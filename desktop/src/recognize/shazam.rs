//! Asking Shazam what a few seconds of audio are: the endpoint SongRec uses,
//! with the signature computed here (only the signature is sent).

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use uuid::Uuid;

use super::signature;
use crate::audio16k::RATE;
use crate::lyrics::{Clock, LookupError};

/// At least this long between two requests.
const GAP: Duration = Duration::from_secs(2);
const TIMEOUT: Duration = Duration::from_secs(20);
/// Shazam's Android app, as SongRec introduces itself.
const USER_AGENT: &str = "Dalvik/2.1.0 (Linux; U; Android 5.0.2; VS980 4G Build/LRX22G)";

/// A recognized snippet: the song, and where in it the snippet is.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub title: String,
    pub artist: String,
    pub offset_s: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    Hit(Hit),
    NoMatch,
}

pub struct Shazam {
    base: String,
    agent: ureq::Agent,
    clock: Arc<dyn Clock>,
    last_request_ms: Mutex<Option<u64>>,
}

impl Shazam {
    pub fn new(base_url: &str, clock: Arc<dyn Clock>) -> Shazam {
        let agent = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).http_status_as_error(false).build().into();
        Shazam { base: base_url.trim_end_matches('/').to_string(), agent, clock, last_request_ms: Mutex::new(None) }
    }

    /// What the 16 kHz `samples` are; nothing is sent for audio without peaks.
    pub fn identify(&self, samples: &[f32]) -> Result<Heard, LookupError> {
        let peaks = signature::peaks(samples);
        if peaks.iter().all(Vec::is_empty) {
            return Ok(Heard::NoMatch);
        }
        let uri = signature::uri(&signature::encode(&peaks, samples.len()));
        self.wait_turn();
        let now = self.clock.now_ms();
        let body = json!({
            "geolocation": {"altitude": 300, "latitude": 45, "longitude": 2},
            "signature": {"samplems": samples.len() * 1000 / RATE, "timestamp": now, "uri": uri},
            "timestamp": now,
            "timezone": "Europe/Paris",
        });
        let url = format!(
            "{}/discovery/v5/en/US/android/-/tag/{}/{}",
            self.base,
            Uuid::new_v4().to_string().to_uppercase(),
            Uuid::new_v4()
        );
        let query = [("sync", "true"), ("webv3", "true"), ("sampling", "true"), ("connected", ""), ("shazamapiversion", "v3"), ("sharehub", "true"), ("video", "v3")];
        let mut request = self.agent.post(url);
        for (key, value) in query {
            request = request.query(key, value);
        }
        let mut response = request
            .header("User-Agent", USER_AGENT)
            .header("Content-Language", "en_US")
            .header("Content-Type", "application/json")
            .send(body.to_string())
            .map_err(|e| LookupError::Network(e.to_string()))?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(LookupError::Server(status));
        }
        let text = response.body_mut().read_to_string().map_err(|e| LookupError::Network(e.to_string()))?;
        read_answer(&text)
    }

    fn wait_turn(&self) {
        let mut last = self.last_request_ms.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(previous) = *last {
            let ready = previous + GAP.as_millis() as u64;
            let now = self.clock.now_ms();
            if now < ready {
                self.clock.sleep(Duration::from_millis(ready - now));
            }
        }
        *last = Some(self.clock.now_ms());
    }
}

/// A hit, no match, or an answer of a shape Shazam doesn't give (an error).
fn read_answer(text: &str) -> Result<Heard, LookupError> {
    let odd = || LookupError::Network("Shazam answered in an unknown shape".into());
    let answer: Value = serde_json::from_str(text).map_err(|_| odd())?;
    let matches = answer.get("matches").and_then(Value::as_array).ok_or_else(odd)?;
    // An empty answer that asks to come back later is Shazam being busy.
    if matches.is_empty() && answer.get("retryms").is_some() {
        return Err(LookupError::Network("Shazam asked to try again later".into()));
    }
    let Some(first) = matches.first() else { return Ok(Heard::NoMatch) };
    let track = answer.get("track").ok_or_else(odd)?;
    let name = |key: &str| track.get(key).and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
    let (Some(title), Some(artist)) = (name("title"), name("subtitle")) else { return Err(odd()) };
    let offset_s = first.get("offset").and_then(Value::as_f64).unwrap_or(0.0);
    Ok(Heard::Hit(Hit { title, artist, offset_s }))
}

/// Two hits name the same song (ignoring case and spaces).
fn same_song(a: &Hit, b: &Hit) -> bool {
    let key = |h: &Hit| format!("{}\0{}", h.title, h.artist).to_lowercase().split_whitespace().collect::<String>();
    key(a) == key(b)
}

/// A recognized song, with a `(file s, original s)` pair per snippet that named it.
pub type Recognized = Option<(Hit, Vec<(f64, f64)>)>;

/// The song these snippets (start s, 16 kHz samples) are, with a `(file s,
/// original s)` pair per snippet that named it: the song two snippets agree
/// on, or the only one recognized. Snippets that disagree recognize nothing.
pub fn recognize(shazam: &Shazam, snippets: &[(f64, Vec<f32>)]) -> Result<Recognized, LookupError> {
    let mut hits: Vec<(f64, Hit)> = Vec::new();
    for (start, samples) in snippets {
        if let Heard::Hit(hit) = shazam.identify(samples)? {
            hits.push((*start, hit));
        }
    }
    let agreed = hits.iter().find(|(_, a)| hits.iter().filter(|(_, b)| same_song(a, b)).count() >= 2);
    let chosen = match (agreed, hits.as_slice()) {
        (Some((_, hit)), _) => hit.clone(),
        (None, [(_, only)]) => only.clone(),
        _ => return Ok(None),
    };
    let pairs = hits.iter().filter(|(_, h)| same_song(h, &chosen)).map(|(at, h)| (*at, h.offset_s)).collect();
    Ok(Some((chosen, pairs)))
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::*;
    use crate::audio16k::windows_of;
    use crate::lyrics::testing::{FakeClock, fake_server};

    /// `secs` of plucked 1 kHz notes, one a second.
    fn plucked(secs: usize) -> Vec<f32> {
        (0..secs * RATE)
            .map(|i| {
                let t = (i % RATE) as f32 / RATE as f32;
                0.5 * (t / 0.03).min(1.0) * (-t / 0.15).exp() * (2.0 * PI * 1000.0 * i as f32 / RATE as f32).sin()
            })
            .collect()
    }

    fn hit(title: &str, artist: &str, offset: f64) -> (u16, String) {
        (200, json!({"matches": [{"offset": offset}], "track": {"title": title, "subtitle": artist}}).to_string())
    }

    fn no_match() -> (u16, String) {
        (200, r#"{"matches":[],"tagid":"x"}"#.into())
    }

    #[test]
    fn a_hit_is_read() {
        let (url, seen) = fake_server(vec![hit("LOCO", "ITZY", 61.2)]);
        let shazam = Shazam::new(&url, FakeClock::new());
        let heard = shazam.identify(&plucked(10)).unwrap();
        assert_eq!(heard, Heard::Hit(Hit { title: "LOCO".into(), artist: "ITZY".into(), offset_s: 61.2 }));
        let request = seen.lock().unwrap()[0].clone();
        assert!(request.starts_with("POST /discovery/v5/en/US/android/-/tag/"), "{request}");
        assert!(request.contains("shazamapiversion=v3"), "{request}");
        let body: Value = serde_json::from_str(&request[request.find("\r\n\r\n").unwrap() + 4..]).unwrap();
        assert_eq!(body["signature"]["samplems"], 10_000);
        assert!(body["signature"]["uri"].as_str().unwrap().starts_with("data:audio/vnd.shazam.sig;base64,"));
    }

    #[test]
    fn no_matches_is_no_match() {
        let (url, _) = fake_server(vec![no_match()]);
        assert_eq!(Shazam::new(&url, FakeClock::new()).identify(&plucked(10)).unwrap(), Heard::NoMatch);
    }

    #[test]
    fn busy_is_not_a_no_match() {
        let (url, _) = fake_server(vec![(429, "{}".into())]);
        assert_eq!(Shazam::new(&url, FakeClock::new()).identify(&plucked(10)), Err(LookupError::Server(429)));
        let (url, _) = fake_server(vec![(200, "<html>sorry</html>".into())]);
        assert!(Shazam::new(&url, FakeClock::new()).identify(&plucked(10)).is_err(), "an unknown answer is an error");
    }

    #[test]
    fn retry_later_is_not_a_no_match() {
        let (url, _) = fake_server(vec![(200, r#"{"matches":[],"retryms":12000}"#.into())]);
        assert!(Shazam::new(&url, FakeClock::new()).identify(&plucked(10)).is_err());
    }

    #[test]
    fn nothing_is_sent_without_peaks() {
        let (url, seen) = fake_server(vec![no_match()]);
        assert_eq!(Shazam::new(&url, FakeClock::new()).identify(&vec![0.0; 160_000]).unwrap(), Heard::NoMatch);
        assert!(seen.lock().unwrap().is_empty());
    }

    #[test]
    fn two_agreeing_snippets_decide() {
        let (url, seen) = fake_server(vec![hit("LOCO", "ITZY", 60.0), hit("Loco ", "itzy", 110.0), hit("Other", "B", 5.0)]);
        let clock = FakeClock::new();
        let shazam = Shazam::new(&url, clock.clone());
        let (song, pairs) = recognize(&shazam, &windows_of(&plucked(200))).unwrap().unwrap();
        assert_eq!(song.title, "LOCO");
        assert_eq!(pairs, vec![(45.0, 60.0), (95.0, 110.0)]);
        assert_eq!(seen.lock().unwrap().len(), 3);
        assert!(clock.sleeps().iter().filter(|d| **d >= Duration::from_millis(1900)).count() >= 2, "{:?}", clock.sleeps());
    }

    #[test]
    fn disagreeing_snippets_are_not_recognized() {
        let (url, _) = fake_server(vec![hit("A", "X", 1.0), hit("B", "Y", 2.0), hit("C", "Z", 3.0)]);
        assert_eq!(recognize(&Shazam::new(&url, FakeClock::new()), &windows_of(&plucked(200))).unwrap(), None);
    }

    #[test]
    fn one_hit_alone_is_the_song() {
        let (url, _) = fake_server(vec![no_match(), hit("LOCO", "ITZY", 100.0), no_match()]);
        let (song, pairs) = recognize(&Shazam::new(&url, FakeClock::new()), &windows_of(&plucked(200))).unwrap().unwrap();
        assert_eq!((song.title.as_str(), pairs), ("LOCO", vec![(95.0, 100.0)]));
    }

    /// The live check (about 3 requests a song): `LIVE_SONGS` names a file of
    /// `kind<TAB>path` lines.
    #[test]
    #[ignore]
    fn live_shazam_check() {
        let list = std::fs::read_to_string(std::env::var("LIVE_SONGS").unwrap()).unwrap();
        let shazam = Shazam::new("https://amp.shazam.com", Arc::new(crate::lyrics::SystemClock));
        let mut recognized = std::collections::HashMap::<&str, usize>::new();
        for line in list.lines().filter(|l| !l.trim().is_empty()) {
            let (kind, path) = line.split_once('\t').unwrap();
            let name = std::path::Path::new(path).file_name().unwrap().to_string_lossy().into_owned();
            let samples = match crate::audio16k::snippets_16k(std::path::Path::new(path), None) {
                Ok(s) => s,
                Err(e) => {
                    println!("{kind}\t{name}\tDECODE {e}");
                    continue;
                }
            };
            match recognize(&shazam, &samples) {
                Ok(Some((hit, pairs))) => {
                    *recognized.entry(kind).or_default() += 1;
                    // Least squares, as fit::fit will do it.
                    let n = pairs.len() as f64;
                    let (sx, sy) = pairs.iter().fold((0.0, 0.0), |(a, b), (x, y)| (a + x, b + y));
                    let (mx, my) = (sx / n, sy / n);
                    let sxx: f64 = pairs.iter().map(|(x, _)| (x - mx).powi(2)).sum();
                    let sxy: f64 = pairs.iter().map(|(x, y)| (x - mx) * (y - my)).sum();
                    let fit = if pairs.len() >= 2 && sxx > 0.0 {
                        let a = sxy / sxx;
                        let b = my - a * mx;
                        let worst = pairs.iter().map(|(x, y)| (a * x + b - y).abs()).fold(0.0, f64::max);
                        format!("a={a:.3} b={b:.2} worst={worst:.2}s")
                    } else {
                        "one pair".into()
                    };
                    println!("{kind}\t{name}\t=> {} — {}\t{pairs:?}\t{fit}", hit.title, hit.artist);
                }
                Ok(None) => println!("{kind}\t{name}\t=> not recognized"),
                Err(e) => println!("{kind}\t{name}\tERROR {e}"),
            }
        }
        println!("recognized: {recognized:?}");
    }
}
