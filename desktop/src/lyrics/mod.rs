//! Lyrics for the songs in the library: found in the files or on LRCLIB,
//! kept in the app's cache, looked up in the background.

pub mod cache;
pub mod find;
pub mod lrclib;
pub mod names;
pub mod netease;
pub mod http;
pub mod pass;
pub mod sidecar;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use music_core::Track;
use music_core::lyrics::Lyrics;

use crate::aliases::{Alias, AliasBook};
use netease::Netease;
use sidecar::{SidecarSweep, Sidecars};

use crate::recognize::shazam::{self, Shazam};
use crate::recognize::{Parts, Recognize, Recognizer};
use crate::timing::Engine;
use crate::timing::timer::{self, Timer};

pub use cache::{LyricsCache, file_stamp};
pub use find::{Tried, find, without_times};
pub use lrclib::{Clock, Found, LookupError, Lrclib, Source, SystemClock, TrackInfo, search_or_text, to_lyrics};
pub use pass::{Finder, LyricsPass, Progress};

/// Where lyrics are looked up.
pub const LRCLIB: &str = "https://lrclib.net";
/// Where synced lyrics LRCLIB lacks are looked up.
pub const NETEASE: &str = "https://music.163.com";
/// Shazam, for songs still without lyrics.
pub const SHAZAM: &str = "https://amp.shazam.com";

/// The app's lyrics: the cache, the services' clients, the aliases lookups
/// try, the NetEase switch and the background pass.
pub struct Lyricist {
    pub cache: Arc<Mutex<LyricsCache>>,
    pub client: Arc<Lrclib>,
    pub netease: Arc<Netease>,
    pub aliases: Arc<RwLock<AliasBook>>,
    pub netease_on: Arc<AtomicBool>,
    /// The `.lrc` files beside the songs, and the sweep that writes them.
    pub sidecars: Arc<Sidecars>,
    pub sweep: SidecarSweep,
    pub pass: LyricsPass,
    /// Songs still without lyrics, recognized from their audio.
    pub recognizer: Recognizer,
    /// Plain lyrics timed on this PC: the models, and the pass that uses them.
    pub engine: Arc<Engine>,
    pub timer: Timer,
}

/// Lookups on LRCLIB (and NetEase while its switch is on) with the aliases of the moment.
pub struct Lookup {
    pub client: Arc<Lrclib>,
    pub netease: Arc<Netease>,
    pub aliases: Arc<RwLock<AliasBook>>,
    pub netease_on: Arc<AtomicBool>,
}

impl Lookup {
    /// The aliases now, so that no lock is held across requests.
    pub fn book(&self) -> AliasBook {
        self.aliases.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// NetEase, when its switch is on.
    pub fn netease(&self) -> Option<&Netease> {
        self.netease_on.load(Ordering::Relaxed).then_some(self.netease.as_ref())
    }
}

impl Finder for Lookup {
    fn find(&self, t: &TrackInfo, tried: Tried) -> Result<(Lyrics, Option<Source>), LookupError> {
        find(&self.client, self.netease(), t, &self.book(), tried)
    }
}

impl Lyricist {
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        cache_file: &Path,
        base_url: &str,
        netease_url: &str,
        shazam_url: &str,
        models_dir: &Path,
        aliases: Vec<Alias>,
        on_progress: Box<dyn Fn(Progress) + Send + Sync>,
        on_found: Arc<dyn Fn(&Path) + Send + Sync>,
        on_files: Box<dyn Fn(usize, usize) + Send>,
        on_recognized: Box<dyn Fn(usize, usize) + Send + Sync>,
        on_timing: Box<dyn Fn(usize, usize, usize) + Send + Sync>,
    ) -> Lyricist {
        let sidecars = Sidecars::new();
        let mut loaded = LyricsCache::load(cache_file);
        loaded.set_sidecars(Arc::clone(&sidecars));
        let cache = Arc::new(Mutex::new(loaded));
        let client = Arc::new(Lrclib::new(base_url, Arc::new(SystemClock)));
        let netease = Arc::new(Netease::new(netease_url, Arc::new(SystemClock)));
        let aliases = Arc::new(RwLock::new(AliasBook::new(&aliases)));
        let netease_on = Arc::new(AtomicBool::new(true));
        let finder = Lookup {
            client: Arc::clone(&client),
            netease: Arc::clone(&netease),
            aliases: Arc::clone(&aliases),
            netease_on: Arc::clone(&netease_on),
        };
        let finder = Arc::new(finder);
        let found = Arc::clone(&on_found);
        let pass = LyricsPass::start(
            Arc::clone(&cache),
            finder.clone(),
            Arc::new(SystemClock),
            on_progress,
            Box::new(move |path| found(path)),
        );
        let sweep = SidecarSweep::start(Arc::clone(&cache), Arc::clone(&sidecars), on_files);
        let shazam = Shazam::new(shazam_url, Arc::new(SystemClock));
        // A file that can't be decoded is a song that can't be recognized.
        let recognize: Recognize = Arc::new(move |t: &TrackInfo| match crate::audio16k::snippets_16k(&t.path, t.duration_ms) {
            Ok(snippets) => shazam::recognize(&shazam, &snippets),
            Err(_) => Ok(None),
        });
        let recognizer = Recognizer::start(Parts {
            cache: Arc::clone(&cache),
            finder,
            recognize,
            pass_idle: pass.idle(),
            in_flight: Arc::clone(pass.in_flight()),
            clock: Arc::new(SystemClock),
            stat: Box::new(file_stamp),
            on_found: Box::new({
                let found = Arc::clone(&on_found);
                move |path| found(path)
            }),
            on_progress: on_recognized,
        });
        let engine = Arc::new(Engine::new(models_dir.to_path_buf()));
        let timing = Arc::clone(&engine);
        let timer = Timer::start(timer::Parts {
            cache: Arc::clone(&cache),
            time: Arc::new(move |path, lines| timing.time(path, lines)),
            // After the lookups, and never while the person's Time automatically waits.
            pass_idle: {
                let (lookups_done, engine) = (pass.idle(), Arc::clone(&engine));
                Arc::new(move || lookups_done() && !engine.wanted())
            },
            in_flight: Arc::clone(pass.in_flight()),
            clock: Arc::new(SystemClock),
            stat: Box::new(file_stamp),
            on_timed: Box::new(move |path| on_found(path)),
            on_progress: on_timing,
            on_idle: {
                let engine = Arc::clone(&engine);
                Box::new(move || engine.unload())
            },
        });
        Lyricist { cache, client, netease, aliases, netease_on, sidecars, sweep, pass, recognizer, engine, timer }
    }
}

/// A lyrics file's text: UTF-8 (with or without a byte-order mark), or
/// UTF-16 with one; `None` for anything else.
pub fn decode_text(bytes: &[u8]) -> Option<String> {
    let utf16 = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let (pairs, odd) = rest.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|&pair| unit(pair)).collect();
        odd.is_empty().then(|| String::from_utf16(&units).ok()).flatten()
    };
    match bytes {
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => String::from_utf8(bytes.to_vec()).ok(),
    }
}

/// What a lookup needs from a library track.
pub fn track_info(track: &Track) -> TrackInfo {
    TrackInfo {
        path: track.path.clone(),
        title: track.meta.title.clone(),
        artist: track.meta.artist.clone(),
        album: track.meta.album.clone(),
        duration_ms: track.meta.duration_ms,
    }
}

/// Test helpers: a clock that doesn't wait and a scripted HTTP server.
#[cfg(test)]
pub(crate) mod testing {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::Duration;

    use std::path::PathBuf;

    use super::Clock;
    use crate::aliases::{Alias, AliasBook};

    /// A clock whose `sleep` returns at once and moves the time on.
    #[derive(Default)]
    pub struct FakeClock {
        now_ms: AtomicU64,
        sleeps: Mutex<Vec<Duration>>,
    }

    impl FakeClock {
        pub fn new() -> Arc<FakeClock> {
            Arc::new(FakeClock { now_ms: AtomicU64::new(1_000_000), ..Default::default() })
        }

        pub fn sleeps(&self) -> Vec<Duration> {
            self.sleeps.lock().unwrap().clone()
        }

        pub fn advance(&self, d: Duration) {
            self.now_ms.fetch_add(d.as_millis() as u64, Ordering::SeqCst);
        }
    }

    impl Clock for FakeClock {
        fn now_ms(&self) -> u64 {
            self.now_ms.load(Ordering::SeqCst)
        }

        fn sleep(&self, d: Duration) {
            self.sleeps.lock().unwrap().push(d);
            self.advance(d);
        }
    }

    pub fn track(title: &str, duration_ms: Option<u64>) -> super::TrackInfo {
        super::TrackInfo {
            path: PathBuf::from("Z:/does/not/exist.flac"),
            title: title.into(),
            artist: Some("Artist".into()),
            album: Some("Album".into()),
            duration_ms,
        }
    }

    pub fn hit(id: u64, duration: f64, synced: bool) -> String {
        let lyrics = if synced {
            r#""plainLyrics":"A","syncedLyrics":"[00:01.00]A""#
        } else {
            r#""plainLyrics":"A","syncedLyrics":null"#
        };
        let names = r#""trackName":"Song","artistName":"Artist","albumName":"Album""#;
        let head = format!(r#""id":{id},{names}"#);
        format!(r#"{{{head},"duration":{duration},"instrumental":false,{lyrics}}}"#)
    }

    /// An LRCLIB entry with these names and two lines ("A", "B"), synced or not.
    pub fn named(id: u64, title: &str, artist: &str, duration: f64, synced: bool) -> String {
        let synced = if synced { r#""[00:01.00]A\n[00:02.00]B""# } else { "null" };
        let names = format!(r#""trackName":"{title}","artistName":"{artist}","albumName":null"#);
        let lyrics = format!(r#""plainLyrics":"A\nB","syncedLyrics":{synced}"#);
        format!(r#"{{"id":{id},{names},"duration":{duration},"instrumental":false,{lyrics}}}"#)
    }

    pub fn named_track(title: &str, artist: &str, duration_ms: u64) -> super::TrackInfo {
        super::TrackInfo { artist: Some(artist.into()), album: None, ..track(title, Some(duration_ms)) }
    }

    pub fn yorushika_book() -> AliasBook {
        let row = |en: &str, kr: &str, jp: &str| Alias { en: Some(en.into()), kr: Some(kr.into()), jp: Some(jp.into()) };
        AliasBook::new(&[row("Yorushika", "요루시카", "ヨルシカ"), row("Snow Country", "설국", "雪国")])
    }

    pub fn list(entries: &[String]) -> (u16, String) {
        (200, format!("[{}]", entries.join(",")))
    }

    /// An LRCLIB entry flagged instrumental.
    pub fn instrumental(id: u64, title: &str, artist: &str, duration: f64) -> String {
        let names = format!(r#""trackName":"{title}","artistName":"{artist}","albumName":null"#);
        format!(r#"{{"id":{id},{names},"duration":{duration},"instrumental":true,"plainLyrics":null,"syncedLyrics":null}}"#)
    }

    /// An HTTP server answering requests in order with `responses` (status,
    /// JSON body), then closing. Returns its base URL and the requests seen
    /// (request line and headers).
    pub fn fake_server(responses: Vec<(u16, String)>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        thread::spawn(move || {
            for (status, body) in responses {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut request = Vec::new();
                let mut buf = [0u8; 4096];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => request.extend_from_slice(&buf[..n]),
                    }
                }
                // A POST's body, as long as its Content-Length says.
                let text = String::from_utf8_lossy(&request).to_lowercase();
                let length = text.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse::<usize>().ok());
                let head_len = request.windows(4).position(|w| w == b"\r\n\r\n").map_or(request.len(), |i| i + 4);
                while length.is_some_and(|want| request.len() < head_len + want) {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => request.extend_from_slice(&buf[..n]),
                    }
                }
                log.lock().unwrap().push(String::from_utf8_lossy(&request).into_owned());
                let head = format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n");
                let length = body.len();
                let tail = format!("Content-Length: {length}\r\nConnection: close\r\n\r\n{body}");
                let reply = format!("{head}{tail}");
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        (url, seen)
    }
}

#[cfg(test)]
mod decode_tests {
    use super::decode_text;

    #[test]
    fn text_files_decode_as_utf8_or_utf16_with_a_mark() {
        assert_eq!(decode_text(b"[00:01.00]A").as_deref(), Some("[00:01.00]A"));
        assert_eq!(decode_text(b"\xef\xbb\xbf[00:01.00]A").as_deref(), Some("[00:01.00]A"));
        assert_eq!(decode_text(&[0xff, 0xfe, 0x00, 0xac]).as_deref(), Some("가"));
        assert_eq!(decode_text(&[0xfe, 0xff, 0xac, 0x00]).as_deref(), Some("가"));
        assert_eq!(decode_text(&[0xff, 0xfe]).as_deref(), Some(""));
        assert_eq!(decode_text(&[0x82, 0xa0]), None, "Shift-JIS");
    }
}
