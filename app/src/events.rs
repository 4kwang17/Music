//! How the backend reaches the window: its events on a channel (each one asks
//! egui to draw again), and closures that must run on the UI thread.

use std::sync::mpsc::{Receiver, Sender, channel as std_channel};
use std::sync::{Arc, Mutex};

use eframe::egui;
use music_backend::{Event, Events};

/// The backend's [`Events`]: each one is queued for the window, which is asked to draw.
pub struct ChannelEvents {
    tx: Mutex<Sender<Event>>,
    ctx: egui::Context,
    /// Settings is open: it shows lyrics progress and the .lrc counts.
    settings_open: std::sync::atomic::AtomicBool,
}

impl ChannelEvents {
    /// Settings opened or closed (its counts wake the window only while it shows them).
    pub fn set_settings_open(&self, open: bool) {
        self.settings_open.store(open, std::sync::atomic::Ordering::Relaxed);
    }
}

impl Events for ChannelEvents {
    fn send(&self, event: Event) {
        // The window may be closing: then nobody is listening, and that's fine.
        let wake = wakes(&event) || self.settings_open.load(std::sync::atomic::Ordering::Relaxed);
        let _ = self.tx.lock().unwrap_or_else(std::sync::PoisonError::into_inner).send(event);
        if wake {
            self.ctx.request_repaint();
        }
    }
}

/// Whether `event` changes what the window shows now; the others wait for the next frame.
/// (Settings' counts show only while it's open: see [`ChannelEvents::set_settings_open`].)
fn wakes(event: &Event) -> bool {
    !matches!(event, Event::LyricsProgress(_) | Event::LyricsFiles(_))
}

/// The backend's events and the window's end of them.
pub fn channel(ctx: &egui::Context) -> (Arc<ChannelEvents>, Receiver<Event>) {
    let (tx, rx) = std_channel();
    (Arc::new(ChannelEvents { tx: Mutex::new(tx), ctx: ctx.clone(), settings_open: Default::default() }), rx)
}

type Job = Box<dyn FnOnce() + Send>;

/// Closures for the UI thread (the OS media controls live there), queued from anywhere.
#[derive(Clone)]
pub struct MainQueue {
    tx: Arc<Mutex<Sender<Job>>>,
    ctx: egui::Context,
}

/// The UI thread's end of a [`MainQueue`].
pub struct MainRunner {
    rx: Receiver<Job>,
}

impl MainQueue {
    pub fn new(ctx: &egui::Context) -> (MainQueue, MainRunner) {
        let (tx, rx) = std_channel();
        (MainQueue { tx: Arc::new(Mutex::new(tx)), ctx: ctx.clone() }, MainRunner { rx })
    }

    /// Run `job` on the UI thread at its next frame.
    pub fn push(&self, job: Job) {
        let _ = self.tx.lock().unwrap_or_else(std::sync::PoisonError::into_inner).send(job);
        self.ctx.request_repaint();
    }
}

impl MainRunner {
    /// Run every closure queued so far, in order. Called at the start of each frame.
    pub fn run_pending(&self) {
        for job in self.rx.try_iter() {
            job();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_sent_by_the_backend_arrive_in_order() {
        let ctx = egui::Context::default();
        let (events, rx) = channel(&ctx);
        events.send(Event::LibraryChanged);
        events.send(Event::PhotosChanged);
        let names: Vec<_> = rx.try_iter().map(|e| e.name()).collect();
        assert_eq!(names, ["library-changed", "photos-changed"]);
    }

    #[test]
    fn quiet_events_dont_wake_the_window() {
        let ctx = egui::Context::default();
        // A new context asks for its first frames; draw them so only later requests count.
        for _ in 0..5 {
            if !ctx.has_requested_repaint() {
                break;
            }
            ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
        }
        let (events, rx) = channel(&ctx);
        assert!(!ctx.has_requested_repaint(), "quiet after the first frame");
        events.send(Event::LyricsProgress(music_backend::events::LyricsProgress { checked: 1, total: 9 }));
        assert!(!ctx.has_requested_repaint(), "nothing on screen shows lyrics progress yet");
        assert_eq!(rx.try_iter().count(), 1, "still delivered, at the next frame");
        events.send(Event::LibraryChanged);
        assert!(ctx.has_requested_repaint());
    }

    #[test]
    fn progress_wakes_the_window_only_while_settings_is_open() {
        let ctx = egui::Context::default();
        for _ in 0..5 {
            if !ctx.has_requested_repaint() {
                break;
            }
            ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
        }
        let (events, rx) = channel(&ctx);
        let progress = || Event::LyricsProgress(music_backend::events::LyricsProgress { checked: 1, total: 9 });
        events.send(progress());
        assert!(!ctx.has_requested_repaint(), "Settings closed: quiet");
        events.set_settings_open(true);
        events.send(Event::LyricsFiles(music_backend::events::LyricsFiles { saved: 3, failed: 0 }));
        assert!(ctx.has_requested_repaint(), "Settings shows the counts");
        assert_eq!(rx.try_iter().count(), 2);
    }

    #[test]
    fn queued_closures_run_on_the_ui_thread_in_order() {
        let ctx = egui::Context::default();
        let (queue, runner) = MainQueue::new(&ctx);
        let seen = Arc::new(Mutex::new(Vec::new()));
        for i in 0..3 {
            let seen = Arc::clone(&seen);
            queue.push(Box::new(move || seen.lock().unwrap().push(i)));
        }
        assert!(seen.lock().unwrap().is_empty(), "nothing runs until the UI drains the queue");
        runner.run_pending();
        assert_eq!(*seen.lock().unwrap(), [0, 1, 2]);
    }
}
