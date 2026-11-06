//! The song lists: songs as shown, search, sorting by a column, and the
//! numbers some looks show on a row (tracklist.js; the group filter from
//! main.js's renderBrowse).

use std::cmp::Ordering;

use crate::backend::TrackDto;
use crate::view::groups::shown_credit;
use crate::view::text::{compare_names, name_key};

/// A song as the window shows it: its names as tagged, the artists listed
/// ("Tak feat. Ui" shows as "Tak, Ui"), and `track` as in the file.
#[derive(Clone, Debug)]
pub struct ShownTrack {
    /// The song with its names as in the file.
    pub track: TrackDto,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
}

impl ShownTrack {
    pub fn of(track: &TrackDto) -> ShownTrack {
        ShownTrack {
            title: track.title.clone(),
            artist: track.artist.as_deref().map(shown_credit),
            album: track.album.clone(),
            album_artist: track.album_artist.as_deref().map(shown_credit),
            genre: track.genre.clone(),
            track: track.clone(),
        }
    }
}

/// What the search box holds, as songs are matched against it: trimmed, NFC, lowercase.
pub fn normalize_query(text: &str) -> String {
    name_key(text.trim())
}

/// A row of a song list: a song, or a playlist entry whose song wasn't found.
pub trait SongRow {
    /// Everything search finds it by: shown names, the file name and the tags as in the file.
    fn search_parts(&self) -> Vec<&str>;
    /// Its value in a text column.
    fn sort_text(&self, key: SortKey) -> Option<&str>;
    fn duration_ms(&self) -> Option<u64>;
}

impl SongRow for ShownTrack {
    fn search_parts(&self) -> Vec<&str> {
        let tagged = &self.track;
        let parts = [
            Some(self.title.as_str()),
            self.artist.as_deref(),
            self.album.as_deref(),
            self.genre.as_deref(),
            Some(tagged.file.as_str()),
            Some(tagged.title.as_str()),
            tagged.artist.as_deref(),
            tagged.album.as_deref(),
            tagged.album_artist.as_deref(),
            tagged.genre.as_deref(),
        ];
        parts.into_iter().flatten().collect()
    }

    fn sort_text(&self, key: SortKey) -> Option<&str> {
        match key {
            SortKey::Title => Some(&self.title),
            SortKey::Artist => self.artist.as_deref(),
            SortKey::Album => self.album.as_deref(),
            SortKey::Genre => self.genre.as_deref(),
            SortKey::Duration => None,
        }
    }

    fn duration_ms(&self) -> Option<u64> {
        self.track.duration_ms
    }
}

/// Every song's search text, built once per library change.
pub struct SongSearch {
    texts: Vec<String>,
}

impl SongSearch {
    /// Each row's [`SongRow::search_parts`], joined and keyed.
    pub fn new<T: SongRow>(rows: &[T]) -> SongSearch {
        let text = |row: &T| name_key(&row.search_parts().into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n"));
        SongSearch { texts: rows.iter().map(text).collect() }
    }

    /// The songs matching `query` (as typed), as indexes into the tracks it was built from, in order.
    pub fn filter(&self, query: &str) -> Vec<usize> {
        let query = normalize_query(query);
        (0..self.texts.len()).filter(|&i| query.is_empty() || self.texts[i].contains(&query)).collect()
    }
}

/// A column the Songs list sorts by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Title,
    Artist,
    Album,
    Genre,
    Duration,
}

/// Ascending or descending by `key`; a missing or empty value always goes last.
pub fn compare_songs<T: SongRow + ?Sized>(a: &T, b: &T, key: SortKey, ascending: bool) -> Ordering {
    let order = |o: Ordering| if ascending { o } else { o.reverse() };
    if key == SortKey::Duration {
        return match (a.duration_ms(), b.duration_ms()) {
            (Some(x), Some(y)) => order(x.cmp(&y)),
            (x, y) => x.is_none().cmp(&y.is_none()),
        };
    }
    let (x, y) = (a.sort_text(key).filter(|v| !v.is_empty()), b.sort_text(key).filter(|v| !v.is_empty()));
    match (x, y) {
        (Some(x), Some(y)) => order(compare_names(x, y)),
        (x, y) => x.is_none().cmp(&y.is_none()),
    }
}

/// Whether a group (its `shown` names) matches `query` (as typed).
pub fn group_matches(shown: &[&str], query: &str) -> bool {
    let query = normalize_query(query);
    if query.is_empty() {
        return true;
    }
    let text: Vec<&str> = shown.iter().copied().filter(|t| !t.is_empty()).collect();
    name_key(&text.join("\n")).contains(&query)
}

/// A row's numbers, for looks that show them: its place in the list (`n`, from
/// 1), a jukebox selection number (`sel`, from 100) and the song's track number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowNumbers {
    pub n: usize,
    pub sel: usize,
    pub no: String,
}

pub fn row_numbers(index: usize, track_no: Option<u32>) -> RowNumbers {
    RowNumbers { n: index + 1, sel: index + 100, no: track_no.map(|n| n.to_string()).unwrap_or_default() }
}

/// A song's length as a share of ten minutes (at most 1; 0 when unknown), for looks that draw it (Studio's clips).
pub fn lane_length(duration_ms: Option<u64>) -> f32 {
    match duration_ms {
        Some(ms) if ms > 0 => (ms as f32 / 600_000.0).min(1.0),
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: u32, title: &str) -> TrackDto {
        TrackDto {
            id,
            title: title.into(),
            artist: None,
            album: None,
            album_artist: None,
            track_no: None,
            disc_no: None,
            duration_ms: None,
            genre: None,
            file: format!("{id}.flac"),
            folder: String::new(),
        }
    }

    fn shown(tracks: &[TrackDto]) -> Vec<ShownTrack> {
        tracks.iter().map(ShownTrack::of).collect()
    }

    #[test]
    fn row_numbers_give_the_place_in_the_list_the_jukebox_number_and_the_track_number() {
        assert_eq!(row_numbers(0, Some(3)), RowNumbers { n: 1, sel: 100, no: "3".into() });
        assert_eq!(row_numbers(12, None), RowNumbers { n: 13, sel: 112, no: String::new() });
    }

    #[test]
    fn lane_length_is_the_songs_share_of_ten_minutes() {
        assert_eq!(lane_length(None), 0.0);
        assert_eq!(lane_length(Some(0)), 0.0);
        assert_eq!(lane_length(Some(300_000)), 0.5);
        assert_eq!(lane_length(Some(600_000)), 1.0);
        assert_eq!(lane_length(Some(1_500_000)), 1.0);
    }

    #[test]
    fn search_finds_every_name_a_song_shows_or_is_tagged_with() {
        let songs = shown(&[
            track(0, "Rain"),
            TrackDto { file: "Elma - 07.flac".into(), artist: Some("Yorushika".into()), ..track(1, "Untitled") },
            track(2, "Lemon"),
        ]);
        let search = SongSearch::new(&songs);
        assert_eq!(search.filter("rain"), vec![0]);
        assert_eq!(search.filter("  RAIN "), vec![0], "trimmed, any case");
        assert_eq!(search.filter("elma"), vec![1], "the file name");
        assert_eq!(search.filter("yorushika"), vec![1]);
        assert_eq!(search.filter(""), vec![0, 1, 2], "the empty query keeps every song in order");
        assert_eq!(search.filter("nothing like it"), Vec::<usize>::new());
    }

    #[test]
    fn a_composed_query_finds_a_decomposed_tag() {
        let songs = shown(&[TrackDto { artist: Some("Beyonce\u{301}".into()), ..track(0, "Halo") }]);
        assert_eq!(SongSearch::new(&songs).filter("beyoncé"), vec![0]);
        assert_eq!(normalize_query("  Beyonce\u{301} "), "beyoncé");
    }

    #[test]
    fn missing_values_sort_last_both_ways() {
        let songs = shown(&[
            TrackDto { artist: Some("b".into()), duration_ms: Some(10), ..track(0, "x") },
            TrackDto { artist: None, duration_ms: None, ..track(1, "x") },
            TrackDto { artist: Some("a".into()), duration_ms: Some(2), ..track(2, "x") },
            TrackDto { artist: Some(String::new()), duration_ms: Some(5), ..track(3, "x") },
        ]);
        let order = |key, ascending| {
            let mut ids: Vec<&ShownTrack> = songs.iter().collect();
            ids.sort_by(|a, b| compare_songs(*a, *b, key, ascending));
            ids.iter().map(|t| t.track.id).collect::<Vec<_>>()
        };
        assert_eq!(order(SortKey::Artist, true), vec![2, 0, 1, 3]);
        assert_eq!(order(SortKey::Artist, false), vec![0, 2, 1, 3]);
        assert_eq!(order(SortKey::Duration, true), vec![2, 3, 0, 1]);
        assert_eq!(order(SortKey::Duration, false), vec![0, 3, 2, 1]);
    }

    #[test]
    fn titles_sort_by_name_with_numbers_as_numbers() {
        let songs = shown(&[track(0, "Track 10"), track(1, "track 2"), track(2, "Track 1")]);
        let mut sorted: Vec<&ShownTrack> = songs.iter().collect();
        sorted.sort_by(|a, b| compare_songs(*a, *b, SortKey::Title, true));
        assert_eq!(sorted.iter().map(|t| t.track.id).collect::<Vec<_>>(), vec![2, 1, 0]);
    }

    #[test]
    fn a_song_shows_its_tags_with_its_artists_listed() {
        let song = TrackDto { artist: Some("Tak feat. Ui".into()), album: Some("Elma".into()), album_artist: Some("Tak & Ui".into()), genre: Some("J-Pop".into()), ..track(1, "忘れてください") };
        let shown = ShownTrack::of(&song);
        assert_eq!(shown.title, "忘れてください");
        assert_eq!((shown.artist.as_deref(), shown.album_artist.as_deref()), (Some("Tak, Ui"), Some("Tak, Ui")));
        assert_eq!((shown.album.as_deref(), shown.genre.as_deref()), (Some("Elma"), Some("J-Pop")));
        assert_eq!(shown.track.artist.as_deref(), Some("Tak feat. Ui"), "the tag as in the file");
        assert_eq!(ShownTrack::of(&track(2, "Ame")).artist, None);
    }

    #[test]
    fn search_finds_a_song_by_its_names_as_tagged_only() {
        // No other-language names: 雨 finds the song titled 雨 only, rain the one titled Rain.
        let songs = shown(&[track(0, "Rain"), TrackDto { artist: Some("Tak feat. Ui".into()), ..track(1, "雨") }]);
        let search = SongSearch::new(&songs);
        assert_eq!(search.filter("雨"), vec![1]);
        assert_eq!(search.filter("rain"), vec![0]);
        assert_eq!(search.filter("tak feat"), vec![1], "the artist as tagged");
        assert_eq!(search.filter("tak, ui"), vec![1], "and as shown");
    }

    #[test]
    fn groups_match_by_their_names() {
        assert!(group_matches(&["Rain", "Yorushika"], "rain"));
        assert!(!group_matches(&["Rain"], "비"), "no other-language names");
        assert!(group_matches(&["Anything"], ""), "the empty query matches all");
        assert!(!group_matches(&["Lemon"], "rain"));
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "timed in release: cargo test --release")]
    fn filtering_ten_thousand_songs_is_quick() {
        let tracks: Vec<TrackDto> = (0..10_000)
            .map(|i| TrackDto { artist: Some(format!("Artist {}", i % 300)), album: Some(format!("Album {}", i % 900)), ..track(i, &format!("Song {i}")) })
            .collect();
        let search = SongSearch::new(&shown(&tracks));
        let start = std::time::Instant::now();
        for _ in 0..100 {
            assert!(!search.filter("song 9").is_empty());
        }
        let each = start.elapsed() / 100;
        assert!(each < std::time::Duration::from_millis(10), "{each:?} per search");
    }
}
