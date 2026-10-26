//! Lyrics for the songs in the library: found in the files or on LRCLIB,
//! kept in the app's cache, looked up in the background.

pub mod cache;
pub mod lrclib;
pub mod names;
pub mod pass;

use std::path::Path;
use std::sync::{Arc, Mutex};

use music_core::Track;

pub use cache::{LyricsCache, file_stamp};
pub use lrclib::{Clock, Found, Lrclib, Source, SystemClock, TrackInfo, find, to_lyrics};
pub use pass::{LyricsPass, Progress};

/// Where lyrics are looked up.
pub const LRCLIB: &str = "https://lrclib.net";

/// The app's lyrics: the cache, the LRCLIB client and the background pass.
pub struct Lyricist {
    pub cache: Arc<Mutex<LyricsCache>>,
    pub client: Arc<Lrclib>,
    pub pass: LyricsPass,
}

impl Lyricist {
    pub fn start(
        cache_file: &Path,
        base_url: &str,
        on_progress: Box<dyn Fn(Progress) + Send + Sync>,
        on_found: Box<dyn Fn(&Path) + Send>,
    ) -> Lyricist {
        let cache = Arc::new(Mutex::new(LyricsCache::load(cache_file)));
        let client = Arc::new(Lrclib::new(base_url, Arc::new(SystemClock)));
        let pass = LyricsPass::start(
            Arc::clone(&cache),
            client.clone(),
            Arc::new(SystemClock),
            on_progress,
            on_found,
        );
        Lyricist { cache, client, pass }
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
