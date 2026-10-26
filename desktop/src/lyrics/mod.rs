//! Lyrics for the songs in the library: found in the files or on LRCLIB,
//! kept in the app's cache, looked up in the background.

pub mod cache;
pub mod lrclib;
pub mod names;
pub mod netease;
pub mod http;
pub mod pass;

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use music_core::Track;
use music_core::lyrics::Lyrics;

use crate::aliases::{Alias, AliasBook};

pub use cache::{LyricsCache, file_stamp};
pub use lrclib::{Clock, Found, LookupError, Lrclib, Source, SystemClock, TrackInfo, find, search_or_text, to_lyrics};
pub use pass::{Finder, LyricsPass, Progress};

/// Where lyrics are looked up.
pub const LRCLIB: &str = "https://lrclib.net";

/// The app's lyrics: the cache, the LRCLIB client, the aliases lookups try
/// and the background pass.
pub struct Lyricist {
    pub cache: Arc<Mutex<LyricsCache>>,
    pub client: Arc<Lrclib>,
    pub aliases: Arc<RwLock<AliasBook>>,
    pub pass: LyricsPass,
}

/// Lookups on LRCLIB with the aliases of the moment.
pub struct LrclibFinder {
    pub client: Arc<Lrclib>,
    pub aliases: Arc<RwLock<AliasBook>>,
}

impl LrclibFinder {
    /// The aliases now, so that no lock is held across requests.
    pub fn book(&self) -> AliasBook {
        self.aliases.read().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl Finder for LrclibFinder {
    fn find(&self, t: &TrackInfo, again: bool) -> Result<(Lyrics, Option<Source>), LookupError> {
        find(&self.client, t, &self.book(), again)
    }
}

impl Lyricist {
    pub fn start(
        cache_file: &Path,
        base_url: &str,
        aliases: Vec<Alias>,
        on_progress: Box<dyn Fn(Progress) + Send + Sync>,
        on_found: Box<dyn Fn(&Path) + Send>,
    ) -> Lyricist {
        let cache = Arc::new(Mutex::new(LyricsCache::load(cache_file)));
        let client = Arc::new(Lrclib::new(base_url, Arc::new(SystemClock)));
        let aliases = Arc::new(RwLock::new(AliasBook::new(&aliases)));
        let finder = LrclibFinder { client: Arc::clone(&client), aliases: Arc::clone(&aliases) };
        let pass = LyricsPass::start(
            Arc::clone(&cache),
            Arc::new(finder),
            Arc::new(SystemClock),
            on_progress,
            on_found,
        );
        Lyricist { cache, client, aliases, pass }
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

    use super::Clock;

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
