//! The web page that plays this library on phones and other devices on the
//! home network: the app serves the page (`web/`), the song list, covers and
//! the song files; the sound comes out of the device that opened the page.
//!
//! Off until turned on in Settings. It answers devices on the home network
//! only, and songs take a six-digit code shown in Settings; after that a
//! cookie remembers the device. Songs are reached by an id, never by a path.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use music_core::{Library, Track, TrackId, find_cover};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tiny_http::{Header, Method, Request, Response, ResponseBox};
use uuid::Uuid;


/// The ports tried, in order: the first is what a phone's bookmark expects.
pub const PORTS: RangeInclusive<u16> = 8734..=8743;
const COOKIE: &str = "music-player-access";
/// A year, in seconds: the device stays signed in until the code is replaced.
const COOKIE_AGE: u32 = 31_536_000;
/// Wrong codes before signing in locks, for [`LOCK_TIME`].
const MAX_WRONG_CODES: u32 = 5;
const LOCK_TIME: Duration = Duration::from_secs(60);

const PAGE: &str = include_str!("../../../desktop/web/index.html");
const APP_JS: &str = include_str!("../../../desktop/web/app.js");
const PAGE_JS: &str = include_str!("../../../desktop/web/page.js");
const STYLE: &str = include_str!("../../../desktop/web/style.css");
// The desktop app's own grouping and formats, so both show the same albums.
const GROUPS_JS: &str = include_str!("../../../desktop/ui/js/groups.js");
const FORMAT_JS: &str = include_str!("../../../desktop/ui/js/format.js");

/// The code a person types once on each device, and the secret its cookie then
/// holds. Replacing them signs every device out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Access {
    pub code: String,
    pub token: String,
}

impl Access {
    pub fn new() -> Access {
        let code = Uuid::new_v4().as_u128() % 1_000_000;
        Access { code: format!("{code:06}"), token: Uuid::new_v4().simple().to_string() }
    }
}

/// What the page shows, from the app.
pub trait Source: Send + Sync + 'static {
    fn library(&self) -> Arc<Library>;
    fn scanning(&self) -> bool;
    /// Each playlist's name and songs, in order.
    fn playlists(&self) -> Vec<(String, Vec<TrackId>)>;
    fn access(&self) -> Access;
}

/// The address of the page, as a phone opens it.
pub fn address(ip: IpAddr, port: u16) -> String {
    format!("http://{ip}:{port}")
}

/// This PC's address on the network it reaches the rest of the world through.
/// Connecting a UDP socket sends nothing; it only picks the way out.
pub fn local_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    Some(socket.local_addr().ok()?.ip()).filter(|ip| !ip.is_unspecified() && !ip.is_loopback())
}

/// A device on the home network, or this PC; never an address from the internet.
fn on_home_network(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

/// Stays the same across rescans, which number the songs anew: a phone's
/// queue goes on working.
fn song_id(root: &Path, path: &Path) -> String {
    let inside = path.strip_prefix(root).unwrap_or(path);
    let hash = Sha256::digest(inside.as_os_str().as_encoded_bytes());
    hash[..8].iter().map(|byte| format!("{byte:02x}")).collect()
}

fn find_song<'a>(library: &'a Library, id: &str) -> Option<&'a Track> {
    library.tracks.iter().find(|track| song_id(&library.root, &track.path) == id)
}

fn audio_type(file: &Path) -> &'static str {
    match file.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).as_deref() {
        Some("mp3") => "audio/mpeg",
        Some("flac") => "audio/flac",
        Some("wav") => "audio/wav",
        Some("ogg" | "oga" | "opus") => "audio/ogg",
        Some("m4a" | "mp4") => "audio/mp4",
        Some("aac") => "audio/aac",
        _ => "application/octet-stream",
    }
}

/// Wrong codes so far, and how long signing in is locked after too many.
#[derive(Default)]
struct Attempts {
    wrong: u32,
    locked_until: Option<Instant>,
}

impl Attempts {
    fn locked(&self, now: Instant) -> bool {
        self.locked_until.is_some_and(|until| now < until)
    }

    fn failed(&mut self, now: Instant) {
        self.wrong += 1;
        if self.wrong >= MAX_WRONG_CODES {
            self.wrong = 0;
            self.locked_until = Some(now + LOCK_TIME);
        }
    }

    fn succeeded(&mut self) {
        self.wrong = 0;
    }
}

/// A reader that fails once hosting has stopped, so a song being sent ends.
struct StopWhen<R> {
    inner: R,
    stop: Arc<AtomicBool>,
}

impl<R: Read> Read for StopWhen<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.stop.load(Ordering::SeqCst) {
            return Err(io::Error::other("hosting stopped"));
        }
        self.inner.read(buffer)
    }
}

fn header(name: &str, value: &str) -> Option<Header> {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).ok()
}

/// `response` with `headers`, closing the connection after it: a phone's next
/// request then finds out at once when hosting has stopped.
fn with_headers(response: ResponseBox, headers: &[(&str, &str)]) -> ResponseBox {
    let closing = [("Connection", "close"), ("X-Content-Type-Options", "nosniff")];
    headers.iter().chain(&closing).filter_map(|(name, value)| header(name, value)).fold(response, Response::with_header)
}

fn status(code: u16) -> ResponseBox {
    with_headers(Response::empty(code).boxed(), &[])
}

fn file(body: &'static str, kind: &str) -> ResponseBox {
    let headers = [
        ("Content-Type", kind),
        ("Cache-Control", "no-cache"),
        ("Content-Security-Policy", "default-src 'self'; frame-ancestors 'none'"),
    ];
    with_headers(Response::from_string(body).boxed(), &headers)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SongDto<'a> {
    id: String,
    title: &'a str,
    artist: Option<&'a str>,
    album: Option<&'a str>,
    album_artist: Option<&'a str>,
    track_no: Option<u32>,
    disc_no: Option<u32>,
    duration_ms: Option<u64>,
    genre: Option<&'a str>,
}

#[derive(Serialize)]
struct PlaylistDto {
    name: String,
    tracks: Vec<String>,
}

#[derive(Serialize)]
struct LibraryDto<'a> {
    scanning: bool,
    tracks: Vec<SongDto<'a>>,
    playlists: Vec<PlaylistDto>,
}

fn library_response(source: &dyn Source) -> ResponseBox {
    let library = source.library();
    let id_of = |track: &Track| song_id(&library.root, &track.path);
    let tracks = library.tracks.iter().map(|track| SongDto {
        id: id_of(track),
        title: &track.meta.title,
        artist: track.meta.artist.as_deref(),
        album: track.meta.album.as_deref(),
        album_artist: track.meta.album_artist.as_deref(),
        track_no: track.meta.track_no,
        disc_no: track.meta.disc_no,
        duration_ms: track.meta.duration_ms,
        genre: track.meta.genre.as_deref(),
    });
    let playlists = source.playlists().into_iter().map(|(name, ids)| PlaylistDto {
        name,
        tracks: ids.into_iter().filter_map(|id| library.get(id)).map(id_of).collect(),
    });
    let dto = LibraryDto { scanning: source.scanning(), tracks: tracks.collect(), playlists: playlists.collect() };
    match serde_json::to_vec(&dto) {
        Ok(json) => with_headers(
            Response::from_data(json).boxed(),
            &[("Content-Type", "application/json"), ("Cache-Control", "no-store")],
        ),
        Err(_) => status(500),
    }
}

/// The bytes `range` asks for in a file of `len` bytes (first and last,
/// inclusive), or None when it can't be satisfied. Only the first range of a
/// list is served.
fn requested(range: &str, len: u64) -> Option<(u64, u64)> {
    let spec = range.trim().strip_prefix("bytes=")?.split(',').next()?.trim();
    let (start, end) = spec.split_once('-')?;
    let (start, end) = match (start.trim(), end.trim()) {
        ("", suffix) => {
            let count: u64 = suffix.parse().ok().filter(|&n| n > 0)?;
            (len.saturating_sub(count), len.checked_sub(1)?)
        }
        (start, "") => (start.parse().ok()?, len.checked_sub(1)?),
        (start, end) => (start.parse().ok()?, end.parse::<u64>().ok()?.min(len.checked_sub(1)?)),
    };
    (start <= end && start < len).then_some((start, end))
}

/// A song's file, or the part of it `range` asks for, read as it's sent.
fn audio_response(track: &Track, range: Option<&str>, stop: &Arc<AtomicBool>) -> ResponseBox {
    let Ok(mut opened) = File::open(&track.path) else { return status(404) };
    let Ok(len) = opened.metadata().map(|m| m.len()) else { return status(404) };
    let kind = audio_type(&track.path);
    let common = [("Content-Type", kind), ("Accept-Ranges", "bytes"), ("Cache-Control", "no-cache")];
    let (code, start, count, content_range) = match range {
        Some(range) => match requested(range, len) {
            Some((start, end)) => (206, start, end - start + 1, Some(format!("bytes {start}-{end}/{len}"))),
            None => {
                let unsatisfiable = format!("bytes */{len}");
                let headers = [common[0], common[1], ("Content-Range", unsatisfiable.as_str())];
                return with_headers(Response::empty(416).boxed(), &headers);
            }
        },
        None => (200, 0, len, None),
    };
    if opened.seek(SeekFrom::Start(start)).is_err() {
        return status(500);
    }
    let body = StopWhen { inner: opened.take(count), stop: Arc::clone(stop) };
    let response = Response::new(code.into(), Vec::new(), Box::new(body) as Box<dyn Read + Send>, Some(count as usize), None);
    let with_range = content_range.as_deref().map(|value| ("Content-Range", value));
    let headers: Vec<_> = common.into_iter().chain(with_range).collect();
    with_headers(response, &headers)
}

fn cover_response(track: &Track) -> ResponseBox {
    match find_cover(&track.path) {
        Some(cover) => with_headers(
            Response::from_data(cover.data).boxed(),
            &[("Content-Type", &cover.mime), ("Cache-Control", "private, max-age=86400")],
        ),
        None => status(404),
    }
}

#[derive(Deserialize)]
struct SignIn {
    code: String,
}

/// The longest sign-in request read: a code fits many times over.
const SIGN_IN_LIMIT: u64 = 256;

struct Handler {
    source: Arc<dyn Source>,
    attempts: Mutex<Attempts>,
    stop: Arc<AtomicBool>,
}

impl Handler {
    fn signed_in(&self, request: &Request) -> bool {
        let token = self.source.access().token;
        request.headers().iter().filter(|h| h.field.equiv("Cookie")).any(|h| {
            h.value.as_str().split(';').any(|pair| pair.trim().split_once('=') == Some((COOKIE, token.as_str())))
        })
    }

    fn sign_in(&self, request: &mut Request) -> ResponseBox {
        let mut attempts = self.attempts.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if attempts.locked(now) {
            return status(429);
        }
        let mut body = String::new();
        let read = request.as_reader().take(SIGN_IN_LIMIT).read_to_string(&mut body);
        let code = read.ok().and_then(|_| serde_json::from_str::<SignIn>(&body).ok()).map(|s| s.code);
        let access = self.source.access();
        if code.as_deref().map(str::trim) != Some(access.code.as_str()) {
            attempts.failed(now);
            return status(401);
        }
        attempts.succeeded();
        let cookie = format!("{COOKIE}={}; Path=/; Max-Age={COOKIE_AGE}; HttpOnly; SameSite=Strict", access.token);
        with_headers(Response::empty(204).boxed(), &[("Set-Cookie", &cookie)])
    }

    fn respond(&self, request: &mut Request) -> ResponseBox {
        if !request.remote_addr().is_some_and(|peer: &SocketAddr| on_home_network(peer.ip())) {
            return status(403);
        }
        let url = request.url().to_string();
        let path = url.split(['?', '#']).next().unwrap_or_default();
        let method = request.method().clone();
        if method == Method::Post && path == "/api/sign-in" {
            return self.sign_in(request);
        }
        if method != Method::Get && method != Method::Head {
            return status(405);
        }
        match path {
            "/" => return file(PAGE, "text/html; charset=utf-8"),
            "/app.js" => return file(APP_JS, "text/javascript; charset=utf-8"),
            "/page.js" => return file(PAGE_JS, "text/javascript; charset=utf-8"),
            "/groups.js" => return file(GROUPS_JS, "text/javascript; charset=utf-8"),
            "/format.js" => return file(FORMAT_JS, "text/javascript; charset=utf-8"),
            "/style.css" => return file(STYLE, "text/css; charset=utf-8"),
            _ => {}
        }
        let private = path == "/api/library" || path.starts_with("/audio/") || path.starts_with("/cover/");
        if !private {
            return status(404);
        }
        if !self.signed_in(request) {
            return status(401);
        }
        if path == "/api/library" {
            return library_response(self.source.as_ref());
        }
        let library = self.source.library();
        if let Some(id) = path.strip_prefix("/audio/") {
            let range = request.headers().iter().find(|h| h.field.equiv("Range")).map(|h| h.value.to_string());
            return match find_song(&library, id) {
                Some(track) => audio_response(track, range.as_deref(), &self.stop),
                None => status(404),
            };
        }
        match path.strip_prefix("/cover/").and_then(|id| find_song(&library, id)) {
            Some(track) => cover_response(track),
            None => status(404),
        }
    }
}

/// The running web server; it stops when dropped.
pub struct Server {
    port: u16,
    http: Arc<tiny_http::Server>,
    stop: Arc<AtomicBool>,
    accepting: Option<JoinHandle<()>>,
}

impl Server {
    /// Listen on every network of this PC, on the first free port of `ports`.
    pub fn start(source: Arc<dyn Source>, ports: RangeInclusive<u16>) -> Result<Server, String> {
        let (http, port) = bind(ports)?;
        let http = Arc::new(http);
        let stop = Arc::new(AtomicBool::new(false));
        let handler = Arc::new(Handler { source, attempts: Mutex::default(), stop: Arc::clone(&stop) });
        let accepting = {
            let (http, stop) = (Arc::clone(&http), Arc::clone(&stop));
            thread::spawn(move || accept(&http, &stop, &handler))
        };
        Ok(Server { port, http, stop, accepting: Some(accepting) })
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.http.unblock();
        if let Some(accepting) = self.accepting.take() {
            let _ = accepting.join();
        }
    }
}

fn bind(ports: RangeInclusive<u16>) -> Result<(tiny_http::Server, u16), String> {
    let mut last = String::from("no port to listen on");
    for port in ports {
        match tiny_http::Server::http((Ipv4Addr::UNSPECIFIED, port)) {
            Ok(http) => {
                let port = http.server_addr().to_ip().map_or(port, |address| address.port());
                return Ok((http, port));
            }
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}

/// One thread per request: a song being sent mustn't hold up the rest.
fn accept(http: &tiny_http::Server, stop: &AtomicBool, handler: &Arc<Handler>) {
    while !stop.load(Ordering::SeqCst) {
        let Ok(mut request) = http.recv() else { return };
        let handler = Arc::clone(handler);
        thread::spawn(move || {
            let response = handler.respond(&mut request);
            let _ = request.respond(response);
        });
    }
}

pub mod control;

#[cfg(test)]
mod tests;
