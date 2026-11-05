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
