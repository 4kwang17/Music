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
