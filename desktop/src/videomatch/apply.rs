//! Applying matches: the video goes to the person's song, the YouTube copy
//! of the audio to the Recycle Bin, and playlists and playback follow; and
//! undoing them (Unmatch).

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};

use music_core::{Library, TrackId};
use serde::{Deserialize, Serialize};

use super::links::{self, Link, path_key};
use super::run::download_of;
use crate::backend::{AppState, loaded_library, lock};
use crate::youtube::jobs::youtube_id;

/// Why a row of an older library, or a video that isn't a YouTube one, is refused.
pub const STALE: &str = "The library changed; run Match videos again";
const TAKEN: &str = "That song already has a video";
const VIDEO_TAKEN: &str = "That video is already matched";
const UNSAVED: &str = "Couldn't save the match";

/// A ticked row of the Match videos dialog.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchRow {
    pub video: String,
    pub song_id: TrackId,
    pub offset_ms: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchReport {
    pub matched: usize,
    pub failed: Vec<MatchFailure>,
    /// YouTube copies sent to the Recycle Bin (a match whose link couldn't
    /// be saved still removed its copy).
    pub recycled: usize,
}

impl MatchReport {
    /// Whether the music folder changed, so the library needs a refresh.
    pub fn files_changed(&self) -> bool {
        self.matched > 0 || self.recycled > 0
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchFailure {
    pub title: String,
    pub reason: String,
}

/// The loaded library and its generation, which go together (a scan stores
/// both while holding the library's lock); with `wanted`, refused unless the
/// library is still that generation.
pub fn current_library(state: &AppState, wanted: Option<u64>) -> Result<(u64, Arc<Library>), String> {
    let loaded = state.library.read().unwrap_or_else(PoisonError::into_inner);
    let generation = state.library_generation.load(Ordering::SeqCst);
    if wanted.is_some_and(|wanted| wanted != generation) {
        return Err(STALE.into());
    }
    Ok((generation, Arc::clone(&loaded)))
}

/// Send `path` to the Recycle Bin, only where there is one: Windows deletes
/// files on other drives (USB sticks, network shares) for good without asking.
pub fn recycle(path: &Path) -> Result<(), String> {
    if !has_recycle_bin(path) {
        return Err("This drive has no Recycle Bin, so the YouTube copy was left as it is".into());
    }
    trash::delete(path).map_err(|e| format!("Couldn't move it to the Recycle Bin: {e}"))
}

/// Whether files deleted at `path` go to a Recycle Bin: on Windows, only on
/// fixed drives (macOS has a Trash on every volume).
pub fn has_recycle_bin(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let Some(root) = path.ancestors().last() else { return false };
        let wide: Vec<u16> = root.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: `wide` is a NUL-terminated UTF-16 string that outlives the call.
        let kind = unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(wide.as_ptr()) };
        drive_type_has_recycle_bin(kind)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        true
    }
}

#[cfg(windows)]
fn drive_type_has_recycle_bin(kind: u32) -> bool {
    kind == windows_sys::Win32::System::WindowsProgramming::DRIVE_FIXED
}

/// Whether `video` is a song's video inside the library's `YouTube` folder.
fn in_youtube_folder(library: &Library, video: &Path) -> bool {
    // `..` could climb out of it while the text still starts with it.
    if video.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return false;
    }
    let folder = format!("{}/", path_key(&library.root.join("YouTube")));
    let name = video.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    path_key(video).starts_with(&folder)
        && [".video.webm", ".video.mp4"].iter().any(|e| name.ends_with(e))
        && video.is_file()
}

/// Match each row, in order (spec §5): keep the video's sound, recycle its
/// download, point playlists at the song, save the link, and note the move
/// for the next refresh. A row whose download can't be recycled changes
/// nothing. `recycle` is the Recycle Bin (`trash::delete` in the app).
pub fn apply(
    state: &AppState,
    rows: &[MatchRow],
    generation: u64,
    recycle: &dyn Fn(&Path) -> Result<(), String>,
) -> MatchReport {
    let library = loaded_library(state);
    let current = state.library_generation.load(Ordering::SeqCst) == generation
        && !state.scanning.load(Ordering::SeqCst);
    let mut links = links::load(&state.paths.video_links_file);
    let mut taken: HashSet<String> = links.iter().map(|l| path_key(&l.song)).collect();
    let mut taken_videos: HashSet<String> = links.iter().map(|l| path_key(&l.video)).collect();
    let mut report = MatchReport::default();
    let mut recycled = 0;
    for row in rows {
        let video = PathBuf::from(&row.video);
        let title = state.video_match.title(&library, &video);
        let mut fail = |reason: &str| report.failed.push(MatchFailure { title: title.clone(), reason: reason.into() });
        let song = library.get(row.song_id);
        // The song must still be there (another app may have moved it meanwhile).
        let Some(song) = song.filter(|s| {
            current && youtube_id(&s.path).is_none() && s.path.is_file() && in_youtube_folder(&library, &video)
        })
        else {
            fail(STALE);
            continue;
        };
        if song.video.is_some() || taken.contains(&path_key(&song.path)) {
            fail(TAKEN);
            continue;
        }
        if !taken_videos.insert(path_key(&video)) {
            fail(VIDEO_TAKEN);
            continue;
        }
        taken.insert(path_key(&song.path));
        // A row that fails from here on gives its song and video back.
        let release = |taken: &mut HashSet<String>, taken_videos: &mut HashSet<String>| {
            taken.remove(&path_key(&song.path));
            taken_videos.remove(&path_key(&video));
        };
        let download = download_of(&library, &video);
        if let Some(download) = download {
            if let Err(reason) = state.video_match.keep(&video, &download.path) {
                fail(&reason);
                release(&mut taken, &mut taken_videos);
                continue;
            }
            if let Err(reason) = recycle(&download.path) {
                state.video_match.unkeep(&video);
                fail(&reason);
                release(&mut taken, &mut taken_videos);
                continue;
            }
            recycled += 1;
            // Its lyrics file goes with it, when it's the app's; the audio is gone either way.
            if matches!(crate::lyrics::sidecar::read(&download.path), crate::lyrics::sidecar::Lrc::Ours(_)) {
                let _ = recycle(&crate::lyrics::sidecar::path_for(&download.path));
            }
            // The audio is gone either way; a playlist that couldn't be
            // rewritten just shows the YouTube copy as missing.
            if let Err(e) = crate::playlists::replace_song(state, download.id, song.id) {
                eprintln!("match videos: playlists: {e}");
            }
            lock(&state.pending_moves).insert(download.path.clone(), (song.path.clone(), row.offset_ms));
        }
        links.push(Link { song: song.path.clone(), video, offset_ms: row.offset_ms });
        if links::save(&state.paths.video_links_file, &links).is_err() {
            links.pop();
            fail(UNSAVED);
            continue;
        }
        report.matched += 1;
    }
    report.recycled = recycled;
    report
}

/// Take the video away from `song`. The video stays (listed again, from its
/// kept sound); the audio is in the Recycle Bin.
/// `song` is an id of library `generation`.
pub fn unmatch(state: &AppState, song: TrackId, generation: u64) -> Result<(), String> {
    let (_, library) = current_library(state, Some(generation))?;
    let song = library.get(song).ok_or(STALE)?;
    let mut links = links::load(&state.paths.video_links_file);
    let before = links.len();
    links.retain(|l| path_key(&l.song) != path_key(&song.path));
    if links.len() == before {
        return Err("That song has no matched video".into());
    }
    links::save(&state.paths.video_links_file, &links).map_err(|_| "Couldn't save the change".to_string())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;
    use std::path::{Path, PathBuf};

    use music_core::scan;

    use super::*;
    use crate::backend::test_state;
    use crate::videomatch::run::tests::{chords, write_samples, youtube_download};

    struct Setup {
        dir: tempfile::TempDir,
        state: AppState,
        audio: PathBuf,
        video: PathBuf,
        song: TrackId,
        download: TrackId,
    }

    /// A YouTube download of song 1 and the person's own copy, `Album/two.wav`.
    fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("music");
        let (audio, video) = youtube_download(&root, 1);
        write_samples(&root.join("Album/two.wav"), &chords(1, 80));
        write_samples(&root.join("Album/three.wav"), &chords(3, 80));
        let library = scan(&root, None, |_, _| {});
        let id = |name: &str| library.tracks.iter().find(|t| t.path.ends_with(name)).unwrap().id;
        let (song, download) = (id("two.wav"), id("Song [aaaaaaaaaaa].wav"));
        let mut state = test_state(library, 1);
        state.paths.video_links_file = dir.path().join("config/video-links.json");
        Setup { dir, state, audio, video, song, download }
    }

    fn row(s: &Setup, song: TrackId) -> MatchRow {
        MatchRow { video: s.video.display().to_string(), song_id: song, offset_ms: 3000 }
    }

    /// A Recycle Bin that moves files into `bin/` and remembers them.
    fn bin(dir: &Path) -> (PathBuf, RefCell<Vec<PathBuf>>) {
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        (bin, RefCell::new(Vec::new()))
    }

    #[test]
    fn a_match_recycles_the_audio_swaps_playlists_and_saves_the_link() {
        let s = setup();
        crate::playlists::create(&s.state, "Mix", &[s.download], 1).unwrap();
        let (bin, recycled) = bin(s.dir.path());
        let recycle = |path: &Path| {
            recycled.borrow_mut().push(path.to_path_buf());
            fs::rename(path, bin.join(path.file_name().unwrap())).map_err(|e| e.to_string())
        };
        let report = apply(&s.state, &[row(&s, s.song)], 1, &recycle);
        assert_eq!(report, MatchReport { matched: 1, failed: vec![], recycled: 1 });
        assert_eq!(*recycled.borrow(), vec![s.audio.clone()]);
        let playlist = fs::read_to_string(s.dir.path().join("music/My Playlists/Mix.m3u8")).unwrap();
        assert!(playlist.contains("Album/two.wav"), "{playlist}");
        assert!(!playlist.contains("Song [aaaaaaaaaaa]"), "{playlist}");
        let saved = links::load(&s.state.paths.video_links_file);
        assert_eq!(saved.len(), 1);
        assert_eq!((saved[0].video.clone(), saved[0].offset_ms), (s.video.clone(), 3000));
        assert!(saved[0].song.ends_with("Album/two.wav"));
        let moves = lock(&s.state.pending_moves);
        assert_eq!(moves.get(&s.audio).map(|(to, offset)| (to.ends_with("Album/two.wav"), *offset)), Some((true, 3000)));
    }

    #[test]
    fn only_fixed_drives_have_a_recycle_bin() {
        // A folder on this PC's own disk.
        assert!(has_recycle_bin(&std::env::temp_dir()));
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::WindowsProgramming::{DRIVE_CDROM, DRIVE_FIXED, DRIVE_REMOTE, DRIVE_REMOVABLE};
            assert!(drive_type_has_recycle_bin(DRIVE_FIXED));
            for kind in [DRIVE_REMOVABLE, DRIVE_REMOTE, DRIVE_CDROM, 0, 1] {
                assert!(!drive_type_has_recycle_bin(kind), "{kind}");
            }
        }
    }

    #[test]
    fn audio_recycled_without_a_saved_match_still_asks_for_a_refresh() {
        let mut s = setup();
        let blocker = s.dir.path().join("not-a-folder");
        fs::write(&blocker, "").unwrap();
        s.state.paths.video_links_file = blocker.join("video-links.json");
        let (bin, _) = bin(s.dir.path());
        let recycle = |path: &Path| fs::rename(path, bin.join(path.file_name().unwrap())).map_err(|e| e.to_string());
        let report = apply(&s.state, &[row(&s, s.song)], 1, &recycle);
        assert_eq!(report.matched, 0);
        assert_eq!(report.failed[0].reason, "Couldn't save the match");
        assert!(!s.audio.exists());
        assert!(report.files_changed(), "the library must drop the recycled copy");
        assert!(!MatchReport::default().files_changed());
    }

    #[test]
    fn a_recycle_failure_changes_nothing() {
        let s = setup();
        crate::playlists::create(&s.state, "Mix", &[s.download], 1).unwrap();
        let report = apply(&s.state, &[row(&s, s.song)], 1, &|_| Err("in use".into()));
        assert_eq!(report.matched, 0);
        assert_eq!(report.failed, vec![MatchFailure { title: "Song".into(), reason: "in use".into() }]);
        assert!(s.audio.exists());
        assert!(links::load(&s.state.paths.video_links_file).is_empty());
        let playlist = fs::read_to_string(s.dir.path().join("music/My Playlists/Mix.m3u8")).unwrap();
        assert!(playlist.contains("Song [aaaaaaaaaaa]"), "{playlist}");
        assert!(!s.state.video_match.kept_file(&s.video, "fp").exists());
        assert!(lock(&s.state.pending_moves).is_empty());
    }

    #[test]
    fn two_rows_for_one_song_match_only_the_first() {
        let s = setup();
        let other_video = s.dir.path().join("music/YouTube/Chan/Other [bbbbbbbbbbb].video.webm");
        fs::write(&other_video, b"webm").unwrap();
        let (bin, _) = bin(s.dir.path());
        let recycle = |path: &Path| fs::rename(path, bin.join(path.file_name().unwrap())).map_err(|e| e.to_string());
        let second = MatchRow { video: other_video.display().to_string(), ..row(&s, s.song) };
        let report = apply(&s.state, &[row(&s, s.song), second], 1, &recycle);
        assert_eq!(report.matched, 1);
        assert_eq!(report.failed.len(), 1);
        assert_eq!(report.failed[0].reason, "That song already has a video");
    }

    #[test]
    fn a_video_matched_already_or_sent_twice_is_refused() {
        let s = setup();
        let three = loaded_library(&s.state).tracks.iter().find(|t| t.path.ends_with("three.wav")).unwrap().id;
        let (bin, _) = bin(s.dir.path());
        let recycle = |path: &Path| fs::rename(path, bin.join(path.file_name().unwrap())).map_err(|e| e.to_string());
        let report = apply(&s.state, &[row(&s, s.song), row(&s, three)], 1, &recycle);
        assert_eq!(report.matched, 1);
        assert_eq!(report.failed[0].reason, "That video is already matched");
        assert!(s.state.video_match.kept_file(&s.video, "fp").exists(), "the first match keeps its sound");
        // Sent again later.
        let again = apply(&s.state, &[row(&s, three)], 1, &|_| panic!("nothing is recycled"));
        assert_eq!(again.failed[0].reason, "That video is already matched");
        assert_eq!(links::load(&s.state.paths.video_links_file).len(), 1);
    }

    #[test]
    fn a_video_path_climbing_out_of_youtube_is_refused() {
        let s = setup();
        let outside = s.dir.path().join("music/Album/fake.video.mp4");
        fs::write(&outside, b"mp4").unwrap();
        let climbing = s.dir.path().join("music").join("YouTube").join("..").join("Album").join("fake.video.mp4");
        let sneaky = MatchRow { video: climbing.display().to_string(), ..row(&s, s.song) };
        let report = apply(&s.state, &[sneaky], 1, &|_| panic!("nothing is recycled"));
        assert_eq!(report.failed[0].reason, STALE);
        assert!(links::load(&s.state.paths.video_links_file).is_empty());
    }

    #[test]
    fn a_stale_generation_or_a_video_outside_youtube_is_refused() {
        let s = setup();
        let report = apply(&s.state, &[row(&s, s.song)], 2, &|_| panic!("nothing is recycled"));
        assert_eq!(report.failed[0].reason, STALE);
        let outside = MatchRow { video: s.dir.path().join("elsewhere.video.mp4").display().to_string(), ..row(&s, s.song) };
        let report = apply(&s.state, &[outside], 1, &|_| panic!("nothing is recycled"));
        assert_eq!(report.failed[0].reason, STALE);
        assert!(s.audio.exists());
    }

    #[test]
    fn a_song_that_went_isnt_matched_and_nothing_is_recycled() {
        let s = setup();
        // TIDAL Downloader moved it while the dialog was open.
        fs::remove_file(s.dir.path().join("music/Album/two.wav")).unwrap();
        let report = apply(&s.state, &[row(&s, s.song)], 1, &|_| panic!("nothing is recycled"));
        assert_eq!(report.failed[0].reason, STALE);
        assert!(s.audio.exists());
        assert!(!s.state.video_match.kept_file(&s.video, "fp").exists());
    }

    #[test]
    fn the_library_is_taken_with_its_generation_and_an_older_one_is_refused() {
        let s = setup();
        let (generation, library) = current_library(&s.state, None).unwrap();
        assert_eq!(generation, 1);
        assert_eq!(library.tracks.len(), loaded_library(&s.state).tracks.len());
        assert!(current_library(&s.state, Some(1)).is_ok());
        assert_eq!(current_library(&s.state, Some(0)).err(), Some(STALE.to_string()));
    }

    #[test]
    fn unmatch_refuses_ids_of_an_older_library() {
        let s = setup();
        let (bin, _) = bin(s.dir.path());
        let recycle = |path: &Path| fs::rename(path, bin.join(path.file_name().unwrap())).map_err(|e| e.to_string());
        assert_eq!(apply(&s.state, &[row(&s, s.song)], 1, &recycle).matched, 1);
        assert_eq!(unmatch(&s.state, s.song, 0), Err(STALE.to_string()));
        assert_eq!(links::load(&s.state.paths.video_links_file).len(), 1);
    }

    #[test]
    fn unmatch_removes_the_link_and_the_video_is_listed_again() {
        let s = setup();
        let (bin, _) = bin(s.dir.path());
        let recycle = |path: &Path| fs::rename(path, bin.join(path.file_name().unwrap())).map_err(|e| e.to_string());
        assert_eq!(apply(&s.state, &[row(&s, s.song)], 1, &recycle).matched, 1);
        // The refresh after a match: the download is gone, the song has the video.
        let library = scan_after_writes_for_tests(&s.state);
        let song = library.tracks.iter().find(|t| t.path.ends_with("two.wav")).unwrap().id;
        *s.state.library.write().unwrap() = Arc::new(library);
        assert!(s.state.video_match.videos(&loaded_library(&s.state), &links::load(&s.state.paths.video_links_file)).is_empty());

        unmatch(&s.state, song, 1).unwrap();
        assert!(links::load(&s.state.paths.video_links_file).is_empty());
        let listed = s.state.video_match.videos(&loaded_library(&s.state), &[]);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].track_id, None);
        assert_eq!(unmatch(&s.state, song, 1), Err("That song has no matched video".to_string()));
    }

    /// The real Recycle Bin takes a file the player has open (the YouTube copy
    /// playing while it's matched). Ignored: it leaves a small file there.
    #[test]
    #[ignore]
    fn the_recycle_bin_takes_a_playing_file() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("music-player-recycle-check.wav");
        music_core::testutil::write_wav(&song, 1.0, 440.0);
        let playing = music_core::opus::open_source(&song).unwrap();
        trash::delete(&song).unwrap();
        assert!(!song.exists());
        drop(playing);
    }

    fn scan_after_writes_for_tests(state: &AppState) -> Library {
        let root = loaded_library(state).root.clone();
        let mut library = scan(&root, None, |_, _| {});
        links::apply(&mut library, &links::load(&state.paths.video_links_file));
        library
    }

    #[test]
    fn recycling_a_download_recycles_its_lrc() {
        let s = setup();
        crate::lyrics::sidecar::save(&s.audio, &music_core::lyrics::Lyrics::Plain { text: "words".into() }, &Default::default()).unwrap();
        let lrc = crate::lyrics::sidecar::path_for(&s.audio);
        let (bin, recycled) = bin(s.dir.path());
        let recycle = |path: &Path| {
            recycled.borrow_mut().push(path.to_path_buf());
            fs::rename(path, bin.join(path.file_name().unwrap())).map_err(|e| e.to_string())
        };
        apply(&s.state, &[row(&s, s.song)], 1, &recycle);
        assert_eq!(*recycled.borrow(), vec![s.audio.clone(), lrc.clone()]);
    }

    #[test]
    fn someone_elses_lrc_stays_when_the_download_goes() {
        let s = setup();
        let lrc = crate::lyrics::sidecar::path_for(&s.audio);
        fs::write(&lrc, "[00:01.00]theirs").unwrap();
        let (bin, recycled) = bin(s.dir.path());
        let recycle = |path: &Path| {
            recycled.borrow_mut().push(path.to_path_buf());
            fs::rename(path, bin.join(path.file_name().unwrap())).map_err(|e| e.to_string())
        };
        apply(&s.state, &[row(&s, s.song)], 1, &recycle);
        assert_eq!(*recycled.borrow(), vec![s.audio.clone()]);
        assert!(lrc.exists());
    }
}
