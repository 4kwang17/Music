//! Serving a song's video to the window as `artwork://localhost/video/<track id>`,
//! in byte ranges so `<video>` can seek through files of any size without the
//! app reading them whole.
//!
//! WebKitGTK won't play a video from a custom scheme, and over HTTP it copies the
//! whole file to disk as it plays, so on Linux the window plays the file itself.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use music_core::Library;
use percent_encoding::{percent_decode_str, utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use tauri::http::Response;

/// The most bytes one response carries; the window asks again for more.
pub const CHUNK: u64 = 4 * 1024 * 1024;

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
pub(crate) fn requested(range: &str, len: u64) -> Option<(u64, u64)> {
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

/// The address of a video's own file, on Linux, or None elsewhere.
pub fn file_url(file: &Path) -> Option<String> {
    const PATH: &AsciiSet = &NON_ALPHANUMERIC.remove(b'/').remove(b'-').remove(b'_').remove(b'.').remove(b'~');
    cfg!(target_os = "linux").then(|| format!("file://{}", utf8_percent_encode(&file.to_string_lossy(), PATH)))
}

/// Let the window's page play local files, which it otherwise may not.
#[cfg(target_os = "linux")]
pub fn allow_local_files(app: &tauri::AppHandle) {
    use tauri::Manager;
    use webkit2gtk::{SecurityManagerExt, WebContextExt, WebViewExt};
    let Some(window) = app.get_webview_window("main") else { return };
    let _ = window.with_webview(|webview| {
        if let Some(manager) = webview.inner().web_context().and_then(|context| context.security_manager()) {
            manager.register_uri_scheme_as_local("tauri");
        }
    });
}

#[cfg(not(target_os = "linux"))]
pub fn allow_local_files(_app: &tauri::AppHandle) {}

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

    #[test]
    fn a_files_address_is_encoded_for_any_name() {
        if cfg!(target_os = "linux") {
            let url = file_url(Path::new("/m/a #1? 100% 歌.video.mp4")).unwrap();
            assert_eq!(url, "file:///m/a%20%231%3F%20100%25%20%E6%AD%8C.video.mp4");
        } else {
            assert_eq!(file_url(Path::new("/m/a.mp4")), None);
        }
    }
}
