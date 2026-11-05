//! Find genres (genres.js): which albums and songs to look up, and which genre
//! edits to save.

use music_core::TrackId;

use crate::backend::TrackDto;
use crate::genres::GenreQuery;
use crate::view::groups::{Plain, album_key_of, non_blank, split_artists};
use crate::view::text::{compare_names, format_count};

/// One album (or one song without an album) to look a genre up for.
#[derive(Clone, Debug, PartialEq)]
pub struct GenreLookup {
    pub key: String,
    /// The album, or the song's title.
    pub label: String,
    pub artist: Option<String>,
    pub query: GenreQuery,
    pub track_ids: Vec<TrackId>,
}

/// One lookup per album (album + album artist) among the songs without a
/// genre, and one per such song without an album, sorted by artist (songs
/// without one last, like Unknown artist) then label.
pub fn genre_lookups(tracks: &[TrackDto]) -> Vec<GenreLookup> {
    let mut lookups: Vec<GenreLookup> = Vec::new();
    for t in tracks {
        if non_blank(t.genre.as_deref()).is_some() {
            continue;
        }
        let album = non_blank(t.album.as_deref());
        let key = match album {
            Some(_) => album_key_of(t, &Plain),
            None => format!("song:{}", t.id),
        };
        if let Some(lookup) = lookups.iter_mut().find(|l| l.key == key) {
            lookup.track_ids.push(t.id);
            continue;
        }
        let artist = album.and(non_blank(t.album_artist.as_deref())).or(non_blank(t.artist.as_deref())).map(str::to_string);
        let query = GenreQuery {
            artist: artist.clone(),
            artists: artist.as_deref().map(split_artists).unwrap_or_default(),
            album: album.map(str::to_string),
            title: album.is_none().then(|| t.title.clone()),
        };
        lookups.push(GenreLookup { key, label: album.map_or(t.title.clone(), str::to_string), artist, query, track_ids: vec![t.id] });
    }
    lookups.sort_by(|a, b| {
        let by_artist = match (&a.artist, &b.artist) {
            (Some(x), Some(y)) => compare_names(x, y),
            (x, y) => x.is_none().cmp(&y.is_none()),
        };
        by_artist.then_with(|| compare_names(&a.label, &b.label))
    });
    lookups
}

/// A row of Find genres' results: whether it's ticked, its genre and its songs.
#[derive(Clone, Debug)]
pub struct GenreRow {
    pub ticked: bool,
    pub genre: Option<String>,
    pub track_ids: Vec<TrackId>,
}

/// A genre to save to these songs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenreEdit {
    pub genre: String,
    pub track_ids: Vec<TrackId>,
}

/// The ticked rows' genres, one edit per genre, in the order first met.
pub fn genre_edits(rows: &[GenreRow]) -> Vec<GenreEdit> {
    let mut edits: Vec<GenreEdit> = Vec::new();
    for row in rows.iter().filter(|r| r.ticked) {
        let Some(genre) = non_blank(row.genre.as_deref()) else { continue };
        match edits.iter_mut().find(|e| e.genre == genre) {
            Some(edit) => edit.track_ids.extend(&row.track_ids),
            None => edits.push(GenreEdit { genre: genre.to_string(), track_ids: row.track_ids.clone() }),
        }
    }
    edits
}

/// What to say when saving stopped with `error` after `updated` songs were saved.
pub fn save_failure(updated: usize, error: &str) -> String {
    let reason = if error.starts_with("The library was rescanned") { "The library changed. Open Find genres again." } else { error };
    if updated == 0 { reason.to_string() } else { format!("Saved genres to {}. {reason}", format_count(updated, "song", "songs")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: TrackId) -> TrackDto {
        TrackDto {
            id,
            title: format!("T{id}"),
            artist: None,
            album: None,
            album_artist: None,
            track_no: None,
            disc_no: None,
            duration_ms: Some(1000),
            genre: None,
            file: format!("{id}.mp3"),
            folder: String::new(),
        }
    }

    fn s(text: &str) -> Option<String> {
        Some(text.into())
    }

    #[test]
    fn genre_lookups_group_songs_without_a_genre_by_album_and_album_artist() {
        let lookups = genre_lookups(&[
            TrackDto { album: s("Elma"), artist: s("Yorushika"), ..track(1) },
            TrackDto { album: s("Elma"), artist: s("Yorushika"), genre: s("  "), ..track(2) },
            TrackDto { album: s("Elma"), artist: s("Yorushika"), genre: s("Rock"), ..track(3) },
            TrackDto { album: s("Magic Lantern"), artist: s("n-buna"), album_artist: s("Yorushika"), ..track(4) },
        ]);
        let got: Vec<_> = lookups.iter().map(|l| (l.label.as_str(), l.artist.as_deref(), l.track_ids.clone())).collect();
        assert_eq!(got, vec![("Elma", Some("Yorushika"), vec![1, 2]), ("Magic Lantern", Some("Yorushika"), vec![4])]);
        assert_eq!(lookups[0].query, GenreQuery { artist: s("Yorushika"), artists: vec!["Yorushika".into()], album: s("Elma"), title: None });
    }

    #[test]
    fn genre_lookups_look_songs_without_an_album_up_by_title_with_or_without_an_artist() {
        let lookups = genre_lookups(&[TrackDto { title: "Natsuzora".into(), ..track(5) }, TrackDto { title: "DIVA".into(), artist: s("Aiobahn, Tak"), ..track(6) }]);
        assert_eq!(lookups[0].query.artists, vec!["Aiobahn".to_string(), "Tak".to_string()]);
        // Like Unknown artist in the Albums tab, songs without an artist come last.
        assert_eq!(lookups[1].key, "song:5");
        assert_eq!(lookups[1].query, GenreQuery { artist: None, artists: vec![], album: None, title: s("Natsuzora") });
    }

    #[test]
    fn save_failure_says_what_was_saved_before_the_error() {
        let rescanned = "The library was rescanned. Select the songs again";
        assert_eq!(save_failure(0, rescanned), "The library changed. Open Find genres again.");
        assert_eq!(save_failure(14, rescanned), "Saved genres to 14 songs. The library changed. Open Find genres again.");
        assert_eq!(save_failure(1, "Wait for the scan to finish before editing"), "Saved genres to 1 song. Wait for the scan to finish before editing");
    }

    #[test]
    fn genre_edits_group_ticked_rows_by_genre_and_skip_the_rest() {
        let row = |ticked, genre: &str, track_ids: Vec<TrackId>| GenreRow { ticked, genre: s(genre), track_ids };
        let edits = genre_edits(&[row(true, "J-Pop ", vec![1, 2]), row(false, "Rock", vec![3]), row(true, "  ", vec![4]), row(true, "J-Pop", vec![5]), row(true, "Anime", vec![6])]);
        assert_eq!(edits, vec![GenreEdit { genre: "J-Pop".into(), track_ids: vec![1, 2, 5] }, GenreEdit { genre: "Anime".into(), track_ids: vec![6] }]);
    }
}
