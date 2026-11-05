//! What the window shows, apart from drawing it: the library as shown (names
//! through aliases), the Songs list after search and sort, the selection, and
//! the status line and empty states (main.js, tracklist.js).

use std::collections::HashSet;

use music_backend::aliases::Alias;
use music_backend::backend::LibraryDto;
use music_backend::view::naming::{AliasIndex, Lang, ShownTrack, shown_track};
use music_backend::view::songs::{SongSearch, SortKey, compare_songs, normalize_query};
use music_backend::view::text::{format_count, format_number};
use music_core::TrackId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Songs,
    Albums,
    Artists,
    Genres,
    Playlists,
}

impl Tab {
    pub const ALL: [Tab; 5] = [Tab::Songs, Tab::Albums, Tab::Artists, Tab::Genres, Tab::Playlists];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Songs => "Songs",
            Tab::Albums => "Albums",
            Tab::Artists => "Artists",
            Tab::Genres => "Genres",
            Tab::Playlists => "Playlists",
        }
    }
}

/// The search field's placeholder on `tab` (main.js PLACEHOLDERS).
pub fn placeholder(tab: Tab) -> &'static str {
    match tab {
        Tab::Songs => "Search songs, artists, albums",
        Tab::Albums => "Search albums",
        Tab::Artists => "Search artists",
        Tab::Genres => "Search genres",
        Tab::Playlists => "Search playlists",
    }
}

/// A song's file: its folder and name (ids change with each scan; files don't).
type FileKey = (String, String);

/// An empty state: what the list says instead of rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Empty {
    pub title: String,
    pub text: String,
    /// A button's label ("Choose folder", "Clear search").
    pub action: Option<String>,
}

/// What the player bar says when no sound output could be opened (main.js).
pub const NO_AUDIO: &str = "Music Player can't find a sound output. Connect speakers or headphones, then restart Music Player.";

/// The player bar's words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerLine {
    pub title: String,
    pub artist: String,
    /// Why nothing can play (no sound device), shown instead of the song.
    pub error: Option<String>,
}

pub struct Model {
    root: Option<String>,
    root_name: Option<String>,
    scanning: bool,
    scan: Option<(usize, usize)>,
    index: AliasIndex,
    lang: Lang,
    tracks: Vec<music_backend::backend::TrackDto>,
    shown: Vec<ShownTrack>,
    search: SongSearch,
    query: String,
    sort: Option<(SortKey, bool)>,
    /// Every song in the sort's order (library order when unsorted): made again only when the
    /// sort or the songs change, so a keystroke only filters it.
    order: Vec<usize>,
    visible: Vec<usize>,
    /// The library's scan generation: ids name other songs after a new one.
    generation: u64,
    selected: HashSet<TrackId>,
    focus: Option<usize>,
    anchor: Option<usize>,
    loaded: bool,
}

impl Model {
    pub fn new() -> Model {
        Model {
            root: None,
            root_name: None,
            scanning: false,
            scan: None,
            index: AliasIndex::new(&[]),
            lang: Lang::En,
            tracks: Vec::new(),
            shown: Vec::new(),
            search: SongSearch::new::<ShownTrack>(&[]),
            query: String::new(),
            sort: None,
            order: Vec::new(),
            visible: Vec::new(),
            generation: 0,
            selected: HashSet::new(),
            focus: None,
            anchor: None,
            loaded: false,
        }
    }

    pub fn set_library(&mut self, lib: LibraryDto) {
        // A new scan numbers the songs anew: the selection follows the files, not the ids.
        let renumbered = self.loaded && lib.generation != self.generation;
        let kept = renumbered.then(|| self.selection_files());
        if renumbered {
            self.focus = None;
            self.anchor = None;
        }
        self.generation = lib.generation;
        self.root = lib.root;
        self.root_name = lib.root_name;
        self.scanning = lib.scanning;
        if !lib.scanning {
            self.scan = None;
        }
        self.tracks = lib.tracks;
        self.loaded = true;
        self.reshow();
        if let Some((selected, focus, anchor)) = kept {
            self.restore_selection(&selected, focus, anchor);
        }
    }

    /// The selected songs, the focused one and the anchor, by file (folder and name).
    fn selection_files(&self) -> (Vec<FileKey>, Option<FileKey>, Option<FileKey>) {
        let file_of = |id: TrackId| self.track(id).map(|t| (t.track.folder.clone(), t.track.file.clone()));
        let selected = self.selected.iter().filter_map(|&id| file_of(id)).collect();
        let at = |row: Option<usize>| row.and_then(|r| self.id_at(r)).and_then(file_of);
        (selected, at(self.focus), at(self.anchor))
    }

    /// Select these files' songs again after a rescan.
    fn restore_selection(&mut self, selected: &[FileKey], focus: Option<FileKey>, anchor: Option<FileKey>) {
        let by_file: std::collections::HashMap<(&str, &str), TrackId> =
            self.shown.iter().map(|t| ((t.track.folder.as_str(), t.track.file.as_str()), t.track.id)).collect();
        let id_of = |file: &(String, String)| by_file.get(&(file.0.as_str(), file.1.as_str())).copied();
        let visible: HashSet<TrackId> = self.visible.iter().map(|&i| self.shown[i].track.id).collect();
        self.selected = selected.iter().filter_map(id_of).filter(|id| visible.contains(id)).collect();
        self.focus = focus.as_ref().and_then(id_of).and_then(|id| self.row_of(id));
        self.anchor = anchor.as_ref().and_then(id_of).and_then(|id| self.row_of(id));
    }

    /// A scan's progress (`library-scan`).
    pub fn set_scan(&mut self, done: usize, total: usize) {
        self.scanning = true;
        self.scan = Some((done, total));
    }

    pub fn set_aliases(&mut self, rows: Vec<Alias>) {
        self.index = AliasIndex::new(&rows);
        self.reshow();
    }

    pub fn set_language(&mut self, lang: Lang) {
        self.lang = lang;
        self.reshow();
    }

    /// The songs as shown and their search text, made again after the library, aliases or language change.
    fn reshow(&mut self) {
        self.shown = self.tracks.iter().map(|t| shown_track(&self.index, self.lang, t)).collect();
        self.search = SongSearch::new(&self.shown);
        self.resort();
    }

    /// The order every song sorts in, then the visible rows.
    fn resort(&mut self) {
        let mut order: Vec<usize> = (0..self.shown.len()).collect();
        if let Some((key, ascending)) = self.sort {
            let shown = &self.shown;
            order.sort_by(|&a, &b| compare_songs(&shown[a], &shown[b], key, ascending));
        }
        self.order = order;
        self.rebuild();
    }

    /// The visible rows after search and sort; hidden songs leave the selection, focus follows its song.
    fn rebuild(&mut self) {
        let focused = self.focus.and_then(|row| self.id_at(row));
        let anchored = self.anchor.and_then(|row| self.id_at(row));
        // Filtering keeps the sorted order, so a keystroke never sorts.
        let mut matches = vec![false; self.shown.len()];
        for i in self.search.filter(&self.query) {
            matches[i] = true;
        }
        self.visible = self.order.iter().copied().filter(|&i| matches[i]).collect();
        let ids: HashSet<TrackId> = self.visible.iter().map(|&i| self.shown[i].track.id).collect();
        self.selected.retain(|id| ids.contains(id));
        self.focus = focused.and_then(|id| self.row_of(id));
        self.anchor = anchored.and_then(|id| self.row_of(id));
    }

    fn id_at(&self, row: usize) -> Option<TrackId> {
        self.visible.get(row).map(|&i| self.shown[i].track.id)
    }

    fn row_of(&self, id: TrackId) -> Option<usize> {
        self.visible.iter().position(|&i| self.shown[i].track.id == id)
    }

    /// The search field's text; true when it changed the search (not just how it's written).
    pub fn set_query(&mut self, text: &str) -> bool {
        let changed = normalize_query(text) != normalize_query(&self.query);
        self.query = text.to_string();
        if changed {
            self.rebuild();
        }
        changed
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn shown(&self) -> &[ShownTrack] {
        &self.shown
    }

    /// The rows after search and sort, as indexes into [`Model::shown`].
    pub fn visible(&self) -> &[usize] {
        &self.visible
    }

    /// No sort → ascending → descending → no sort (a third click turns sorting off).
    pub fn click_header(&mut self, key: SortKey) {
        self.sort = match self.sort {
            Some((k, true)) if k == key => Some((key, false)),
            Some((k, false)) if k == key => None,
            _ => Some((key, true)),
        };
        self.resort();
    }

    pub fn sort(&self) -> Option<(SortKey, bool)> {
        self.sort
    }

    /// A click on visible row `row`: alone, Ctrl/⌘ toggles it, Shift selects from the anchor.
    pub fn click_row(&mut self, row: usize, ctrl: bool, shift: bool) {
        let Some(id) = self.id_at(row) else { return };
        if shift {
            self.select_range(self.anchor.unwrap_or(row), row, ctrl);
        } else if ctrl {
            if !self.selected.remove(&id) {
                self.selected.insert(id);
            }
            self.anchor = Some(row);
        } else {
            self.selected = HashSet::from([id]);
            self.anchor = Some(row);
        }
        self.focus = Some(row);
    }

    /// The rows from `from` to `to` selected (added to the selection with `keep`).
    fn select_range(&mut self, from: usize, to: usize, keep: bool) {
        if !keep {
            self.selected.clear();
        }
        for row in from.min(to)..=from.max(to) {
            if let Some(id) = self.id_at(row) {
                self.selected.insert(id);
            }
        }
    }

    pub fn select_all(&mut self) {
        self.selected = self.visible.iter().map(|&i| self.shown[i].track.id).collect();
    }

    /// ↑/↓ (`extend`: with Shift).
    pub fn move_focus(&mut self, delta: isize, extend: bool) {
        if self.visible.is_empty() {
            return;
        }
        let last = self.visible.len() as isize - 1;
        let row = match self.focus {
            Some(focus) => (focus as isize + delta).clamp(0, last) as usize,
            None if delta < 0 => last as usize,
            None => 0,
        };
        if extend {
            self.select_range(self.anchor.unwrap_or(row), row, false);
        } else {
            self.selected = self.id_at(row).into_iter().collect();
            self.anchor = Some(row);
        }
        self.focus = Some(row);
    }

    pub fn is_selected(&self, row: usize) -> bool {
        self.id_at(row).is_some_and(|id| self.selected.contains(&id))
    }

    #[allow(dead_code)] // the songs' menu (phase 4)
    pub fn selected_ids(&self) -> Vec<TrackId> {
        self.visible.iter().map(|&i| self.shown[i].track.id).filter(|id| self.selected.contains(id)).collect()
    }

    pub fn focus(&self) -> Option<usize> {
        self.focus
    }

    /// Playing visible row `row`: the list as shown, and where in it to start.
    pub fn play_request(&self, row: usize) -> (Vec<TrackId>, usize) {
        (self.visible.iter().map(|&i| self.shown[i].track.id).collect(), row)
    }

    /// Whether a search hides songs.
    fn filtered(&self) -> bool {
        !normalize_query(&self.query).is_empty()
    }

    /// The status line on the Songs tab (main.js renderStatus).
    pub fn status(&self) -> String {
        if self.scanning {
            return match self.scan {
                Some((done, total)) if total > 0 => format!("Scanning {} of {}", format_number(done), format_number(total)),
                _ => "Scanning…".into(),
            };
        }
        if !self.loaded {
            return String::new();
        }
        let total = format_count(self.shown.len(), "track", "tracks");
        if self.filtered() { format!("{} of {total}", format_number(self.visible.len())) } else { total }
    }

    /// What the Songs list says instead of rows, if anything (main.js renderEmpty).
    pub fn empty(&self) -> Option<Empty> {
        const FORMATS: &str = "MP3, FLAC, WAV, OGG and M4A";
        let empty = |title: &str, text: String, action: Option<&str>| Some(Empty { title: title.into(), text, action: action.map(Into::into) });
        if !self.loaded {
            None
        } else if self.scanning && self.shown.is_empty() {
            empty("Scanning your music", "This can take a minute the first time.".into(), None)
        } else if self.root.is_none() {
            empty("Choose your music folder", format!("Music Player plays {FORMATS} files from a folder on this computer."), Some("Choose folder"))
        } else if self.shown.is_empty() {
            let folder = self.root_name.as_deref().unwrap_or_default();
            empty("No music in this folder", format!("Music Player looks for {FORMATS} files in {folder} and its subfolders."), Some("Choose another folder"))
        } else if self.visible.is_empty() && self.filtered() {
            empty("No matches", format!("Nothing in your library matches “{}”.", self.query.trim()), Some("Clear search"))
        } else {
            None
        }
    }

    /// The player bar's words for `current` (the playing song), or the reason nothing can play.
    pub fn player_line(&self, current: Option<TrackId>, audio_error: Option<&str>) -> PlayerLine {
        let song = current.and_then(|id| self.shown.iter().find(|t| t.track.id == id));
        PlayerLine {
            title: song.map(|t| t.title.clone()).unwrap_or_default(),
            artist: song.and_then(|t| t.artist.clone()).unwrap_or_default(),
            error: audio_error.map(|_| NO_AUDIO.to_string()),
        }
    }

    /// A song as shown, by its id.
    pub fn track(&self, id: TrackId) -> Option<&ShownTrack> {
        self.shown.iter().find(|t| t.track.id == id)
    }
}

/// The lossless badge (player.js): how the song reaches the speakers.
pub fn badge(output: &music_core::OutputInfo) -> String {
    match output.mode {
        music_core::OutputMode::BitPerfect => format!("Bit-perfect · {}", output.format),
        music_core::OutputMode::Exclusive => format!("Exclusive · {}", output.format),
        music_core::OutputMode::Shared => "Shared".into(),
    }
}

/// Repeat's next mode on a click: off → all → one → off.
pub fn next_repeat(repeat: music_core::Repeat) -> music_core::Repeat {
    use music_core::Repeat::*;
    match repeat {
        Off => All,
        All => One,
        One => Off,
    }
}

/// The repeat button's tooltip.
pub fn repeat_label(repeat: music_core::Repeat) -> &'static str {
    match repeat {
        music_core::Repeat::Off => "Repeat: off",
        music_core::Repeat::All => "Repeat: all",
        music_core::Repeat::One => "Repeat: one",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_backend::backend::TrackDto;

    fn track(id: TrackId, title: &str, artist: Option<&str>) -> TrackDto {
        TrackDto {
            id,
            title: title.into(),
            artist: artist.map(Into::into),
            album: None,
            album_artist: None,
            track_no: None,
            disc_no: None,
            duration_ms: Some(1000 * (id as u64 + 1)),
            genre: None,
            file: format!("{title}.flac"),
            folder: String::new(),
        }
    }

    fn library(tracks: Vec<TrackDto>) -> LibraryDto {
        LibraryDto { root: Some("/music".into()), root_name: Some("music".into()), scanning: false, generation: 1, audio_error: None, tracks }
    }

    fn model(tracks: Vec<TrackDto>) -> Model {
        let mut m = Model::new();
        m.set_library(library(tracks));
        m
    }

    fn three() -> Model {
        model(vec![track(0, "Rain", Some("Yorushika")), track(1, "Lemon", Some("Kenshi Yonezu")), track(2, "Ame", None)])
    }

    fn ids(m: &Model) -> Vec<TrackId> {
        m.visible().iter().map(|&i| m.shown()[i].track.id).collect()
    }

    #[test]
    fn sorting_cycles_ascending_descending_off() {
        let mut m = three();
        m.click_header(SortKey::Title);
        assert_eq!((m.sort(), ids(&m)), (Some((SortKey::Title, true)), vec![2, 1, 0]));
        m.click_header(SortKey::Title);
        assert_eq!((m.sort(), ids(&m)), (Some((SortKey::Title, false)), vec![0, 1, 2]));
        m.click_header(SortKey::Title);
        assert_eq!((m.sort(), ids(&m)), (None, vec![0, 1, 2]), "library order again");
        m.click_header(SortKey::Artist);
        assert_eq!(ids(&m), vec![1, 0, 2], "a song without an artist last");
    }

    #[test]
    fn search_and_sort_compose() {
        let mut m = three();
        m.set_query("  M ");
        m.click_header(SortKey::Title);
        assert_eq!(ids(&m), vec![2, 1], "Ame and Lemon have an m (Rain doesn't, nor its file name)");
    }

    #[test]
    fn shift_click_selects_a_range_and_ctrl_click_toggles() {
        let mut m = three();
        m.click_row(0, false, false);
        m.click_row(2, false, true);
        assert_eq!(m.selected_ids(), vec![0, 1, 2]);
        m.click_row(1, true, false);
        assert_eq!(m.selected_ids(), vec![0, 2]);
        m.click_row(1, false, false);
        assert_eq!(m.selected_ids(), vec![1]);
        m.select_all();
        assert_eq!(m.selected_ids(), vec![0, 1, 2]);
        m.click_row(0, false, false);
        m.move_focus(1, true);
        assert_eq!((m.focus(), m.selected_ids()), (Some(1), vec![0, 1]));
        m.move_focus(5, false);
        assert_eq!((m.focus(), m.selected_ids()), (Some(2), vec![2]), "stops at the last row");
    }

    #[test]
    fn a_new_query_keeps_only_visible_selected_songs() {
        let mut m = three();
        m.select_all();
        m.set_query("lemon");
        assert_eq!(m.selected_ids(), vec![1]);
        m.set_query("");
        assert_eq!(m.selected_ids(), vec![1], "hidden songs left the selection");
    }

    #[test]
    fn play_request_is_the_list_as_shown() {
        let mut m = three();
        m.click_header(SortKey::Title);
        assert_eq!(m.play_request(1), (vec![2, 1, 0], 1));
    }

    #[test]
    fn status_reads_as_in_the_web_ui() {
        let mut m = three();
        assert_eq!(m.status(), "3 tracks");
        m.set_query("lemon");
        assert_eq!(m.status(), "1 of 3 tracks");
        let mut scanning = Model::new();
        scanning.set_library(LibraryDto { scanning: true, ..library(vec![]) });
        assert_eq!(scanning.status(), "Scanning…");
        scanning.set_scan(3, 10);
        assert_eq!(scanning.status(), "Scanning 3 of 10");
        assert_eq!(Model::new().status(), "", "nothing before the library arrives");
        let big = model((0..1200).map(|i| track(i, "x", None)).collect());
        assert_eq!(big.status(), "1,200 tracks");
    }

    #[test]
    fn empty_states_for_no_folder_an_empty_folder_and_no_matches() {
        let formats = "MP3, FLAC, WAV, OGG and M4A";
        let mut none = Model::new();
        assert_eq!(none.empty(), None, "nothing before the library arrives");
        none.set_library(LibraryDto { root: None, root_name: None, ..library(vec![]) });
        assert_eq!(
            none.empty(),
            Some(Empty { title: "Choose your music folder".into(), text: format!("Music Player plays {formats} files from a folder on this computer."), action: Some("Choose folder".into()) })
        );
        let empty = model(vec![]);
        assert_eq!(
            empty.empty(),
            Some(Empty { title: "No music in this folder".into(), text: format!("Music Player looks for {formats} files in music and its subfolders."), action: Some("Choose another folder".into()) })
        );
        let mut scanning = Model::new();
        scanning.set_library(LibraryDto { scanning: true, ..library(vec![]) });
        assert_eq!(scanning.empty().unwrap().title, "Scanning your music");
        let mut m = three();
        m.set_query("zzz");
        assert_eq!(m.empty(), Some(Empty { title: "No matches".into(), text: "Nothing in your library matches “zzz”.".into(), action: Some("Clear search".into()) }));
        m.set_query("rain");
        assert_eq!(m.empty(), None);
    }

    #[test]
    fn placeholders_match_the_web_ui() {
        assert_eq!(placeholder(Tab::Songs), "Search songs, artists, albums");
        assert_eq!(placeholder(Tab::Albums), "Search albums");
        assert_eq!(placeholder(Tab::Artists), "Search artists");
        assert_eq!(placeholder(Tab::Genres), "Search genres");
        assert_eq!(placeholder(Tab::Playlists), "Search playlists");
    }

    #[test]
    fn player_state_without_an_engine_shows_the_audio_error() {
        let m = three();
        let line = m.player_line(None, Some("cpal: no default output device"));
        assert_eq!(
            line.error.as_deref(),
            Some("Music Player can't find a sound output. Connect speakers or headphones, then restart Music Player."),
            "the web UI's words, not the device library's"
        );
        let playing = m.player_line(Some(0), None);
        assert_eq!((playing.title.as_str(), playing.artist.as_str(), playing.error), ("Rain", "Yorushika", None));
        assert_eq!(m.player_line(None, None), PlayerLine { title: String::new(), artist: String::new(), error: None });
    }

    #[test]
    fn the_badge_says_how_the_song_reaches_the_speakers() {
        use music_core::{OutputInfo, OutputMode};
        let info = |mode, format: &str| OutputInfo { mode, format: format.into(), reason: None };
        assert_eq!(badge(&info(OutputMode::BitPerfect, "24-bit / 96 kHz")), "Bit-perfect · 24-bit / 96 kHz");
        assert_eq!(badge(&info(OutputMode::Exclusive, "44.1 kHz")), "Exclusive · 44.1 kHz");
        assert_eq!(badge(&info(OutputMode::Shared, "44.1 kHz")), "Shared");
    }

    #[test]
    fn repeat_cycles_off_all_one() {
        use music_core::Repeat;
        assert_eq!(next_repeat(Repeat::Off), Repeat::All);
        assert_eq!(next_repeat(Repeat::All), Repeat::One);
        assert_eq!(next_repeat(Repeat::One), Repeat::Off);
        assert_eq!(repeat_label(Repeat::Off), "Repeat: off");
        assert_eq!(repeat_label(Repeat::All), "Repeat: all");
        assert_eq!(repeat_label(Repeat::One), "Repeat: one");
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "timed in release: cargo test --release")]
    fn typing_into_a_sorted_ten_thousand_song_list_is_quick() {
        let mut m = model((0..10_000).map(|i| track(i, &format!("Song {i}"), Some(&format!("Artist {}", i % 300)))).collect());
        m.click_header(SortKey::Title);
        let start = std::time::Instant::now();
        for query in ["s", "so", "son", "song", "song ", "song 9", "song 99", "song 9", "song", ""] {
            m.set_query(query);
        }
        let each = start.elapsed() / 10;
        assert!(each < std::time::Duration::from_millis(5), "{each:?} per keystroke");
        assert_eq!(m.visible().len(), 10_000);
    }

    #[test]
    fn after_a_rescan_the_selection_follows_the_files() {
        let mut m = three();
        m.click_row(1, false, false); // Lemon
        assert_eq!(m.selected_ids(), vec![1]);
        // A new song comes first: every id moves up by one.
        let renumbered = vec![track(0, "Aaa", None), track(1, "Rain", Some("Yorushika")), track(2, "Lemon", Some("Kenshi Yonezu")), track(3, "Ame", None)];
        m.set_library(LibraryDto { generation: 2, ..library(renumbered) });
        assert_eq!(m.selected_ids(), vec![2], "still Lemon, now id 2");
        assert_eq!(m.focus().map(|row| m.shown()[m.visible()[row]].title.clone()).as_deref(), Some("Lemon"));
    }

    #[test]
    fn set_query_says_when_the_search_changed() {
        let mut m = three();
        assert!(m.set_query("rain"));
        assert!(!m.set_query("  RAIN "), "the same search, written differently");
        assert!(m.set_query(""));
    }
}
