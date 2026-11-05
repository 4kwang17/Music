//! Find genres: looks up the genre of an album (or a song without one) on
//! iTunes Search, then Deezer, for the Find genres dialog.

use std::cmp::Reverse;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::lyrics::Clock;
use crate::lyrics::lrclib::user_agent;

pub const ITUNES: &str = "https://itunes.apple.com";
pub const DEEZER: &str = "https://api.deezer.com";
/// What the dialog shows when no store could be asked.
pub const UNREACHABLE: &str = "Couldn't reach Apple or Deezer";
/// When iTunes found nothing and Deezer, the last hope, couldn't be asked.
const DEEZER_UNREACHABLE: &str = "Couldn't reach Deezer";

/// iTunes Search allows about 20 requests a minute.
const ITUNES_INTERVAL: Duration = Duration::from_secs(3);
const DEEZER_INTERVAL: Duration = Duration::from_millis(200);
/// How long iTunes is left alone after it refuses (403 or 429).
const ITUNES_PAUSE: Duration = Duration::from_secs(60);
const TIMEOUT: Duration = Duration::from_secs(15);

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

#[derive(Clone, Copy)]
enum Store {
    ITunes,
    Deezer,
}

/// What one store said.
enum Answer {
    Found(GenreFound),
    Nothing,
    /// Unreachable, an error status, or an answer that made no sense.
    Failed,
}

#[derive(Default)]
struct Pacing {
    itunes_last_ms: Option<u64>,
    deezer_last_ms: Option<u64>,
    itunes_paused_until_ms: u64,
}

/// Looks genres up: iTunes US, then iTunes Japan, then Deezer. Requests to
/// each store are spaced out, and iTunes is skipped for a while after it
/// refuses.
pub struct GenreFinder {
    itunes: String,
    deezer: String,
    agent: ureq::Agent,
    clock: Arc<dyn Clock>,
    pacing: Mutex<Pacing>,
    /// The latest run of the Find genres dialog; lookups from earlier runs stop.
    runs: AtomicU64,
}

impl GenreFinder {
    pub fn new(itunes_base: &str, deezer_base: &str, clock: Arc<dyn Clock>) -> GenreFinder {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .user_agent(user_agent())
            .build()
            .into();
        GenreFinder {
            itunes: itunes_base.trim_end_matches('/').to_string(),
            deezer: deezer_base.trim_end_matches('/').to_string(),
            agent,
            clock,
            pacing: Mutex::new(Pacing::default()),
            runs: AtomicU64::new(0),
        }
    }

    /// Start a new run of lookups; lookups of earlier runs ask no more stores.
    pub fn new_run(&self) -> u64 {
        self.runs.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// The genre of `query`'s album or song; `None` when the stores that
    /// answered have none (or `run` is over); an error when no store could be
    /// asked, or when only Deezer was left to ask and it couldn't be.
    pub fn find(&self, query: &GenreQuery, run: u64) -> Result<Option<GenreFound>, String> {
        let over = || run < self.runs.load(Ordering::SeqCst);
        let mut answered = false;
        for country in ["US", "JP"] {
            if over() {
                return Ok(None);
            }
            if self.itunes_paused() {
                break;
            }
            match self.ask_itunes(query, country) {
                Answer::Found(found) => return Ok(Some(found)),
                Answer::Nothing => answered = true,
                Answer::Failed => {}
            }
        }
        if over() {
            return Ok(None);
        }
        match self.ask_deezer(query) {
            Answer::Found(found) => Ok(Some(found)),
            Answer::Nothing => Ok(None),
            Answer::Failed if answered => Err(DEEZER_UNREACHABLE.into()),
            Answer::Failed => Err(UNREACHABLE.into()),
        }
    }

    fn pacing(&self) -> std::sync::MutexGuard<'_, Pacing> {
        self.pacing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn itunes_paused(&self) -> bool {
        self.clock.now_ms() < self.pacing().itunes_paused_until_ms
    }

    fn ask_itunes(&self, query: &GenreQuery, country: &str) -> Answer {
        let song = query.album.is_none();
        let term = [query.artist.as_deref(), Some(name_of(query))]
            .into_iter()
            .flatten()
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let mut params = vec![
            ("term", term),
            ("entity", (if song { "song" } else { "album" }).to_string()),
            ("limit", "10".to_string()),
            ("country", country.to_string()),
        ];
        if country != "US" {
            // English genre names from the other stores too.
            params.push(("lang", "en_us".to_string()));
        }
        let body = match self.send(Store::ITunes, "/search", &params) {
            Ok((200, body)) => body,
            Ok((403 | 429, _)) => {
                self.pacing().itunes_paused_until_ms = self.clock.now_ms() + ITUNES_PAUSE.as_millis() as u64;
                return Answer::Failed;
            }
            _ => return Answer::Failed,
        };
        let Ok(candidates) = itunes_candidates(&body, song) else {
            return Answer::Failed;
        };
        match best(query, &candidates) {
            Some(pick) => match &pick.genre {
                Some(genre) => found(genre, "iTunes", &pick.name),
                None => Answer::Nothing,
            },
            None => Answer::Nothing,
        }
    }

    fn ask_deezer(&self, query: &GenreQuery) -> Answer {
        let song = query.album.is_none();
        // A quote inside a name would end its field early.
        let field = |text: &str| text.replace('"', "").trim().to_string();
        let mut q = Vec::new();
        if let Some(artist) = query.artist.as_deref().map(field).filter(|a| !a.is_empty()) {
            q.push(format!("artist:\"{artist}\""));
        }
        q.push(format!("{}:\"{}\"", if song { "track" } else { "album" }, field(name_of(query))));
        let path = if song { "/search/track" } else { "/search/album" };
        let candidates = match self.send(Store::Deezer, path, &[("q", q.join(" "))]) {
            Ok((200, body)) => match deezer_candidates(&body, song) {
                Ok(candidates) => candidates,
                Err(_) => return Answer::Failed,
            },
            _ => return Answer::Failed,
        };
        let Some(pick) = best(query, &candidates) else {
            return Answer::Nothing;
        };
        let Some(album) = pick.album_id else {
            return Answer::Nothing;
        };
        match self.send(Store::Deezer, &format!("/album/{album}"), &[]) {
            Ok((200, body)) => match deezer_genre(&body) {
                Ok(Some(genre)) => found(&genre, "Deezer", &pick.name),
                Ok(None) => Answer::Nothing,
                Err(_) => Answer::Failed,
            },
            _ => Answer::Failed,
        }
    }

    /// A request, once the store's interval since the previous one has passed.
    fn send(&self, store: Store, path: &str, query: &[(&str, String)]) -> Result<(u16, String), String> {
        let (base, interval) = match store {
            Store::ITunes => (&self.itunes, ITUNES_INTERVAL),
            Store::Deezer => (&self.deezer, DEEZER_INTERVAL),
        };
        // Book this request's turn, then wait for it without holding the lock.
        let (now, turn) = {
            let mut pacing = self.pacing();
            let last = match store {
                Store::ITunes => &mut pacing.itunes_last_ms,
                Store::Deezer => &mut pacing.deezer_last_ms,
            };
            let now = self.clock.now_ms();
            let turn = last.map_or(now, |previous| now.max(previous + interval.as_millis() as u64));
            *last = Some(turn);
            (now, turn)
        };
        if turn > now {
            self.clock.sleep(Duration::from_millis(turn - now));
        }
        let mut request = self.agent.get(format!("{base}{path}"));
        for (key, value) in query {
            request = request.query(*key, value);
        }
        let mut response = request.call().map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        let body = response.body_mut().read_to_string().map_err(|e| e.to_string())?;
        Ok((status, body))
    }
}

/// The album's name, or the song's title for a song without an album.
fn name_of(query: &GenreQuery) -> &str {
    query.album.as_deref().or(query.title.as_deref()).unwrap_or_default()
}

fn found(genre: &str, source: &str, matched: &str) -> Answer {
    Answer::Found(GenreFound { genre: genre.to_string(), source: source.to_string(), matched: matched.to_string() })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::lyrics::testing::{FakeClock, fake_server};

    fn album_query(artist: &str, album: &str) -> GenreQuery {
        GenreQuery {
            artist: Some(artist.into()),
            artists: vec![artist.into()],
            album: Some(album.into()),
            title: None,
        }
    }

    fn itunes(genre: &str) -> String {
        format!(
            r#"{{"resultCount":1,"results":[{{"collectionName":"B","trackName":"T","artistName":"A","primaryGenreName":"{genre}"}}]}}"#
        )
    }

    fn empty_itunes() -> String {
        r#"{"resultCount":0,"results":[]}"#.into()
    }

    fn deezer_album(id: u64, title: &str) -> String {
        format!(r#"{{"data":[{{"id":{id},"title":"{title}","artist":{{"name":"A"}}}}]}}"#)
    }

    fn deezer_genres(names: &[&str]) -> String {
        let data: Vec<String> = names.iter().map(|n| format!(r#"{{"name":"{n}"}}"#)).collect();
        format!(r#"{{"genres":{{"data":[{}]}}}}"#, data.join(","))
    }

    const NOWHERE: &str = "http://127.0.0.1:9";

    #[test]
    fn itunes_us_answers_first() {
        let (apple, seen) = fake_server(vec![(200, itunes("Rock"))]);
        let finder = GenreFinder::new(&apple, NOWHERE, FakeClock::new());
        let found = finder.find(&album_query("Yorushika", "Plagiarism"), 0).unwrap().unwrap();
        assert_eq!((found.genre.as_str(), found.source.as_str()), ("Rock", "iTunes"));
        let request = seen.lock().unwrap()[0].clone();
        for part in ["GET /search?", "entity=album", "country=US", "limit=10"] {
            assert!(request.contains(part), "{part} in {request}");
        }
    }

    #[test]
    fn japan_store_then_deezer_fill_the_gaps() {
        let (apple, seen) = fake_server(vec![(200, empty_itunes()), (200, itunes("J-Pop"))]);
        let finder = GenreFinder::new(&apple, NOWHERE, FakeClock::new());
        assert_eq!(finder.find(&album_query("Yorushika", "Elma"), 0).unwrap().unwrap().genre, "J-Pop");
        let second = seen.lock().unwrap()[1].clone();
        assert!(second.contains("country=JP") && second.contains("lang=en_us"), "{second}");

        let (apple, _) = fake_server(vec![(200, empty_itunes()), (200, empty_itunes())]);
        let (deezer, seen) = fake_server(vec![
            (200, deezer_album(42, "Magic Lantern")),
            (200, deezer_genres(&["Alternative"])),
        ]);
        let finder = GenreFinder::new(&apple, &deezer, FakeClock::new());
        let found = finder.find(&album_query("Yorushika", "Magic Lantern"), 0).unwrap().unwrap();
        assert_eq!(
            (found.genre.as_str(), found.source.as_str(), found.matched.as_str()),
            ("Alternative", "Deezer", "Magic Lantern")
        );
        assert!(seen.lock().unwrap()[1].starts_with("GET /album/42"));
    }

    #[test]
    fn an_empty_genre_counts_as_no_result() {
        let (apple, _) = fake_server(vec![(200, itunes("")), (200, empty_itunes())]);
        let (deezer, _) = fake_server(vec![(200, r#"{"data":[]}"#.into())]);
        let finder = GenreFinder::new(&apple, &deezer, FakeClock::new());
        assert_eq!(finder.find(&album_query("A", "B"), 0), Ok(None));
    }

    #[test]
    fn apple_refusing_pauses_it_for_a_minute_and_deezer_steps_in() {
        let (apple, apple_seen) = fake_server(vec![(429, "{}".into()), (200, itunes("Anime"))]);
        let (deezer, _) = fake_server(vec![
            (200, deezer_album(1, "B")),
            (200, deezer_genres(&["Pop"])),
            (200, deezer_album(1, "B")),
            (200, deezer_genres(&["Pop"])),
        ]);
        let clock = FakeClock::new();
        let finder = GenreFinder::new(&apple, &deezer, clock.clone());
        assert_eq!(finder.find(&album_query("A", "B"), 0).unwrap().unwrap().source, "Deezer");
        // Still paused.
        assert_eq!(finder.find(&album_query("A", "B"), 0).unwrap().unwrap().source, "Deezer");
        assert_eq!(apple_seen.lock().unwrap().len(), 1);
        clock.advance(Duration::from_secs(60));
        assert_eq!(finder.find(&album_query("A", "B"), 0).unwrap().unwrap().genre, "Anime");
    }

    #[test]
    fn nothing_reachable_is_an_error_but_a_quota_error_is_not_no_result() {
        let finder = GenreFinder::new(NOWHERE, NOWHERE, FakeClock::new());
        assert_eq!(finder.find(&album_query("A", "B"), 0), Err("Couldn't reach Apple or Deezer".into()));
        let (apple, _) = fake_server(vec![(503, "{}".into()), (503, "{}".into())]);
        let quota = r#"{"error":{"type":"Exception","message":"Quota limit exceeded","code":4}}"#;
        let (deezer, _) = fake_server(vec![(200, quota.into())]);
        let finder = GenreFinder::new(&apple, &deezer, FakeClock::new());
        assert!(finder.find(&album_query("A", "B"), 0).is_err());
    }

    #[test]
    fn apple_paused_and_deezer_empty_is_not_found() {
        let (apple, _) = fake_server(vec![(403, "{}".into())]);
        let empty = || (200, r#"{"data":[]}"#.to_string());
        let (deezer, _) = fake_server(vec![empty(), empty()]);
        let finder = GenreFinder::new(&apple, &deezer, FakeClock::new());
        assert_eq!(finder.find(&album_query("A", "B"), 0), Ok(None));
        // Apple is paused now; Deezer alone answers.
        assert_eq!(finder.find(&album_query("A", "B"), 0), Ok(None));
    }

    #[test]
    fn deezer_failing_after_apple_found_nothing_is_an_error() {
        let (apple, _) = fake_server(vec![(200, empty_itunes()), (200, empty_itunes())]);
        let quota = r#"{"error":{"type":"Exception","message":"Quota limit exceeded","code":4}}"#;
        let (deezer, _) = fake_server(vec![(200, quota.into())]);
        let finder = GenreFinder::new(&apple, &deezer, FakeClock::new());
        assert_eq!(finder.find(&album_query("A", "B"), 0), Err("Couldn't reach Deezer".into()));
    }

    #[test]
    fn a_lookup_from_an_earlier_run_asks_no_store() {
        let (apple, seen) = fake_server(vec![(200, itunes("Rock"))]);
        let finder = GenreFinder::new(&apple, NOWHERE, FakeClock::new());
        let old = finder.new_run();
        let current = finder.new_run();
        assert_eq!(finder.find(&album_query("A", "B"), old), Ok(None));
        assert!(seen.lock().unwrap().is_empty());
        assert_eq!(finder.find(&album_query("A", "B"), current).unwrap().unwrap().genre, "Rock");
    }

    #[test]
    fn straight_quotes_are_left_out_of_deezer_fields() {
        let (apple, _) = fake_server(vec![(200, empty_itunes()), (200, empty_itunes())]);
        let (deezer, seen) = fake_server(vec![(200, r#"{"data":[]}"#.into())]);
        let finder = GenreFinder::new(&apple, &deezer, FakeClock::new());
        finder.find(&album_query("The \"Band\"", "Say \"Hi\""), 0).unwrap();
        let search = seen.lock().unwrap()[0].clone();
        // Only the quotes around the two fields are left.
        assert_eq!(search.matches("%22").count(), 4, "{search}");
    }

    #[test]
    fn itunes_requests_are_three_seconds_apart() {
        let (apple, _) = fake_server(vec![(200, itunes("Rock")), (200, itunes("Rock"))]);
        let clock = FakeClock::new();
        let finder = GenreFinder::new(&apple, NOWHERE, clock.clone());
        finder.find(&album_query("A", "B"), 0).unwrap();
        finder.find(&album_query("A", "B"), 0).unwrap();
        assert_eq!(clock.sleeps(), vec![Duration::from_secs(3)]);
    }

    #[test]
    fn a_song_without_artist_is_searched_by_title_alone() {
        let (apple, seen) = fake_server(vec![(200, empty_itunes()), (200, empty_itunes())]);
        let (deezer, deezer_seen) = fake_server(vec![(200, r#"{"data":[]}"#.into())]);
        let finder = GenreFinder::new(&apple, &deezer, FakeClock::new());
        let q = GenreQuery { artist: None, artists: vec![], album: None, title: Some("Natsuzora".into()) };
        assert_eq!(finder.find(&q, 0), Ok(None));
        let first = seen.lock().unwrap()[0].clone();
        assert!(first.contains("term=Natsuzora&") && first.contains("entity=song"), "{first}");
        let search = deezer_seen.lock().unwrap()[0].clone();
        assert!(search.starts_with("GET /search/track?") && !search.contains("artist"), "{search}");
    }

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
