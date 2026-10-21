//! The lobby image the Blue Archive look shows: the person's own picture,
//! kept as `lobby.png` in the app's config folder (never in the music
//! folder) and served to the window as `artwork://localhost/lobby`.

use std::fs;
use std::io;
use std::path::Path;

use music_core::artwork::prepare_lobby;
use tauri::http::Response;
use tauri::http::header::{CACHE_CONTROL, CONTENT_TYPE};

/// Make the image at `image` the lobby image, kept at `file`. Written beside
/// it first, so a failed write keeps the old one.
pub fn save_lobby(file: &Path, image: &Path) -> Result<(), String> {
    let png = prepare_lobby(image).map_err(|e| format!("{e:#}"))?;
    let failed = |e: io::Error| format!("Couldn't save the lobby image: {e}");
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(failed)?;
    }
    let temporary = file.with_extension("png.tmp");
    fs::write(&temporary, png)
        .and_then(|()| fs::rename(&temporary, file))
        .map_err(|e| {
            let _ = fs::remove_file(&temporary);
            failed(e)
        })
}

/// Remove the lobby image; fine when there is none.
pub fn remove_lobby(file: &Path) -> Result<(), String> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            Err(format!("Couldn't remove the lobby image: {e}"))
        }
        _ => Ok(()),
    }
}

/// Serve the lobby image, or 404. Its address carries the photo version, so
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

    fn picture(dir: &Path) -> std::path::PathBuf {
        let path = dir.join("pick.png");
        fs::write(&path, solid_png(64, [200, 30, 30])).unwrap();
        path
    }

    #[test]
    fn saving_writes_a_png_and_removing_deletes_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config").join("lobby.png");
        save_lobby(&file, &picture(dir.path())).unwrap();
        assert!(fs::read(&file).unwrap().starts_with(b"\x89PNG"));
        remove_lobby(&file).unwrap();
        assert!(!file.is_file());
        remove_lobby(&file).unwrap();
    }

    #[test]
    fn a_failed_prepare_keeps_the_old_lobby() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("lobby.png");
        save_lobby(&file, &picture(dir.path())).unwrap();
        let before = fs::read(&file).unwrap();
        let text = dir.path().join("note.png");
        fs::write(&text, "not an image").unwrap();
        let error = save_lobby(&file, &text).unwrap_err();
        assert!(error.contains("Couldn't open that image"), "{error}");
        assert_eq!(fs::read(&file).unwrap(), before);
        assert!(!dir.path().join("lobby.png.tmp").exists());
    }

    #[test]
    fn lobby_address_serves_png() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("lobby.png");
        save_lobby(&file, &picture(dir.path())).unwrap();
        let response = lobby_response(&file);
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()[CONTENT_TYPE], "image/png");
    }

    #[test]
    fn lobby_address_404s_without_a_file() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(lobby_response(&dir.path().join("lobby.png")).status(), 404);
    }
}
