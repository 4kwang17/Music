//! A started backend for tests: its own folders, one song, nothing looked up online.

use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use music_core::testutil::{virtual_output, write_wav};
use tempfile::TempDir;

use super::{Backend, Paths, start_with_output};
use crate::events::{Events, Recorder};

/// A backend started on a folder with one 1 s song, once its first scan has
/// finished; the recorder has every event it sent.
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
    while !recorder.names().contains(&"library-changed") {
        assert!(Instant::now() < deadline, "no library-changed in 5 s: {:?}", recorder.names());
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
