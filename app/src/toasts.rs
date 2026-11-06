//! The notes at the bottom of the window (main.js toast): up to three at once, the newest under
//! the others; each for 4 seconds, or until it's taken down (an album photo's write). Nothing
//! fades: a toast is there, then gone.

use std::time::{Duration, Instant};

/// Toasts shown at most; a fourth pushes the oldest out.
pub const MOST: usize = 3;
/// How long a toast shows.
pub const SHOWN_FOR: Duration = Duration::from_secs(4);

pub struct Toast {
    pub key: u64,
    pub text: String,
    /// Gone at this time; `None`: until it's closed.
    until: Option<Instant>,
}

#[derive(Default)]
pub struct Toasts {
    /// Oldest first.
    shown: Vec<Toast>,
    next: u64,
}

impl Toasts {
    /// A new toast's key, for one shown now or later (a job's lasting toast).
    pub fn key(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    /// Show `text` for [`SHOWN_FOR`] from `now`.
    pub fn show(&mut self, text: &str, now: Instant) {
        let key = self.key();
        self.add(key, text, Some(now + SHOWN_FOR));
    }

    /// Show `text` until [`Toasts::close`] takes it down.
    pub fn show_lasting(&mut self, key: u64, text: &str) {
        self.add(key, text, None);
    }

    fn add(&mut self, key: u64, text: &str, until: Option<Instant>) {
        self.shown.push(Toast { key, text: text.to_string(), until });
        let over = self.shown.len().saturating_sub(MOST);
        self.shown.drain(..over);
    }

    /// Take the toast `key` down (nothing if it's gone already).
    pub fn close(&mut self, key: u64) {
        self.shown.retain(|t| t.key != key);
    }

    /// Take every lasting toast down (a job that held one failed).
    pub fn close_lasting(&mut self) {
        self.shown.retain(|t| t.until.is_some());
    }

    /// Drop the toasts whose time is up at `now`; gives when the next one's is (wake then).
    pub fn expire(&mut self, now: Instant) -> Option<Instant> {
        self.shown.retain(|t| t.until.is_none_or(|until| now < until));
        self.shown.iter().filter_map(|t| t.until).min()
    }

    /// The toasts on show, oldest first.
    pub fn shown(&self) -> &[Toast] {
        &self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(toasts: &Toasts) -> Vec<&str> {
        toasts.shown().iter().map(|t| t.text.as_str()).collect()
    }

    #[test]
    fn three_show_at_once_and_a_fourth_pushes_the_oldest_out() {
        let now = Instant::now();
        let mut toasts = Toasts::default();
        for text in ["one", "two", "three"] {
            toasts.show(text, now);
        }
        assert_eq!(texts(&toasts), ["one", "two", "three"], "oldest first: the newest is drawn under the others");
        toasts.show("four", now);
        assert_eq!(texts(&toasts), ["two", "three", "four"]);
    }

    #[test]
    fn a_toast_shows_four_seconds_and_the_window_wakes_when_one_goes() {
        let start = Instant::now();
        let mut toasts = Toasts::default();
        toasts.show("first", start);
        toasts.show("second", start + Duration::from_secs(1));
        assert_eq!(toasts.expire(start + Duration::from_millis(3999)), Some(start + SHOWN_FOR), "wake when the first goes");
        assert_eq!(texts(&toasts), ["first", "second"]);
        assert_eq!(toasts.expire(start + SHOWN_FOR), Some(start + Duration::from_secs(5)));
        assert_eq!(texts(&toasts), ["second"]);
        assert_eq!(toasts.expire(start + Duration::from_secs(5)), None, "nothing left to wake for");
        assert!(toasts.shown().is_empty());
    }

    #[test]
    fn a_lasting_toast_stays_until_its_write_ends() {
        let start = Instant::now();
        let mut toasts = Toasts::default();
        let saving = toasts.key();
        toasts.show_lasting(saving, "Saving the photo into 12 songs…");
        toasts.show("Added to queue", start);
        assert_eq!(toasts.expire(start + Duration::from_secs(60)), None, "the lasting one doesn't wake the window");
        assert_eq!(texts(&toasts), ["Saving the photo into 12 songs…"]);
        toasts.close(saving);
        assert!(toasts.shown().is_empty());
        // Pushed out by three newer ones before its write ended: closing it then is harmless.
        let removing = toasts.key();
        toasts.show_lasting(removing, "Removing the photo from 2 songs…");
        for text in ["a", "b", "c"] {
            toasts.show(text, start);
        }
        toasts.close(removing);
        assert_eq!(texts(&toasts), ["a", "b", "c"]);
    }

    #[test]
    fn a_failed_job_takes_its_lasting_toast_down() {
        let now = Instant::now();
        let mut toasts = Toasts::default();
        let key = toasts.key();
        toasts.show_lasting(key, "Saving the photo into 4 songs…");
        toasts.show("Added to queue: Rain", now);
        toasts.close_lasting();
        assert_eq!(toasts.shown().iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["Added to queue: Rain"]);
    }
}