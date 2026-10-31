//! Asking Gemini what song a downloaded video is. It's asked from the video's
//! title and channel first; only when those don't tell does it watch the video
//! (hundreds of times the tokens). Any failure leaves the name from the title.

use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};

use super::jobs::Job;

const MODEL: &str = "gemini-3.5-flash-lite";
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const WATCH_TIMEOUT: Duration = Duration::from_secs(120);
/// Longer videos aren't watched: the cost grows with the length, and they're
/// rarely one song.
const MAX_WATCH_S: u64 = 15 * 60;
/// A longer name than this isn't a song's name.
const MAX_NAME: usize = 200;
const PROMPT: &str = "Identify the song used in this YouTube video.\n\
    title: the song's own name, without extras such as \"Official Video\", \"MV\", \"MMD\", or the names of \
    dancers, characters, games or camera credits.\n\
    artist: whoever originally released the song. If the video is a cover sung by someone else, still the \
    original artist.\n\
    Write both as the song was released, in that language and script.\n\
    known: false if you can't tell which song it is, or the video isn't built around one song. Don't guess.";

/// A song's name.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub title: String,
    pub artist: String,
}

/// Says what song a video is, if it can (Gemini in the app, a fake in tests).
pub trait Identifier: Send + Sync {
    fn identify(&self, job: &Job) -> Option<Song>;
}

/// The key to use: the one saved in Settings, else the environment's.
pub fn api_key(saved: &str, environment: Option<String>) -> Option<String> {
    let saved = saved.trim();
    if saved.is_empty() {
        environment.map(|key| key.trim().to_string()).filter(|key| !key.is_empty())
    } else {
        Some(saved.to_string())
    }
}

pub struct Gemini {
    base: String,
    key: Box<dyn Fn() -> Option<String> + Send + Sync>,
}

impl Gemini {
    pub fn new(base_url: &str, key: Box<dyn Fn() -> Option<String> + Send + Sync>) -> Self {
        Gemini { base: base_url.trim_end_matches('/').to_string(), key }
    }

    pub fn official(key: Box<dyn Fn() -> Option<String> + Send + Sync>) -> Self {
        Gemini::new("https://generativelanguage.googleapis.com", key)
    }

    /// `Ok(None)` when Gemini doesn't know the song.
    fn ask(&self, key: &str, parts: Vec<Value>, timeout: Duration) -> Result<Option<Song>, String> {
        let agent: ureq::Agent =
            ureq::Agent::config_builder().timeout_global(Some(timeout)).http_status_as_error(false).build().into();
        let body = json!({
            "contents": [{"parts": parts}],
            "generationConfig": {
                "responseMimeType": "application/json",
                "responseSchema": {
                    "type": "OBJECT",
                    "properties": {"known": {"type": "BOOLEAN"}, "title": {"type": "STRING"}, "artist": {"type": "STRING"}},
                    "required": ["known", "title", "artist"],
                },
                "mediaResolution": "MEDIA_RESOLUTION_LOW",
            },
        });
        let mut response = agent
            .post(format!("{}/v1beta/models/{MODEL}:generateContent", self.base))
            .header("x-goog-api-key", key)
            .header("Content-Type", "application/json")
            .send(body.to_string())
            .map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(format!("Gemini answered {status}"));
        }
        read_answer(&response.body_mut().read_to_string().map_err(|e| e.to_string())?)
    }
}

impl Identifier for Gemini {
    fn identify(&self, job: &Job) -> Option<Song> {
        let key = (self.key)()?;
        let about = json!({"text": format!("{PROMPT}\n\nVideo title: {}\nChannel: {}", job.title, job.channel)});
        let answer = match self.ask(&key, vec![about.clone()], READ_TIMEOUT) {
            Ok(None) if job.duration_s.is_some_and(|length| length <= MAX_WATCH_S) => {
                let url = format!("https://www.youtube.com/watch?v={}", job.video_id);
                self.ask(&key, vec![json!({"fileData": {"fileUri": url}}), about], WATCH_TIMEOUT)
            }
            answer => answer,
        };
        answer.unwrap_or_else(|e| {
            eprintln!("youtube: couldn't identify {}: {e}", job.video_id);
            None
        })
    }
}

/// The song in Gemini's reply; `Ok(None)` when it doesn't know or names nothing usable.
fn read_answer(text: &str) -> Result<Option<Song>, String> {
    #[derive(Deserialize)]
    struct Answer {
        known: bool,
        #[serde(default)]
        title: String,
        #[serde(default)]
        artist: String,
    }
    let reply: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let parts = reply["candidates"][0]["content"]["parts"].as_array().ok_or("Gemini gave no answer")?;
    let answer: String = parts.iter().filter_map(|part| part["text"].as_str()).collect();
    let answer: Answer = serde_json::from_str(&answer).map_err(|e| e.to_string())?;
    let name = |text: &str| {
        let text = text.trim();
        let usable = !text.is_empty()
            && text.chars().count() <= MAX_NAME
            && !text.chars().any(char::is_control)
            && !text.eq_ignore_ascii_case("unknown");
        usable.then(|| text.to_string())
    };
    Ok(match (answer.known, name(&answer.title), name(&answer.artist)) {
        (true, Some(title), Some(artist)) => Some(Song { title, artist }),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    use super::*;

    fn job(duration_s: Option<u64>) -> Job {
        Job {
            id: "1".into(),
            video_id: "aaaaaaaaaaa".into(),
            title: "【MMD】Haru".into(),
            channel: "Someone".into(),
            album: None,
            thumbnail: None,
            duration_s,
            stem: String::new(),
            folder: String::new(),
            status: "running".into(),
            audio: Default::default(),
            video: Default::default(),
            error: None,
            note: None,
        }
    }

    fn reply(answer: &str) -> String {
        json!({"candidates": [{"content": {"parts": [{"text": answer}]}}]}).to_string()
    }

    const KNOWN: &str = r#"{"known":true,"title":"晴る","artist":"ヨルシカ"}"#;
    const UNKNOWN: &str = r#"{"known":false,"title":"","artist":""}"#;

    /// Answers each request with the next (status, body), and keeps the requests.
    fn serve(replies: Vec<(u16, String)>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&seen);
        thread::spawn(move || {
            for (status, body) in replies {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                let mut buffer = [0u8; 4096];
                loop {
                    let n = stream.read(&mut buffer).unwrap();
                    request.extend_from_slice(&buffer[..n]);
                    let text = String::from_utf8_lossy(&request).into_owned();
                    let Some(end) = text.find("\r\n\r\n") else { continue };
                    let length = text[..end]
                        .lines()
                        .find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                        .unwrap_or(0);
                    if n == 0 || request.len() >= end + 4 + length {
                        break;
                    }
                }
                heard.lock().unwrap().push(String::from_utf8_lossy(&request).into_owned());
                let answer = format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                stream.write_all(answer.as_bytes()).unwrap();
            }
        });
        (base, seen)
    }

    fn gemini(base: &str) -> Gemini {
        Gemini::new(base, Box::new(|| Some("the-key".to_string())))
    }

    #[test]
    fn the_title_is_enough_for_a_song_it_knows() {
        let (base, seen) = serve(vec![(200, reply(KNOWN))]);
        let song = gemini(&base).identify(&job(Some(200))).unwrap();
        assert_eq!(song, Song { title: "晴る".into(), artist: "ヨルシカ".into() });
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert!(seen[0].to_ascii_lowercase().contains("x-goog-api-key: the-key"));
        assert!(!seen[0].lines().next().unwrap().contains("the-key"), "the key stays out of the address");
        assert!(seen[0].contains("【MMD】Haru") && seen[0].contains("Someone"));
        assert!(!seen[0].contains("fileData"));
    }

    #[test]
    fn an_unknown_title_gets_the_video_watched_with_its_title() {
        let (base, seen) = serve(vec![(200, reply(UNKNOWN)), (200, reply(KNOWN))]);
        assert!(gemini(&base).identify(&job(Some(200))).is_some());
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert!(seen[1].contains("https://www.youtube.com/watch?v=aaaaaaaaaaa"));
        assert!(seen[1].contains("【MMD】Haru"));
    }

    #[test]
    fn long_or_unmeasured_videos_are_not_watched() {
        for duration in [Some(MAX_WATCH_S + 1), None] {
            let (base, seen) = serve(vec![(200, reply(UNKNOWN))]);
            assert_eq!(gemini(&base).identify(&job(duration)), None);
            assert_eq!(seen.lock().unwrap().len(), 1);
        }
    }

    #[test]
    fn a_failure_is_not_retried_by_watching() {
        for failure in [(403, "{}".to_string()), (200, "not json".to_string()), (200, "{\"candidates\":[]}".to_string())] {
            let (base, seen) = serve(vec![failure]);
            assert_eq!(gemini(&base).identify(&job(Some(200))), None);
            assert_eq!(seen.lock().unwrap().len(), 1);
        }
    }

    #[test]
    fn without_a_key_nothing_is_sent() {
        let gemini = Gemini::new("http://127.0.0.1:9", Box::new(|| None));
        assert_eq!(gemini.identify(&job(Some(200))), None);
    }

    #[test]
    fn unusable_names_are_not_songs() {
        for answer in [
            r#"{"known":true,"title":"","artist":"A"}"#,
            r#"{"known":true,"title":"T","artist":"  "}"#,
            r#"{"known":true,"title":"Unknown","artist":"A"}"#,
            r#"{"known":true,"title":"T\nU","artist":"A"}"#,
            r#"{"known":false,"title":"T","artist":"A"}"#,
        ] {
            assert_eq!(read_answer(&reply(answer)), Ok(None), "{answer}");
        }
        let long = format!(r#"{{"known":true,"title":"{}","artist":"A"}}"#, "x".repeat(MAX_NAME + 1));
        assert_eq!(read_answer(&reply(&long)), Ok(None));
        assert_eq!(read_answer(&reply(r#"{"known":true,"title":" T ","artist":"A"}"#)), Ok(Some(Song { title: "T".into(), artist: "A".into() })));
    }

    #[test]
    fn the_saved_key_comes_before_the_environments() {
        assert_eq!(api_key(" saved ", Some("env".into())).as_deref(), Some("saved"));
        assert_eq!(api_key("  ", Some(" env ".into())).as_deref(), Some("env"));
        assert_eq!(api_key("", Some(" ".into())), None);
        assert_eq!(api_key("", None), None);
    }

    /// The real Gemini on one video's title: run with GEMINI_API_KEY and
    /// LIVE_TITLES (a file of `title|channel|id|seconds` lines) and --ignored.
    #[test]
    #[ignore]
    fn the_real_gemini_names_songs() {
        let gemini = Gemini::official(Box::new(|| std::env::var("GEMINI_API_KEY").ok()));
        for line in std::fs::read_to_string(std::env::var("LIVE_TITLES").unwrap()).unwrap().lines() {
            let fields: Vec<&str> = line.split('|').collect();
            let mut video = job(fields[3].parse().ok());
            video.title = fields[0].into();
            video.channel = fields[1].into();
            video.video_id = fields[2].into();
            eprintln!("{} => {:?}", video.title, gemini.identify(&video));
        }
    }
}
