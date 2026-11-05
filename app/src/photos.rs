//! Artists', genres' and playlists' photos as textures, read off the UI
//! thread; the photos' version is part of the key, so a changed photo is read
//! again, the older one shown until then (no flash of the note).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui;
use music_backend::backend::Backend;
use music_core::artwork::PhotoKind;

type Key = (u8, String, u64);

pub struct Photos {
    backend: Arc<Backend>,
    textures: HashMap<Key, Option<egui::TextureHandle>>,
    pending: HashSet<Key>,
    tx: Sender<(Key, Option<egui::ColorImage>)>,
    rx: Receiver<(Key, Option<egui::ColorImage>)>,
}

fn kind_id(kind: PhotoKind) -> u8 {
    match kind {
        PhotoKind::Artist => 0,
        PhotoKind::Genre => 1,
        PhotoKind::Playlist => 2,
    }
}

impl Photos {
    pub fn new(backend: Arc<Backend>) -> Photos {
        let (tx, rx) = channel();
        Photos { backend, textures: HashMap::new(), pending: HashSet::new(), tx, rx }
    }

    /// The photo of `kind` under `key` (a name key) at photo `version`, or `None` while it's read.
    pub fn get(&mut self, ctx: &egui::Context, kind: PhotoKind, key: &str, version: u64) -> Option<egui::TextureHandle> {
        for (key, image) in self.rx.try_iter().collect::<Vec<_>>() {
            self.pending.remove(&key);
            // This photo's older versions go once the new one is here.
            self.textures.retain(|k, _| !(k.0 == key.0 && k.1 == key.1 && k.2 < key.2));
            let texture = image.map(|image| ctx.load_texture(format!("photo-{}-{}", key.0, key.1), image, egui::TextureOptions::LINEAR));
            self.textures.insert(key, texture);
        }
        let wanted: Key = (kind_id(kind), key.to_string(), version);
        if let Some(texture) = self.textures.get(&wanted) {
            return texture.clone();
        }
        // Meanwhile: the version shown before, if any.
        let older = self.textures.iter().filter(|(k, _)| k.0 == wanted.0 && k.1 == wanted.1).max_by_key(|(k, _)| k.2).and_then(|(_, t)| t.clone());
        if self.pending.insert(wanted.clone()) {
            let (backend, tx, ctx) = (Arc::clone(&self.backend), self.tx.clone(), ctx.clone());
            let key = key.to_string();
            std::thread::spawn(move || {
                let image = backend.photo_image(kind, &key).and_then(|bytes| crate::covers::decode(&bytes));
                let _ = tx.send((wanted, image));
                ctx.request_repaint();
            });
        }
        older
    }
}
