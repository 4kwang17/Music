//! Backend calls that write files (playlists, photos) run on a thread; what
//! they come back with is applied on the UI thread, one change at a time
//! (main.js `state.changing`).

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui;
use music_backend::backend::Backend;
use music_backend::playlists::PlaylistsDto;

/// What a finished change asks the window to do.
#[derive(Default)]
pub struct Done {
    /// The playlists as saved.
    pub playlists: Option<PlaylistsDto>,
    /// Read the playlists again (the change failed; show what's saved).
    pub reload: bool,
    /// Select these rows on the playlist page with this name (moved rows, at their new places).
    pub select: Option<(String, Vec<u64>)>,
    pub toast: Option<String>,
}

impl Done {
    pub fn toast(text: impl Into<String>) -> Done {
        Done { toast: Some(text.into()), ..Done::default() }
    }

    /// A playlist change's answer: the playlists, or the error shown and the saved ones read again.
    pub fn playlists(result: Result<PlaylistsDto, String>) -> Done {
        match result {
            Ok(playlists) => Done { playlists: Some(playlists), ..Done::default() },
            Err(error) => Done { reload: true, toast: Some(error), ..Done::default() },
        }
    }
}

pub struct Jobs {
    backend: Arc<Backend>,
    tx: Sender<Done>,
    rx: Receiver<Done>,
    busy: bool,
}

impl Jobs {
    pub fn new(backend: Arc<Backend>) -> Jobs {
        let (tx, rx) = channel();
        Jobs { backend, tx, rx, busy: false }
    }

    /// Run `job` on a thread, unless a change is still running (then it's dropped, as main.js).
    pub fn run(&mut self, ctx: &egui::Context, job: impl FnOnce(&Backend) -> Done + Send + 'static) {
        if self.busy {
            return;
        }
        self.busy = true;
        let (backend, tx, ctx) = (Arc::clone(&self.backend), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(job(&backend));
            ctx.request_repaint();
        });
    }

    /// The changes finished since the last call.
    pub fn take(&mut self) -> Vec<Done> {
        let done: Vec<Done> = self.rx.try_iter().collect();
        if !done.is_empty() {
            self.busy = false;
        }
        done
    }
}
