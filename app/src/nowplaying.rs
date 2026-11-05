//! What the now-playing panel and the lyrics view show (lyrics.js, upnext.js):
//! the song's lyrics as they load, the line being sung, and Up next.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use eframe::egui;
use music_backend::api::lyrics::{LineDto, LyricsDto};
use music_backend::backend::Backend;
use music_core::TrackId;

/// A hand scroll stops the lines following the song for this long (lyrics.js FOLLOW_PAUSE_MS).
pub const FOLLOW_PAUSE: Duration = Duration::from_millis(5000);

/// The lyrics on show.
#[derive(Clone, Debug)]
pub enum LyricsShown {
    /// Nothing is playing.
    Nothing,
    Loading(TrackId),
    Ready(LyricsDto),
}

impl LyricsShown {
    /// What to say instead of words (lyrics.js MESSAGES), or `None` when there are words.
    pub fn message(&self) -> Option<&'static str> {
        match self {
            LyricsShown::Nothing => Some("Lyrics appear here when a song plays"),
            LyricsShown::Loading(_) => Some("Looking for lyrics…"),
            LyricsShown::Ready(dto) => match dto.state {
                "synced" | "plain" => None,
                "unreachable" => Some("Couldn't reach the lyrics service"),
                "off" => Some("Lyrics lookup is off"),
                "instrumental" => Some("Instrumental"),
                _ => Some("No lyrics found"),
            },
        }
    }

    /// Where the words came from, under them.
    pub fn credit(&self) -> Option<&'static str> {
        let LyricsShown::Ready(dto) = self else { return None };
        match dto.source {
            Some("lrclib") => Some("Lyrics: LRCLIB"),
            Some("netease") => Some("Lyrics: NetEase"),
            Some("timed") => Some("Timed on this PC"),
            _ => None,
        }
    }

    /// The synced lines, if the lyrics are synced.
    pub fn lines(&self) -> &[LineDto] {
        match self {
            LyricsShown::Ready(dto) if dto.state == "synced" => &dto.lines,
            _ => &[],
        }
    }
}

/// Asks the backend for a song's lyrics (it may look them up online) off the UI thread.
pub struct LyricsLoader {
    pub shown: LyricsShown,
    asked: Option<TrackId>,
    tx: Sender<(TrackId, Option<LyricsDto>)>,
    rx: Receiver<(TrackId, Option<LyricsDto>)>,
}

impl LyricsLoader {
    pub fn new() -> LyricsLoader {
        let (tx, rx) = channel();
        LyricsLoader { shown: LyricsShown::Nothing, asked: None, tx, rx }
    }

    /// Show `track`'s lyrics (nothing for `None`), asking the backend for them on a thread.
    pub fn request(&mut self, track: Option<TrackId>, backend: &Arc<Backend>, ctx: &egui::Context) {
        self.asked = track;
        let Some(id) = track else {
            self.shown = LyricsShown::Nothing;
            return;
        };
        self.shown = LyricsShown::Loading(id);
        let (backend, tx, ctx) = (Arc::clone(backend), self.answer(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send((id, backend.get_lyrics(id).ok()));
            ctx.request_repaint();
        });
    }

    /// Take the answers that came in; true when what's shown changed. An answer for a song
    /// asked about before the last one is dropped.
    pub fn take(&mut self) -> bool {
        let mut changed = false;
        for (id, answer) in self.rx.try_iter().collect::<Vec<_>>() {
            if self.asked != Some(id) {
                continue;
            }
            let unreachable = || LyricsDto { track_id: id, state: "unreachable", lines: Vec::new(), text: String::new(), source: None };
            self.shown = LyricsShown::Ready(answer.unwrap_or_else(unreachable));
            changed = true;
        }
        changed
    }

    /// Hand in an answer (the thread's, or a test's).
    fn answer(&self) -> Sender<(TrackId, Option<LyricsDto>)> {
        self.tx.clone()
    }
}

/// When the next line after `ms` starts, so the window can wake for it (and only then).
pub fn next_line_at(lines: &[LineDto], ms: u64) -> Option<u64> {
    let next = lines.partition_point(|line| line.at_ms <= ms);
    lines.get(next).map(|line| line.at_ms)
}

/// Whether the lines follow the song, or wait after a hand scroll.
#[derive(Default)]
pub struct Follow {
    paused_until: Option<Instant>,
}

impl Follow {
    pub fn scrolled(&mut self, now: Instant) {
        self.paused_until = Some(now + FOLLOW_PAUSE);
    }

    pub fn follows(&self, now: Instant) -> bool {
        self.paused_until.is_none_or(|until| now >= until)
    }

    /// A click on a line: follow again at once.
    pub fn resume(&mut self) {
        self.paused_until = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dto(state: &'static str, source: Option<&'static str>) -> LyricsDto {
        LyricsDto { track_id: 1, state, lines: Vec::new(), text: String::new(), source }
    }

    #[test]
    fn messages_are_the_web_uis() {
        assert_eq!(LyricsShown::Nothing.message(), Some("Lyrics appear here when a song plays"));
        assert_eq!(LyricsShown::Loading(1).message(), Some("Looking for lyrics…"));
        assert_eq!(LyricsShown::Ready(dto("none", None)).message(), Some("No lyrics found"));
        assert_eq!(LyricsShown::Ready(dto("unreachable", None)).message(), Some("Couldn't reach the lyrics service"));
        assert_eq!(LyricsShown::Ready(dto("off", None)).message(), Some("Lyrics lookup is off"));
        assert_eq!(LyricsShown::Ready(dto("instrumental", Some("lrclib"))).message(), Some("Instrumental"));
        assert_eq!(LyricsShown::Ready(dto("synced", Some("lrclib"))).message(), None);
        assert_eq!(LyricsShown::Ready(dto("plain", Some("file"))).message(), None);
        assert_eq!(LyricsShown::Ready(dto("synced", Some("lrclib"))).credit(), Some("Lyrics: LRCLIB"));
        assert_eq!(LyricsShown::Ready(dto("synced", Some("netease"))).credit(), Some("Lyrics: NetEase"));
        assert_eq!(LyricsShown::Ready(dto("synced", Some("timed"))).credit(), Some("Timed on this PC"));
        assert_eq!(LyricsShown::Ready(dto("plain", Some("file"))).credit(), None, "a song's own lyrics need no credit");
    }

    #[test]
    fn an_answer_for_an_older_song_is_dropped() {
        let mut loader = LyricsLoader::new();
        loader.asked = Some(2);
        loader.shown = LyricsShown::Loading(2);
        let send = loader.answer();
        send.send((1, Some(dto("synced", Some("lrclib"))))).unwrap();
        assert!(!loader.take(), "song 1's lyrics came after song 2 was asked for");
        assert!(matches!(loader.shown, LyricsShown::Loading(2)));
        send.send((2, None)).unwrap();
        assert!(loader.take());
        assert!(matches!(&loader.shown, LyricsShown::Ready(d) if d.state == "unreachable"), "a failed lookup can't be reached");
    }

    #[test]
    fn the_next_line_wakes_the_window() {
        let lines: Vec<LineDto> = [1000, 4000, 8000].iter().map(|&at_ms| LineDto { at_ms, text: String::new() }).collect();
        assert_eq!(next_line_at(&lines, 0), Some(1000));
        assert_eq!(next_line_at(&lines, 1000), Some(4000));
        assert_eq!(next_line_at(&lines, 7999), Some(8000));
        assert_eq!(next_line_at(&lines, 9000), None);
        assert_eq!(next_line_at(&[], 0), None);
    }

    #[test]
    fn a_hand_scroll_pauses_following_for_five_seconds() {
        let start = Instant::now();
        let mut follow = Follow::default();
        assert!(follow.follows(start));
        follow.scrolled(start);
        assert!(!follow.follows(start + Duration::from_millis(4999)));
        assert!(follow.follows(start + Duration::from_millis(5000)));
        follow.scrolled(start);
        follow.resume();
        assert!(follow.follows(start), "a click on a line follows again");
    }
}
