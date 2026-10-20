//! Playlists in the music folder, matched to the loaded library.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError, RwLockWriteGuard};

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

/// A playlist, the library song each entry is (if found), and its revision.
struct Matched {
    playlist: Playlist,
    track_ids: Vec<Option<TrackId>>,
    revision: u64,
}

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
            return Err("The playlist changed. Try again".into());
        }
        Ok(index)
    }

    fn matched(&mut self, playlist: Playlist, matcher: &Matcher) -> Matched {
        let track_ids = playlist.entries.iter().map(|e| matcher.find(&e.path)).collect();
        Matched {
            playlist,
            track_ids,
            revision: self.next_revision(),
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

/// Read every playlist again and match it to the loaded library.
pub fn reload(state: &AppState) {
    let library = loaded_library(state);
    let (found, unreadable) = if library.root.as_os_str().is_empty() {
        (Vec::new(), Vec::new())
    } else {
        files::list_playlists(&library.root)
    };
    let matcher = Matcher::new(&library);
    let mut playlists = write(state);
    playlists.list = found.into_iter().map(|p| playlists.matched(p, &matcher)).collect();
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
/// the list shows exactly what's on disk.
fn save(
    playlists: &mut Playlists,
    replacing: Option<usize>,
    library: &Library,
    root: &Path,
    playlist: Playlist,
) -> Result<(), String> {
    let matcher = Matcher::new(library);
    files::write_playlist(root, &playlist, library, &matcher).map_err(|e| format!("{e:#}"))?;
    let saved = files::read_playlist(&files::playlist_path(root, &playlist.name))
        .map_err(|e| format!("Couldn't save {}: {e:#}", playlist.name))?;
    let matched = playlists.matched(saved, &matcher);
    playlists.put(replacing, matched);
    Ok(())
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
        return Err("The playlist changed. Try again".into());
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
    fs::rename(&from, &to).map_err(|e| format!("Couldn't rename {name}: {e}"))?;
    rename_photo(&root, PhotoKind::Playlist, &photo_key(name), &photo_key(&new_name))
        .map_err(|e| format!("{e:#}"))?;
    let renamed = files::read_playlist(&to).map_err(|e| format!("{e:#}"))?;
    let matched = playlists.matched(renamed, &Matcher::new(&library));
    playlists.put(Some(index), matched);
    Ok(dto(&playlists))
}

/// Delete the playlist `name` and its photo. Its songs stay.
pub fn delete(state: &AppState, name: &str) -> Result<PlaylistsDto, String> {
    let (_, root) = music(state)?;
    let mut playlists = write(state);
    let index = playlists.index_of(name)?;
    match fs::remove_file(files::playlist_path(&root, name)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            return Err(format!("Couldn't delete {name}: {e}"));
        }
        _ => {}
    }
    remove_photo(&root, PhotoKind::Playlist, &photo_key(name)).map_err(|e| format!("{e:#}"))?;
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
}
