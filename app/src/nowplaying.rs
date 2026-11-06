//! What the now-playing panel and the lyrics view show (lyrics.js, upnext.js):
//! the song's lyrics as they load, the line being sung, and Up next.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use eframe::egui;
use music_backend::api::lyrics::{LineDto, LyricsDto};
use music_backend::backend::{Backend, TrackDto};
use music_backend::media::ShownNames;
use music_backend::view::naming::ShownTrack;
use music_core::TrackId;

/// A hand scroll stops the lines following the song for this long (lyrics.js FOLLOW_PAUSE_MS).
pub const FOLLOW_PAUSE: Duration = Duration::from_millis(5000);

/// The lyrics on show.
#[derive(Clone, Debug)]
pub enum LyricsShown {
    /// Nothing is playing.
    Nothing,
    /// Looking for this song's lyrics.
    #[allow(dead_code)] // which song: read by the tests, shown by nothing yet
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

/// What a song's lyrics were asked for by: the song and its file's title, artist and album
/// (main.js renderPlayer: lyrics are found by those tags, so new tags mean another lookup).
#[derive(Clone, Debug, PartialEq)]
pub struct LyricsKey {
    id: TrackId,
    tags: Option<(String, Option<String>, Option<String>)>,
}

impl LyricsKey {
    /// Song `id`'s key; `tags`: the song as in its file, if the library has it.
    pub fn of(id: TrackId, tags: Option<&TrackDto>) -> LyricsKey {
        LyricsKey { id, tags: tags.map(|t| (t.title.clone(), t.artist.clone(), t.album.clone())) }
    }

    pub fn track(&self) -> TrackId {
        self.id
    }

    /// Whether this is song `id`'s key with `tags`, without making one.
    fn matches(&self, id: TrackId, tags: Option<&TrackDto>) -> bool {
        self.id == id
            && match (&self.tags, tags) {
                (Some((title, artist, album)), Some(t)) => *title == t.title && *artist == t.artist && *album == t.album,
                (None, None) => true,
                _ => false,
            }
    }
}

/// Whether the playing song's lyrics have to be asked for: `asked` is what they were last asked
/// for (`Some(None)`: nothing playing; `None`: never, or ask again), `current` the playing song
/// and `tags` it as in its file.
pub fn lyrics_wanted(asked: &Option<Option<LyricsKey>>, current: Option<TrackId>, tags: Option<&TrackDto>) -> bool {
    match (asked, current) {
        (Some(Some(key)), Some(id)) => !key.matches(id, tags),
        (Some(None), None) => false,
        _ => true,
    }
}

/// The playing song's names as shown (aliases and the language applied) to tell the OS media
/// controls, when they aren't what it was told last (main.js sendShownNames); nothing while the
/// song isn't in the library.
pub fn shown_names_to_send(last: Option<&ShownNames>, id: TrackId, song: Option<&ShownTrack>) -> Option<ShownNames> {
    let song = song?;
    let told = last.is_some_and(|n| n.track_id == id && n.title == song.title && n.artist == song.artist && n.album == song.album);
    (!told).then(|| ShownNames { track_id: id, title: song.title.clone(), artist: song.artist.clone(), album: song.album.clone() })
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

/// A row of Up next (upnext.js).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpNextRow {
    /// A section's heading; `clear` puts a Clear button on it (the queue's).
    Section { label: String, clear: bool },
    /// A song in the person's queue, at `index`.
    Queue { index: usize, id: TrackId },
    /// A song that follows from the list playback started in, at `order_index` there.
    Context { order_index: usize, id: TrackId },
    Empty(&'static str),
}

/// The queue, then what follows from the list playback started in (`context_label`).
pub fn up_next_rows(state: Option<&music_core::PlayerState>, context_label: &str) -> Vec<UpNextRow> {
    let mut rows = Vec::new();
    let (queue, up_next) = state.map_or((&[][..], &[][..]), |s| (&s.queue[..], &s.up_next[..]));
    if !queue.is_empty() {
        rows.push(UpNextRow::Section { label: "Queue".into(), clear: true });
        rows.extend(queue.iter().enumerate().map(|(index, &id)| UpNextRow::Queue { index, id }));
    }
    if !up_next.is_empty() {
        rows.push(UpNextRow::Section { label: context_label.into(), clear: false });
        rows.extend(up_next.iter().map(|u| UpNextRow::Context { order_index: u.order_index, id: u.track }));
    }
    if rows.is_empty() {
        rows.push(UpNextRow::Empty("Right-click a song and choose Play next or Add to queue to line it up here."));
    }
    rows
}

/// Up next's heading for the list playback continues through (main.js searchLabel).
pub fn context_label(query: &str) -> String {
    match query.trim() {
        "" => "Next from Library".into(),
        query => format!("Next from “{query}”"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dto(state: &'static str, source: Option<&'static str>) -> LyricsDto {
        LyricsDto { track_id: 1, state, lines: Vec::new(), text: String::new(), source }
    }

    fn tagged(id: TrackId, title: &str, artist: Option<&str>, album: Option<&str>) -> TrackDto {
        TrackDto {
            id,
            title: title.into(),
            artist: artist.map(Into::into),
            album: album.map(Into::into),
            album_artist: None,
            track_no: None,
            disc_no: None,
            duration_ms: None,
            genre: Some("J-Pop".into()),
            file: format!("{title}.flac"),
            folder: String::new(),
        }
    }

    #[test]
    fn lyrics_are_asked_for_again_for_another_song_or_new_tags() {
        let rain = tagged(1, "Rain", Some("Yorushika"), Some("Elma"));
        let asked = Some(Some(LyricsKey::of(1, Some(&rain))));
        assert!(lyrics_wanted(&None, Some(1), Some(&rain)), "never asked");
        assert!(lyrics_wanted(&None, None, None), "nothing playing, never asked: say so");
        assert!(!lyrics_wanted(&asked, Some(1), Some(&rain)), "the same song, the same tags");
        assert!(!lyrics_wanted(&asked, Some(1), Some(&TrackDto { genre: None, file: "x.flac".into(), ..rain.clone() })), "lyrics aren't found by the genre or the file");
        for edited in [
            TrackDto { title: "Rain (2020)".into(), ..rain.clone() },
            TrackDto { artist: Some("n-buna".into()), ..rain.clone() },
            TrackDto { album: None, ..rain.clone() },
        ] {
            assert!(lyrics_wanted(&asked, Some(1), Some(&edited)), "{edited:?}");
        }
        assert!(lyrics_wanted(&asked, Some(2), Some(&TrackDto { id: 2, ..rain.clone() })), "another song");
        assert!(lyrics_wanted(&asked, None, None), "it stopped");
        assert!(lyrics_wanted(&asked, Some(1), None), "the song left the library");
        assert!(!lyrics_wanted(&Some(None), None, None), "still nothing playing");
        assert_eq!(LyricsKey::of(1, Some(&rain)).track(), 1);
    }

    fn shown(id: TrackId, title: &str, artist: Option<&str>) -> ShownTrack {
        let track = tagged(id, "雨", Some("ヨルシカ"), Some("エルマ"));
        ShownTrack { track, title: title.into(), artist: artist.map(Into::into), album: Some("Elma".into()), album_artist: None, genre: None, alias_terms: String::new() }
    }

    #[test]
    fn the_os_is_told_the_shown_names_when_they_change() {
        let rain = shown(1, "Rain", Some("Yorushika"));
        let first = shown_names_to_send(None, 1, Some(&rain)).expect("first time");
        assert_eq!(first, ShownNames { track_id: 1, title: "Rain".into(), artist: Some("Yorushika".into()), album: Some("Elma".into()) });
        assert_eq!(shown_names_to_send(Some(&first), 1, Some(&rain)), None, "nothing new: not sent again");
        let japanese = shown(1, "雨", Some("ヨルシカ"));
        assert_eq!(shown_names_to_send(Some(&first), 1, Some(&japanese)).map(|n| n.title), Some("雨".into()), "another language");
        let no_artist = shown(1, "Rain", None);
        assert_eq!(shown_names_to_send(Some(&first), 1, Some(&no_artist)).map(|n| n.artist), Some(None));
        assert!(shown_names_to_send(Some(&first), 2, Some(&shown(2, "Rain", Some("Yorushika")))).is_some(), "another song, the same names");
        assert_eq!(shown_names_to_send(Some(&first), 3, None), None, "not in the library: nothing to tell");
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

    fn state(queue: Vec<TrackId>, up_next: Vec<(TrackId, usize)>) -> music_core::PlayerState {
        music_core::PlayerState {
            current: Some(1),
            playing: true,
            position_ms: 0,
            duration_ms: None,
            volume: 0.7,
            shuffle: false,
            repeat: music_core::Repeat::Off,
            queue,
            up_next: up_next.into_iter().map(|(track, order_index)| music_core::UpNext { track, order_index }).collect(),
            output: None,
        }
    }

    #[test]
    fn up_next_lists_the_queue_then_the_context() {
        let rows = up_next_rows(Some(&state(vec![7, 8], vec![(2, 1), (3, 2)])), "Next from Library");
        assert_eq!(
            rows,
            vec![
                UpNextRow::Section { label: "Queue".into(), clear: true },
                UpNextRow::Queue { index: 0, id: 7 },
                UpNextRow::Queue { index: 1, id: 8 },
                UpNextRow::Section { label: "Next from Library".into(), clear: false },
                UpNextRow::Context { order_index: 1, id: 2 },
                UpNextRow::Context { order_index: 2, id: 3 },
            ]
        );
        let only_context = up_next_rows(Some(&state(vec![], vec![(2, 1)])), "Next from “rain”");
        assert_eq!(only_context[0], UpNextRow::Section { label: "Next from “rain”".into(), clear: false });
    }

    #[test]
    fn an_empty_up_next_says_how_to_fill_it() {
        let empty = UpNextRow::Empty("Right-click a song and choose Play next or Add to queue to line it up here.");
        assert_eq!(up_next_rows(Some(&state(vec![], vec![])), "Next from Library"), vec![empty.clone()]);
        assert_eq!(up_next_rows(None, "Next from Library"), vec![empty]);
    }

    #[test]
    fn the_context_label_names_the_search() {
        assert_eq!(context_label(""), "Next from Library");
        assert_eq!(context_label("  "), "Next from Library");
        assert_eq!(context_label(" rain "), "Next from “rain”");
    }
}
