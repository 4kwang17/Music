//! Cover pictures as textures, by track id: read and shrunk on a background
//! thread (the window draws on without waiting), the most recently used kept.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui;
use music_backend::backend::Backend;
use music_core::TrackId;

/// Textures kept at most; older ones are dropped.
const KEEP: usize = 256;
/// Covers are shrunk to fit a square this wide (the player bar's and the lists' covers are smaller).
const SIDE: u32 = 512;

/// Which ids were used most recently, and which one to drop when there are too many.
#[derive(Default)]
pub struct Recent {
    order: VecDeque<TrackId>,
}

impl Recent {
    /// `id` was used; returns the ids to drop to keep at most `keep`.
    pub fn touch(&mut self, id: TrackId, keep: usize) -> Vec<TrackId> {
        if self.order.back() != Some(&id) {
            self.order.retain(|&kept| kept != id);
            self.order.push_back(id);
        }
        let over = self.order.len().saturating_sub(keep);
        self.order.drain(..over).collect()
    }
}

pub struct Covers {
    backend: Arc<Backend>,
    textures: HashMap<TrackId, Option<egui::TextureHandle>>,
    recent: Recent,
    pending: HashSet<TrackId>,
    tx: Sender<(TrackId, Option<egui::ColorImage>)>,
    rx: Receiver<(TrackId, Option<egui::ColorImage>)>,
}

impl Covers {
    pub fn new(backend: Arc<Backend>) -> Covers {
        let (tx, rx) = channel();
        Covers { backend, textures: HashMap::new(), recent: Recent::default(), pending: HashSet::new(), tx, rx }
    }

    /// The cover of `id`, or `None` while it's read or when the song has none.
    pub fn get(&mut self, ctx: &egui::Context, id: TrackId) -> Option<egui::TextureHandle> {
        self.take_ready(ctx);
        for gone in self.recent.touch(id, KEEP) {
            self.textures.remove(&gone);
        }
        if let Some(texture) = self.textures.get(&id) {
            return texture.clone();
        }
        if self.pending.insert(id) {
            let (backend, tx, ctx) = (Arc::clone(&self.backend), self.tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                let image = backend.cover_image(id).and_then(|bytes| decode(&bytes));
                let _ = tx.send((id, image));
                ctx.request_repaint();
            });
        }
        None
    }

    /// Forget every cover (the library was scanned again: ids name other songs).
    pub fn clear(&mut self) {
        self.textures.clear();
        self.recent = Recent::default();
    }

    fn take_ready(&mut self, ctx: &egui::Context) {
        for (id, image) in self.rx.try_iter() {
            self.pending.remove(&id);
            let texture = image.map(|image| ctx.load_texture(format!("cover-{id}"), image, egui::TextureOptions::LINEAR));
            self.textures.insert(id, texture);
        }
    }
}

/// The picture shrunk to fit [`SIDE`].
pub(crate) fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = if image.width() > SIDE || image.height() > SIDE { image.thumbnail(SIDE, SIDE) } else { image };
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_least_recently_used_cover_goes_first() {
        let mut recent = Recent::default();
        assert!(recent.touch(1, 2).is_empty());
        assert!(recent.touch(2, 2).is_empty());
        assert!(recent.touch(1, 2).is_empty(), "1 is used again: now 2 is the oldest");
        assert_eq!(recent.touch(3, 2), vec![2]);
        assert_eq!(recent.touch(4, 2), vec![1]);
    }

    #[test]
    fn a_big_cover_is_shrunk() {
        let png = music_core::testutil::solid_png(1200, [10, 20, 30]);
        let image = decode(&png).unwrap();
        assert_eq!(image.size, [512, 512]);
        assert_eq!(decode(b"not a picture"), None);
    }
}
