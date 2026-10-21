//! Find genres: looks up the genre of an album (or a song without one) on
//! iTunes Search, then Deezer, for the Find genres dialog.

use std::cmp::Reverse;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What to look up: an album, or a song without one.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenreQuery {
    /// The credit as tagged, for search terms.
    pub artist: Option<String>,
    /// The same credit split into artists, for matching.
    pub artists: Vec<String>,
    /// Exactly one of `album` and `title` is set.
    pub album: Option<String>,
    pub title: Option<String>,
}

/// A genre found, where it came from ("iTunes" or "Deezer") and the name it matched.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenreFound {
    pub genre: String,
    pub source: String,
    pub matched: String,
}

/// One album or song a store answered with.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub name: String,
    pub artist: String,
    /// iTunes gives it with the result; Deezer needs another request.
    pub genre: Option<String>,
    /// Deezer's album, for that request.
    pub album_id: Option<u64>,
}

/// A name for comparing: lowercase, without " - Single" / " - EP" or
/// featured artists, letters and digits only (any script).
pub fn normalize(name: &str) -> String {
    let mut name = name.to_lowercase();
    for suffix in [" - single", " - ep"] {
        if let Some(rest) = name.strip_suffix(suffix) {
            name = rest.to_string();
        }
    }
    for (open, close) in [("(feat.", ')'), ("[feat.", ']'), ("(ft.", ')'), ("[ft.", ']')] {
        while let Some(start) = name.find(open) {
            let end = name[start..].find(close).map_or(name.len(), |i| start + i + 1);
            name.replace_range(start..end, "");
        }
    }
    for marker in [" feat. ", " ft. "] {
        if let Some(start) = name.find(marker) {
            name.truncate(start);
        }
    }
    name.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The candidate that best matches `query`: 2 points for the same album (or
/// song) name, 1 for one of its artists. Ties, and no match at all, go to the
/// store's order.
pub fn best<'a>(query: &GenreQuery, candidates: &'a [Candidate]) -> Option<&'a Candidate> {
    let wanted = normalize(query.album.as_deref().or(query.title.as_deref()).unwrap_or_default());
    let artists: Vec<String> =
        query.artists.iter().map(|a| normalize(a)).filter(|a| !a.is_empty()).collect();
    let score = |c: &Candidate| {
        let artist = normalize(&c.artist);
        let same_name = !wanted.is_empty() && normalize(&c.name) == wanted;
        2 * u8::from(same_name) + u8::from(artists.iter().any(|a| artist.contains(a.as_str())))
    };
    candidates.iter().enumerate().max_by_key(|(i, c)| (score(c), Reverse(*i))).map(|(_, c)| c)
}

fn json(body: &str) -> Result<Value, String> {
    serde_json::from_str(body).map_err(|e| format!("unexpected answer: {e}"))
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

/// A genre as given, or `None` when blank.
fn genre(value: &Value) -> Option<String> {
    value.as_str().map(str::trim).filter(|g| !g.is_empty()).map(String::from)
}

/// The albums (or, for `song`, songs) in an iTunes Search answer.
pub fn itunes_candidates(body: &str, song: bool) -> Result<Vec<Candidate>, String> {
    let answer = json(body)?;
    let results = answer["results"].as_array().ok_or("unexpected answer: no results")?;
    let name = if song { "trackName" } else { "collectionName" };
    Ok(results
        .iter()
        .map(|r| Candidate {
            name: text(&r[name]),
            artist: text(&r["artistName"]),
            genre: genre(&r["primaryGenreName"]),
            album_id: None,
        })
        .collect())
}

/// Deezer answers some errors (a used-up quota, say) with status 200.
fn deezer_answer(body: &str) -> Result<Value, String> {
    let answer = json(body)?;
    match answer.get("error") {
        Some(error) => Err(format!("Deezer answered an error: {error}")),
        None => Ok(answer),
    }
}

/// The albums (or, for `song`, songs with their album) in a Deezer search answer.
pub fn deezer_candidates(body: &str, song: bool) -> Result<Vec<Candidate>, String> {
    let answer = deezer_answer(body)?;
    let data = answer["data"].as_array().ok_or("unexpected answer: no data")?;
    Ok(data
        .iter()
        .map(|d| Candidate {
            name: text(&d["title"]),
            artist: text(&d["artist"]["name"]),
            genre: None,
            album_id: if song { d["album"]["id"].as_u64() } else { d["id"].as_u64() },
        })
        .collect())
}

/// The first genre of a Deezer album.
pub fn deezer_genre(body: &str) -> Result<Option<String>, String> {
    Ok(genre(&deezer_answer(body)?["genres"]["data"][0]["name"]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_drops_case_punctuation_and_release_suffixes() {
        assert_eq!(normalize("Lucky Bon Bon - Single"), "luckybonbon");
        assert_eq!(normalize("Re:Kessoku Band - EP"), "rekessokuband");
        assert_eq!(normalize("MTMTM (feat. Hatsune Miku)"), "mtmtm");
        assert_eq!(normalize("Reverse Moon feat. asmi"), "reversemoon");
        assert_eq!(normalize("結束バンド TOUR “We will B”"), "結束バンドtourwewillb");
    }

    fn candidate(name: &str, artist: &str) -> Candidate {
        Candidate { name: name.into(), artist: artist.into(), genre: Some("G".into()), album_id: None }
    }

    #[test]
    fn best_prefers_name_then_artist_and_falls_back_to_the_first() {
        let q = GenreQuery {
            artist: Some("Tak, Hatsune Miku".into()),
            artists: vec!["Tak".into(), "Hatsune Miku".into()],
            album: Some("MTMTM".into()),
            title: None,
        };
        let list = [
            candidate("Other", "Tak"),
            candidate("MTMTM - Single", "Someone"),
            candidate("MTMTM (feat. Hatsune Miku) - Single", "Tak"),
        ];
        // Name and artist (3) beat name alone (2), which beats artist alone (1).
        assert_eq!(best(&q, &list).unwrap().name, "MTMTM (feat. Hatsune Miku) - Single");
        let none_match = [candidate("結束バンド", "結束バンド"), candidate("x", "y")];
        assert_eq!(best(&q, &none_match).unwrap().name, "結束バンド");
        assert_eq!(best(&q, &[]), None);
    }

    #[test]
    fn parses_itunes_albums_and_songs() {
        let body = r#"{"resultCount":1,"results":[{"collectionName":"Plagiarism","trackName":"Hitchcock","artistName":"ヨルシカ","primaryGenreName":"Rock"}]}"#;
        assert_eq!(
            itunes_candidates(body, false).unwrap()[0],
            Candidate { name: "Plagiarism".into(), artist: "ヨルシカ".into(), genre: Some("Rock".into()), album_id: None }
        );
        assert_eq!(itunes_candidates(body, true).unwrap()[0].name, "Hitchcock");
        assert!(itunes_candidates("not json", false).is_err());
    }

    #[test]
    fn parses_deezer_search_album_and_errors() {
        let albums = r#"{"data":[{"id":42,"title":"Magic Lantern","artist":{"name":"Yorushika"}}]}"#;
        assert_eq!(deezer_candidates(albums, false).unwrap()[0].album_id, Some(42));
        let tracks = r#"{"data":[{"id":7,"title":"Lucky Bon Bon","artist":{"name":"Chopil"},"album":{"id":99,"title":"Lucky Bon Bon"}}]}"#;
        assert_eq!(deezer_candidates(tracks, true).unwrap()[0].album_id, Some(99));
        assert_eq!(
            deezer_genre(r#"{"genres":{"data":[{"name":"Alternative"},{"name":"Rock"}]}}"#),
            Ok(Some("Alternative".into()))
        );
        assert_eq!(deezer_genre(r#"{"genres":{"data":[]}}"#), Ok(None));
        let quota = r#"{"error":{"type":"Exception","message":"Quota limit exceeded","code":4}}"#;
        assert!(deezer_candidates(quota, false).is_err());
        assert!(deezer_genre(quota).is_err());
    }
}
