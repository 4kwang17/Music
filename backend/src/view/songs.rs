//! The song lists: search, sorting by a column, and the numbers some looks
//! show on a row (tracklist.js; the group filter from main.js's renderBrowse).

use std::cmp::Ordering;

use crate::view::naming::{AliasIndex, ShownTrack, alias_words};
use crate::view::text::{compare_names, name_key};

/// What the search box holds, as songs are matched against it: trimmed, NFC, lowercase.
pub fn normalize_query(text: &str) -> String {
    name_key(text.trim())
}

/// A row of a song list: a song, or a playlist entry whose song wasn't found.
pub trait SongRow {
    /// Everything search finds it by: shown names, the file name, the tags as in the file and alias words.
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
            Some(self.alias_terms.as_str()),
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

/// Every song's search text, built once per library or alias change.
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

/// Whether a group (its `shown` names) matches `query` (as typed), by them or their alias words.
pub fn group_matches(index: &AliasIndex, shown: &[&str], query: &str) -> bool {
    let query = normalize_query(query);
    if query.is_empty() {
        return true;
    }
    let words = alias_words(index, shown);
    let text: Vec<&str> = shown.iter().copied().chain(words.iter().map(String::as_str)).filter(|t| !t.is_empty()).collect();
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
    use crate::aliases::Alias;
    use crate::backend::TrackDto;
    use crate::view::naming::{Lang, shown_track};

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

    fn rain_index() -> AliasIndex {
        AliasIndex::new(&[Alias { en: Some("Rain".into()), kr: Some("비".into()), jp: Some("雨".into()) }])
    }

    fn shown(tracks: &[TrackDto]) -> Vec<ShownTrack> {
        let index = rain_index();
        tracks.iter().map(|t| shown_track(&index, Lang::En, t)).collect()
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
        assert_eq!(search.filter("雨"), vec![0], "an alias's other name");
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
    fn groups_match_by_their_names_or_their_alias_words() {
        let index = rain_index();
        assert!(group_matches(&index, &["Rain", "Yorushika"], "rain"));
        assert!(group_matches(&index, &["Rain"], "비"), "the alias's Korean name");
        assert!(group_matches(&index, &["Anything"], ""), "the empty query matches all");
        assert!(!group_matches(&index, &["Lemon"], "rain"));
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
