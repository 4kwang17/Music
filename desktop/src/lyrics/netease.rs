//! Lyrics from NetEase Cloud Music (music.163.com), asked when LRCLIB has
//! no synced lyrics for a song. Its API is unofficial and needs no account.

use std::sync::Arc;

use serde::Deserialize;

use super::http::Http;
use super::lrclib::{Clock, LookupError};

/// Lines that credit people rather than being sung: one of these, then `:` or `：`.
const CREDIT_LABELS: &[&str] = &[
    "作词", "作曲", "编曲", "制作人", "作詞", "編曲", "混音", "母带", "和声", "和聲", "吉他", "贝斯", "鼓", "弦乐", "录音",
    "监制", "出品", "制作", "词", "曲", "작사", "작곡", "편곡", "OP", "SP", "Lyrics", "Lyricist", "Composer", "Arranger",
    "Producer", "Mixing", "Mastering",
];
/// A credit's label part (before the colon) is at most this many characters: `作词/作曲`, `lyrics by`.
const CREDIT_LABEL_CHARS: usize = 16;

/// One song in a NetEase search.
#[derive(Clone, Debug, PartialEq)]
pub struct NeteaseSong {
    pub id: u64,
    pub name: String,
    pub artists: Vec<String>,
    pub duration_ms: Option<u64>,
}

#[derive(Deserialize)]
struct SearchAnswer {
    result: Option<SearchResult>,
}

#[derive(Deserialize)]
struct SearchResult {
    #[serde(default)]
    songs: Vec<SongJson>,
}

#[derive(Deserialize)]
struct SongJson {
    id: u64,
    #[serde(default, deserialize_with = "or_empty")]
    name: String,
    #[serde(default)]
    artists: Vec<ArtistJson>,
    duration: Option<u64>,
}

#[derive(Deserialize)]
struct ArtistJson {
    #[serde(default, deserialize_with = "or_empty")]
    name: String,
}

/// A name, or empty when NetEase sends null: one odd song doesn't spoil a search.
fn or_empty<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}

#[derive(Deserialize)]
struct LyricAnswer {
    lrc: Option<LrcJson>,
}

#[derive(Deserialize)]
struct LrcJson {
    lyric: Option<String>,
}

/// A NetEase client; every request waits until a second after the previous one.
pub struct Netease {
    http: Http,
}

impl Netease {
    pub fn new(base_url: &str, clock: Arc<dyn Clock>) -> Netease {
        Netease { http: Http::new(base_url, clock, vec![("Referer", "https://music.163.com/".to_string())]) }
    }

    /// Songs for a free-text search; none when NetEase refuses the query or answers oddly.
    pub fn search(&self, text: &str) -> Result<Vec<NeteaseSong>, LookupError> {
        let query = [("s", text.to_string()), ("type", "1".to_string()), ("limit", "10".to_string())];
        match self.http.request("/api/search/get", &query)? {
            (200, body) => {
                let songs = serde_json::from_str::<SearchAnswer>(&body).ok().and_then(|a| a.result).map(|r| r.songs);
                Ok(songs.unwrap_or_default().into_iter().map(NeteaseSong::from).collect())
            }
            (status, _) if (400..500).contains(&status) && status != 429 => Ok(Vec::new()),
            (status, _) => Err(LookupError::Server(status)),
        }
    }

    /// A song's LRC text, if NetEase has lyrics for it.
    pub fn lyric(&self, id: u64) -> Result<Option<String>, LookupError> {
        let query = [("id", id.to_string()), ("lv", "1".to_string())];
        match self.http.request("/api/song/lyric", &query)? {
            (200, body) => Ok(serde_json::from_str::<LyricAnswer>(&body).ok().and_then(|a| a.lrc).and_then(|l| l.lyric)),
            (status, _) if (400..500).contains(&status) && status != 429 => Ok(None),
            (status, _) => Err(LookupError::Server(status)),
        }
    }
}

impl From<SongJson> for NeteaseSong {
    fn from(song: SongJson) -> NeteaseSong {
        NeteaseSong {
            id: song.id,
            name: song.name,
            artists: song.artists.into_iter().map(|a| a.name).collect(),
            duration_ms: song.duration,
        }
    }
}

/// `lrc` without the lines crediting the lyricist, composer and others.
pub fn clean_credits(lrc: &str) -> String {
    let is_credit = |line: &str| {
        let mut text = line.trim_start();
        while let Some(rest) = text.strip_prefix('[').and_then(|r| r.split_once(']')).map(|(_, rest)| rest) {
            text = rest.trim_start();
        }
        // "作词 : X", "작곡/편곡：Y", "lyrics by: Z": a short label part holding a label, then a colon.
        let Some((label_part, _)) = text.split_once([':', '：']) else { return false };
        let label_part = label_part.trim().to_lowercase();
        if label_part.chars().count() > CREDIT_LABEL_CHARS {
            return false;
        }
        // English labels as whole words ("hope" isn't "op"); others anywhere in the label part.
        let words: Vec<&str> = label_part.split(|c: char| c.is_whitespace() || "/&,、・".contains(c)).collect();
        CREDIT_LABELS.iter().map(|label| label.to_lowercase()).any(|label| {
            if label.is_ascii() { words.contains(&label.as_str()) } else { label_part.contains(&label) }
        })
    };
    lrc.lines().filter(|line| !is_credit(line)).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::lyrics::testing::{FakeClock, fake_server};

    const SEARCH: &str = r#"{"result":{"songs":[{"id":1393207315,"name":"고래","artists":[{"name":"AKMU"}],"duration":199000}]},"code":200}"#;

    #[test]
    fn search_reads_names_artists_and_lengths() {
        let (url, requests) = fake_server(vec![(200, SEARCH.into())]);
        let songs = Netease::new(&url, FakeClock::new()).search("AKMU 고래").unwrap();
        let want = NeteaseSong { id: 1393207315, name: "고래".into(), artists: vec!["AKMU".into()], duration_ms: Some(199_000) };
        assert_eq!(songs, vec![want]);
        let request = requests.lock().unwrap()[0].clone();
        assert!(request.starts_with("GET /api/search/get?"), "{request}");
        for part in ["type=1", "limit=10", "%EA%B3%A0%EB%9E%98"] {
            assert!(request.contains(part), "{part} in {request}");
        }
        let lower = request.to_lowercase();
        assert!(lower.contains("referer: https://music.163.com/"), "{request}");
        assert!(lower.contains(&format!("user-agent: {}", crate::lyrics::lrclib::user_agent()).to_lowercase()), "{request}");
    }

    #[test]
    fn search_without_songs_or_refused_is_empty() {
        let answers = vec![(200, r#"{"result":{},"code":200}"#.into()), (400, "{}".into()), (500, "{}".into())];
        let (url, _) = fake_server(answers);
        let client = Netease::new(&url, FakeClock::new());
        assert_eq!(client.search("x"), Ok(Vec::new()));
        assert_eq!(client.search("x"), Ok(Vec::new()));
        assert_eq!(client.search("x"), Err(LookupError::Server(500)));
    }

    #[test]
    fn lyric_returns_the_lrc_text() {
        let lyric = r#"{"lrc":{"lyric":"[00:00.00] 作词 : 李灿赫\n[00:19.20]고래야"},"code":200}"#;
        let (url, requests) = fake_server(vec![(200, lyric.into()), (200, r#"{"code":200}"#.into())]);
        let client = Netease::new(&url, FakeClock::new());
        assert_eq!(client.lyric(7).unwrap().as_deref(), Some("[00:00.00] 作词 : 李灿赫\n[00:19.20]고래야"));
        assert_eq!(client.lyric(7), Ok(None));
        let request = requests.lock().unwrap()[0].clone();
        assert!(request.starts_with("GET /api/song/lyric?") && request.contains("id=7") && request.contains("lv=1"), "{request}");
    }

    #[test]
    fn requests_are_a_second_apart_and_busy_is_retried_once() {
        let answers = vec![(503, "{}".into()), (200, SEARCH.into()), (200, SEARCH.into())];
        let (url, requests) = fake_server(answers);
        let clock = FakeClock::new();
        let client = Netease::new(&url, clock.clone());
        assert_eq!(client.search("a").unwrap().len(), 1);
        assert_eq!(client.search("b").unwrap().len(), 1);
        assert_eq!(requests.lock().unwrap().len(), 3);
        assert!(clock.sleeps().contains(&Duration::from_secs(2)), "{:?}", clock.sleeps());
    }

    #[test]
    fn credits_are_dropped_and_lyrics_kept() {
        let lrc = "[00:00.00] 作词 : 李灿赫\n[00:01.00]作曲：X\n[00:02.00] Lyricist: Y\n[00:19.20]고래야\n[00:30.00]Love: me";
        assert_eq!(clean_credits(lrc), "[00:19.20]고래야\n[00:30.00]Love: me");
    }

    #[test]
    fn korean_and_combined_credits_are_dropped() {
        let lrc = "[00:00.00] 작사 : A\n[00:00.50]작곡/편곡：B\n[00:01.00] 作词/作曲 : C\n[00:01.50]lyrics by: D\n[00:20.00]고래야\n[00:30.00]Love: me";
        assert_eq!(clean_credits(lrc), "[00:20.00]고래야\n[00:30.00]Love: me");
    }

    #[test]
    fn a_song_without_a_name_does_not_spoil_the_search() {
        let body = r#"{"result":{"songs":[{"id":1,"name":null,"artists":[{"name":null}],"duration":1000},{"id":2,"name":"고래","artists":[{"name":"AKMU"}],"duration":199000}]},"code":200}"#;
        let (url, _) = fake_server(vec![(200, body.into())]);
        let songs = Netease::new(&url, FakeClock::new()).search("x").unwrap();
        assert_eq!(songs.iter().map(|s| s.id).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(songs[1].name, "고래");
    }

    #[test]
    fn english_labels_count_only_as_whole_words() {
        let lrc = "[00:10.00]I hope: you know
[00:12.00]Stop: go
[00:14.00]OP: someone";
        assert_eq!(clean_credits(lrc), "[00:10.00]I hope: you know
[00:12.00]Stop: go");
    }
}
