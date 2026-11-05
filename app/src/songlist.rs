//! A list of songs as the window shows it (tracklist.js): searched, sorted,
//! with a selection and a focused row. The Songs tab and every page use one;
//! a playlist page's rows are its entries, songs not found included.

use std::collections::{HashMap, HashSet};

use music_backend::view::naming::ShownTrack;
use music_backend::view::playlists::PlaylistRow;
use music_backend::view::songs::{SongRow, SongSearch, SortKey, compare_songs, normalize_query};
use music_core::TrackId;

/// A song's file: its folder and name (ids change with each scan; files don't).
pub type FileKey = (String, String);

/// A row a [`SongList`] can hold.
pub trait ListRow: SongRow {
    /// What keeps the row the same row while the list is searched or sorted: its song's id,
    /// or a playlist entry's place (the same song can be in a playlist twice).
    fn key(&self) -> u64;
    /// The song, when there is one (a playlist entry may not have been found).
    fn track_id(&self) -> Option<TrackId>;
    /// The song's file, to find it again after a rescan.
    fn file(&self) -> Option<FileKey>;
    fn track_no(&self) -> Option<u32>;
}

impl ListRow for ShownTrack {
    fn key(&self) -> u64 {
        self.track.id as u64
    }
    fn track_id(&self) -> Option<TrackId> {
        Some(self.track.id)
    }
    fn file(&self) -> Option<FileKey> {
        Some((self.track.folder.clone(), self.track.file.clone()))
    }
    fn track_no(&self) -> Option<u32> {
        self.track.track_no
    }
}

impl ListRow for PlaylistRow {
    fn key(&self) -> u64 {
        self.key as u64
    }
    fn track_id(&self) -> Option<TrackId> {
        self.track.as_ref().map(|t| t.track.id)
    }
    fn file(&self) -> Option<FileKey> {
        None
    }
    fn track_no(&self) -> Option<u32> {
        self.track.as_ref().and_then(|t| t.track.track_no)
    }
}

pub struct SongList<R> {
    rows: Vec<R>,
    search: SongSearch,
    query: String,
    sort: Option<(SortKey, bool)>,
    /// Every row in the sort's order (as given when unsorted): made again only when the sort or
    /// the rows change, so a keystroke only filters it.
    order: Vec<usize>,
    /// The rows after search and sort, as indexes into `rows`.
    visible: Vec<usize>,
    selected: HashSet<u64>,
    focus: Option<usize>,
    anchor: Option<usize>,
    /// The rows are a playlist's entries, in its order.
    playlist: bool,
}

impl<R: ListRow> SongList<R> {
    pub fn new() -> SongList<R> {
        SongList {
            rows: Vec::new(),
            search: SongSearch::new::<R>(&[]),
            query: String::new(),
            sort: None,
            order: Vec::new(),
            visible: Vec::new(),
            selected: HashSet::new(),
            focus: None,
            anchor: None,
            playlist: false,
        }
    }

    /// Show `rows` (`playlist`: a playlist's entries, in its order). With `renumbered` (a new scan
    /// numbered the songs anew) the selection and focus follow the files, not the ids.
    pub fn set_rows(&mut self, rows: Vec<R>, playlist: bool, renumbered: bool) {
        let kept = renumbered.then(|| self.selection_files());
        if renumbered {
            self.focus = None;
            self.anchor = None;
        }
        self.rows = rows;
        self.playlist = playlist;
        self.search = SongSearch::new(&self.rows);
        self.resort();
        if let Some((selected, focus, anchor)) = kept {
            self.restore_selection(&selected, focus, anchor);
        }
    }

    /// The selected rows, the focused one and the anchor, by file.
    fn selection_files(&self) -> (Vec<FileKey>, Option<FileKey>, Option<FileKey>) {
        let selected = self.rows.iter().filter(|r| self.selected.contains(&r.key())).filter_map(R::file).collect();
        let at = |row: Option<usize>| row.and_then(|r| self.row(r)).and_then(R::file);
        (selected, at(self.focus), at(self.anchor))
    }

    /// Select these files' rows again after a rescan.
    fn restore_selection(&mut self, selected: &[FileKey], focus: Option<FileKey>, anchor: Option<FileKey>) {
        let by_file: HashMap<FileKey, u64> = self.rows.iter().filter_map(|r| r.file().map(|f| (f, r.key()))).collect();
        let visible: HashSet<u64> = self.visible.iter().map(|&i| self.rows[i].key()).collect();
        self.selected = selected.iter().filter_map(|f| by_file.get(f).copied()).filter(|k| visible.contains(k)).collect();
        let row_of = |file: Option<FileKey>| file.and_then(|f| by_file.get(&f).copied()).and_then(|k| self.row_of(k));
        let (focus, anchor) = (row_of(focus), row_of(anchor));
        self.focus = focus;
        self.anchor = anchor;
    }

    /// The order every row sorts in, then the visible rows.
    fn resort(&mut self) {
        let mut order: Vec<usize> = (0..self.rows.len()).collect();
        if let Some((key, ascending)) = self.sort {
            let rows = &self.rows;
            order.sort_by(|&a, &b| compare_songs(&rows[a], &rows[b], key, ascending));
        }
        self.order = order;
        self.rebuild();
    }

    /// The visible rows after search and sort; hidden rows leave the selection, focus follows its row.
    fn rebuild(&mut self) {
        let focused = self.focus.and_then(|row| self.key_at(row));
        let anchored = self.anchor.and_then(|row| self.key_at(row));
        // Filtering keeps the sorted order, so a keystroke never sorts.
        let mut matches = vec![false; self.rows.len()];
        for i in self.search.filter(&self.query) {
            matches[i] = true;
        }
        self.visible = self.order.iter().copied().filter(|&i| matches[i]).collect();
        let keys: HashSet<u64> = self.visible.iter().map(|&i| self.rows[i].key()).collect();
        self.selected.retain(|key| keys.contains(key));
        self.focus = focused.and_then(|key| self.row_of(key));
        self.anchor = anchored.and_then(|key| self.row_of(key));
    }

    fn key_at(&self, row: usize) -> Option<u64> {
        self.row(row).map(R::key)
    }

    fn row_of(&self, key: u64) -> Option<usize> {
        self.visible.iter().position(|&i| self.rows[i].key() == key)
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

    pub fn rows(&self) -> &[R] {
        &self.rows
    }

    /// The rows after search and sort, as indexes into [`SongList::rows`].
    pub fn visible(&self) -> &[usize] {
        &self.visible
    }

    /// Visible row `row`.
    pub fn row(&self, row: usize) -> Option<&R> {
        self.visible.get(row).map(|&i| &self.rows[i])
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
        let Some(key) = self.key_at(row) else { return };
        if shift {
            self.select_range(self.anchor.unwrap_or(row), row, ctrl);
        } else if ctrl {
            if !self.selected.remove(&key) {
                self.selected.insert(key);
            }
            self.anchor = Some(row);
        } else {
            self.selected = HashSet::from([key]);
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
            if let Some(key) = self.key_at(row) {
                self.selected.insert(key);
            }
        }
    }

    pub fn select_all(&mut self) {
        self.selected = self.visible.iter().map(|&i| self.rows[i].key()).collect();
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
            self.selected = self.key_at(row).into_iter().collect();
            self.anchor = Some(row);
        }
        self.focus = Some(row);
    }

    pub fn is_selected(&self, row: usize) -> bool {
        self.key_at(row).is_some_and(|key| self.selected.contains(&key))
    }

    /// The selected rows' keys, in the order shown (a playlist page's are entry places).
    pub fn selected_keys(&self) -> Vec<u64> {
        self.visible.iter().map(|&i| self.rows[i].key()).filter(|k| self.selected.contains(k)).collect()
    }

    /// The selected songs, in the order shown (entries not found left out).
    pub fn selected_ids(&self) -> Vec<TrackId> {
        self.visible.iter().map(|&i| &self.rows[i]).filter(|r| self.selected.contains(&r.key())).filter_map(R::track_id).collect()
    }

    pub fn focus(&self) -> Option<usize> {
        self.focus
    }

    /// A right-click on visible row `row`: outside the selection it selects just that row (tracklist.js).
    pub fn right_click(&mut self, row: usize) {
        if self.is_selected(row) {
            self.focus = Some(row);
        } else {
            self.click_row(row, false, false);
        }
    }

    /// Nothing selected or focused.
    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.focus = None;
        self.anchor = None;
    }

    /// Select the rows with these keys (the moved rows at their new places); focus the first.
    pub fn select_keys(&mut self, keys: &[u64]) {
        self.selected = keys.iter().copied().collect();
        self.focus = keys.first().and_then(|&k| self.row_of(k));
        self.anchor = self.focus;
    }

    /// Playing visible row `row`: the songs as shown (entries not found left out), and where to
    /// start among them; `None` when the row has no song.
    pub fn play_request(&self, row: usize) -> Option<(Vec<TrackId>, usize)> {
        self.row(row)?.track_id()?;
        let playable = |r: &usize| self.rows[*r].track_id().is_some();
        let start = self.visible[..row].iter().filter(|r| playable(r)).count();
        let ids = self.visible.iter().filter_map(|&i| self.rows[i].track_id()).collect();
        Some((ids, start))
    }

    /// Whether rows can be moved: a playlist shown in its own order, unsearched (tracklist.js canMove).
    pub fn movable(&self) -> bool {
        self.playlist && self.sort.is_none() && !self.filtered()
    }

    /// Whether a search hides rows.
    pub fn filtered(&self) -> bool {
        !normalize_query(&self.query).is_empty()
    }
}

/// What the keyboard does to whichever list is in front (the Songs tab's or a page's).
pub trait ActiveList {
    fn len(&self) -> usize;
    fn move_focus(&mut self, delta: isize, extend: bool);
    fn select_all(&mut self);
    fn focus(&self) -> Option<usize>;
    fn play_request(&self, row: usize) -> Option<(Vec<TrackId>, usize)>;
    /// The songs as shown (entries not found left out).
    fn ids(&self) -> Vec<TrackId>;
    fn selected_ids(&self) -> Vec<TrackId>;
}

impl<R: ListRow> ActiveList for SongList<R> {
    fn len(&self) -> usize {
        self.visible.len()
    }
    fn move_focus(&mut self, delta: isize, extend: bool) {
        SongList::move_focus(self, delta, extend);
    }
    fn select_all(&mut self) {
        SongList::select_all(self);
    }
    fn focus(&self) -> Option<usize> {
        self.focus
    }
    fn play_request(&self, row: usize) -> Option<(Vec<TrackId>, usize)> {
        SongList::play_request(self, row)
    }
    fn ids(&self) -> Vec<TrackId> {
        self.visible.iter().filter_map(|&i| self.rows[i].track_id()).collect()
    }
    fn selected_ids(&self) -> Vec<TrackId> {
        SongList::selected_ids(self)
    }
}

#[cfg(test)]
mod tests {
    use music_backend::backend::TrackDto;
    use music_backend::view::naming::{AliasIndex, Lang, shown_track};

    use super::*;

    fn song(id: TrackId, title: &str) -> ShownTrack {
        let dto = TrackDto {
            id,
            title: title.into(),
            artist: Some("Ada Lin".into()),
            album: None,
            album_artist: None,
            track_no: None,
            disc_no: None,
            duration_ms: Some(1000),
            genre: None,
            file: format!("{title}.flac"),
            folder: String::new(),
        };
        shown_track(&AliasIndex::new(&[]), Lang::En, &dto)
    }

    fn entry(key: usize, found: Option<ShownTrack>, label: &str) -> PlaylistRow {
        PlaylistRow { key, label: found.as_ref().map_or(label.to_string(), |t| t.title.clone()), duration_ms: Some(1000), track: found }
    }

    /// A playlist: Rain, a song not found, Lemon, Rain again.
    fn playlist() -> SongList<PlaylistRow> {
        let mut list = SongList::new();
        let rows = vec![entry(0, Some(song(1, "Rain")), ""), entry(1, None, "Gone.flac"), entry(2, Some(song(2, "Lemon")), ""), entry(3, Some(song(1, "Rain")), "")];
        list.set_rows(rows, true, false);
        list
    }

    #[test]
    fn play_request_skips_songs_not_found() {
        let list = playlist();
        assert_eq!(list.play_request(2), Some((vec![1, 2, 1], 1)), "Lemon is the second song that can play");
        assert_eq!(list.play_request(1), None, "a song not found can't play");
        assert_eq!(list.play_request(0), Some((vec![1, 2, 1], 0)));
    }

    #[test]
    fn only_an_unsorted_unsearched_playlist_moves() {
        let mut list = playlist();
        assert!(list.movable());
        list.click_header(SortKey::Title);
        assert!(!list.movable(), "sorted");
        list.click_header(SortKey::Title);
        list.click_header(SortKey::Title);
        assert!(list.movable(), "sorting off again");
        list.set_query("rain");
        assert!(!list.movable(), "searched");
        let mut songs: SongList<ShownTrack> = SongList::new();
        songs.set_rows(vec![song(1, "Rain")], false, false);
        assert!(!songs.movable(), "not a playlist");
    }

    #[test]
    fn a_right_click_outside_the_selection_selects_that_song() {
        let mut list = playlist();
        list.click_row(0, false, false);
        list.click_row(2, true, false);
        list.right_click(2);
        assert_eq!(list.selected_keys(), vec![0, 2], "inside the selection: kept");
        assert_eq!(list.focus(), Some(2));
        list.right_click(3);
        assert_eq!(list.selected_keys(), vec![3], "outside: just that song");
    }

    #[test]
    fn selection_keys_are_playlist_positions() {
        let mut list = playlist();
        list.click_row(0, false, false);
        list.click_row(3, true, false);
        assert_eq!(list.selected_keys(), vec![0, 3], "Rain twice: two entries, not one song");
        assert_eq!(list.selected_ids(), vec![1, 1]);
        list.click_row(1, false, false);
        assert_eq!((list.selected_keys(), list.selected_ids()), (vec![1], vec![]), "the song not found has no id");
    }
}
