//! The library: what's in it, which folder, and editing songs' tags.

use std::path::PathBuf;

use music_core::{TagEdit, TrackId};

use crate::backend::{self, Backend, EditReport, LibraryDto, ScanOrigin, lock};

impl Backend {
    pub fn get_library(&self) -> Result<LibraryDto, String> {
        Ok(backend::library_dto(self))
    }

    /// Scan `folder` (just picked) and remember it once scanned.
    pub fn open_folder(&self, folder: PathBuf) {
        backend::start_scan(self, folder, ScanOrigin::Chosen);
    }

    pub fn rescan(&self) -> Result<(), String> {
        let root = lock(&self.root).clone();
        match root {
            Some(root) => {
                backend::start_scan(self, root, ScanOrigin::Rescan);
                Ok(())
            }
            None => Err("Choose a music folder first".into()),
        }
    }

    /// Write title/artist/album/genre changes into the songs' files.
    /// `generation` is that of the library the track ids were taken from.
    pub fn edit_tracks(&self, track_ids: Vec<TrackId>, edit: TagEdit, generation: u64) -> Result<EditReport, String> {
        backend::edit_tracks(self, &track_ids, &edit, generation)
    }
}

/// The cover of track `id` (its file's picture, else a cover file beside it), as image bytes.
pub fn cover_image(state: &crate::backend::AppState, id: TrackId) -> Option<Vec<u8>> {
    let library = backend::loaded_library(state);
    let track = library.get(id)?;
    music_core::find_cover(&track.path).map(|cover| cover.data)
}

impl Backend {
    /// The cover of track `id` as image bytes, for a UI that draws it itself.
    pub fn cover_image(&self, id: TrackId) -> Option<Vec<u8>> {
        cover_image(self, id)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use music_core::scan;
    use music_core::testutil::{solid_png, write_wav};

    use super::*;

    #[test]
    fn cover_image_gives_a_songs_cover_bytes() {
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("a.wav"), 0.2, 440.0);
        fs::write(dir.path().join("cover.png"), solid_png(4, [1, 2, 3])).unwrap();
        let state = crate::backend::test_state(scan(dir.path(), None, |_, _| {}), 1);
        let bytes = cover_image(&state, 0).expect("the song's cover");
        assert_eq!(bytes, solid_png(4, [1, 2, 3]));
        assert_eq!(cover_image(&state, 99), None, "no such song");
    }

    #[test]
    fn a_rescan_while_a_chosen_folder_scans_still_remembers_it() {
        use std::sync::atomic::Ordering;
        use std::time::{Duration, Instant};
        let (dir, backend, _) = crate::backend::testing::started();
        let chosen = dir.path().join("chosen");
        fs::create_dir_all(&chosen).unwrap();
        // Enough songs that the chosen folder's scan is still reading when Rescan comes.
        for i in 0..60 {
            write_wav(&chosen.join(format!("{i:02}.wav")), 0.3, 440.0);
        }
        backend.open_folder(chosen.clone());
        backend.rescan().unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        while backend.scanning.load(Ordering::SeqCst) {
            assert!(Instant::now() < deadline, "the scans didn't finish");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(crate::backend::lock(&backend.settings).library_dir.as_deref(), Some(chosen.as_path()));
    }
}