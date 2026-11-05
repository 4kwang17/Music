use std::fs;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use music_core::{Library, Track, TrackId, TrackMeta};
use ureq::Agent;

use super::*;

const CODE: &str = "123456";
const TOKEN: &str = "a-long-random-token";

struct FakeSource {
    library: Mutex<Arc<Library>>,
    playlists: Vec<(String, Vec<TrackId>)>,
}

impl Source for FakeSource {
    fn library(&self) -> Arc<Library> {
        self.library.lock().unwrap().clone()
    }
    fn scanning(&self) -> bool {
        false
    }
    fn playlists(&self) -> Vec<(String, Vec<TrackId>)> {
        self.playlists.clone()
    }
    fn access(&self) -> Access {
        Access { code: CODE.into(), token: TOKEN.into() }
    }
}

fn track(id: TrackId, path: PathBuf, title: &str) -> Track {
    Track {
        id,
        path,
        folder: String::new(),
        meta: TrackMeta { title: title.into(), ..TrackMeta::default() },
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    server: Server,
    url: String,
    agent: Agent,
}

impl Fixture {
    fn get(&self, path: &str) -> ureq::http::Response<ureq::Body> {
        self.agent.get(format!("{}{path}", self.url)).call().unwrap()
    }

    fn signed_in_get(&self, path: &str) -> ureq::http::Response<ureq::Body> {
        self.agent.get(format!("{}{path}", self.url)).header("Cookie", format!("{COOKIE}={TOKEN}")).call().unwrap()
    }

    fn ranged(&self, path: &str, range: &str) -> ureq::http::Response<ureq::Body> {
        let request = self.agent.get(format!("{}{path}", self.url));
        request.header("Cookie", format!("{COOKIE}={TOKEN}")).header("Range", range).call().unwrap()
    }

    fn sign_in(&self, code: &str) -> ureq::http::Response<ureq::Body> {
        let body = serde_json::json!({ "code": code }).to_string();
        self.agent.post(format!("{}/api/sign-in", self.url)).send(&body).unwrap()
    }

    fn library(&self) -> serde_json::Value {
        let mut response = self.signed_in_get("/api/library");
        assert_eq!(response.status(), 200);
        serde_json::from_slice(&response.body_mut().read_to_vec().unwrap()).unwrap()
    }

    /// The address id of the song called `title`.
    fn id_of(&self, title: &str) -> String {
        let library = self.library();
        let tracks = library["tracks"].as_array().unwrap();
        let found = tracks.iter().find(|t| t["title"] == title).unwrap();
        found["id"].as_str().unwrap().to_string()
    }
}

/// A host of two songs: `a.flac` (ten known bytes, a cover beside it, in a
/// folder of its own) and `b.mp3`, on any free port.
fn host() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let album = dir.path().join("album");
    fs::create_dir(&album).unwrap();
    fs::write(album.join("a.flac"), b"0123456789").unwrap();
    fs::write(album.join("cover.jpg"), b"not really a jpeg").unwrap();
    fs::write(dir.path().join("b.mp3"), b"mp3").unwrap();
    let library = Library {
        root: dir.path().to_path_buf(),
        tracks: vec![track(0, album.join("a.flac"), "Song A"), track(1, dir.path().join("b.mp3"), "Song B")],
    };
    let source = FakeSource {
        library: Mutex::new(Arc::new(library)),
        playlists: vec![("Mix".into(), vec![1, 99, 0])],
    };
    let server = Server::start(Arc::new(source), 0..=0).unwrap();
    let url = format!("http://127.0.0.1:{}", server.port());
    let agent = Agent::config_builder().http_status_as_error(false).build().new_agent();
    Fixture { _dir: dir, server, url, agent }
}

fn text(mut response: ureq::http::Response<ureq::Body>) -> String {
    response.body_mut().read_to_string().unwrap()
}

fn bytes(mut response: ureq::http::Response<ureq::Body>) -> Vec<u8> {
    response.body_mut().read_to_vec().unwrap()
}

fn header(response: &ureq::http::Response<ureq::Body>, name: &str) -> String {
    response.headers().get(name).map(|v| v.to_str().unwrap().to_string()).unwrap_or_default()
}

#[test]
fn the_page_opens_without_a_code() {
    let host = host();
    let page = host.get("/");
    assert_eq!(page.status(), 200);
    assert!(header(&page, "content-type").starts_with("text/html"));
    assert!(text(page).contains("Music Player"));
    for (path, kind) in [("/app.js", "text/javascript"), ("/page.js", "text/javascript"), ("/groups.js", "text/javascript"), ("/format.js", "text/javascript"), ("/style.css", "text/css")] {
        let file = host.get(path);
        assert_eq!(file.status(), 200, "{path}");
        assert!(header(&file, "content-type").starts_with(kind), "{path}");
    }
}

#[test]
fn songs_need_the_code() {
    let host = host();
    let id = host.id_of("Song A");
    for path in ["/api/library".to_string(), format!("/audio/{id}"), format!("/cover/{id}")] {
        assert_eq!(host.get(&path).status(), 401, "{path}");
    }
    let wrong = host.agent.get(format!("{}/api/library", host.url)).header("Cookie", format!("{COOKIE}=guess")).call().unwrap();
    assert_eq!(wrong.status(), 401);
}

#[test]
fn the_right_code_signs_in_and_a_wrong_one_does_not() {
    let host = host();
    let wrong = host.sign_in("000000");
    assert_eq!(wrong.status(), 401);
    assert_eq!(header(&wrong, "set-cookie"), "");

    let right = host.sign_in(CODE);
    assert_eq!(right.status(), 204);
    let cookie = header(&right, "set-cookie");
    assert!(cookie.starts_with(&format!("{COOKIE}={TOKEN};")), "{cookie}");
    assert!(cookie.contains("HttpOnly"), "{cookie}");
    assert!(cookie.contains("SameSite=Strict"), "{cookie}");
    assert!(cookie.contains("Max-Age="), "{cookie}");
}

#[test]
fn too_many_wrong_codes_lock_signing_in_even_with_the_right_code() {
    let host = host();
    for _ in 0..MAX_WRONG_CODES {
        assert_eq!(host.sign_in("000000").status(), 401);
    }
    assert_eq!(host.sign_in(CODE).status(), 429);
}

#[test]
fn the_lock_lifts_after_a_while_and_the_right_code_clears_the_count() {
    let start = Instant::now();
    let mut attempts = Attempts::default();
    for _ in 0..MAX_WRONG_CODES - 1 {
        attempts.failed(start);
    }
    assert!(!attempts.locked(start));
    attempts.succeeded();
    attempts.failed(start);
    assert!(!attempts.locked(start));
    for _ in 0..MAX_WRONG_CODES - 1 {
        attempts.failed(start);
    }
    assert!(attempts.locked(start));
    assert!(attempts.locked(start + LOCK_TIME - Duration::from_secs(1)));
    assert!(!attempts.locked(start + LOCK_TIME));
}

#[test]
fn the_library_lists_songs_and_playlists_without_saying_where_files_are() {
    let host = host();
    let library = host.library();
    assert_eq!(library["scanning"], false);
    let tracks = library["tracks"].as_array().unwrap();
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0]["title"], "Song A");
    let playlists = library["playlists"].as_array().unwrap();
    assert_eq!(playlists[0]["name"], "Mix");
    // In the playlist's order, and a song no longer in the library is left out.
    let ids: Vec<_> = playlists[0]["tracks"].as_array().unwrap().iter().map(|id| id.as_str().unwrap()).collect();
    assert_eq!(ids, [host.id_of("Song B"), host.id_of("Song A")]);
    assert!(!library.to_string().contains(&host._dir.path().display().to_string()));
}

#[test]
fn a_song_keeps_its_address_when_a_rescan_renumbers_it() {
    let root = PathBuf::from("/music");
    let (one, two) = (root.join("a.flac"), root.join("b.flac"));
    assert_eq!(song_id(&root, &one), song_id(&root, &one));
    assert_ne!(song_id(&root, &one), song_id(&root, &two));
    assert_eq!(song_id(&root, &one).len(), 16);
    let before = Library { root: root.clone(), tracks: vec![track(0, one.clone(), "A"), track(1, two.clone(), "B")] };
    let after = Library { root: root.clone(), tracks: vec![track(0, two.clone(), "B"), track(1, one.clone(), "A")] };
    let id = song_id(&root, &one);
    assert_eq!(find_song(&before, &id).unwrap().path, one);
    assert_eq!(find_song(&after, &id).unwrap().path, one);
    assert!(find_song(&after, "0000000000000000").is_none());
}

#[test]
fn a_song_streams_whole_with_its_type() {
    let host = host();
    let id = host.id_of("Song A");
    let song = host.signed_in_get(&format!("/audio/{id}"));
    assert_eq!(song.status(), 200);
    assert_eq!(header(&song, "content-type"), "audio/flac");
    assert_eq!(header(&song, "accept-ranges"), "bytes");
    assert_eq!(bytes(song), b"0123456789");
}

#[test]
fn a_range_of_a_song_is_served_exactly_as_asked() {
    let host = host();
    let id = host.id_of("Song A");
    let part = host.ranged(&format!("/audio/{id}"), "bytes=2-5");
    assert_eq!(part.status(), 206);
    assert_eq!(header(&part, "content-range"), "bytes 2-5/10");
    assert_eq!(bytes(part), b"2345");
    let rest = host.ranged(&format!("/audio/{id}"), "bytes=8-");
    assert_eq!(header(&rest, "content-range"), "bytes 8-9/10");
    assert_eq!(bytes(rest), b"89");
}

#[test]
fn a_range_outside_the_song_is_416() {
    let host = host();
    let id = host.id_of("Song A");
    let response = host.ranged(&format!("/audio/{id}"), "bytes=50-60");
    assert_eq!(response.status(), 416);
    assert_eq!(header(&response, "content-range"), "bytes */10");
}

#[test]
fn only_songs_in_the_library_can_be_reached() {
    let host = host();
    for path in ["/audio/0000000000000000", "/audio/..%2f..%2f..%2fetc%2fpasswd", "/audio/../../etc/passwd", "/cover/nope", "/nothing"] {
        assert_eq!(host.signed_in_get(path).status(), 404, "{path}");
    }
}

#[test]
fn a_cover_is_served_when_the_song_has_one() {
    let host = host();
    let cover = host.signed_in_get(&format!("/cover/{}", host.id_of("Song A")));
    assert_eq!(cover.status(), 200);
    assert_eq!(bytes(cover), b"not really a jpeg");
}

#[test]
fn stopping_closes_the_port_and_the_same_port_can_start_again() {
    let host = host();
    let port = host.server.port();
    let source = FakeSource { library: Mutex::new(Arc::new(Library::default())), playlists: Vec::new() };
    let Fixture { server, url, agent, _dir } = host;
    drop(server);
    assert!(agent.get(format!("{url}/")).call().is_err());
    let again = Server::start(Arc::new(source), port..=port).unwrap();
    assert_eq!(again.port(), port);
    assert_eq!(agent.get(format!("{url}/")).call().unwrap().status(), 200);
}

#[test]
fn the_next_port_is_used_when_the_first_is_taken() {
    let taken = host();
    let port = taken.server.port();
    let source = FakeSource { library: Mutex::new(Arc::new(Library::default())), playlists: Vec::new() };
    let Some(next) = port.checked_add(1) else { return };
    let second = Server::start(Arc::new(source), port..=next).unwrap();
    assert_eq!(second.port(), next);
}

#[test]
fn a_song_being_sent_ends_when_hosting_stops() {
    let stop = Arc::new(AtomicBool::new(false));
    let mut reader = StopWhen { inner: &b"0123456789"[..], stop: Arc::clone(&stop) };
    let mut buffer = [0u8; 4];
    assert_eq!(reader.read(&mut buffer).unwrap(), 4);
    stop.store(true, Ordering::SeqCst);
    assert!(reader.read(&mut buffer).is_err());
}

#[test]
fn only_devices_on_the_home_network_are_answered() {
    let allowed = ["127.0.0.1", "192.168.1.20", "10.0.0.7", "172.16.5.1", "169.254.1.1", "::1", "fe80::1", "fd12::1", "::ffff:192.168.1.20"];
    for ip in allowed {
        assert!(on_home_network(ip.parse::<IpAddr>().unwrap()), "{ip}");
    }
    let refused = ["8.8.8.8", "172.32.0.1", "100.64.0.1", "2001:4860:4860::8888", "::ffff:8.8.8.8"];
    for ip in refused {
        assert!(!on_home_network(ip.parse::<IpAddr>().unwrap()), "{ip}");
    }
}

#[test]
fn songs_are_labelled_with_their_audio_type() {
    let expected = [
        ("a.mp3", "audio/mpeg"),
        ("a.FLAC", "audio/flac"),
        ("a.wav", "audio/wav"),
        ("a.ogg", "audio/ogg"),
        ("a.oga", "audio/ogg"),
        ("a.opus", "audio/ogg"),
        ("a.m4a", "audio/mp4"),
        ("a.mp4", "audio/mp4"),
        ("a.aac", "audio/aac"),
        ("a.unknown", "application/octet-stream"),
    ];
    for (file, kind) in expected {
        assert_eq!(audio_type(std::path::Path::new(file)), kind, "{file}");
    }
}

#[test]
fn new_access_is_a_six_digit_code_and_an_unguessable_token() {
    let one = Access::new();
    let two = Access::new();
    assert_eq!(one.code.len(), 6);
    assert!(one.code.bytes().all(|b| b.is_ascii_digit()));
    assert!(one.token.len() >= 32);
    assert_ne!(one.token, two.token);
}

#[test]
fn the_address_is_a_link_a_phone_can_open() {
    assert_eq!(address("192.168.1.20".parse().unwrap(), 8734), "http://192.168.1.20:8734");
}

#[test]
fn a_range_reads_as_first_and_last_byte() {
    assert_eq!(requested("bytes=10-19", 1000), Some((10, 19)));
    assert_eq!(requested("bytes=990-", 1000), Some((990, 999)));
    assert_eq!(requested("bytes=-5", 1000), Some((995, 999)));
    assert_eq!(requested("bytes=10-5000", 1000), Some((10, 999)));
    assert_eq!(requested("bytes=999999999-", 1000), None);
    assert_eq!(requested("bytes=20-10", 1000), None);
    assert_eq!(requested("items=0-1", 1000), None);
}
