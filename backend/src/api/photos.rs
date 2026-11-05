//! Photos for albums, artists, genres and playlists, and the looks' picture galleries.

use std::path::Path;

use crate::backend::{Backend, EditReport};
use crate::cutout::is_transparent;
use crate::cutter::GalleryDto;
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

    /// Add the images at `paths` to `slot`'s gallery, in order, and cut them out
    /// in the background. Images that can't be read (or don't fit) are skipped
    /// and said in `skipped`; an error only when none was added. Blocks.
    pub fn add_pictures(&self, slot: String, paths: Vec<String>) -> Result<GalleryDto, String> {
        let mut skipped = Vec::new();
        let mut added = 0;
        for path in &paths {
            let png = match music_core::artwork::prepare_lobby(Path::new(path)) {
                Ok(png) => png,
                Err(e) => {
                    skipped.push(format!("{e:#}"));
                    continue;
                }
            };
            let id = match self.pictures.add(&slot, &png) {
                Ok(id) => id,
                Err(e) => {
                    // Full (or unwritable): the rest won't fit either.
                    skipped.push(e);
                    break;
                }
            };
            added += 1;
            let see_through = image::load_from_memory(&png).is_ok_and(|img| is_transparent(&img.to_rgba8()));
            if !see_through {
                self.cutter.queue(&slot, &id);
            }
        }
        if added == 0 && !skipped.is_empty() {
            return Err(skipped.join("\n"));
        }
        let mut gallery = self.cutter.gallery(&slot)?;
        gallery.skipped = skipped;
        Ok(gallery)
    }

    /// Remove picture `id` from `slot`'s gallery.
    pub fn remove_picture(&self, slot: String, id: String) -> Result<GalleryDto, String> {
        self.pictures.remove(&slot, &id)?;
        self.cutter.forget(&slot, &id);
        self.cutter.gallery(&slot)
    }

    /// Show picture `id` of `slot`'s gallery.
    pub fn choose_picture(&self, slot: String, id: String) -> Result<GalleryDto, String> {
        self.pictures.choose(&slot, &id)?;
        self.cutter.gallery(&slot)
    }

    /// Show picture `id`'s cutout (`on`) or its original.
    pub fn set_cutout(&self, slot: String, id: String, on: bool) -> Result<GalleryDto, String> {
        self.pictures.set_cutout(&slot, &id, on)?;
        self.cutter.gallery(&slot)
    }

    /// Cut picture `id` out again (after a failed or interrupted cut).
    pub fn retry_cutout(&self, slot: String, id: String) -> Result<GalleryDto, String> {
        if !self.pictures.load(&slot)?.items.iter().any(|item| item.id == id) {
            return Err("That picture is gone".into());
        }
        self.cutter.queue(&slot, &id);
        self.cutter.gallery(&slot)
    }
}
