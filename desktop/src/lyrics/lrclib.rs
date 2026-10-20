//! Lyrics from LRCLIB (lrclib.net), a free, community-run lyrics database.

use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use music_core::lyrics::{Lyrics, parse_lrc, read_embedded};
use serde::{Deserialize, Serialize};

/// LRCLIB asks for at most a request a second or so; the whole app shares this.
const MIN_INTERVAL: Duration = Duration::from_millis(1000);
/// How far a match's length may be from the song's.
const LENGTH_TOLERANCE_S: f64 = 3.0;
const TIMEOUT: Duration = Duration::from_secs(15);
/// LRCLIB answers "busy, retry in a moment" now and then.
const BUSY_RETRY: Duration = Duration::from_secs(2);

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

/// How the app introduces itself to LRCLIB.
pub fn user_agent() -> String {
    format!("Music Player/{} (personal music player)", env!("CARGO_PKG_VERSION"))
}

/// An LRCLIB client; every request waits until a second after the previous one.
pub struct Lrclib {
    base: String,
    agent: ureq::Agent,
    clock: Arc<dyn Clock>,
    last_request_ms: Mutex<Option<u64>>,
}

impl Lrclib {
    pub fn new(base_url: &str, clock: Arc<dyn Clock>) -> Lrclib {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .user_agent(user_agent())
            .build()
            .into();
        Lrclib {
            base: base_url.trim_end_matches('/').to_string(),
            agent,
            clock,
            last_request_ms: Mutex::new(None),
        }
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
        match self.request("/api/get", &query)? {
            (404, _) => Ok(None),
            (200, body) => Ok(Some(parse(&body)?)),
            (status, _) => Err(LookupError::Server(status)),
        }
    }

    /// One entry by its LRCLIB id.
    pub fn get_by_id(&self, id: u64) -> Result<Option<Found>, LookupError> {
        match self.request(&format!("/api/get/{id}"), &[])? {
            (404, _) => Ok(None),
            (200, body) => Ok(Some(parse(&body)?)),
            (status, _) => Err(LookupError::Server(status)),
        }
    }

    pub fn search(&self, title: &str, artist: Option<&str>) -> Result<Vec<Found>, LookupError> {
        let mut query = vec![("track_name", title.to_string())];
        if let Some(artist) = artist {
            query.push(("artist_name", artist.to_string()));
        }
        match self.request("/api/search", &query)? {
            (200, body) => parse(&body),
            (status, _) => Err(LookupError::Server(status)),
        }
    }

    /// A request; a "busy" answer (503, 429) is tried once more after a short wait.
    fn request(&self, path: &str, query: &[(&str, String)]) -> Result<(u16, String), LookupError> {
        let answer = self.send(path, query)?;
        if matches!(answer.0, 429 | 503) {
            self.clock.sleep(BUSY_RETRY);
            return self.send(path, query);
        }
        Ok(answer)
    }

    fn send(&self, path: &str, query: &[(&str, String)]) -> Result<(u16, String), LookupError> {
        {
            let mut last = self.last_request_ms.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(previous) = *last {
                let ready = previous + MIN_INTERVAL.as_millis() as u64;
                let now = self.clock.now_ms();
                if now < ready {
                    self.clock.sleep(Duration::from_millis(ready - now));
                }
            }
            *last = Some(self.clock.now_ms());
        }
        let mut request = self.agent.get(format!("{}{path}", self.base));
        for (key, value) in query {
            request = request.query(*key, value);
        }
        let mut response = request.call().map_err(|e| LookupError::Network(e.to_string()))?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|e| LookupError::Network(e.to_string()))?;
        Ok((status, body))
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

/// `title` without one trailing "(…)", "[…]" or " - …" part, if it has one.
pub fn clean_title(title: &str) -> Option<String> {
    let title = title.trim();
    let cut = if let Some(stripped) = title.strip_suffix(')') {
        stripped.rfind('(')
    } else if let Some(stripped) = title.strip_suffix(']') {
        stripped.rfind('[')
    } else {
        title.rfind(" - ")
    }?;
    let cleaned = title[..cut].trim();
    (!cleaned.is_empty()).then(|| cleaned.to_string())
}

/// The best search result for `t`: within 3 s of its length (any length when
/// it has none), with lyrics, synced first, then the closest length.
fn best(results: Vec<Found>, t: &TrackInfo) -> Option<Found> {
    let length_s = t.duration_ms.map(|ms| ms as f64 / 1000.0);
    let off = |f: &Found| match (length_s, f.duration_s) {
        (Some(want), Some(have)) => (want - have).abs(),
        (Some(_), None) => f64::INFINITY,
        (None, _) => 0.0,
    };
    results
        .into_iter()
        .filter(|f| off(f) <= LENGTH_TOLERANCE_S && to_lyrics(f) != Lyrics::None)
        .min_by(|a, b| {
            let synced = |f: &Found| matches!(to_lyrics(f), Lyrics::Synced { .. });
            synced(b).cmp(&synced(a)).then(off(a).total_cmp(&off(b)))
        })
}

/// A song's lyrics: from its file, else LRCLIB by exact match, then by
/// search, then by search with a cleaned title. `(None, None)` when none.
pub fn find(client: &Lrclib, t: &TrackInfo) -> Result<(Lyrics, Option<Source>), LookupError> {
    if let Some(lyrics) = read_embedded(&t.path) {
        return Ok((lyrics, Some(Source::File)));
    }
    let found = |f: Found| Ok((to_lyrics(&f), Some(Source::Lrclib(f.id))));
    if t.duration_ms.is_some()
        && let Some(f) = client.get(t)?
        && to_lyrics(&f) != Lyrics::None
    {
        return found(f);
    }
    if let Some(f) = best(client.search(&t.title, t.artist.as_deref())?, t) {
        return found(f);
    }
    if let Some(cleaned) = clean_title(&t.title)
        && let Some(f) = best(client.search(&cleaned, t.artist.as_deref())?, t)
    {
        return found(f);
    }
    Ok((Lyrics::None, None))
}

#[cfg(test)]
mod tests {
    use music_core::testutil::{TestTags, tag, write_wav};

    use super::*;
    use crate::lyrics::testing::{FakeClock, fake_server};

    fn track(title: &str, duration_ms: Option<u64>) -> TrackInfo {
        TrackInfo {
            path: PathBuf::from("Z:/does/not/exist.flac"),
            title: title.into(),
            artist: Some("Artist".into()),
            album: Some("Album".into()),
            duration_ms,
        }
    }

    fn hit(id: u64, duration: f64, synced: bool) -> String {
        let lyrics = if synced {
            r#""plainLyrics":"A","syncedLyrics":"[00:01.00]A""#
        } else {
            r#""plainLyrics":"A","syncedLyrics":null"#
        };
        let names = r#""trackName":"Song","artistName":"Artist","albumName":"Album""#;
        let head = format!(r#""id":{id},{names}"#);
        format!(r#"{{{head},"duration":{duration},"instrumental":false,{lyrics}}}"#)
    }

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
    fn find_prefers_file_lyrics() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        write_wav(&path, 0.2, 440.0);
        tag(&path, &TestTags { lyrics: Some("from file"), ..Default::default() });
        let (url, requests) = fake_server(vec![]);
        let client = Lrclib::new(&url, FakeClock::new());
        let t = TrackInfo { path, ..track("Song", Some(200_000)) };
        let found = find(&client, &t).unwrap();
        assert_eq!(found, (Lyrics::Plain { text: "from file".into() }, Some(Source::File)));
        assert!(requests.lock().unwrap().is_empty());
    }

    #[test]
    fn find_falls_back_to_search_within_3_s_preferring_synced() {
        let (a, b, c) = (hit(1, 200.0, false), hit(2, 201.0, true), hit(3, 260.0, true));
        let results = format!("[{a},{b},{c}]");
        let (url, requests) = fake_server(vec![(404, "{}".into()), (200, results)]);
        let client = Lrclib::new(&url, FakeClock::new());
        let (lyrics, source) = find(&client, &track("Song", Some(200_000))).unwrap();
        assert_eq!(source, Some(Source::Lrclib(2)));
        assert!(matches!(lyrics, Lyrics::Synced { .. }));
        assert!(requests.lock().unwrap()[1].starts_with("GET /api/search?"));
    }

    #[test]
    fn find_retries_with_a_cleaned_title() {
        let found = format!("[{}]", hit(9, 200.0, true));
        let answers = vec![(404, "{}".into()), (200, "[]".into()), (200, found)];
        let (url, requests) = fake_server(answers);
        let client = Lrclib::new(&url, FakeClock::new());
        let (_, source) = find(&client, &track("Song (feat. X)", Some(200_000))).unwrap();
        assert_eq!(source, Some(Source::Lrclib(9)));
        assert!(requests.lock().unwrap()[2].contains("track_name=Song&"));
        assert_eq!(clean_title("Song (feat. X)").as_deref(), Some("Song"));
        assert_eq!(clean_title("Song [Remastered 2011]").as_deref(), Some("Song"));
        assert_eq!(clean_title("Song - Live").as_deref(), Some("Song"));
        assert_eq!(clean_title("Song"), None);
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
    fn find_nothing_and_instrumental() {
        let (url, _) = fake_server(vec![(404, "{}".into()), (200, "[]".into())]);
        let client = Lrclib::new(&url, FakeClock::new());
        assert_eq!(find(&client, &track("Song", Some(200_000))), Ok((Lyrics::None, None)));

        let quiet = r#"{"id":4,"trackName":"Song","artistName":"Artist","albumName":null,
            "duration":200,
            "instrumental":true,"plainLyrics":null,"syncedLyrics":null}"#;
        let (url, _) = fake_server(vec![(200, quiet.into())]);
        let client = Lrclib::new(&url, FakeClock::new());
        let found = find(&client, &track("Song", Some(200_000))).unwrap();
        assert_eq!(found, (Lyrics::Instrumental, Some(Source::Lrclib(4))));
    }
}
