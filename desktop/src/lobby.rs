//! Serving a look's picture file to the window (the galleries themselves
//! live in pictures.rs).

use std::fs;
use std::path::Path;

use tauri::http::Response;
use tauri::http::header::{CACHE_CONTROL, CONTENT_TYPE};

/// Serve a picture file, or 404. Its address carries the photo version, so
/// caching it for long is safe.
pub fn lobby_response(file: &Path) -> Response<Vec<u8>> {
    let response = match fs::read(file) {
        Ok(png) => Response::builder()
            .header(CONTENT_TYPE, "image/png")
            .header(CACHE_CONTROL, "max-age=31536000, immutable")
            .body(png),
        Err(_) => Response::builder().status(404).body(Vec::new()),
    };
    response.expect("static response parts are valid")
}

#[cfg(test)]
mod tests {
    use std::fs;

    use music_core::testutil::solid_png;
    use tauri::http::header::CONTENT_TYPE;

    use super::*;

    #[test]
    fn a_picture_file_is_served_as_png() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.png");
        fs::write(&file, solid_png(8, [1, 2, 3])).unwrap();
        let response = lobby_response(&file);
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()[CONTENT_TYPE], "image/png");
    }

    #[test]
    fn a_missing_file_is_404() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(lobby_response(&dir.path().join("none.png")).status(), 404);
    }
}
