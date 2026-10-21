//! The looks' picture galleries: the person's own pictures, several per slot
//! (Blue Archive's lobby, and Konosuba's Megumin, Aqua and Darkness), one of
//! them shown. Kept in the app's config folder as `pictures/<slot>/`: each
//! picture's prepared original `<id>.png`, its cutout `<id>-cut.png` when it
//! has one, and `gallery.json` with the order, which one is shown and whether
//! each shows its cutout. Served to the window as `artwork://localhost/
//! picture/<slot>[/<id>]` (`/lobby` for Blue Archive's shown one).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use tauri::http::Response;

use crate::lobby::lobby_response;

/// The galleries, in the order the window lists them.
pub const SLOTS: [&str; 4] = ["bluearchive", "megumin", "aqua", "darkness"];
/// The most pictures one gallery holds.
pub const MAX_PICTURES: usize = 50;

/// One picture: its id, whether it shows its cutout, whether a cut was
/// asked for and hasn't finished (so a cut cut short by closing the app is
/// noticed at the next start), and why its last cut failed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub cutout: bool,
    #[serde(default)]
    pub pending: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
}

/// A gallery's `gallery.json`: the pictures in order and the one shown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GalleryFile {
    pub chosen: Option<String>,
    pub items: Vec<Item>,
    /// Raised by every change, so the window can tell an older copy from a newer one.
    pub revision: u64,
    /// Whether the single picture of earlier versions has been moved in.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub migrated: bool,
}

pub struct Pictures {
    root: PathBuf,
    /// Held while a gallery is read and written, so a command and the cutout
    /// worker never interleave.
    lock: Mutex<()>,
    /// The latest revision given out, so revisions only rise even after a
    /// gallery was rebuilt.
    revision: AtomicU64,
}

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A new 8-hex-digit id: the clock mixed with a counter.
fn new_id() -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let count = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{:08x}", (nanos as u32) ^ count.wrapping_mul(0x9E37_79B9))
}

/// A new id no picture of `file` has.
fn fresh_id(file: &GalleryFile) -> String {
    let mut id = new_id();
    while file.items.iter().any(|item| item.id == id) {
        id = new_id();
    }
    id
}

/// The picture id a file of a gallery folder belongs to (`<id>.png`, `<id>-cut.png`).
fn picture_of(name: &str) -> Option<&str> {
    let id = name.strip_suffix("-cut.png").or_else(|| name.strip_suffix(".png"))?;
    valid_id(id).then_some(id)
}

fn valid_id(id: &str) -> bool {
    id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn slot_ok(slot: &str) -> Result<(), String> {
    if SLOTS.contains(&slot) { Ok(()) } else { Err("Unknown picture".into()) }
}

/// Write `bytes` to `file` through a temporary file beside it, on the disk
/// before it takes the file's place (so a power cut leaves the old or the new).
fn write_atomic(file: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let temporary = file.with_extension("tmp");
    let written = (|| {
        let mut out = fs::File::create(&temporary)?;
        out.write_all(bytes)?;
        out.sync_all()
    })();
    written.and_then(|()| fs::rename(&temporary, file)).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

impl Pictures {
    /// The galleries under `root` (`<config>/pictures`).
    pub fn new(root: PathBuf) -> Self {
        Pictures { root, lock: Mutex::new(()), revision: AtomicU64::new(0) }
    }

    fn dir(&self, slot: &str) -> PathBuf {
        self.root.join(slot)
    }

    /// Slot `slot`'s gallery; when its `gallery.json` is damaged or missing,
    /// rebuilt from the pictures in its folder (none: an empty gallery). A file
    /// that's there but can't be read (locked, say) is an error, so nothing is
    /// changed or tidied on the strength of a list that only looks empty.
    fn read(&self, slot: &str) -> Result<GalleryFile, String> {
        match fs::read(self.dir(slot).join("gallery.json")) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_else(|_| self.rebuild(slot))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(self.rebuild(slot)),
            Err(e) => Err(format!("Couldn't read the gallery: {e}")),
        }
    }

    /// A gallery of the pictures in slot `slot`'s folder, oldest first, each
    /// showing its cutout when it has one, the first shown.
    fn rebuild(&self, slot: &str) -> GalleryFile {
        let mut found: Vec<(SystemTime, String)> = fs::read_dir(self.dir(slot))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let id = name.strip_suffix(".png").filter(|id| valid_id(id))?.to_string();
                let modified = entry.metadata().and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH);
                Some((modified, id))
            })
            .collect();
        found.sort();
        let items: Vec<Item> = found
            .into_iter()
            .map(|(_, id)| Item { cutout: self.dir(slot).join(format!("{id}-cut.png")).is_file(), id, pending: false, failed: None })
            .collect();
        GalleryFile { chosen: items.first().map(|item| item.id.clone()), items, ..GalleryFile::default() }
    }

    fn write(&self, slot: &str, file: &GalleryFile) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(file).map_err(|e| e.to_string())?;
        write_atomic(&self.dir(slot).join("gallery.json"), &bytes)
            .map_err(|e| format!("Couldn't save the gallery: {e}"))
    }

    /// Change slot `slot`'s gallery with `change`, under the lock.
    fn update<T>(&self, slot: &str, change: impl FnOnce(&mut GalleryFile) -> Result<T, String>) -> Result<T, String> {
        slot_ok(slot)?;
        let _held = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut file = self.read(slot)?;
        let result = change(&mut file)?;
        let revision = file.revision.max(self.revision.load(Ordering::SeqCst)) + 1;
        self.revision.store(revision, Ordering::SeqCst);
        file.revision = revision;
        self.write(slot, &file)?;
        Ok(result)
    }

    /// Slot `slot`'s gallery (empty when it has none yet).
    pub fn load(&self, slot: &str) -> Result<GalleryFile, String> {
        slot_ok(slot)?;
        let _held = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        self.read(slot)
    }

    /// Add a prepared picture (PNG bytes) at the end; the first one is shown.
    pub fn add(&self, slot: &str, png: &[u8]) -> Result<String, String> {
        self.update(slot, |file| {
            if file.items.len() >= MAX_PICTURES {
                return Err("A gallery holds up to 50 pictures".into());
            }
            let id = fresh_id(file);
            write_atomic(&self.dir(slot).join(format!("{id}.png")), png)
                .map_err(|e| format!("Couldn't save the picture: {e}"))?;
            file.items.push(Item { id: id.clone(), cutout: false, pending: false, failed: None });
            if file.chosen.is_none() {
                file.chosen = Some(id.clone());
            }
            Ok(id)
        })
    }

    /// Remove a picture and its files; when it was shown, the next one shows
    /// (or the previous, or none).
    pub fn remove(&self, slot: &str, id: &str) -> Result<GalleryFile, String> {
        self.update(slot, |file| {
            let Some(index) = file.items.iter().position(|item| item.id == id) else {
                return Ok(file.clone());
            };
            file.items.remove(index);
            for name in [format!("{id}.png"), format!("{id}-cut.png")] {
                let _ = fs::remove_file(self.dir(slot).join(name));
            }
            if file.chosen.as_deref() == Some(id) {
                file.chosen = file.items.get(index).or(index.checked_sub(1).and_then(|i| file.items.get(i))).map(|item| item.id.clone());
            }
            Ok(file.clone())
        })
    }

    /// Show picture `id`.
    pub fn choose(&self, slot: &str, id: &str) -> Result<GalleryFile, String> {
        self.update(slot, |file| {
            if !file.items.iter().any(|item| item.id == id) {
                return Err("That picture is gone".into());
            }
            file.chosen = Some(id.to_string());
            Ok(file.clone())
        })
    }

    /// Show picture `id`'s cutout (`on`) or its original.
    pub fn set_cutout(&self, slot: &str, id: &str, on: bool) -> Result<GalleryFile, String> {
        self.update(slot, |file| {
            let item = file.items.iter_mut().find(|item| item.id == id).ok_or("That picture is gone")?;
            item.cutout = on;
            Ok(file.clone())
        })
    }

    /// Mark picture `id` as waiting for (or done with) its cut; an earlier
    /// failure is forgotten.
    pub fn set_pending(&self, slot: &str, id: &str, pending: bool) -> Result<GalleryFile, String> {
        self.update(slot, |file| {
            let item = file.items.iter_mut().find(|item| item.id == id).ok_or("That picture is gone")?;
            item.pending = pending;
            item.failed = None;
            Ok(file.clone())
        })
    }

    /// Note that picture `id`'s cut failed, and why.
    pub fn set_failed(&self, slot: &str, id: &str, reason: &str) -> Result<GalleryFile, String> {
        self.update(slot, |file| {
            let item = file.items.iter_mut().find(|item| item.id == id).ok_or("That picture is gone")?;
            item.pending = false;
            item.failed = Some(reason.to_string());
            Ok(file.clone())
        })
    }

    /// Clear what an interrupted write left in the galleries: temporary
    /// files, and pictures no gallery lists. A damaged `gallery.json` is
    /// rebuilt from its pictures first, so none of them is lost.
    pub fn tidy(&self) {
        for slot in SLOTS {
            let dir = self.dir(slot);
            if !dir.is_dir() {
                continue;
            }
            let tidied = self.update(slot, |file| {
                for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
                    let Ok(name) = entry.file_name().into_string() else { continue };
                    let listed = picture_of(&name).map(|id| file.items.iter().any(|item| item.id == id));
                    if name.ends_with(".tmp") || listed == Some(false) {
                        let _ = fs::remove_file(entry.path());
                    }
                }
                Ok(())
            });
            if let Err(e) = tidied {
                eprintln!("pictures: {e}");
            }
        }
    }

    /// Keep picture `id`'s cutout (PNG bytes) and show it, the cut done. A
    /// picture removed meanwhile gets no cut file.
    pub fn save_cut(&self, slot: &str, id: &str, png: &[u8]) -> Result<GalleryFile, String> {
        self.update(slot, |file| {
            let item = file.items.iter_mut().find(|item| item.id == id).ok_or("That picture is gone")?;
            write_atomic(&self.dir(slot).join(format!("{id}-cut.png")), png)
                .map_err(|e| format!("Couldn't save the cutout: {e}"))?;
            item.cutout = true;
            item.pending = false;
            item.failed = None;
            Ok(file.clone())
        })
    }

    /// Where picture `id`'s prepared original is.
    pub fn original_file(&self, slot: &str, id: &str) -> Result<PathBuf, String> {
        slot_ok(slot)?;
        if !valid_id(id) {
            return Err("That picture is gone".into());
        }
        Ok(self.dir(slot).join(format!("{id}.png")))
    }

    /// Whether picture `id` has been cut out.
    pub fn has_cut(&self, slot: &str, id: &str) -> bool {
        slot_ok(slot).is_ok() && valid_id(id) && self.dir(slot).join(format!("{id}-cut.png")).is_file()
    }

    /// The file picture `id` shows: its cutout when on and present, else its original.
    pub fn shown_file(&self, slot: &str, id: &str) -> Option<PathBuf> {
        let file = self.load(slot).ok()?;
        let item = file.items.iter().find(|item| item.id == id)?;
        let original = self.original_file(slot, id).ok()?;
        let cut = self.dir(slot).join(format!("{id}-cut.png"));
        Some(if item.cutout && cut.is_file() { cut } else { original })
    }

    /// The file of the picture slot `slot` shows, if any.
    pub fn chosen_file(&self, slot: &str) -> Option<PathBuf> {
        let chosen = self.load(slot).ok()?.chosen?;
        self.shown_file(slot, &chosen)
    }

    /// Move the single pictures of earlier versions (`lobby.png`,
    /// `picture-<character>.png` in the config folder) in as their gallery's
    /// first, shown picture, once: the gallery notes it, so an old file that
    /// couldn't be removed isn't moved in again.
    pub fn migrate(&self, config_dir: &Path) -> Result<(), String> {
        for slot in SLOTS {
            let old = match slot {
                "bluearchive" => config_dir.join("lobby.png"),
                _ => config_dir.join(format!("picture-{slot}.png")),
            };
            if !old.is_file() {
                continue;
            }
            self.update(slot, |file| {
                if file.migrated {
                    return Ok(());
                }
                let png = fs::read(&old).map_err(|e| format!("Couldn't move the old picture: {e}"))?;
                let id = fresh_id(file);
                write_atomic(&self.dir(slot).join(format!("{id}.png")), &png)
                    .map_err(|e| format!("Couldn't save the picture: {e}"))?;
                // It comes first and is shown.
                file.items.insert(0, Item { id: id.clone(), cutout: false, pending: false, failed: None });
                file.chosen = Some(id);
                file.migrated = true;
                Ok(())
            })?;
            fs::remove_file(&old).map_err(|e| format!("Couldn't move the old picture: {e}"))?;
        }
        Ok(())
    }
}

/// The response for a picture address, or None when `request_path` isn't one:
/// `/lobby` (Blue Archive's shown picture), `/picture/<slot>` (the shown one),
/// `/picture/<slot>/<id>` (that picture). The window's addresses arrive
/// percent-encoded ("/picture%2Faqua%2F<id>").
pub fn picture_response(pictures: &Pictures, request_path: &str) -> Option<Response<Vec<u8>>> {
    let decoded = percent_decode_str(request_path).decode_utf8().ok()?;
    let path = decoded.as_ref();
    let rest = match path.strip_prefix("/picture/") {
        Some(rest) => rest,
        None if path == "/lobby" => "bluearchive",
        None => return None,
    };
    let file = match rest.split_once('/') {
        Some((slot, id)) if valid_id(id) => pictures.shown_file(slot, id),
        Some(_) => None,
        None => pictures.chosen_file(rest),
    };
    Some(match file {
        Some(file) => lobby_response(&file),
        None => Response::builder().status(404).body(Vec::new()).expect("static response parts are valid"),
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use music_core::testutil::solid_png;

    use super::*;

    fn png() -> Vec<u8> {
        solid_png(8, [200, 30, 30])
    }

    fn gallery(dir: &Path) -> Pictures {
        Pictures::new(dir.join("pictures"))
    }

    fn ids(file: &GalleryFile) -> Vec<String> {
        file.items.iter().map(|item| item.id.clone()).collect()
    }

    #[test]
    fn adding_appends_and_chooses_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = gallery(dir.path());
        let a = pictures.add("aqua", &png()).unwrap();
        let b = pictures.add("aqua", &png()).unwrap();
        let file = pictures.load("aqua").unwrap();
        assert_eq!(ids(&file), [a.clone(), b]);
        assert_eq!(file.chosen.as_deref(), Some(a.as_str()));
        assert!(pictures.original_file("aqua", &a).unwrap().is_file());
    }

    #[test]
    fn removing_the_chosen_picks_the_next_then_previous_then_none() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = gallery(dir.path());
        let a = pictures.add("megumin", &png()).unwrap();
        let b = pictures.add("megumin", &png()).unwrap();
        let c = pictures.add("megumin", &png()).unwrap();
        pictures.choose("megumin", &b).unwrap();
        let file = pictures.remove("megumin", &b).unwrap();
        assert_eq!(file.chosen.as_deref(), Some(c.as_str()));
        let file = pictures.remove("megumin", &c).unwrap();
        assert_eq!(file.chosen.as_deref(), Some(a.as_str()));
        let file = pictures.remove("megumin", &a).unwrap();
        assert_eq!(file.chosen, None);
        assert!(file.items.is_empty());
        assert!(!pictures.original_file("megumin", &a).unwrap().exists());
    }

    #[test]
    fn the_fifty_first_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = gallery(dir.path());
        for _ in 0..MAX_PICTURES {
            pictures.add("darkness", &png()).unwrap();
        }
        assert_eq!(pictures.add("darkness", &png()).unwrap_err(), "A gallery holds up to 50 pictures");
        assert_eq!(pictures.load("darkness").unwrap().items.len(), 50);
    }

    #[test]
    fn two_adds_in_a_row_keep_order_and_ids_unique() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = gallery(dir.path());
        let added: Vec<String> = (0..20).map(|_| pictures.add("bluearchive", &png()).unwrap()).collect();
        assert_eq!(ids(&pictures.load("bluearchive").unwrap()), added);
        let mut unique = added.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 20);
        assert!(added.iter().all(|id| id.len() == 8 && id.chars().all(|c| c.is_ascii_hexdigit())));
    }

    #[test]
    fn cutout_flag_picks_the_shown_file() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = gallery(dir.path());
        let a = pictures.add("aqua", &png()).unwrap();
        let original = pictures.original_file("aqua", &a).unwrap();
        assert_eq!(pictures.shown_file("aqua", &a), Some(original.clone()));
        pictures.save_cut("aqua", &a, &png()).unwrap();
        pictures.set_cutout("aqua", &a, true).unwrap();
        let shown = pictures.shown_file("aqua", &a).unwrap();
        assert!(shown.ends_with(format!("{a}-cut.png")));
        pictures.set_cutout("aqua", &a, false).unwrap();
        assert_eq!(pictures.shown_file("aqua", &a), Some(original));
        assert_eq!(pictures.chosen_file("aqua"), pictures.shown_file("aqua", &a));
    }

    #[test]
    fn migration_moves_old_pictures_in_as_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path();
        fs::write(config.join("lobby.png"), png()).unwrap();
        fs::write(config.join("picture-aqua.png"), png()).unwrap();
        let pictures = gallery(config);
        pictures.migrate(config).unwrap();
        assert!(!config.join("lobby.png").exists());
        assert!(!config.join("picture-aqua.png").exists());
        for slot in ["bluearchive", "aqua"] {
            let file = pictures.load(slot).unwrap();
            assert_eq!(file.items.len(), 1);
            assert!(!file.items[0].cutout);
            assert_eq!(file.chosen.as_deref(), Some(file.items[0].id.as_str()));
            assert!(pictures.chosen_file(slot).unwrap().is_file());
        }
        assert!(pictures.load("megumin").unwrap().items.is_empty());
        pictures.migrate(config).unwrap();
        assert_eq!(pictures.load("aqua").unwrap().items.len(), 1);
    }

    #[test]
    fn serving_routes_and_refuses() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = gallery(dir.path());
        let a = pictures.add("aqua", &png()).unwrap();
        pictures.add("bluearchive", &png()).unwrap();
        let status = |path: &str| picture_response(&pictures, path).map(|r| r.status().as_u16());
        assert_eq!(status("/picture/aqua"), Some(200));
        assert_eq!(status(&format!("/picture%2Faqua%2F{a}")), Some(200));
        assert_eq!(status(&format!("/picture/aqua/{a}")), Some(200));
        assert_eq!(status("/picture/aqua/../../x"), Some(404));
        assert_eq!(status("/picture/aqua/zzzzzzzz"), Some(404));
        assert_eq!(status("/picture/megumin"), Some(404));
        assert_eq!(status("/picture/bard"), Some(404));
        assert_eq!(status("/lobby"), Some(200));
        assert_eq!(status("/artist/x"), None);
    }

    #[test]
    fn a_failure_is_kept_with_its_reason_until_the_next_try() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = gallery(dir.path());
        let a = pictures.add("aqua", &png()).unwrap();
        pictures.set_pending("aqua", &a, true).unwrap();
        pictures.set_failed("aqua", &a, "No character found in this picture").unwrap();
        let item = &pictures.load("aqua").unwrap().items[0];
        assert!(!item.pending);
        assert_eq!(item.failed.as_deref(), Some("No character found in this picture"));
        pictures.set_pending("aqua", &a, true).unwrap();
        assert_eq!(pictures.load("aqua").unwrap().items[0].failed, None);
    }

    #[test]
    fn every_change_raises_the_revision() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = gallery(dir.path());
        assert_eq!(pictures.load("aqua").unwrap().revision, 0);
        let a = pictures.add("aqua", &png()).unwrap();
        let after_add = pictures.load("aqua").unwrap().revision;
        pictures.choose("aqua", &a).unwrap();
        let after_choose = pictures.load("aqua").unwrap().revision;
        pictures.remove("aqua", &a).unwrap();
        let after_remove = pictures.load("aqua").unwrap().revision;
        assert!(0 < after_add && after_add < after_choose && after_choose < after_remove);
    }

    #[test]
    fn a_damaged_gallery_is_rebuilt_from_its_pictures() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = gallery(dir.path());
        let a = pictures.add("aqua", &png()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let b = pictures.add("aqua", &png()).unwrap();
        pictures.save_cut("aqua", &b, &png()).unwrap();
        let json = dir.path().join("pictures/aqua/gallery.json");
        fs::write(&json, b"{\"chosen\": \"").unwrap();
        let file = pictures.load("aqua").unwrap();
        assert_eq!(ids(&file), [a.clone(), b]);
        assert!(!file.items[0].cutout && file.items[1].cutout);
        assert_eq!(file.chosen.as_deref(), Some(a.as_str()));
    }

    #[test]
    fn tidying_removes_leftovers_and_pictures_no_gallery_has() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = gallery(dir.path());
        let a = pictures.add("aqua", &png()).unwrap();
        let folder = dir.path().join("pictures/aqua");
        fs::write(folder.join("gallery.tmp"), b"half").unwrap();
        fs::write(folder.join("0badf00d.png"), png()).unwrap();
        fs::write(folder.join("0badf00d-cut.png"), png()).unwrap();
        fs::write(folder.join("notes.txt"), b"keep me").unwrap();
        pictures.tidy();
        assert!(!folder.join("gallery.tmp").exists());
        assert!(!folder.join("0badf00d.png").exists());
        assert!(!folder.join("0badf00d-cut.png").exists());
        assert!(folder.join("notes.txt").exists());
        assert!(folder.join(format!("{a}.png")).exists());
        assert_eq!(ids(&pictures.load("aqua").unwrap()), [a]);
        // Galleries never used stay absent.
        assert!(!dir.path().join("pictures/megumin").exists());
    }

    #[test]
    fn migration_runs_once_even_when_the_old_file_stays() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path();
        fs::write(config.join("picture-aqua.png"), png()).unwrap();
        let pictures = gallery(config);
        pictures.migrate(config).unwrap();
        // As if removing the old file had failed: it's still there next start.
        fs::write(config.join("picture-aqua.png"), png()).unwrap();
        pictures.migrate(config).unwrap();
        assert_eq!(pictures.load("aqua").unwrap().items.len(), 1);
        assert!(!config.join("picture-aqua.png").exists());
    }

    #[test]
    fn a_missing_gallery_file_keeps_its_pictures() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = gallery(dir.path());
        let a = pictures.add("aqua", &png()).unwrap();
        fs::remove_file(dir.path().join("pictures/aqua/gallery.json")).unwrap();
        pictures.tidy();
        assert!(dir.path().join(format!("pictures/aqua/{a}.png")).exists());
        assert_eq!(ids(&pictures.load("aqua").unwrap()), [a]);
    }
}
