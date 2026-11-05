//! A started backend for tests: its own folders, one song, nothing looked up online.

use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use music_core::testutil::{virtual_output, write_wav};
use tempfile::TempDir;

use super::{Backend, Paths, start_with_output};
use crate::events::{Events, Recorder};

/// A backend started on a folder with one 1 s song, once its first scan has
/// finished and sent all it sends (its last is `player-state`, after
/// `photos-changed`); the recorder has every event so far.
pub fn started() -> (TempDir, Arc<Backend>, Arc<Recorder>) {
    let dir = tempfile::tempdir().unwrap();
    let (config, cache, music) = (dir.path().join("config"), dir.path().join("cache"), dir.path().join("music"));
    fs::create_dir_all(&config).unwrap();
    fs::create_dir_all(&music).unwrap();
    fs::write(config.join("settings.json"), r#"{"lyricsOnline": false}"#).unwrap();
    write_wav(&music.join("a.wav"), 1.0, 440.0);
    let recorder = Arc::new(Recorder::default());
    let events = Arc::clone(&recorder) as Arc<dyn Events>;
    let backend = start_with_output(Paths::in_dirs(config, cache), events, Some(music), Ok(virtual_output()));
    let deadline = Instant::now() + Duration::from_secs(5);
    let scan_done = |names: &[&str]| {
        let photos = names.iter().rposition(|n| *n == "photos-changed");
        photos.is_some_and(|at| names[at..].contains(&"player-state"))
    };
    while !scan_done(&recorder.names()) {
        assert!(Instant::now() < deadline, "the first scan didn't finish in 5 s: {:?}", recorder.names());
        std::thread::sleep(Duration::from_millis(10));
    }
    (dir, backend, recorder)
}

#[cfg(test)]
mod tests {
    use super::started;
    use crate::backend::library_dto;

    #[test]
    fn starting_scans_the_folder_and_says_so() {
        let (_dir, backend, recorder) = started();
        let names = recorder.names();
        let scan = names.iter().position(|n| *n == "library-scan").expect("library-scan sent");
        let changed = names.iter().position(|n| *n == "library-changed").expect("library-changed sent");
        assert!(scan < changed);
        assert_eq!(library_dto(&backend).tracks.len(), 1);
    }
}
