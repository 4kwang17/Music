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
    /// Close the playlist page with this name (it was deleted).
    pub close: Option<String>,
    /// A rename's answer (it worked or not).
    pub renamed: bool,
    /// Look again started for this many songs (Settings shows it).
    pub look_again: Option<usize>,
    /// The language (first) couldn't be saved: show names in the one before (second) again.
    pub language_back: Option<(music_backend::settings::Language, music_backend::settings::Language)>,
    /// Ask for the playing song's lyrics again (lookups were turned on).
    pub relookup: bool,
    /// A write of music files started (true) or ended (false): no folder change meanwhile.
    pub writing: Option<bool>,
    /// Show a toast with this key until `closes` names it (an album photo's write).
    pub lasting: Option<(u64, String)>,
    /// Take the lasting toast with this key down.
    pub closes: Option<u64>,
    /// An answer for a dialog.
    pub reply: Option<Reply>,
    /// The job panicked: what it held is let go (its lasting toast, the writing count, a dialog
    /// waiting on it), as main.js's `finally` did.
    pub panicked: bool,
}

/// What a job gave, or when it panicked, an answer that says so.
pub(crate) fn guarded(job: impl FnOnce() -> Done) -> Done {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).unwrap_or_else(|_| Done { panicked: true, ..Done::toast("Something went wrong") })
}

/// An answer for one of the dialogs.
pub enum Reply {
    /// Edit's save: the aliases as saved (when they were), then the files' report, or why not.
    Edited { aliases: Option<Vec<music_backend::aliases::Alias>>, result: Result<Option<music_backend::backend::EditReport>, String> },
    /// What couldn't be done, for the report dialog: a title, a summary and a line per problem.
    Report { title: String, lines: Vec<String> },
    /// For Find lyrics opening `opened`.
    Lyrics { opened: u64, answer: crate::findlyrics::Answer },
    /// Find genres run `run`'s answer for row `index`.
    Genre { run: u64, index: usize, answer: Result<Option<music_backend::genres::GenreFound>, String> },
    /// Edit aliases' save: every alias as saved, or why not.
    AliasesSaved(Result<Vec<music_backend::aliases::Alias>, String>),
}

impl Done {
    pub fn toast(text: impl Into<String>) -> Done {
        Done { toast: Some(text.into()), ..Done::default() }
    }

    pub fn reply(reply: Reply) -> Done {
        Done { reply: Some(reply), ..Done::default() }
    }

    /// A playlist change's answer: the playlists, or the error shown and the saved ones read again.
    pub fn playlists(result: Result<PlaylistsDto, String>) -> Done {
        match result {
            Ok(playlists) => Done { playlists: Some(playlists), ..Done::default() },
            Err(error) => Done { reload: true, toast: Some(error), ..Done::default() },
        }
    }
}

/// Sends a word from a running job (see [`Jobs::notifier`]).
pub struct Notify {
    tx: Sender<(bool, Done)>,
    ctx: egui::Context,
}

impl Notify {
    pub fn send(&self, done: Done) {
        let _ = self.tx.send((false, done));
        self.ctx.request_repaint();
    }
}

pub struct Jobs {
    backend: Arc<Backend>,
    /// Each answer says whether it ends the one change that runs at a time.
    tx: Sender<(bool, Done)>,
    rx: Receiver<(bool, Done)>,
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
        self.spawn(ctx, true, job);
    }

    /// Run `job` on a thread whatever else runs (queueing songs, a photo, a dialog's answer).
    pub fn run_free(&mut self, ctx: &egui::Context, job: impl FnOnce(&Backend) -> Done + Send + 'static) {
        self.spawn(ctx, false, job);
    }

    fn spawn(&self, ctx: &egui::Context, gated: bool, job: impl FnOnce(&Backend) -> Done + Send + 'static) {
        let (backend, tx, ctx) = (Arc::clone(&self.backend), self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            // A panic still answers: the gate opens and what the job held is let go.
            let _ = tx.send((gated, guarded(|| job(&backend))));
            ctx.request_repaint();
        });
    }

    /// A way for a running job to say something before it ends (an album photo's "Saving…").
    pub fn notifier(&self, ctx: &egui::Context) -> Notify {
        Notify { tx: self.tx.clone(), ctx: ctx.clone() }
    }

    /// The changes finished since the last call.
    pub fn take(&mut self) -> Vec<Done> {
        let mut done = Vec::new();
        for (gated, answer) in self.rx.try_iter() {
            if gated {
                self.busy = false;
            }
            done.push(answer);
        }
        done
    }
}

#[cfg(test)]
mod guard_tests {
    use super::*;

    #[test]
    fn a_job_that_panics_still_answers() {
        // Its answer says so, so what it held (a lasting toast, the writing count, the gate) is let go.
        let answer = guarded(|| panic!("a broken file"));
        assert!(answer.panicked);
        assert_eq!(answer.toast.as_deref(), Some("Something went wrong"));
        let answer = guarded(|| Done::toast("Saved 2 songs"));
        assert!(!answer.panicked);
        assert_eq!(answer.toast.as_deref(), Some("Saved 2 songs"));
    }
}
