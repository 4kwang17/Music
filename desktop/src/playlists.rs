//! Playlists in the music folder, matched to the loaded library.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError, RwLockWriteGuard};
use std::time::SystemTime;

use music_core::artwork::{PhotoKind, photo_key, remove_photo, rename_photo};
use music_core::playlists::{self as files, Entry, Matcher, Playlist};
use music_core::{Library, TrackId};
use serde::Serialize;

use crate::backend::{AppState, loaded_library};

/// The playlists in the music folder, matched to the loaded library.
#[derive(Default)]
pub struct Playlists {
    list: Vec<Matched>,
    /// Names of playlist files that couldn't be read.
    unreadable: Vec<String>,
    /// The revision the last saved or reloaded playlist got.
    last_revision: u64,
}

/// A playlist, the library song each entry is (if found), its revision, and
/// its file's stamp when it was read.
struct Matched {
    playlist: Playlist,
    track_ids: Vec<Option<TrackId>>,
    revision: u64,
    stamp: Option<Stamp>,
}

/// When a playlist file last changed, and its size: what another app writing
/// it changes.
type Stamp = (SystemTime, u64);

fn stamp(path: &Path) -> Option<Stamp> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

const CHANGED: &str = "The playlist changed. Try again";

impl Playlists {
    fn next_revision(&mut self) -> u64 {
        self.last_revision += 1;
        self.last_revision
    }

    fn index_of(&self, name: &str) -> Result<usize, String> {
        self.list
            .iter()
            .position(|m| m.playlist.name == name)
            .ok_or_else(|| format!("No playlist called {name}"))
    }

    /// The playlist called `name` as shown at `revision`, or why not.
    fn current(&self, name: &str, revision: u64) -> Result<usize, String> {
        let index = self.index_of(name)?;
        if self.list[index].revision != revision {
            return Err(CHANGED.into());
        }
        Ok(index)
    }

    /// `playlist`, just read from its file in the music folder `root`, matched.
    fn matched(&mut self, playlist: Playlist, root: &Path, matcher: &Matcher) -> Matched {
        let stamp = stamp(&files::playlist_path(root, &playlist.name));
        let track_ids = playlist.entries.iter().map(|e| matcher.find(&e.path)).collect();
        Matched {
            playlist,
            track_ids,
            revision: self.next_revision(),
            stamp,
        }
    }

    /// Put `matched` in the list (replacing the playlist at `replacing`), A–Z.
    fn put(&mut self, replacing: Option<usize>, matched: Matched) {
        match replacing {
            Some(index) => self.list[index] = matched,
            None => self.list.push(matched),
        }
        self.list.sort_by_cached_key(|m| photo_key(&m.playlist.name));
    }

    fn names_except(&self, name: Option<&str>) -> Vec<&str> {
        let names = self.list.iter().map(|m| m.playlist.name.as_str());
        names.filter(|n| Some(*n) != name).collect()
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistsDto {
    pub playlists: Vec<PlaylistDto>,
    pub unreadable: Vec<String>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDto {
    pub name: String,
    pub revision: u64,
    pub entries: Vec<EntryDto>,
}

/// A playlist entry: its song, or for a song not found, a label and length.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryDto {
    pub track_id: Option<TrackId>,
    /// The `#EXTINF` title, else the file name.
    pub label: String,
    /// Only for songs not found; found songs use their own length.
    pub duration_ms: Option<u64>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddReport {
    pub added: usize,
    pub skipped: usize,
    pub playlists: PlaylistsDto,
}

fn write(state: &AppState) -> RwLockWriteGuard<'_, Playlists> {
    state.playlists.write().unwrap_or_else(PoisonError::into_inner)
}

/// The loaded library and its folder, or why there's none.
fn music(state: &AppState) -> Result<(Arc<Library>, PathBuf), String> {
    let library = loaded_library(state);
    if library.root.as_os_str().is_empty() {
        return Err("Choose a music folder first".into());
    }
    let root = library.root.clone();
    Ok((library, root))
}

/// Every scan numbers the songs anew, so older ids may be other songs now.
fn check_generation(state: &AppState, generation: u64) -> Result<(), String> {
    if state.library_generation.load(Ordering::SeqCst) != generation {
        return Err("The library was rescanned. Select the songs again".into());
    }
    Ok(())
}

/// Read every playlist again and match it to the loaded library. Photos of
/// playlists whose files were deleted outside the app go too.
pub fn reload(state: &AppState) {
    let library = loaded_library(state);
    let root = &library.root;
    // Held throughout, so a playlist made meanwhile can't lose its new photo.
    let mut playlists = write(state);
    let listed = if root.as_os_str().is_empty() {
        Ok((Vec::new(), Vec::new()))
    } else {
        files::read_playlists(root)
    };
    // Only a full listing proves a playlist gone, and only one the app had
    // listed, whose own file is now missing, loses its photo. Anything less
    // sure (a folder not synced yet, a file a sync client renamed) keeps it.
    if let Ok((found, unreadable)) = &listed {
        let names = found.iter().map(|p| p.name.as_str());
        let present: HashSet<String> =
            names.chain(unreadable.iter().map(String::as_str)).map(photo_key).collect();
        for gone in playlists.list.iter().map(|m| &m.playlist.name) {
            let missing = fs::metadata(files::playlist_path(root, gone))
                .is_err_and(|e| e.kind() == io::ErrorKind::NotFound);
            if missing && !present.contains(&photo_key(gone)) {
                let _ = remove_photo(root, PhotoKind::Playlist, &photo_key(gone));
            }
        }
    }
    let (found, unreadable) = listed.unwrap_or_default();
    let matcher = Matcher::new(&library);
    playlists.list = found.into_iter().map(|p| playlists.matched(p, root, &matcher)).collect();
    playlists.unreadable = unreadable;
}

pub fn playlists_dto(state: &AppState) -> PlaylistsDto {
    let playlists = state.playlists.read().unwrap_or_else(PoisonError::into_inner);
    dto(&playlists)
}

fn dto(playlists: &Playlists) -> PlaylistsDto {
    let entry = |(entry, &track_id): (&Entry, &Option<TrackId>)| EntryDto {
        track_id,
        label: entry.title.clone().unwrap_or_else(|| file_name(&entry.path)),
        duration_ms: entry.duration_ms.filter(|_| track_id.is_none()),
    };
    PlaylistsDto {
        playlists: playlists
            .list
            .iter()
            .map(|m| PlaylistDto {
                name: m.playlist.name.clone(),
                revision: m.revision,
                entries: m.playlist.entries.iter().zip(&m.track_ids).map(entry).collect(),
            })
            .collect(),
        unreadable: playlists.unreadable.clone(),
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Save `playlist` (replacing the one at `replacing`), then read it back, so
/// the list shows exactly what's on disk. A file another app changed since it
/// was read, or made since the last scan, is read again instead.
fn save(
    playlists: &mut Playlists,
    replacing: Option<usize>,
    library: &Library,
    root: &Path,
    playlist: Playlist,
) -> Result<(), String> {
    let path = files::playlist_path(root, &playlist.name);
    let refusal = match replacing {
        Some(index) if stamp(&path) != playlists.list[index].stamp => Some(CHANGED.to_string()),
        None if path.exists() => {
            Some(format!("There's already a playlist called {}", playlist.name))
        }
        _ => None,
    };
    if let Some(refusal) = refusal {
        reread(playlists, library, root, &playlist.name);
        return Err(refusal);
    }
    let matcher = Matcher::new(library);
    files::write_playlist(root, &playlist, library, &matcher).map_err(|e| format!("{e:#}"))?;
    let saved = files::read_playlist(&path)
        .map_err(|e| format!("Couldn't save {}: {e:#}", playlist.name))?;
    let matched = playlists.matched(saved, root, &matcher);
    playlists.put(replacing, matched);
    Ok(())
}

/// Read the playlist file `name` again, after another app changed or made it.
fn reread(playlists: &mut Playlists, library: &Library, root: &Path, name: &str) {
    let index = playlists.index_of(name).ok();
    match files::read_playlist(&files::playlist_path(root, name)) {
        Ok(playlist) => {
            let matched = playlists.matched(playlist, root, &Matcher::new(library));
            playlists.put(index, matched);
        }
        // Gone, or not readable: the list shouldn't offer it.
        Err(_) => {
            if let Some(index) = index {
                playlists.list.remove(index);
            }
        }
    }
}

/// Library songs `ids` (each once) as playlist entries; ids not in the library are left out.
fn entries(library: &Library, ids: &[TrackId]) -> Vec<Entry> {
    let mut seen = HashSet::new();
    ids.iter()
        .filter(|id| seen.insert(**id))
        .filter_map(|&id| library.get(id))
        .map(Entry::for_track)
        .collect()
}

/// Make a playlist called `name` holding `ids` (from library `generation`).
pub fn create(
    state: &AppState,
    name: &str,
    ids: &[TrackId],
    generation: u64,
) -> Result<PlaylistsDto, String> {
    let (library, root) = music(state)?;
    check_generation(state, generation)?;
    let mut playlists = write(state);
    let name = files::check_name(name, &playlists.names_except(None))?;
    let playlist = Playlist {
        name,
        entries: entries(&library, ids),
    };
    save(&mut playlists, None, &library, &root, playlist)?;
    Ok(dto(&playlists))
}

/// Add `ids` (from library `generation`) at the end, skipping songs already there.
pub fn add(
    state: &AppState,
    name: &str,
    ids: &[TrackId],
    generation: u64,
) -> Result<AddReport, String> {
    let (library, root) = music(state)?;
    check_generation(state, generation)?;
    let mut playlists = write(state);
    let index = playlists.index_of(name)?;
    let present: HashSet<TrackId> =
        playlists.list[index].track_ids.iter().flatten().copied().collect();
    let new: Vec<TrackId> = ids.iter().copied().filter(|id| !present.contains(id)).collect();
    let added = entries(&library, &new);
    let report = (added.len(), ids.len() - new.len());
    if !added.is_empty() {
        let mut playlist = playlists.list[index].playlist.clone();
        playlist.entries.extend(added);
        save(&mut playlists, Some(index), &library, &root, playlist)?;
    }
    Ok(AddReport {
        added: report.0,
        skipped: report.1,
        playlists: dto(&playlists),
    })
}

/// Point every entry for song `from` at song `to` instead (Match videos
/// replacing a YouTube copy with the person's own); how many playlists changed.
pub fn replace_song(state: &AppState, from: TrackId, to: TrackId) -> Result<usize, String> {
    let (library, root) = music(state)?;
    let to = library.get(to).ok_or("That song isn't in the library")?;
    let mut playlists = write(state);
    let holding: Vec<usize> =
        (0..playlists.list.len()).filter(|&i| playlists.list[i].track_ids.contains(&Some(from))).collect();
    for &index in &holding {
        let matched = &playlists.list[index];
        let mut playlist = matched.playlist.clone();
        for (entry, id) in playlist.entries.iter_mut().zip(&matched.track_ids) {
            if *id == Some(from) {
                *entry = Entry::for_track(to);
            }
        }
        save(&mut playlists, Some(index), &library, &root, playlist)?;
    }
    Ok(holding.len())
}

/// Take the entries at `positions` out of the playlist shown at `revision`.
pub fn remove(
    state: &AppState,
    name: &str,
    positions: &[usize],
    revision: u64,
) -> Result<PlaylistsDto, String> {
    let (library, root) = music(state)?;
    let mut playlists = write(state);
    let index = playlists.current(name, revision)?;
    let mut playlist = playlists.list[index].playlist.clone();
    if positions.iter().any(|&p| p >= playlist.entries.len()) {
        return Err(CHANGED.into());
    }
    let mut position = 0;
    playlist.entries.retain(|_| {
        let keep = !positions.contains(&position);
        position += 1;
        keep
    });
    save(&mut playlists, Some(index), &library, &root, playlist)?;
    Ok(dto(&playlists))
}

/// Move the entries at `positions` to index `to` of the list without them.
pub fn move_in(
    state: &AppState,
    name: &str,
    positions: &[usize],
    to: usize,
    revision: u64,
) -> Result<PlaylistsDto, String> {
    let (library, root) = music(state)?;
    let mut playlists = write(state);
    let index = playlists.current(name, revision)?;
    let mut playlist = playlists.list[index].playlist.clone();
    files::move_entries(&mut playlist.entries, positions, to)?;
    save(&mut playlists, Some(index), &library, &root, playlist)?;
    Ok(dto(&playlists))
}

/// Give the playlist `name` the name `new_name`, with its photo.
pub fn rename(state: &AppState, name: &str, new_name: &str) -> Result<PlaylistsDto, String> {
    let (library, root) = music(state)?;
    let mut playlists = write(state);
    let index = playlists.index_of(name)?;
    let new_name = files::check_name(new_name, &playlists.names_except(Some(name)))?;
    let (from, to) = (files::playlist_path(&root, name), files::playlist_path(&root, &new_name));
    let (old_key, new_key) = (photo_key(name), photo_key(&new_name));
    // Unless only the capitals change, a file there is another app's playlist,
    // made since the last scan.
    if old_key != new_key && to.exists() {
        reread(&mut playlists, &library, &root, &new_name);
        return Err(format!("There's already a playlist called {new_name}"));
    }
    fs::rename(&from, &to).map_err(|e| format!("Couldn't rename {name}: {e}"))?;
    if let Err(e) = rename_photo(&root, PhotoKind::Playlist, &old_key, &new_key) {
        // The photo can't follow: keep the old name, so the two stay together.
        let _ = fs::rename(&to, &from);
        return Err(format!("{e:#}"));
    }
    let renamed = files::read_playlist(&to).map_err(|e| format!("{e:#}"))?;
    let matched = playlists.matched(renamed, &root, &Matcher::new(&library));
    playlists.put(Some(index), matched);
    Ok(dto(&playlists))
}

/// Delete the playlist `name` and its photo. Its songs stay.
pub fn delete(state: &AppState, name: &str) -> Result<PlaylistsDto, String> {
    let (_, root) = music(state)?;
    let mut playlists = write(state);
    let index = playlists.index_of(name)?;
    // The photo first: if it can't go, nothing has changed yet.
    remove_photo(&root, PhotoKind::Playlist, &photo_key(name)).map_err(|e| format!("{e:#}"))?;
    match fs::remove_file(files::playlist_path(&root, name)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            return Err(format!("Couldn't delete {name}: {e}"));
        }
        _ => {}
    }
    playlists.list.remove(index);
    Ok(dto(&playlists))
}

/// `name` trimmed, if a playlist can be called that (renaming `renaming`); else why not.
pub fn check_name(state: &AppState, name: &str, renaming: Option<&str>) -> Result<String, String> {
    let playlists = state.playlists.read().unwrap_or_else(PoisonError::into_inner);
    files::check_name(name, &playlists.names_except(renaming))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Arc;

    use music_core::artwork::photo_path;
    use music_core::playlists::{playlist_dir, playlist_path};
    use music_core::testutil::{solid_png, write_wav};
    use music_core::{Library, scan};

    use super::*;
    use crate::backend::test_state;
    use crate::photos::{PhotoTarget, change_photo, photos_dto};

    /// A music folder of untagged WAVs, so the ids follow the names.
    fn music(names: &[&str]) -> (tempfile::TempDir, Library) {
        let dir = tempfile::tempdir().unwrap();
        for name in names {
            write_wav(&dir.path().join(name), 0.2, 440.0);
        }
        let library = scan(dir.path(), None, |_, _| {});
        (dir, library)
    }

    fn ids(dto: &PlaylistsDto, name: &str) -> Vec<Option<TrackId>> {
        let playlist = dto.playlists.iter().find(|p| p.name == name).unwrap();
        playlist.entries.iter().map(|e| e.track_id).collect()
    }

    fn names(dto: &PlaylistsDto) -> Vec<&str> {
        dto.playlists.iter().map(|p| p.name.as_str()).collect()
    }

    fn give_photo(state: &AppState, dir: &Path, name: &str) {
        let png = dir.join("photo.png");
        fs::write(&png, solid_png(16, [1, 2, 3])).unwrap();
        let target = PhotoTarget::Playlist { name: name.into() };
        change_photo(state, &target, Some(&png)).unwrap();
    }

    const CHANGED: &str = "The playlist changed. Try again";

    #[test]
    fn create_then_add_skips_songs_already_there() {
        let (dir, library) = music(&["a.wav", "b.wav"]);
        let state = test_state(library, 1);

        create(&state, "Rainy days", &[0], 1).unwrap();
        let report = add(&state, "Rainy days", &[0, 1], 1).unwrap();

        assert_eq!((report.added, report.skipped), (1, 1));
        assert_eq!(ids(&report.playlists, "Rainy days"), [Some(0), Some(1)]);
        let text = fs::read_to_string(playlist_path(dir.path(), "Rainy days")).unwrap();
        assert!(text.contains("../a.wav") && text.contains("../b.wav"), "{text}");
    }

    #[test]
    fn remove_and_move_need_the_current_revision() {
        let (_dir, library) = music(&["a.wav", "b.wav", "c.wav"]);
        let state = test_state(library, 1);
        let revision = create(&state, "Mix", &[0, 1, 2], 1).unwrap().playlists[0].revision;

        assert_eq!(remove(&state, "Mix", &[0], revision + 1), Err(CHANGED.into()));

        let moved = move_in(&state, "Mix", &[2], 0, revision).unwrap();
        assert_eq!(ids(&moved, "Mix"), [Some(2), Some(0), Some(1)]);
        let next = moved.playlists[0].revision;
        let removed = remove(&state, "Mix", &[1], next).unwrap();
        assert_eq!(ids(&removed, "Mix"), [Some(2), Some(1)]);
        assert_eq!(move_in(&state, "Mix", &[0], 1, next), Err(CHANGED.into()));
    }

    #[test]
    fn rename_moves_the_file_and_its_photo() {
        let (dir, library) = music(&["a.wav"]);
        let state = test_state(library, 1);
        create(&state, "Rainy days", &[0], 1).unwrap();
        give_photo(&state, dir.path(), "Rainy days");

        let dto = rename(&state, "Rainy days", "Sunny days").unwrap();

        assert_eq!(names(&dto), ["Sunny days"]);
        assert!(!playlist_path(dir.path(), "Rainy days").exists());
        assert!(playlist_path(dir.path(), "Sunny days").exists());
        assert_eq!(photos_dto(&state).playlists, ["sunny days"]);
    }

    #[test]
    fn renaming_only_the_capitals_works() {
        let (dir, library) = music(&["a.wav"]);
        let state = test_state(library, 1);
        create(&state, "rock", &[0], 1).unwrap();

        let dto = rename(&state, "rock", "Rock").unwrap();

        assert_eq!(names(&dto), ["Rock"]);
        let files: Vec<_> = fs::read_dir(playlist_dir(dir.path()))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(files, ["Rock.m3u8"]);
    }

    #[test]
    fn delete_removes_the_file_and_photo_but_not_the_songs() {
        let (dir, library) = music(&["a.wav"]);
        let state = test_state(library, 1);
        create(&state, "Rainy days", &[0], 1).unwrap();
        give_photo(&state, dir.path(), "Rainy days");

        let dto = delete(&state, "Rainy days").unwrap();

        assert!(dto.playlists.is_empty());
        assert!(!playlist_path(dir.path(), "Rainy days").exists());
        assert!(photos_dto(&state).playlists.is_empty());
        assert!(dir.path().join("a.wav").exists());
        assert_eq!(delete(&state, "Rainy days"), Err("No playlist called Rainy days".into()));
    }

    #[test]
    fn adding_songs_from_before_a_rescan_is_refused() {
        let (_dir, library) = music(&["a.wav"]);
        let state = test_state(library, 2);
        create(&state, "Mix", &[], 2).unwrap();

        let refused = "The library was rescanned. Select the songs again";
        assert_eq!(add(&state, "Mix", &[0], 1).unwrap_err(), refused);
        assert_eq!(create(&state, "Other", &[0], 1).unwrap_err(), refused);
    }

    #[test]
    fn playlists_follow_their_songs_when_a_rescan_renumbers_them() {
        let (dir, library) = music(&["b.wav"]);
        let state = test_state(library, 1);
        create(&state, "Mix", &[0], 1).unwrap();

        // a.wav sorts first, so the rescan gives b.wav the id 1.
        write_wav(&dir.path().join("a.wav"), 0.2, 440.0);
        *state.library.write().unwrap() = Arc::new(scan(dir.path(), None, |_, _| {}));
        reload(&state);

        assert_eq!(ids(&playlists_dto(&state), "Mix"), [Some(1)]);
    }

    #[test]
    fn songs_not_found_stay_in_the_list() {
        let (dir, library) = music(&["a.wav"]);
        fs::create_dir_all(playlist_dir(dir.path())).unwrap();
        let text = "#EXTM3U\n#EXTINF:100,Gone\n../gone.mp3\n";
        fs::write(playlist_path(dir.path(), "Old"), text).unwrap();
        let state = test_state(library, 1);

        reload(&state);

        let dto = playlists_dto(&state);
        let gone = EntryDto {
            track_id: None,
            label: "Gone".into(),
            duration_ms: Some(100_000),
        };
        assert_eq!(dto.playlists[0].entries, [gone]);
    }

    #[test]
    fn unreadable_playlists_are_reported() {
        let (dir, library) = music(&["a.wav"]);
        fs::create_dir_all(playlist_dir(dir.path()).join("Bad.m3u8")).unwrap();
        let state = test_state(library, 1);

        reload(&state);

        assert_eq!(playlists_dto(&state).unreadable, ["Bad"]);
    }

    /// A fine playlist name, but too long for a photo's file name: each % is
    /// written there as %25.
    fn too_long_for_a_photo() -> String {
        "%".repeat(70)
    }

    #[test]
    fn a_playlist_without_a_photo_can_take_a_name_too_long_for_one() {
        let (dir, library) = music(&["a.wav"]);
        let state = test_state(library, 1);
        create(&state, "Mix", &[0], 1).unwrap();
        let long = too_long_for_a_photo();

        let renamed = rename(&state, "Mix", &long).unwrap();
        assert_eq!(names(&renamed), [long.as_str()]);
        assert!(playlist_path(dir.path(), &long).exists());

        assert!(delete(&state, &long).unwrap().playlists.is_empty());
        assert!(!playlist_path(dir.path(), &long).exists());
    }

    #[test]
    fn a_rename_its_photo_cant_follow_changes_nothing() {
        let (dir, library) = music(&["a.wav"]);
        let state = test_state(library, 1);
        create(&state, "Mix", &[0], 1).unwrap();
        give_photo(&state, dir.path(), "Mix");

        let refused = rename(&state, "Mix", &too_long_for_a_photo());

        assert_eq!(refused, Err("That name is too long for a photo".into()));
        assert!(playlist_path(dir.path(), "Mix").exists());
        assert_eq!(names(&playlists_dto(&state)), ["Mix"]);
        assert_eq!(photos_dto(&state).playlists, ["mix"]);
    }

    #[test]
    fn a_photo_that_cant_be_removed_keeps_its_playlist() {
        let (dir, library) = music(&["a.wav"]);
        let state = test_state(library, 1);
        create(&state, "Mix", &[0], 1).unwrap();
        // A folder where the photo goes can't be removed like a file.
        fs::create_dir_all(photo_path(dir.path(), PhotoKind::Playlist, "mix").unwrap()).unwrap();

        assert!(delete(&state, "Mix").is_err());
        assert!(playlist_path(dir.path(), "Mix").exists());
        assert_eq!(names(&playlists_dto(&state)), ["Mix"]);
    }

    #[test]
    fn a_playlist_deleted_elsewhere_loses_its_photo_at_the_next_scan() {
        let (dir, library) = music(&["a.wav"]);
        let state = test_state(library, 1);
        for name in ["Mix", "Keep"] {
            create(&state, name, &[0], 1).unwrap();
            give_photo(&state, dir.path(), name);
        }
        // "Bad" can't be read, but its file is there: its photo stays.
        fs::create_dir_all(playlist_dir(dir.path()).join("Bad.m3u8")).unwrap();
        give_photo(&state, dir.path(), "Bad");
        fs::remove_file(playlist_path(dir.path(), "Mix")).unwrap();

        reload(&state);

        assert_eq!(photos_dto(&state).playlists, ["bad", "keep"]);
    }

    #[test]
    fn only_photos_of_playlists_the_app_listed_can_go() {
        let (dir, library) = music(&["a.wav"]);
        let state = test_state(library, 1);
        create(&state, "Mix", &[0], 1).unwrap();
        // A photo whose playlist this session never listed (a sync still arriving, say).
        give_photo(&state, dir.path(), "Ghost");

        reload(&state);

        assert_eq!(photos_dto(&state).playlists, ["ghost"]);
    }

    #[test]
    fn photos_stay_when_the_playlist_folder_is_missing() {
        let (dir, library) = music(&["a.wav"]);
        let state = test_state(library, 1);
        create(&state, "Mix", &[0], 1).unwrap();
        give_photo(&state, dir.path(), "Mix");
        // Moved aside for a backup, or not synced yet.
        fs::remove_dir_all(playlist_dir(dir.path())).unwrap();

        reload(&state);

        assert_eq!(photos_dto(&state).playlists, ["mix"]);
    }

    #[test]
    fn photos_stay_when_the_playlist_folder_cant_be_read() {
        let (dir, library) = music(&["a.wav"]);
        let state = test_state(library, 1);
        create(&state, "Mix", &[0], 1).unwrap();
        give_photo(&state, dir.path(), "Mix");
        // Something that isn't a folder where the playlists should be.
        fs::remove_dir_all(playlist_dir(dir.path())).unwrap();
        fs::write(playlist_dir(dir.path()), b"").unwrap();

        reload(&state);

        assert_eq!(photos_dto(&state).playlists, ["mix"]);
    }

    /// What another player does: write the playlist file itself.
    fn write_elsewhere(dir: &Path, name: &str, paths: &str) -> String {
        let text = format!("#EXTM3U\n{paths}");
        fs::write(playlist_path(dir, name), &text).unwrap();
        text
    }

    #[test]
    fn changes_another_app_made_are_not_written_over() {
        let (dir, library) = music(&["a.wav", "b.wav", "c.wav", "d.wav"]);
        let state = test_state(library, 1);
        let revision = create(&state, "Mix", &[0, 1], 1).unwrap().playlists[0].revision;
        let file = playlist_path(dir.path(), "Mix");

        // Another player adds c.wav: removing is refused, and the list shows the file.
        let theirs = write_elsewhere(dir.path(), "Mix", "../a.wav\n../b.wav\n../c.wav\n");
        assert_eq!(remove(&state, "Mix", &[0], revision), Err(CHANGED.into()));
        assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
        assert_eq!(ids(&playlists_dto(&state), "Mix"), [Some(0), Some(1), Some(2)]);

        // It changes the file again: adding is refused too.
        let theirs = write_elsewhere(dir.path(), "Mix", "../c.wav\n");
        assert_eq!(add(&state, "Mix", &[3], 1).map(|r| r.added), Err(CHANGED.into()));
        assert_eq!(fs::read_to_string(&file).unwrap(), theirs);
        assert_eq!(ids(&playlists_dto(&state), "Mix"), [Some(2)]);
    }

    #[test]
    fn files_another_app_made_are_not_replaced() {
        let (dir, library) = music(&["a.wav", "b.wav"]);
        let state = test_state(library, 1);
        create(&state, "Mix", &[0], 1).unwrap();
        // Another player saves two playlists before a rescan shows them here.
        let road = write_elsewhere(dir.path(), "Road trip", "../a.wav\n");
        let night = write_elsewhere(dir.path(), "Night drive", "../b.wav\n");

        let renamed = rename(&state, "Mix", "Road trip");
        let created = create(&state, "Night drive", &[1], 1);

        assert_eq!(renamed.unwrap_err(), "There's already a playlist called Road trip");
        assert_eq!(created.unwrap_err(), "There's already a playlist called Night drive");
        assert_eq!(fs::read_to_string(playlist_path(dir.path(), "Road trip")).unwrap(), road);
        assert_eq!(fs::read_to_string(playlist_path(dir.path(), "Night drive")).unwrap(), night);
        assert!(playlist_path(dir.path(), "Mix").exists());
        assert_eq!(names(&playlists_dto(&state)), ["Mix", "Night drive", "Road trip"]);
    }
}
