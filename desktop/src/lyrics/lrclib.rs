//! Lyrics from LRCLIB (lrclib.net), a free, community-run lyrics database.

use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use music_core::lyrics::{Lyrics, parse_lrc, read_embedded};
use serde::{Deserialize, Serialize};

use super::names::{Names, Query, is_instrumental};
use crate::aliases::AliasBook;

/// LRCLIB asks for at most a request a second or so; the whole app shares this.
const MIN_INTERVAL: Duration = Duration::from_millis(1000);
/// How far a match's length may be from the song's.
const LENGTH_TOLERANCE_S: f64 = 3.0;
/// A result within the length counts when its title or artist is this close.
const GOOD_NAME: f64 = 0.5;
/// A result of another length counts when its title and artist are this close.
const OFF_LENGTH_TITLE: f64 = 0.8;
const OFF_LENGTH_ARTIST: f64 = 0.5;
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
    /// Pasted or opened by the person (Find lyrics… → Your own lyrics…).
    Own,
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
        match self.request("/api/search", &query)? {
            (200, body) => parse(&body),
            // A query LRCLIB refuses finds nothing; it isn't worth asking again.
            (status, _) if (400..500).contains(&status) && status != 429 => Ok(Vec::new()),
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

/// How far a result's length is from the song's, in seconds: 0 when the song
/// has no length, infinite when the result has none.
fn length_gap(found: &Found, duration_ms: Option<u64>) -> f64 {
    match (duration_ms.map(|ms| ms as f64 / 1000.0), found.duration_s) {
        (Some(want), Some(have)) => (want - have).abs(),
        (Some(_), None) => f64::INFINITY,
        (None, _) => 0.0,
    }
}

/// A search's good pick, and its closest off-length one (with its gap in seconds).
type Picks = (Option<Found>, Option<(f64, Found)>);

/// The best of a search's results: a good one (within 3 s and named alike:
/// synced first, then the closest length), and the closest off-length one
/// whose names match well.
fn pick(results: Vec<Found>, names: &Names, duration_ms: Option<u64>) -> Picks {
    let synced = |f: &Found| matches!(to_lyrics(f), Lyrics::Synced { .. });
    let (mut good, mut off) = (Vec::<(f64, Found)>::new(), Vec::<(f64, Found)>::new());
    // The song's own title has vocals (find returns earlier otherwise): an
    // "(Off Vocal)" entry never stands in for it.
    let usable = |f: &Found| to_lyrics(f) != Lyrics::None && !is_instrumental(&f.title);
    for found in results.into_iter().filter(usable) {
        let gap = length_gap(&found, duration_ms);
        let (title, artist) = (names.title_match(&found.title), names.artist_match(&found.artist));
        if gap <= LENGTH_TOLERANCE_S && (title >= GOOD_NAME || artist >= GOOD_NAME) {
            good.push((gap, found));
        } else if title >= OFF_LENGTH_TITLE && artist >= OFF_LENGTH_ARTIST && !found.instrumental {
            // Another version's "instrumental" says nothing about this one.
            off.push((gap, found));
        }
    }
    let good = good
        .into_iter()
        .min_by(|(gap_a, a), (gap_b, b)| synced(b).cmp(&synced(a)).then(gap_a.total_cmp(gap_b)))
        .map(|(_, f)| f);
    (good, off.into_iter().min_by(|(a, _), (b, _)| a.total_cmp(b)))
}

/// Lyrics from a version of another length: their words, without times.
fn without_times(lyrics: Lyrics) -> Lyrics {
    match lyrics {
        Lyrics::Synced { lines } => {
            let text = lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
            Lyrics::Plain { text }
        }
        other => other,
    }
}

/// A song's lyrics: from its file; none for a title without vocals; else
/// LRCLIB by exact match, then by searches under other names (names.rs),
/// stopping at the first good result. `again` (the song was looked up
/// before with these tags) skips the exact match and the as-tagged search.
/// `(None, None)` when nothing is found.
pub fn find(client: &Lrclib, t: &TrackInfo, book: &AliasBook, again: bool) -> Result<(Lyrics, Option<Source>), LookupError> {
    if let Some(lyrics) = read_embedded(&t.path) {
        return Ok((lyrics, Some(Source::File)));
    }
    if is_instrumental(&t.title) {
        return Ok((Lyrics::Instrumental, None));
    }
    let found = |f: Found| Ok((to_lyrics(&f), Some(Source::Lrclib(f.id))));
    if !again
        && t.duration_ms.is_some()
        && let Some(f) = client.get(t)?
        && to_lyrics(&f) != Lyrics::None
    {
        return found(f);
    }
    let names = Names::of(&t.title, t.artist.as_deref(), book);
    let mut off_length: Option<(f64, Found)> = None;
    for query in names.searches().into_iter().skip(usize::from(again)) {
        let (good, off) = pick(client.search(&query)?, &names, t.duration_ms);
        if let Some(f) = good {
            return found(f);
        }
        if let Some((gap, f)) = off
            && off_length.as_ref().is_none_or(|(best, _)| gap < *best)
        {
            off_length = Some((gap, f));
        }
    }
    match off_length {
        Some((_, f)) => Ok((without_times(to_lyrics(&f)), Some(Source::Lrclib(f.id)))),
        None => Ok((Lyrics::None, None)),
    }
}

#[cfg(test)]
mod tests {
    use music_core::testutil::{TestTags, tag, write_wav};

    use super::*;
    use crate::aliases::{Alias, AliasBook};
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
        let found = find(&client, &t, &AliasBook::default(), false).unwrap();
        assert_eq!(found, (Lyrics::Plain { text: "from file".into() }, Some(Source::File)));
        assert!(requests.lock().unwrap().is_empty());
    }

    #[test]
    fn find_falls_back_to_search_within_3_s_preferring_synced() {
        let (a, b, c) = (hit(1, 200.0, false), hit(2, 201.0, true), hit(3, 260.0, true));
        let results = format!("[{a},{b},{c}]");
        let (url, requests) = fake_server(vec![(404, "{}".into()), (200, results)]);
        let client = Lrclib::new(&url, FakeClock::new());
        let (lyrics, source) = find(&client, &track("Song", Some(200_000)), &AliasBook::default(), false).unwrap();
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
        let (_, source) = find(&client, &track("Song (feat. X)", Some(200_000)), &AliasBook::default(), false).unwrap();
        assert_eq!(source, Some(Source::Lrclib(9)));
        assert!(requests.lock().unwrap()[2].contains("track_name=Song&"));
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
        let (url, _) = fake_server(vec![(404, "{}".into()), (200, "[]".into()), (200, "[]".into())]);
        let client = Lrclib::new(&url, FakeClock::new());
        assert_eq!(find(&client, &track("Song", Some(200_000)), &AliasBook::default(), false), Ok((Lyrics::None, None)));

        let quiet = r#"{"id":4,"trackName":"Song","artistName":"Artist","albumName":null,
            "duration":200,
            "instrumental":true,"plainLyrics":null,"syncedLyrics":null}"#;
        let (url, _) = fake_server(vec![(200, quiet.into())]);
        let client = Lrclib::new(&url, FakeClock::new());
        let found = find(&client, &track("Song", Some(200_000)), &AliasBook::default(), false).unwrap();
        assert_eq!(found, (Lyrics::Instrumental, Some(Source::Lrclib(4))));
    }

    /// An LRCLIB entry with these names and two lines ("A", "B"), synced or not.
    fn named(id: u64, title: &str, artist: &str, duration: f64, synced: bool) -> String {
        let synced = if synced { r#""[00:01.00]A\n[00:02.00]B""# } else { "null" };
        let names = format!(r#""trackName":"{title}","artistName":"{artist}","albumName":null"#);
        let lyrics = format!(r#""plainLyrics":"A\nB","syncedLyrics":{synced}"#);
        format!(r#"{{"id":{id},{names},"duration":{duration},"instrumental":false,{lyrics}}}"#)
    }

    fn named_track(title: &str, artist: &str, duration_ms: u64) -> TrackInfo {
        TrackInfo { artist: Some(artist.into()), album: None, ..track(title, Some(duration_ms)) }
    }

    fn yorushika_book() -> AliasBook {
        let row = |en: &str, kr: &str, jp: &str| Alias { en: Some(en.into()), kr: Some(kr.into()), jp: Some(jp.into()) };
        AliasBook::new(&[row("Yorushika", "요루시카", "ヨルシカ"), row("Snow Country", "설국", "雪国")])
    }

    fn list(entries: &[String]) -> (u16, String) {
        (200, format!("[{}]", entries.join(",")))
    }

    #[test]
    fn a_miss_as_tagged_then_a_hit_with_the_first_artist() {
        let t = named_track("Transparent Palette", "Aqu3ra, Hatsune Miku", 180_000);
        let hit = named(5, "Transparent Palette", "Aqu3ra", 180.0, false);
        let (url, requests) = fake_server(vec![(404, "{}".into()), list(&[]), list(&[hit])]);
        let (lyrics, source) = find(&Lrclib::new(&url, FakeClock::new()), &t, &AliasBook::default(), false).unwrap();
        assert_eq!(source, Some(Source::Lrclib(5)));
        assert_eq!(lyrics, Lyrics::Plain { text: "A\nB".into() });
        let third = requests.lock().unwrap()[2].clone();
        assert!(third.contains("artist_name=Aqu3ra") && !third.contains("Hatsune"), "{third}");
    }

    #[test]
    fn a_hit_through_an_alias() {
        let t = named_track("10. 설국", "Yorushika", 288_000);
        let hit = named(6, "雪国", "ヨルシカ", 288.0, true);
        let answers = vec![(404, "{}".into()), list(&[]), list(&[]), list(&[hit])];
        let (url, requests) = fake_server(answers);
        let (lyrics, source) = find(&Lrclib::new(&url, FakeClock::new()), &t, &yorushika_book(), false).unwrap();
        assert_eq!(source, Some(Source::Lrclib(6)));
        assert!(matches!(lyrics, Lyrics::Synced { .. }));
        let fourth = requests.lock().unwrap()[3].clone();
        assert!(fourth.contains("track_name=%E9%9B%AA%E5%9B%BD"), "{fourth}"); // 雪国
    }

    #[test]
    fn a_hit_only_by_free_text() {
        let t = named_track("UIKOUSEN", "Shigure Ui", 266_000);
        let hit = named(7, "UIKOUSEN", "Ui Shigure", 265.0, false);
        let (url, requests) = fake_server(vec![(404, "{}".into()), list(&[]), list(&[hit])]);
        let (_, source) = find(&Lrclib::new(&url, FakeClock::new()), &t, &AliasBook::default(), false).unwrap();
        assert_eq!(source, Some(Source::Lrclib(7)));
        let third = requests.lock().unwrap()[2].clone();
        assert!(third.starts_with("GET /api/search?q="), "{third}");
    }

    #[test]
    fn off_length_name_match_is_kept_as_plain() {
        let t = named_track("Love is War", "Supercell", 188_000);
        let results =
            [named(3, "Love is War", "ryo (supercell)", 238.0, true), named(2, "Love is War", "supercell", 236.0, true)];
        let (url, _) = fake_server(vec![(404, "{}".into()), list(&results), list(&results)]);
        let found = find(&Lrclib::new(&url, FakeClock::new()), &t, &AliasBook::default(), false).unwrap();
        assert_eq!(found, (Lyrics::Plain { text: "A\nB".into() }, Some(Source::Lrclib(2))));
    }

    #[test]
    fn a_good_pick_beats_an_earlier_off_length_one() {
        let t = named_track("Song (Live)", "Artist", 200_000);
        let off = named(1, "Song", "Artist", 260.0, true);
        let good = named(2, "Song", "Artist", 200.0, false);
        let (url, requests) = fake_server(vec![(404, "{}".into()), list(&[off]), list(&[good])]);
        let found = find(&Lrclib::new(&url, FakeClock::new()), &t, &AliasBook::default(), false).unwrap();
        assert_eq!(found, (Lyrics::Plain { text: "A\nB".into() }, Some(Source::Lrclib(2))));
        assert_eq!(requests.lock().unwrap().len(), 3, "the ladder stops at a good pick");
    }

    #[test]
    fn a_same_length_result_with_an_unrelated_name_is_refused() {
        let wrong = named(8, "Completely Different", "Someone Else", 200.0, true);
        let answers = vec![(404, "{}".into()), list(std::slice::from_ref(&wrong)), list(&[wrong])];
        let (url, _) = fake_server(answers);
        let t = track("Song", Some(200_000));
        let found = find(&Lrclib::new(&url, FakeClock::new()), &t, &AliasBook::default(), false);
        assert_eq!(found, Ok((Lyrics::None, None)));
    }

    #[test]
    fn instrumental_titles_send_nothing() {
        let (url, requests) = fake_server(vec![]);
        let t = track("Unravel - Tokyo Ghoul OP [Piano]", Some(248_000));
        let found = find(&Lrclib::new(&url, FakeClock::new()), &t, &AliasBook::default(), false);
        assert_eq!(found, Ok((Lyrics::Instrumental, None)));
        assert!(requests.lock().unwrap().is_empty());
    }

    #[test]
    fn at_most_five_requests_and_three_when_again() {
        let t = named_track("10. 설국 (Live)", "Yorushika, n-buna", 200_000);
        let mut answers = vec![(404, "{}".to_string())];
        answers.extend((0..4).map(|_| list(&[])));
        let (url, requests) = fake_server(answers);
        let found = find(&Lrclib::new(&url, FakeClock::new()), &t, &yorushika_book(), false);
        assert_eq!(found, Ok((Lyrics::None, None)));
        assert_eq!(requests.lock().unwrap().len(), 5);

        let (url, requests) = fake_server((0..3).map(|_| list(&[])).collect());
        let found = find(&Lrclib::new(&url, FakeClock::new()), &t, &yorushika_book(), true);
        assert_eq!(found, Ok((Lyrics::None, None)));
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert!(requests.iter().all(|r| r.starts_with("GET /api/search?")), "{requests:?}");
        assert!(!requests[0].contains("Live"), "the as-tagged search was sent before: {}", requests[0]);
    }

    #[test]
    fn an_error_midway_fails_the_lookup() {
        let t = named_track("Song (Live)", "Artist", 200_000);
        let (url, _) = fake_server(vec![(404, "{}".into()), list(&[]), (500, "{}".into())]);
        let found = find(&Lrclib::new(&url, FakeClock::new()), &t, &AliasBook::default(), false);
        assert_eq!(found, Err(LookupError::Server(500)));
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

    /// An LRCLIB entry flagged instrumental.
    fn instrumental(id: u64, title: &str, artist: &str, duration: f64) -> String {
        let names = format!(r#""trackName":"{title}","artistName":"{artist}","albumName":null"#);
        format!(r#"{{"id":{id},{names},"duration":{duration},"instrumental":true,"plainLyrics":null,"syncedLyrics":null}}"#)
    }

    #[test]
    fn an_instrumental_entry_never_stands_in_for_a_sung_song() {
        // A TV-size song: a same-length "Off Vocal" entry and the full song flagged instrumental.
        let t = named_track("Song (TV Size Ver.)", "Artist", 90_000);
        let results = [instrumental(1, "Song (Off Vocal)", "Artist", 90.0), instrumental(2, "Song", "Artist", 240.0)];
        let answers = vec![(404, "{}".into()), list(&results), list(&results), list(&results)];
        let (url, _) = fake_server(answers);
        let found = find(&Lrclib::new(&url, FakeClock::new()), &t, &AliasBook::default(), false);
        assert_eq!(found, Ok((Lyrics::None, None)));
    }

    #[test]
    fn a_refused_search_counts_as_no_results() {
        let t = named_track("Song (Live)", "Artist", 200_000);
        let hit = named(3, "Song", "Artist", 200.0, true);
        let (url, _) = fake_server(vec![(404, "{}".into()), (400, "{}".into()), list(&[hit])]);
        let (_, source) = find(&Lrclib::new(&url, FakeClock::new()), &t, &AliasBook::default(), false).unwrap();
        assert_eq!(source, Some(Source::Lrclib(3)), "the next step still runs");
    }
}
