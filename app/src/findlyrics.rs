//! Find lyrics…' state (findlyrics.js): search LRCLIB (and NetEase) for a
//! song's lyrics and keep the ones picked, keep the person's own (pasted, or
//! from a .lrc file), or time lyrics by tapping as each line starts (Sync…).

use std::sync::atomic::{AtomicU64, Ordering};

use music_backend::api::lyrics::{FoundDto, QueryDto};
use music_backend::backend::TrackDto;
use music_backend::view::sync::{Sync, SyncLine, from_text};
use music_backend::view::text::format_time;
use music_core::TrackId;

pub const UNREACHABLE: &str = "Couldn't reach the lyrics service";
pub const CANT_PLAY: &str = "Couldn't play the song";
pub const NOTHING_TO_SYNC: &str = "Paste lyrics in Your own lyrics… to sync them";

/// Each opening's number: answers for an earlier opening are dropped.
static OPENED: AtomicU64 = AtomicU64::new(0);

pub struct FindLyrics {
    pub track_id: TrackId,
    pub duration_ms: Option<u64>,
    pub title: String,
    pub artist: String,
    /// Showing the person's own lyrics instead of the results.
    pub own: bool,
    /// The sync step is shown (over the results or the own lyrics).
    pub syncing: bool,
    pub results: Vec<FoundDto>,
    pub selected: Option<usize>,
    pub status: String,
    /// The song's other names, to search with (Also try).
    pub also: Vec<QueryDto>,
    /// The song's own lyrics as lines to time (results mode's Sync…).
    pub song_lines: Vec<SyncLine>,
    pub own_text: String,
    /// The taps (kept while the dialog is open) and what they were made from.
    sync: Option<(String, Sync)>,
    /// The search whose answer is awaited.
    searching: u64,
    pub opened: u64,
    /// NetEase results whose first lines are being fetched.
    previewing: Vec<(&'static str, u64)>,
    /// Put the keyboard in the shown part's field: the title, or the own lyrics' text (on
    /// opening, and when the part changes).
    pub focus_field: bool,
    /// Bring the selected result, or the next line to tap, into view.
    pub reveal: bool,
}

/// A search to run: its ticket and what to search for.
#[derive(Debug, PartialEq)]
pub struct Search {
    pub ticket: u64,
    pub title: String,
    pub artist: Option<String>,
    pub duration_ms: Option<u64>,
}

impl FindLyrics {
    /// Open for `track` (as in its file), searching from its title and artist.
    pub fn open(track: &TrackDto) -> FindLyrics {
        FindLyrics {
            track_id: track.id,
            duration_ms: track.duration_ms,
            title: track.title.clone(),
            artist: track.artist.clone().unwrap_or_default(),
            own: false,
            syncing: false,
            results: Vec::new(),
            selected: None,
            status: String::new(),
            also: Vec::new(),
            song_lines: Vec::new(),
            own_text: String::new(),
            sync: None,
            searching: 0,
            opened: OPENED.fetch_add(1, Ordering::Relaxed) + 1,
            previewing: Vec::new(),
            focus_field: true,
            reveal: false,
        }
    }

    /// Start a search with the fields as they are.
    pub fn search(&mut self) -> Search {
        self.searching += 1;
        self.status = "Searching…".into();
        let artist = self.artist.trim();
        Search { ticket: self.searching, title: self.title.trim().to_string(), artist: (!artist.is_empty()).then(|| artist.to_string()), duration_ms: self.duration_ms }
    }

    /// A search's answer; an earlier search's is dropped. Gives a NetEase preview to fetch.
    pub fn searched(&mut self, ticket: u64, answer: Result<Vec<FoundDto>, String>) -> Option<(&'static str, u64)> {
        if ticket != self.searching {
            return None;
        }
        match answer {
            Ok(found) => self.show(found),
            Err(error) => {
                let fetch = self.show(Vec::new());
                if !self.own && !self.syncing {
                    self.status = if error.contains("off") { "Lyrics lookup is off".into() } else { UNREACHABLE.into() };
                }
                fetch
            }
        }
    }

    fn show(&mut self, found: Vec<FoundDto>) -> Option<(&'static str, u64)> {
        self.results = found;
        self.previewing.clear();
        if !self.own && !self.syncing {
            self.status = if self.results.is_empty() { "No matches".into() } else { String::new() };
        }
        self.select((!self.results.is_empty()).then_some(0))
    }

    /// Select a result. NetEase results come without their lyrics: gives the one to fetch.
    pub fn select(&mut self, index: Option<usize>) -> Option<(&'static str, u64)> {
        self.selected = index.filter(|&i| i < self.results.len());
        self.reveal = true;
        let hit = self.results.get(self.selected?)?;
        let key = (hit.source, hit.id);
        if hit.source == "netease" && hit.preview.is_empty() && !self.previewing.contains(&key) {
            self.previewing.push(key);
            return Some(key);
        }
        None
    }

    /// ↑ (-1) or ↓ (+1) in the results.
    pub fn step(&mut self, by: isize) -> Option<(&'static str, u64)> {
        if self.results.is_empty() {
            return None;
        }
        let at = self.selected.map_or(0, |i| i as isize + by).clamp(0, self.results.len() as isize - 1);
        self.select(Some(at as usize))
    }

    /// A NetEase result's first lines came (or didn't: `lines` None).
    pub fn previewed(&mut self, key: (&'static str, u64), lines: Option<Vec<String>>) {
        self.previewing.retain(|k| *k != key);
        if let Some(lines) = lines
            && let Some(hit) = self.results.iter_mut().find(|h| (h.source, h.id) == key)
        {
            hit.preview = lines;
        }
    }

    pub fn also_loaded(&mut self, opened: u64, queries: Vec<QueryDto>) {
        if opened == self.opened {
            self.also = queries;
        }
    }

    pub fn song_lines_loaded(&mut self, opened: u64, lines: Vec<SyncLine>) {
        if opened == self.opened {
            self.song_lines = lines;
        }
    }

    /// Also try's button for `q`: "Title — Artist", or the title alone.
    pub fn also_label(q: &QueryDto) -> String {
        match &q.artist {
            Some(artist) => format!("{} — {artist}", q.title),
            None => q.title.clone(),
        }
    }

    /// Search with one of Also try's names.
    pub fn try_also(&mut self, i: usize) -> Option<Search> {
        let q = self.also.get(i)?;
        self.title = q.title.clone();
        self.artist = q.artist.clone().unwrap_or_default();
        Some(self.search())
    }

    /// Also try shows with the results only.
    pub fn also_shown(&self) -> bool {
        !self.own && !self.syncing && !self.also.is_empty()
    }

    /// A result's line under its name: album · length · NetEase.
    pub fn meta(hit: &FoundDto) -> String {
        let length = hit.duration_ms.map(|ms| format_time(Some(ms)));
        let from = (hit.source == "netease").then(|| "NetEase".to_string());
        [hit.album.clone(), length, from].into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }

    pub fn name(hit: &FoundDto) -> String {
        format!("{} — {}", hit.title, hit.artist)
    }

    /// Whether Use these (Save, in the sync step) can be pressed.
    pub fn can_use(&self) -> bool {
        if self.syncing {
            return self.sync.as_ref().is_some_and(|(_, s)| s.complete());
        }
        if self.own { !self.own_text.trim().is_empty() } else { self.selected.is_some() }
    }

    pub fn use_label(&self) -> &'static str {
        if self.syncing { "Save" } else { "Use these" }
    }

    /// Sync… can be pressed when there are lines to time; else its hint says why (results only).
    pub fn sync_enabled(&self) -> bool {
        if self.own { !from_text(&self.own_text).is_empty() } else { !self.song_lines.is_empty() }
    }

    pub fn sync_hint(&self) -> Option<&'static str> {
        (!self.sync_enabled() && !self.own).then_some(NOTHING_TO_SYNC)
    }

    /// The results, or the person's own lyrics.
    pub fn show_own(&mut self, on: bool) {
        self.own = on;
        self.status.clear();
        self.focus_field = true;
    }

    /// The text of an opened .lrc file.
    pub fn file_read(&mut self, text: String) {
        self.own_text = text;
        self.status.clear();
    }

    /// Open the sync step: the taps stay while it's made from the same lines. Gives where to
    /// play from, or None when there's nothing to time.
    pub fn open_sync(&mut self) -> Option<u64> {
        let source = if self.own { format!("own:{}", self.own_text) } else { "song".to_string() };
        if self.sync.as_ref().is_none_or(|(made_from, _)| *made_from != source) {
            let lines = if self.own { from_text(&self.own_text) } else { self.song_lines.clone() };
            if lines.is_empty() {
                return None;
            }
            self.sync = Some((source, Sync::new(lines)));
        }
        self.syncing = true;
        self.status.clear();
        self.reveal = true;
        self.sync().map(Sync::start_ms)
    }

    /// Back to where the sync step was opened; the taps stay until the dialog closes.
    pub fn leave_sync(&mut self) {
        self.syncing = false;
        self.status.clear();
        self.focus_field = true;
    }

    pub fn sync(&self) -> Option<&Sync> {
        self.sync.as_ref().map(|(_, s)| s)
    }

    pub fn sync_mut(&mut self) -> Option<&mut Sync> {
        self.reveal = true;
        self.sync.as_mut().map(|(_, s)| s)
    }

    /// Keeping a result failed.
    pub fn choose_failed(&mut self, error: &str) {
        self.status = if error.contains("reach") { UNREACHABLE.into() } else { error.to_string() };
    }

    /// Something else failed (keeping own lyrics, reading a file, playing).
    pub fn failed(&mut self, error: &str) {
        self.status = error.to_string();
    }

    /// The sync step's position line: "0:42 / 3:41", or nothing when another song plays.
    pub fn position_text(&self, position_ms: u64, on_the_song: bool) -> String {
        if !on_the_song {
            return String::new();
        }
        let length = self.duration_ms.map(|ms| format!(" / {}", format_time(Some(ms)))).unwrap_or_default();
        format!("{}{length}", format_time(Some(position_ms)))
    }
}

/// An answer for Find lyrics, with the opening it was asked in.
pub enum Answer {
    Searched { ticket: u64, answer: Result<Vec<FoundDto>, String> },
    Previewed { key: (&'static str, u64), lines: Option<Vec<String>> },
    Also(Vec<QueryDto>),
    SongLines(Vec<SyncLine>),
    /// Lyrics were kept (a result, none, own or synced ones), or why not (`chose`: a result or none).
    Kept { answer: Result<music_backend::api::lyrics::LyricsDto, String>, chose: bool },
    /// An opened .lrc file's text (None: nothing picked), or why it couldn't be read.
    File(Result<Option<String>, String>),
    Failed(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song() -> TrackDto {
        TrackDto {
            id: 4,
            title: "Rain".into(),
            artist: Some("Ada Lin".into()),
            album: None,
            album_artist: None,
            track_no: None,
            disc_no: None,
            duration_ms: Some(221_000),
            genre: None,
            file: "rain.flac".into(),
            folder: String::new(),
        }
    }

    fn hit(id: u64, source: &'static str, preview: &[&str]) -> FoundDto {
        FoundDto { id, title: "Rain".into(), artist: "Ada Lin".into(), album: Some("Weather".into()), duration_ms: Some(221_000), synced: true, preview: preview.iter().map(|s| s.to_string()).collect(), source }
    }

    #[test]
    fn find_lyrics_matches_findlyrics_js() {
        let mut find = FindLyrics::open(&song());
        let other = FindLyrics::open(&song());
        assert_ne!(find.opened, other.opened);

        // Searching: a later search's answer wins; an earlier one is dropped.
        let first = find.search();
        assert_eq!(first, Search { ticket: 1, title: "Rain".into(), artist: Some("Ada Lin".into()), duration_ms: Some(221_000) });
        assert_eq!(find.status, "Searching…");
        let second = find.search();
        assert_eq!(find.searched(first.ticket, Ok(vec![hit(1, "lrclib", &["a"])])), None);
        assert!(find.results.is_empty(), "the earlier search's answer is dropped");
        assert!(!find.can_use());
        let fetch = find.searched(second.ticket, Ok(vec![hit(9, "netease", &[]), hit(2, "lrclib", &["x"])]));
        assert_eq!(fetch, Some(("netease", 9)), "a NetEase result's lines are fetched when it's selected");
        assert_eq!(find.selected, Some(0));
        assert_eq!(find.status, "");
        assert!(find.can_use());
        assert_eq!(find.select(Some(0)), None, "fetched once");
        find.previewed(("netease", 9), Some(vec!["line".into()]));
        assert_eq!(find.results[0].preview, ["line"]);
        assert_eq!(find.step(1), None);
        assert_eq!(find.selected, Some(1));
        assert_eq!(find.step(1), None);
        assert_eq!(find.selected, Some(1), "stays at the last");

        // Nothing found, and failures.
        let t = find.search().ticket;
        find.searched(t, Ok(vec![]));
        assert_eq!(find.status, "No matches");
        let t = find.search().ticket;
        find.searched(t, Err("Lyrics lookups are off".into()));
        assert_eq!(find.status, "Lyrics lookup is off");
        let t = find.search().ticket;
        find.searched(t, Err("timed out".into()));
        assert_eq!(find.status, UNREACHABLE);
        find.choose_failed("Couldn't reach LRCLIB");
        assert_eq!(find.status, UNREACHABLE);
        find.choose_failed("Those lyrics are no longer on NetEase");
        assert_eq!(find.status, "Those lyrics are no longer on NetEase");

        // The result's lines.
        assert_eq!(FindLyrics::name(&hit(1, "lrclib", &[])), "Rain — Ada Lin");
        assert_eq!(FindLyrics::meta(&hit(1, "lrclib", &[])), "Weather · 3:41");
        assert_eq!(FindLyrics::meta(&FoundDto { album: None, duration_ms: None, ..hit(1, "netease", &[]) }), "NetEase");

        // Also try, for this opening only.
        find.also_loaded(other.opened, vec![QueryDto { title: "x".into(), artist: None }]);
        assert!(find.also.is_empty());
        find.also_loaded(find.opened, vec![QueryDto { title: "비".into(), artist: Some("에이다".into()) }, QueryDto { title: "Rain".into(), artist: None }]);
        assert_eq!(FindLyrics::also_label(&find.also[0]), "비 — 에이다");
        assert_eq!(FindLyrics::also_label(&find.also[1]), "Rain");
        assert!(find.also_shown());
        let s = find.try_also(1).unwrap();
        assert_eq!((s.title.as_str(), s.artist.as_deref()), ("Rain", None));
        assert_eq!(find.artist, "");
    }

    #[test]
    fn own_lyrics_and_sync_match_findlyrics_js() {
        let mut find = FindLyrics::open(&song());
        // Results mode: Sync… needs the song's own lines.
        assert!(!find.sync_enabled());
        assert_eq!(find.sync_hint(), Some(NOTHING_TO_SYNC));
        assert_eq!(find.open_sync(), None);
        find.song_lines_loaded(find.opened, vec![SyncLine { text: "one".into(), at_ms: Some(5000) }, SyncLine { text: "two".into(), at_ms: None }]);
        assert!(find.sync_enabled());
        assert_eq!(find.open_sync(), Some(2000), "a little before the timed line above the next");
        assert!(find.syncing);
        assert_eq!(find.use_label(), "Save");
        assert!(!find.can_use());
        find.sync_mut().unwrap().tap(9000);
        assert!(find.can_use());
        find.leave_sync();
        assert_eq!(find.use_label(), "Use these");
        assert_eq!(find.open_sync(), Some(6000), "the taps stay while the dialog is open: from before the last tap");
        assert!(find.sync().unwrap().complete());
        find.leave_sync();

        // Own lyrics: Use needs text; Sync… times them, made anew when the text changes.
        find.show_own(true);
        assert!(!find.can_use());
        assert!(!find.sync_enabled());
        assert_eq!(find.sync_hint(), None, "no hint on the own lyrics");
        find.file_read("[ar:Ada]\nfirst\n\nsecond".into());
        assert!(find.can_use());
        assert!(find.sync_enabled());
        assert_eq!(find.open_sync(), Some(0));
        assert_eq!(find.sync().unwrap().lines().len(), 2);
        find.sync_mut().unwrap().tap(1000);
        find.leave_sync();
        find.open_sync();
        assert_eq!(find.sync().unwrap().next(), 1, "same text, same taps");
        find.leave_sync();
        find.own_text.push_str("\nthird");
        find.open_sync();
        assert_eq!(find.sync().unwrap().next(), 0, "other text, taps made anew");
        assert!(!find.also_shown());

        assert_eq!(find.position_text(42_000, true), "0:42 / 3:41");
        assert_eq!(find.position_text(42_000, false), "");
    }
}
