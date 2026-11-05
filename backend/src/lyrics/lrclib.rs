//! Lyrics from LRCLIB (lrclib.net), a free, community-run lyrics database.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use music_core::lyrics::{Lyrics, parse_lrc};
use serde::{Deserialize, Serialize};

pub use super::http::user_agent;
use super::http::Http;

use super::names::Query;


/// What a lookup needs to know about a song.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackInfo {
    pub path: PathBuf,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
}

/// Where a song's lyrics came from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Source {
    File,
    Lrclib(u64),
    /// Pasted or opened by the person (Find lyrics… → Your own lyrics…).
    Own,
    /// NetEase Cloud Music, by its song id.
    Netease(u64),
    /// Plain lyrics timed on this PC by earlier versions; still read so those lyrics stay.
    Timed,
}

/// One LRCLIB entry.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub id: u64,
    #[serde(rename = "trackName")]
    pub title: String,
    #[serde(rename = "artistName")]
    pub artist: String,
    #[serde(rename = "albumName")]
    pub album: Option<String>,
    #[serde(rename = "duration")]
    pub duration_s: Option<f64>,
    #[serde(rename = "syncedLyrics")]
    pub synced: Option<String>,
    #[serde(rename = "plainLyrics")]
    pub plain: Option<String>,
    #[serde(default)]
    pub instrumental: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LookupError {
    /// LRCLIB couldn't be reached.
    Network(String),
    /// LRCLIB answered with an error status.
    Server(u16),
}

impl fmt::Display for LookupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LookupError::Network(e) => write!(f, "couldn't reach the lyrics service: {e}"),
            LookupError::Server(status) => write!(f, "the lyrics service answered {status}"),
        }
    }
}

/// Time, injectable for tests.
pub trait Clock: Send + Sync {
    fn now_ms(&self) -> u64;
    fn sleep(&self, d: Duration);
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
    }

    fn sleep(&self, d: Duration) {
        thread::sleep(d);
    }
}

/// An LRCLIB client; every request waits until a second after the previous one.
pub struct Lrclib {
    http: Http,
}

impl Lrclib {
    pub fn new(base_url: &str, clock: Arc<dyn Clock>) -> Lrclib {
        Lrclib { http: Http::new(base_url, clock, Vec::new()) }
    }

    /// The entry matching the song exactly (LRCLIB allows ±2 s of length).
    pub fn get(&self, t: &TrackInfo) -> Result<Option<Found>, LookupError> {
        let mut query = vec![("track_name", t.title.clone())];
        if let Some(artist) = &t.artist {
            query.push(("artist_name", artist.clone()));
        }
        if let Some(album) = &t.album {
            query.push(("album_name", album.clone()));
        }
        if let Some(ms) = t.duration_ms {
            query.push(("duration", ((ms as f64) / 1000.0).round().to_string()));
        }
        match self.http.request("/api/get", &query)? {
            (404, _) => Ok(None),
            (200, body) => Ok(Some(parse(&body)?)),
            (status, _) => Err(LookupError::Server(status)),
        }
    }

    /// One entry by its LRCLIB id.
    pub fn get_by_id(&self, id: u64) -> Result<Option<Found>, LookupError> {
        match self.http.request(&format!("/api/get/{id}"), &[])? {
            (404, _) => Ok(None),
            (200, body) => Ok(Some(parse(&body)?)),
            (status, _) => Err(LookupError::Server(status)),
        }
    }

    /// Entries by title and artist, or by free text.
    pub fn search(&self, query: &Query) -> Result<Vec<Found>, LookupError> {
        let query = match query {
            Query::Fields { title, artist } => {
                let mut query = vec![("track_name", title.clone())];
                if let Some(artist) = artist {
                    query.push(("artist_name", artist.clone()));
                }
                query
            }
            Query::Text(text) => vec![("q", text.clone())],
        };
        match self.http.request("/api/search", &query)? {
            (200, body) => parse(&body),
            // A query LRCLIB refuses finds nothing; it isn't worth asking again.
            (status, _) if (400..500).contains(&status) && status != 429 => Ok(Vec::new()),
            (status, _) => Err(LookupError::Server(status)),
        }
    }
}

fn parse<T: serde::de::DeserializeOwned>(body: &str) -> Result<T, LookupError> {
    serde_json::from_str(body).map_err(|e| LookupError::Network(format!("unexpected answer: {e}")))
}

/// The lyrics in an LRCLIB entry.
pub fn to_lyrics(found: &Found) -> Lyrics {
    if found.instrumental {
        return Lyrics::Instrumental;
    }
    if let Some(synced) = found.synced.as_deref().filter(|s| !s.trim().is_empty()) {
        return parse_lrc(synced);
    }
    match found.plain.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(text) => Lyrics::Plain { text: text.into() },
        None => Lyrics::None,
    }
}

/// Find lyrics…'s search: by title and artist, else (with an artist) by
/// the free text "artist title".
pub fn search_or_text(client: &Lrclib, title: &str, artist: Option<&str>) -> Result<Vec<Found>, LookupError> {
    let artist = artist.map(str::trim).filter(|a| !a.is_empty());
    let found = client.search(&Query::Fields { title: title.to_string(), artist: artist.map(str::to_string) })?;
    match artist {
        Some(artist) if found.is_empty() => client.search(&Query::Text(format!("{artist} {title}"))),
        _ => Ok(found),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::testing::{FakeClock, fake_server, hit, list, named, track};

    #[test]
    fn get_finds_by_signature() {
        let (url, requests) = fake_server(vec![(200, hit(7, 200.0, true))]);
        let client = Lrclib::new(&url, FakeClock::new());
        let found = client.get(&track("Song", Some(200_400))).unwrap().unwrap();
        assert_eq!((found.id, found.title.as_str(), found.duration_s), (7, "Song", Some(200.0)));
        assert_eq!(found.synced.as_deref(), Some("[00:01.00]A"));
        let request = requests.lock().unwrap()[0].clone();
        assert!(request.starts_with("GET /api/get?"), "{request}");
        for part in ["track_name=Song", "artist_name=Artist", "album_name=Album", "duration=200"] {
            assert!(request.contains(part), "{part} in {request}");
        }
        let agent = format!("user-agent: {}", user_agent());
        assert!(request.to_lowercase().contains(&agent.to_lowercase()), "{request}");
    }

    #[test]
    fn get_404_is_none() {
        let (url, _) = fake_server(vec![(404, "{}".into()), (500, "{}".into())]);
        let client = Lrclib::new(&url, FakeClock::new());
        assert_eq!(client.get(&track("Song", Some(1000))), Ok(None));
        assert_eq!(client.get(&track("Song", Some(1000))), Err(LookupError::Server(500)));
        let nowhere = Lrclib::new("http://127.0.0.1:9", FakeClock::new());
        assert!(matches!(nowhere.get(&track("Song", Some(1000))), Err(LookupError::Network(_))));
    }

    #[test]
    fn a_busy_answer_is_retried_once_after_two_seconds() {
        let busy = r#"{"message":"The server is busy, please retry in a moment","statusCode":503}"#;
        let (url, requests) = fake_server(vec![(503, busy.into()), (200, hit(7, 200.0, true))]);
        let clock = FakeClock::new();
        let client = Lrclib::new(&url, clock.clone());
        assert_eq!(client.get(&track("Song", Some(200_000))).unwrap().map(|f| f.id), Some(7));
        assert_eq!(requests.lock().unwrap().len(), 2);
        assert!(clock.sleeps().contains(&Duration::from_secs(2)), "{:?}", clock.sleeps());

        let (url, requests) = fake_server(vec![(429, "{}".into()), (429, "{}".into())]);
        let client = Lrclib::new(&url, FakeClock::new());
        assert_eq!(client.get(&track("Song", Some(200_000))), Err(LookupError::Server(429)));
        assert_eq!(requests.lock().unwrap().len(), 2, "only one retry");
    }

    #[test]
    fn requests_are_a_second_apart() {
        let (url, _) = fake_server(vec![(404, "{}".into()), (404, "{}".into())]);
        let clock = FakeClock::new();
        let client = Lrclib::new(&url, clock.clone());
        client.get(&track("Song", Some(1000))).unwrap();
        client.get(&track("Song", Some(1000))).unwrap();
        assert_eq!(clock.sleeps(), vec![Duration::from_millis(1000)]);
    }

    #[test]
    fn utf8_titles_round_trip() {
        let (url, requests) = fake_server(vec![(404, "{}".into())]);
        let client = Lrclib::new(&url, FakeClock::new());
        client.get(&track("夜に駆ける 사랑", Some(1000))).unwrap();
        let request = requests.lock().unwrap()[0].clone();
        assert!(request.contains("%E5%A4%9C%E3%81%AB"), "{request}"); // 夜に
        assert!(request.contains("%EC%82%AC%EB%9E%91"), "{request}"); // 사랑
    }

    #[test]
    fn get_by_id_fetches_one_entry() {
        let (url, requests) = fake_server(vec![(200, hit(42, 180.0, true)), (404, "{}".into())]);
        let client = Lrclib::new(&url, FakeClock::new());
        assert_eq!(client.get_by_id(42).unwrap().map(|f| f.id), Some(42));
        assert!(requests.lock().unwrap()[0].starts_with("GET /api/get/42 "));
        assert_eq!(client.get_by_id(43), Ok(None));
    }

    #[test]
    fn search_falls_back_to_free_text() {
        let hit = named(4, "Song", "Artist", 200.0, true);
        let (url, requests) = fake_server(vec![list(&[]), list(&[hit])]);
        let found = search_or_text(&Lrclib::new(&url, FakeClock::new()), "Song", Some("Artist")).unwrap();
        assert_eq!(found.iter().map(|f| f.id).collect::<Vec<_>>(), [4]);
        let second = requests.lock().unwrap()[1].clone();
        assert!(second.starts_with("GET /api/search?q=Artist"), "{second}");

        let (url, requests) = fake_server(vec![list(&[])]);
        assert!(search_or_text(&Lrclib::new(&url, FakeClock::new()), "Song", None).unwrap().is_empty());
        assert_eq!(requests.lock().unwrap().len(), 1, "no free text without an artist");
    }
}
