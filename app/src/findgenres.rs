//! Find genres…' state (findgenres.js): look genres up for the songs without
//! one, an album at a time, and save the ones the person keeps.

use std::sync::atomic::{AtomicU64, Ordering};

use music_backend::genres::GenreFound;
use music_backend::view::genres::{GenreEdit, GenreLookup, GenreRow, genre_edits};
use music_backend::view::text::format_count;

pub const UNREACHABLE: &str = "Couldn't reach Apple or Deezer";

/// Each opening is a run; answers from an earlier run are dropped.
static RUNS: AtomicU64 = AtomicU64::new(0);

pub struct Row {
    pub lookup: GenreLookup,
    pub ticked: bool,
    pub genre: String,
    /// Where the suggestion came from, or how the lookup went ("Looking up…" at first).
    pub source: String,
}

pub struct FindGenres {
    pub run: u64,
    pub rows: Vec<Row>,
    pub status: String,
    /// The scan the songs were taken from; the saves name it.
    pub generation: u64,
    found: usize,
    failed: usize,
    answered: usize,
}

impl FindGenres {
    pub fn open(lookups: Vec<GenreLookup>, generation: u64) -> FindGenres {
        let rows = lookups.into_iter().map(|lookup| Row { lookup, ticked: false, genre: String::new(), source: "Looking up…".into() }).collect();
        let mut find = FindGenres { run: RUNS.fetch_add(1, Ordering::Relaxed) + 1, rows, status: String::new(), generation, found: 0, failed: 0, answered: 0 };
        find.say_next();
        find
    }

    /// The status while row `answered` is looked up: its place, or that nothing could be reached.
    fn say_next(&mut self) {
        let i = self.answered;
        if i >= self.rows.len() {
            return;
        }
        self.status = if i > 0 && self.failed == i { UNREACHABLE.into() } else { format!("Looking up {} of {}…", i + 1, self.rows.len()) };
    }

    /// Row `index`'s answer in run `run`: the genre found, none (`Ok(None)`), or the stores
    /// couldn't be reached. An answer from another run is dropped.
    pub fn answer(&mut self, run: u64, index: usize, answer: Result<Option<GenreFound>, String>) {
        if run != self.run || index >= self.rows.len() {
            return;
        }
        let row = &mut self.rows[index];
        match answer {
            Err(_) => {
                self.failed += 1;
                row.source = "Couldn't look this up".into();
            }
            Ok(None) => row.source = "Not found".into(),
            Ok(Some(found)) => {
                self.found += 1;
                // Something typed while the lookup ran stays.
                if row.genre.trim().is_empty() {
                    row.genre = found.genre;
                    row.ticked = true;
                }
                row.source = format!("{}: {}", found.source, found.matched);
            }
        }
        self.answered += 1;
        if self.answered < self.rows.len() {
            self.say_next();
        } else {
            let total = self.rows.len();
            self.status = if self.failed == total { UNREACHABLE.into() } else { format!("Found genres for {} of {total}", self.found) };
        }
    }

    /// A genre was typed: typing keeps the row, clearing it leaves the row out.
    pub fn typed(&mut self, index: usize) {
        if let Some(row) = self.rows.get_mut(index) {
            row.ticked = !row.genre.trim().is_empty();
        }
    }

    fn kept_songs(&self) -> usize {
        self.rows.iter().filter(|r| r.ticked && !r.genre.trim().is_empty()).map(|r| r.lookup.track_ids.len()).sum()
    }

    /// "Save genres to 4 songs"; off with none.
    pub fn save_label(&self) -> String {
        format!("Save genres to {}", format_count(self.kept_songs(), "song", "songs"))
    }

    pub fn can_save(&self) -> bool {
        self.kept_songs() > 0
    }

    /// The ticked rows' genres, one edit per genre.
    pub fn edits(&self) -> Vec<GenreEdit> {
        let rows: Vec<GenreRow> = self.rows.iter().map(|r| GenreRow { ticked: r.ticked, genre: Some(r.genre.clone()), track_ids: r.lookup.track_ids.clone() }).collect();
        genre_edits(&rows)
    }

    /// A row's line under its name: the artist · how many songs.
    pub fn meta(row: &Row) -> String {
        let songs = format_count(row.lookup.track_ids.len(), "song", "songs");
        match &row.lookup.artist {
            Some(artist) => format!("{artist} · {songs}"),
            None => songs,
        }
    }
}

/// Why Find genres can't open now (main.js openFindGenres), if it can't.
pub fn busy(scanning: bool, writing: bool) -> Option<&'static str> {
    if scanning {
        Some("Wait for the scan to finish, then find genres")
    } else if writing {
        Some("Wait for the songs to be saved, then find genres")
    } else {
        None
    }
}

/// What a save says: the report's title and lines when songs failed, else a toast.
pub fn saved(updated: usize, failed: Vec<music_backend::backend::EditFailure>) -> Result<String, (String, Vec<String>)> {
    if failed.is_empty() {
        return Ok(format!("Saved genres to {}", format_count(updated, "song", "songs")));
    }
    let report = music_backend::backend::EditReport { updated, failed };
    Err(("Couldn't save every genre".into(), music_backend::view::messages::problem_lines(&report)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_backend::genres::GenreQuery;

    fn lookup(label: &str, artist: Option<&str>, ids: &[u32]) -> GenreLookup {
        GenreLookup { key: label.into(), label: label.into(), artist: artist.map(Into::into), query: GenreQuery { artist: None, artists: Vec::new(), album: Some(label.into()), title: None }, track_ids: ids.to_vec() }
    }

    fn found(genre: &str) -> Result<Option<GenreFound>, String> {
        Ok(Some(GenreFound { genre: genre.into(), source: "Apple Music".into(), matched: "Weather".into() }))
    }

    #[test]
    fn find_genres_matches_findgenres_js() {
        let mut find = FindGenres::open(vec![lookup("Weather", Some("Ada Lin"), &[1, 2]), lookup("Rain", None, &[3]), lookup("Sun", Some("Bo"), &[4])], 5);
        assert_eq!(find.status, "Looking up 1 of 3…");
        assert_eq!(find.rows[0].source, "Looking up…");
        assert_eq!(FindGenres::meta(&find.rows[0]), "Ada Lin · 2 songs");
        assert_eq!(FindGenres::meta(&find.rows[1]), "1 song");
        assert_eq!(find.save_label(), "Save genres to 0 songs");
        assert!(!find.can_save());

        // An earlier run's answer is dropped.
        let run = find.run;
        find.answer(run - 1, 0, found("Pop"));
        assert_eq!(find.rows[0].genre, "");

        find.answer(run, 0, found("Pop"));
        assert_eq!((find.rows[0].genre.as_str(), find.rows[0].ticked), ("Pop", true));
        assert_eq!(find.rows[0].source, "Apple Music: Weather");
        assert_eq!(find.status, "Looking up 2 of 3…");
        assert_eq!(find.save_label(), "Save genres to 2 songs");

        // Typed while looking up: it stays.
        find.rows[1].genre = "Jazz".into();
        find.typed(1);
        assert!(find.rows[1].ticked);
        find.answer(run, 1, found("Rock"));
        assert_eq!(find.rows[1].genre, "Jazz");

        find.answer(run, 2, Ok(None));
        assert_eq!(find.rows[2].source, "Not found");
        assert_eq!(find.status, "Found genres for 2 of 3");

        // Clearing a genre leaves the row out; unticking does too.
        find.rows[0].genre.clear();
        find.typed(0);
        assert!(!find.rows[0].ticked);
        assert_eq!(find.save_label(), "Save genres to 1 song");
        find.rows[0].genre = "Pop".into();
        find.typed(0);
        find.rows[1].genre = "Pop".into();
        assert_eq!(find.edits(), [GenreEdit { genre: "Pop".into(), track_ids: vec![1, 2, 3] }]);
    }

    #[test]
    fn unreachable_stores_are_said() {
        let mut find = FindGenres::open(vec![lookup("A", None, &[1]), lookup("B", None, &[2])], 1);
        let run = find.run;
        find.answer(run, 0, Err("offline".into()));
        assert_eq!(find.rows[0].source, "Couldn't look this up");
        assert_eq!(find.status, UNREACHABLE, "every lookup so far failed");
        find.answer(run, 1, Err("offline".into()));
        assert_eq!(find.status, UNREACHABLE);

        assert_eq!(busy(true, false), Some("Wait for the scan to finish, then find genres"));
        assert_eq!(busy(false, true), Some("Wait for the songs to be saved, then find genres"));
        assert_eq!(busy(false, false), None);
        assert_eq!(saved(3, vec![]), Ok("Saved genres to 3 songs".to_string()));
        let failure = music_backend::backend::EditFailure { file: "a.mp3".into(), error: "read-only".into() };
        assert_eq!(saved(1, vec![failure]), Err(("Couldn't save every genre".to_string(), vec!["Saved 1 song. Couldn't save 1:".to_string(), "a.mp3: read-only".to_string()])));
    }
}
