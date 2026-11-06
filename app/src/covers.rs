//! Cover pictures as textures, by track id: read and shrunk by two background
//! threads (the window draws on without waiting), newest request first, the most
//! recently used kept.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

use eframe::egui;
use music_backend::backend::Backend;
use music_core::TrackId;

/// Textures kept at most; older ones are dropped.
const KEEP: usize = 256;
/// Covers are shrunk to fit a square this wide (the player bar's and the lists' covers are smaller).
const SIDE: u32 = 512;
/// Threads reading covers: a long list scrolled fast asks for hundreds, which wait their turn.
const WORKERS: usize = 2;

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

    /// Whether `id` is still kept.
    pub fn contains(&self, id: TrackId) -> bool {
        self.order.contains(&id)
    }
}

/// The covers asked for and not yet read: the newest first (the rows in view now), and the ones
/// that went out of use taken back.
#[derive(Default)]
pub struct Queue {
    ids: Vec<TrackId>,
}

impl Queue {
    pub fn push(&mut self, id: TrackId) {
        self.ids.retain(|&queued| queued != id);
        self.ids.push(id);
    }

    /// Take `id` back; false when it isn't waiting (it's being read, or was never asked for).
    pub fn cancel(&mut self, id: TrackId) -> bool {
        let before = self.ids.len();
        self.ids.retain(|&queued| queued != id);
        self.ids.len() != before
    }

    pub fn next(&mut self) -> Option<TrackId> {
        self.ids.pop()
    }
}

/// The queue the workers read from, and the bell that wakes them.
#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    bell: Condvar,
}

pub struct Covers {
    backend: Arc<Backend>,
    textures: HashMap<TrackId, Option<egui::TextureHandle>>,
    recent: Recent,
    pending: HashSet<TrackId>,
    shared: Arc<Shared>,
    /// The workers are started with the first request (they need the window's context).
    started: bool,
    tx: Sender<(TrackId, Option<egui::ColorImage>)>,
    rx: Receiver<(TrackId, Option<egui::ColorImage>)>,
}

impl Covers {
    pub fn new(backend: Arc<Backend>) -> Covers {
        let (tx, rx) = channel();
        Covers { backend, textures: HashMap::new(), recent: Recent::default(), pending: HashSet::new(), shared: Arc::default(), started: false, tx, rx }
    }

    /// The cover of `id`, or `None` while it's read or when the song has none.
    pub fn get(&mut self, ctx: &egui::Context, id: TrackId) -> Option<egui::TextureHandle> {
        self.take_ready(ctx);
        for gone in self.recent.touch(id, KEEP) {
            self.textures.remove(&gone);
            // Not read yet: it needn't be. Being read: it's dropped when it comes (take_ready).
            if self.pending.remove(&gone) {
                lock(&self.shared.queue).cancel(gone);
            }
        }
        if let Some(texture) = self.textures.get(&id) {
            return texture.clone();
        }
        if self.pending.insert(id) {
            self.start(ctx);
            lock(&self.shared.queue).push(id);
            self.shared.bell.notify_one();
        }
        None
    }

    /// Start the workers: each reads the newest cover asked for, until the app ends.
    fn start(&mut self, ctx: &egui::Context) {
        if std::mem::replace(&mut self.started, true) {
            return;
        }
        for _ in 0..WORKERS {
            let (backend, shared, tx, ctx) = (Arc::clone(&self.backend), Arc::clone(&self.shared), self.tx.clone(), ctx.clone());
            std::thread::spawn(move || loop {
                let id = {
                    let mut queue = lock(&shared.queue);
                    loop {
                        if let Some(id) = queue.next() {
                            break id;
                        }
                        queue = shared.bell.wait(queue).unwrap_or_else(|poisoned| poisoned.into_inner());
                    }
                };
                let image = backend.cover_image(id).and_then(|bytes| decode(&bytes));
                if tx.send((id, image)).is_err() {
                    return;
                }
                ctx.request_repaint();
            });
        }
    }

    /// Forget every cover (the library was scanned again: ids name other songs).
    pub fn clear(&mut self) {
        self.textures.clear();
        self.recent = Recent::default();
        // The ones waiting aren't read; the ones being read are dropped when they come.
        *lock(&self.shared.queue) = Queue::default();
        self.pending.clear();
    }

    fn take_ready(&mut self, ctx: &egui::Context) {
        for (id, image) in self.rx.try_iter() {
            self.pending.remove(&id);
            // Out of use before it came: not kept, or nothing would ever drop it.
            if !self.recent.contains(id) {
                continue;
            }
            let texture = image.map(|image| ctx.load_texture(format!("cover-{id}"), image, egui::TextureOptions::LINEAR));
            self.textures.insert(id, texture);
        }
    }
}

fn lock(queue: &Mutex<Queue>) -> std::sync::MutexGuard<'_, Queue> {
    queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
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

    #[test]
    fn recent_knows_what_it_keeps() {
        let mut recent = Recent::default();
        recent.touch(1, 2);
        recent.touch(2, 2);
        recent.touch(3, 2);
        assert!(!recent.contains(1), "dropped: a cover for it arriving late isn't kept");
        assert!(recent.contains(2) && recent.contains(3));
    }

    #[test]
    fn the_queue_reads_the_newest_request_first_and_forgets_cancelled_ones() {
        let mut queue = Queue::default();
        queue.push(1);
        queue.push(2);
        queue.push(3);
        queue.push(1);
        assert!(queue.cancel(2), "scrolled out of view before it was read");
        assert!(!queue.cancel(9));
        assert_eq!(queue.next(), Some(1), "asked again last: read first");
        assert_eq!(queue.next(), Some(3));
        assert_eq!(queue.next(), None);
    }
}