//! Photos for albums, artists, genres and playlists.

use std::path::Path;

use crate::backend::{Backend, EditReport};
use crate::events::Event;
use crate::media;
use crate::photos::{self, PhotoTarget, PhotosDto};

impl Backend {
    pub fn get_photos(&self) -> Result<PhotosDto, String> {
        Ok(photos::photos_dto(self))
    }

    /// Set the photo of `target` from the image file at `image_path`.
    pub fn set_photo(&self, target: PhotoTarget, image_path: String) -> Result<EditReport, String> {
        let report = photos::change_photo(self, &target, Some(Path::new(&image_path)))?;
        self.photo_changed(&target);
        Ok(report)
    }

    pub fn remove_photo(&self, target: PhotoTarget) -> Result<EditReport, String> {
        let report = photos::change_photo(self, &target, None)?;
        self.photo_changed(&target);
        Ok(report)
    }

    fn photo_changed(&self, target: &PhotoTarget) {
        self.send(Event::PhotosChanged);
        // An album's photo is its songs' cover, which the OS media controls show.
        if matches!(target, PhotoTarget::Album { .. }) {
            media::cover_changed(self);
        }
    }
}

/// The photo of `kind` saved under `key` (a name key), as JPEG bytes.
pub fn photo_image(state: &crate::backend::AppState, kind: music_core::artwork::PhotoKind, key: &str) -> Option<Vec<u8>> {
    music_core::artwork::read_photo(&photos::music_root(state)?, kind, key)
}

impl Backend {
    /// An artist's, genre's or playlist's photo as JPEG bytes, for a UI that draws it itself.
    pub fn photo_image(&self, kind: music_core::artwork::PhotoKind, key: &str) -> Option<Vec<u8>> {
        photo_image(self, kind, key)
    }
}

#[cfg(test)]
mod tests {
    use music_core::Library;
    use music_core::artwork::{PhotoKind, save_photo};

    use super::*;

    #[test]
    fn photo_image_gives_a_saved_photo() {
        let dir = tempfile::tempdir().unwrap();
        let library = Library { root: dir.path().to_path_buf(), ..Library::default() };
        let state = crate::backend::test_state(library, 1);
        save_photo(dir.path(), PhotoKind::Artist, "ada lin", b"jpeg bytes").unwrap();
        assert_eq!(photo_image(&state, PhotoKind::Artist, "ada lin").as_deref(), Some(&b"jpeg bytes"[..]));
        assert_eq!(photo_image(&state, PhotoKind::Genre, "ada lin"), None, "another kind");
        assert_eq!(photo_image(&state, PhotoKind::Artist, "nobody"), None);
    }
}
