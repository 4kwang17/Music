//! Serving a song's video to the window as `artwork://localhost/video/<track id>`,
//! in byte ranges so `<video>` can seek through files of any size without the
//! app reading them whole.
//!
//! WebKitGTK won't play a video from a custom scheme, so on Linux they come from
//! a server on this computer instead (`serve_locally`).

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use music_core::Library;
use percent_encoding::percent_decode_str;
use tauri::http::Response;

/// The most bytes one response carries; the window asks again for more.
pub const CHUNK: u64 = 4 * 1024 * 1024;
/// The most bytes of a request `serve_locally` reads.
const MAX_REQUEST: u64 = 16 * 1024;
/// How long `serve_locally` waits for a request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// The response for `/video/<track id>` (the window's address arrives
/// percent-encoded), or None for other addresses. `range` is the request's
/// `Range` header.
pub fn video_response(library: &Library, request_path: &str, range: Option<&str>) -> Option<Response<Vec<u8>>> {
    let path = percent_decode_str(request_path).decode_utf8().ok()?;
    let id = path.strip_prefix("/video/")?;
    let file = id.parse().ok().and_then(|id| library.get(id)).and_then(|track| track.video.clone());
    Some(match file {
        Some(file) => serve(&file, range).unwrap_or_else(|| status(404)),
        None => status(404),
    })
}

fn status(code: u16) -> Response<Vec<u8>> {
    Response::builder().status(code).body(Vec::new()).expect("static response parts are valid")
}

fn content_type(file: &Path) -> &'static str {
    match file.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).as_deref() {
        Some("mp4") => "video/mp4",
        _ => "video/webm",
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

fn serve(file: &Path, range: Option<&str>) -> Option<Response<Vec<u8>>> {
    let mut opened = File::open(file).ok()?;
    let len = opened.metadata().ok()?.len();
    let builder = Response::builder()
        .header("Content-Type", content_type(file))
        .header("Accept-Ranges", "bytes")
        .header("Cache-Control", "no-cache");
    // A small file without a range comes whole; a large one in chunks even
    // then (the window always asks for ranges when it plays a video).
    let (start, end, partial) = match range {
        Some(range) => match requested(range, len) {
            Some((start, end)) => (start, end, true),
            None => {
                return builder
                    .status(416)
                    .header("Content-Range", format!("bytes */{len}"))
                    .body(Vec::new())
                    .ok();
            }
        },
        None if len <= CHUNK => (0, len.saturating_sub(1), false),
        None => (0, len - 1, true),
    };
    let end = end.min(start + CHUNK - 1);
    let mut body = vec![0u8; if len == 0 { 0 } else { (end - start + 1) as usize }];
    opened.seek(SeekFrom::Start(start)).ok()?;
    opened.read_exact(&mut body).ok()?;
    let builder = builder.header("Content-Length", body.len().to_string());
    let builder = if partial {
        builder.status(206).header("Content-Range", format!("bytes {start}-{end}/{len}"))
    } else {
        builder.status(200)
    };
    builder.body(body).ok()
}

/// Serve songs' videos over HTTP on this computer, returning the address they
/// go under (a track's id follows it). The address holds a random token, so only
/// this window can reach the library.
pub fn serve_locally(library: impl Fn() -> Arc<Library> + Send + Sync + 'static) -> io::Result<String> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    let prefix = format!("/{}/video/", uuid::Uuid::new_v4().simple());
    let base = format!("http://127.0.0.1:{port}{prefix}");
    let (library, prefix) = (Arc::new(library), Arc::new(prefix));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (library, prefix) = (library.clone(), prefix.clone());
            // Errors here are mostly the window moving on from a video mid-answer.
            std::thread::spawn(move || answer(stream, &prefix, &*library));
        }
    });
    Ok(base)
}

/// A request's first line and its `Range` header.
fn read_request(stream: &TcpStream) -> io::Result<(String, Option<String>)> {
    let mut reader = BufReader::new(stream.take(MAX_REQUEST));
    let mut request = String::new();
    reader.read_line(&mut request)?;
    let mut range = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            return Ok((request, range));
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("range") {
                range = Some(value.trim().to_string());
            }
        }
    }
}

/// Answer one request, then close. Unlike `serve`, a range comes whole:
/// WebKitGTK takes the end of an answer for the end of the video.
fn answer(mut stream: TcpStream, prefix: &str, library: &dyn Fn() -> Arc<Library>) -> io::Result<()> {
    stream.set_read_timeout(Some(REQUEST_TIMEOUT))?;
    let (request, range) = read_request(&stream)?;
    let id = request
        .strip_prefix("GET ")
        .and_then(|rest| rest.split(' ').next())
        .and_then(|target| target.strip_prefix(prefix))
        .and_then(|id| id.parse().ok());
    let file = id.and_then(|id| library().get(id).and_then(|track| track.video.clone()));
    let Some(mut opened) = file.as_ref().and_then(|file| File::open(file).ok()) else {
        return write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    };
    let len = opened.metadata()?.len();
    let (status, content_range, start, count) = match range.as_deref() {
        None => ("200 OK", String::new(), 0, len),
        Some(range) => match requested(range, len) {
            Some((start, end)) => {
                ("206 Partial Content", format!("Content-Range: bytes {start}-{end}/{len}\r\n"), start, end - start + 1)
            }
            None => ("416 Range Not Satisfiable", format!("Content-Range: bytes */{len}\r\n"), 0, 0),
        },
    };
    let kind = content_type(file.as_deref().unwrap_or(Path::new("")));
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nAccept-Ranges: bytes\r\nCache-Control: no-cache\r\n{content_range}Content-Length: {count}\r\nConnection: close\r\n\r\n"
    )?;
    opened.seek(SeekFrom::Start(start))?;
    io::copy(&mut opened.take(count), &mut stream)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Seek, SeekFrom, Write};
    use std::path::PathBuf;
    use std::time::Instant;

    use music_core::{Library, Track, TrackMeta};

    use super::*;

    fn library_with(video: Option<PathBuf>) -> Library {
        Library {
            root: PathBuf::new(),
            tracks: vec![Track {
                id: 0,
                path: PathBuf::from("song.opus"),
                folder: String::new(),
                meta: TrackMeta::default(),
                video,
                video_offset_ms: 0,
            }],
        }
    }

    fn header(response: &Response<Vec<u8>>, name: &str) -> String {
        response.headers().get(name).map(|v| v.to_str().unwrap().to_string()).unwrap_or_default()
    }

    fn file_of(dir: &std::path::Path, name: &str, len: usize) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, (0..len).map(|i| (i % 251) as u8).collect::<Vec<_>>()).unwrap();
        path
    }

    #[test]
    fn whole_file_without_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = file_of(dir.path(), "a.video.webm", 1000);
        let response = video_response(&library_with(Some(path.clone())), "/video/0", None).unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(header(&response, "accept-ranges"), "bytes");
        assert_eq!(header(&response, "content-type"), "video/webm");
        assert_eq!(response.body(), &fs::read(path).unwrap());
    }

    #[test]
    fn a_range_is_served_partially() {
        let dir = tempfile::tempdir().unwrap();
        let path = file_of(dir.path(), "a.video.mp4", 1000);
        let response = video_response(&library_with(Some(path.clone())), "/video/0", Some("bytes=10-19")).unwrap();
        assert_eq!(response.status(), 206);
        assert_eq!(header(&response, "content-range"), "bytes 10-19/1000");
        assert_eq!(header(&response, "content-type"), "video/mp4");
        assert_eq!(response.body(), &fs::read(path).unwrap()[10..20]);
    }

    #[test]
    fn an_open_range_is_capped() {
        let dir = tempfile::tempdir().unwrap();
        let path = file_of(dir.path(), "a.video.webm", 20 * 1024 * 1024);
        let response = video_response(&library_with(Some(path)), "/video/0", Some("bytes=0-")).unwrap();
        assert_eq!(response.status(), 206);
        assert_eq!(response.body().len(), CHUNK as usize);
        assert_eq!(header(&response, "content-range"), format!("bytes 0-{}/{}", CHUNK - 1, 20 * 1024 * 1024));
    }

    #[test]
    fn the_end_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = file_of(dir.path(), "a.video.webm", 1000);
        let response = video_response(&library_with(Some(path.clone())), "/video/0", Some("bytes=-5")).unwrap();
        assert_eq!(response.status(), 206);
        assert_eq!(header(&response, "content-range"), "bytes 995-999/1000");
        assert_eq!(response.body(), &fs::read(path).unwrap()[995..]);
    }

    #[test]
    fn a_bad_range_is_416() {
        let dir = tempfile::tempdir().unwrap();
        let path = file_of(dir.path(), "a.video.webm", 1000);
        let response = video_response(&library_with(Some(path)), "/video/0", Some("bytes=999999999-")).unwrap();
        assert_eq!(response.status(), 416);
        assert_eq!(header(&response, "content-range"), "bytes */1000");
    }

    #[test]
    fn a_huge_file_reads_only_the_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.video.webm");
        let len: u64 = 1_000_000_000;
        let mut file = fs::File::create(&path).unwrap();
        file.set_len(len).unwrap();
        file.seek(SeekFrom::Start(len - 10)).unwrap();
        file.write_all(b"0123456789").unwrap();
        drop(file);
        let started = Instant::now();
        let response = video_response(&library_with(Some(path)), "/video/0", Some(&format!("bytes={}-", len - 10))).unwrap();
        assert!(started.elapsed().as_millis() < 500, "{:?}", started.elapsed());
        assert_eq!(response.status(), 206);
        assert_eq!(response.body(), b"0123456789");
    }

    #[test]
    fn unknown_or_videoless_tracks_are_404() {
        assert_eq!(video_response(&library_with(None), "/video/0", None).unwrap().status(), 404);
        assert_eq!(video_response(&library_with(None), "/video/7", None).unwrap().status(), 404);
        assert_eq!(video_response(&library_with(None), "/video/x", None).unwrap().status(), 404);
        assert!(video_response(&library_with(None), "/artist/x", None).is_none());
    }

    /// The answer to a request with these extra header lines: head and body.
    fn ask(address: &str, target: &str, headers: &str) -> (String, Vec<u8>) {
        let mut stream = TcpStream::connect(address).unwrap();
        write!(stream, "GET {target} HTTP/1.1\r\nHost: x\r\n{headers}\r\n").unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let split = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        (String::from_utf8(answer[..split].to_vec()).unwrap(), answer[split + 4..].to_vec())
    }

    /// A local server for `video`: its host and port, and the path a track's id follows.
    fn local_server(video: Option<PathBuf>) -> (String, String) {
        let library = Arc::new(library_with(video));
        let base = serve_locally(move || library.clone()).unwrap();
        let rest = base.strip_prefix("http://").unwrap();
        let split = rest.find('/').unwrap();
        (rest[..split].to_string(), rest[split..].to_string())
    }

    #[test]
    fn the_local_server_sends_a_range_past_the_chunk_size_whole() {
        let dir = tempfile::tempdir().unwrap();
        let len = CHUNK as usize + 1000;
        let path = file_of(dir.path(), "a.video.mp4", len);
        let (address, prefix) = local_server(Some(path.clone()));
        let (head, body) = ask(&address, &format!("{prefix}0"), "range: bytes=10-\r\n");
        assert!(head.starts_with("HTTP/1.1 206"), "{head}");
        assert!(head.contains(&format!("Content-Range: bytes 10-{}/{len}", len - 1)), "{head}");
        assert!(head.contains("Content-Type: video/mp4"), "{head}");
        assert_eq!(body, fs::read(path).unwrap()[10..]);
    }

    #[test]
    fn the_local_server_sends_a_whole_file_without_a_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = file_of(dir.path(), "a.video.webm", 1000);
        let (address, prefix) = local_server(Some(path.clone()));
        let (head, body) = ask(&address, &format!("{prefix}0"), "");
        assert!(head.starts_with("HTTP/1.1 200"), "{head}");
        assert_eq!(body, fs::read(path).unwrap());
    }

    #[test]
    fn the_local_server_refuses_a_bad_range() {
        let dir = tempfile::tempdir().unwrap();
        let path = file_of(dir.path(), "a.video.webm", 1000);
        let (address, prefix) = local_server(Some(path));
        let (head, body) = ask(&address, &format!("{prefix}0"), "Range: bytes=5000-\r\n");
        assert!(head.starts_with("HTTP/1.1 416"), "{head}");
        assert!(head.contains("Content-Range: bytes */1000"), "{head}");
        assert!(body.is_empty());
    }

    #[test]
    fn the_local_server_needs_its_token_and_a_known_video() {
        let dir = tempfile::tempdir().unwrap();
        let path = file_of(dir.path(), "a.video.webm", 1000);
        let (address, prefix) = local_server(Some(path));
        assert!(ask(&address, "/video/0", "").0.starts_with("HTTP/1.1 404"));
        assert!(ask(&address, "/00000000000000000000000000000000/video/0", "").0.starts_with("HTTP/1.1 404"));
        assert!(ask(&address, &format!("{prefix}7"), "").0.starts_with("HTTP/1.1 404"));
        assert!(ask(&address, &format!("{prefix}x"), "").0.starts_with("HTTP/1.1 404"));
    }
}
