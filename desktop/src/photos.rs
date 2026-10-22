//! Photos: an album's cover in its songs' files, and the artist, genre and
//! playlist photos in the music folder; served to the window as `artwork://`.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

use music_core::artwork::{
    PhotoKind, list_photos, photo_key, photo_path, prepare_photo, read_photo, remove_photo,
    save_photo,
};
use music_core::{TrackId, write_cover};
use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use tauri::http::Response;
use tauri::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use tauri::{AppHandle, Manager};

use crate::backend::{
    AppState, EditFailure, EditReport, loaded_library, lock, path_in, write_track,
};

/// Whose photo: an album (its songs, picked from library `generation`), or an
/// artist, genre or playlist by name.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PhotoTarget {
    Album {
        track_ids: Vec<TrackId>,
        generation: u64,
    },
    Artist {
        name: String,
    },
    Genre {
        name: String,
    },
    Playlist {
        name: String,
    },
}

/// The photos that exist, by key, and the version image addresses carry.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotosDto {
    pub version: u64,
    pub artists: Vec<String>,
    pub genres: Vec<String>,
    pub playlists: Vec<String>,
}

/// The first photo version: the time the app started, so image addresses
/// never repeat across runs (the web view keeps its image cache).
pub fn start_version() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

/// The music folder of the library shown, if any. Photos follow it, not a
/// newly chosen folder that's still being scanned.
fn music_root(state: &AppState) -> Option<PathBuf> {
    let library = loaded_library(state);
    (!library.root.as_os_str().is_empty()).then(|| library.root.clone())
}

pub fn photos_dto(state: &AppState) -> PhotosDto {
    let photos = music_root(state).as_deref().map(list_photos).unwrap_or_default();
    PhotosDto {
        version: state.photo_version.load(Ordering::SeqCst),
        artists: photos.artists,
        genres: photos.genres,
        playlists: photos.playlists,
    }
}

/// Set the photo of `target` from the image file `image`, or remove it (`None`).
pub fn change_photo(
    state: &AppState,
    target: &PhotoTarget,
    image: Option<&Path>,
) -> Result<EditReport, String> {
    let report = match target {
        PhotoTarget::Album {
            track_ids,
            generation,
        } => album_photo(state, track_ids, *generation, image)?,
        PhotoTarget::Artist { name } => named_photo(state, PhotoKind::Artist, name, image)?,
        PhotoTarget::Genre { name } => named_photo(state, PhotoKind::Genre, name, image)?,
        PhotoTarget::Playlist { name } => named_photo(state, PhotoKind::Playlist, name, image)?,
    };
    state.photo_version.fetch_add(1, Ordering::SeqCst);
    Ok(report)
}

/// Write the cover into each song's file. The playing song is held and
/// reopened in place (see `write_track`).
fn album_photo(
    state: &AppState,
    ids: &[TrackId],
    generation: u64,
    image: Option<&Path>,
) -> Result<EditReport, String> {
    if state.scanning.load(Ordering::SeqCst) {
        return Err("Wait for the scan to finish before changing photos".into());
    }
    // Every scan numbers the songs anew, so older ids may be other songs now.
    if state.library_generation.load(Ordering::SeqCst) != generation {
        return Err("The library was rescanned. Select the songs again".into());
    }
    let jpeg = image.map(prepare_photo).transpose().map_err(|e| format!("{e:#}"))?;
    let library = loaded_library(state);
    let _writing = lock(&state.file_writes);
    // A scan that started while this waited for the lock reads these files.
    if state.scanning.load(Ordering::SeqCst) {
        return Err("Wait for the scan to finish before changing photos".into());
    }
    let mut report = EditReport::default();
    for &id in ids {
        let Some(track) = library.get(id) else {
            report.failed.push(EditFailure {
                file: format!("track {id}"),
                error: "it is not in the library".into(),
            });
            continue;
        };
        let path = &track.path;
        match write_track(&state.engine, path, || write_cover(path, jpeg.as_deref())) {
            Ok(changed) => report.updated += usize::from(changed),
            Err(e) => report.failed.push(EditFailure {
                file: path_in(&library.root, path),
                error: format!("{e:#}"),
            }),
        }
    }
    Ok(report)
}

/// Save or remove the photo of an artist, genre or playlist called `name`.
fn named_photo(
    state: &AppState,
    kind: PhotoKind,
    name: &str,
    image: Option<&Path>,
) -> Result<EditReport, String> {
    let root = music_root(state).ok_or("Choose a music folder first")?;
    let key = photo_key(name);
    let changed = match image {
        Some(image) => {
            let jpeg = prepare_photo(image).map_err(|e| format!("{e:#}"))?;
            save_photo(&root, kind, &key, &jpeg).map_err(|e| format!("{e:#}"))?;
            true
        }
        None => {
            let had = photo_path(&root, kind, &key).is_ok_and(|path| path.exists());
            remove_photo(&root, kind, &key).map_err(|e| format!("{e:#}"))?;
            had
        }
    };
    Ok(EditReport {
        updated: usize::from(changed),
        failed: Vec::new(),
    })
}

pub fn artwork_response_for(app: &AppHandle, request_path: &str, range: Option<&str>) -> Response<Vec<u8>> {
    // Songs' videos, in byte ranges.
    if let Some(response) = crate::video::video_response(&loaded_library(&app.state::<AppState>()), request_path, range) {
        return response;
    }
    // Kept thumbnails of matched videos live in the cache folder.
    if let Some(response) = crate::videomatch::run::thumb_response(&app.state::<AppState>().video_match, request_path) {
        return response;
    }
    // The looks' pictures live in the config folder, not the music folder.
    if let Some(response) = crate::pictures::picture_response(&app.state::<AppState>().pictures, request_path) {
        return response;
    }
    let root = music_root(&app.state::<AppState>());
    artwork_response(root.as_deref(), request_path)
}

/// Serve `artwork://localhost/<kind>/<key>` (kind `artist`, `genre` or
/// `playlist`, key percent-encoded): the photo, or 404. Addresses carry the
/// photo version, so caching them for long is safe.
pub fn artwork_response(root: Option<&Path>, request_path: &str) -> Response<Vec<u8>> {
    let photo = root.and_then(|root| {
        let path = percent_decode_str(request_path).decode_utf8().ok()?;
        let (kind, key) = path.trim_start_matches('/').split_once('/')?;
        let kind = match kind {
            "artist" => PhotoKind::Artist,
            "genre" => PhotoKind::Genre,
            "playlist" => PhotoKind::Playlist,
            _ => return None,
        };
        if key.is_empty() {
            return None;
        }
        read_photo(root, kind, key)
    });
    let response = match photo {
        Some(jpeg) => Response::builder()
            .header(CONTENT_TYPE, "image/jpeg")
            .header(CACHE_CONTROL, "max-age=31536000, immutable")
            .body(jpeg),
        None => Response::builder().status(404).body(Vec::new()),
    };
    response.expect("static response parts are valid")
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::thread;
    use std::time::Duration;

    use music_core::testutil::{PictureType, TestTags, solid_png, tag, virtual_output, write_wav};
    use music_core::{Engine, find_cover, scan};

    use super::*;
    use crate::backend::{lock, test_state};

    /// A 64×64 PNG to choose as a photo.
    fn image(dir: &Path) -> PathBuf {
        let path = dir.join("photo.png");
        fs::write(&path, solid_png(64, [20, 160, 60])).unwrap();
        path
    }

    fn album(ids: &[TrackId], generation: u64) -> PhotoTarget {
        PhotoTarget::Album {
            track_ids: ids.to_vec(),
            generation,
        }
    }

    fn version(state: &AppState) -> u64 {
        state.photo_version.load(Ordering::SeqCst)
    }

    #[test]
    fn photos_go_with_the_library_shown_while_another_folder_scans() {
        let dir = tempfile::tempdir().unwrap();
        let music = dir.path().join("music");
        write_wav(&music.join("a.wav"), 0.2, 440.0);
        let state = test_state(scan(&music, None, |_, _| {}), 1);
        // A newly chosen folder is being scanned; the library shown is still the old one.
        let chosen = dir.path().join("chosen");
        *lock(&state.root) = Some(chosen.clone());

        let artist = PhotoTarget::Artist {
            name: "Ada Lin".into(),
        };
        change_photo(&state, &artist, Some(&image(dir.path()))).unwrap();

        assert!(photo_path(&music, PhotoKind::Artist, "ada lin").unwrap().exists());
        assert!(!chosen.join(".artwork").exists());
        assert_eq!(photos_dto(&state).artists, ["ada lin"]);
    }

    #[test]
    fn album_photo_goes_into_every_song_and_bumps_the_version() {
        let dir = tempfile::tempdir().unwrap();
        let music = dir.path().join("music");
        for name in ["a.wav", "b.wav"] {
            write_wav(&music.join(name), 0.2, 440.0);
        }
        let state = test_state(scan(&music, None, |_, _| {}), 1);
        let before = version(&state);

        let report = change_photo(&state, &album(&[0, 1], 1), Some(&image(dir.path()))).unwrap();

        assert_eq!(report, EditReport { updated: 2, failed: vec![] });
        for name in ["a.wav", "b.wav"] {
            assert_eq!(find_cover(&music.join(name)).unwrap().mime, "image/jpeg");
        }
        assert!(version(&state) > before);
    }

    #[test]
    fn album_photo_keeps_the_playing_song_playing() {
        let dir = tempfile::tempdir().unwrap();
        let music = dir.path().join("music");
        write_wav(&music.join("a.wav"), 60.0, 440.0);
        write_wav(&music.join("b.wav"), 60.0, 440.0);
        let library = scan(&music, None, |_, _| {});
        let state = test_state(library.clone(), 1);
        *lock(&state.engine) = Some(Engine::new(Arc::new(library), virtual_output()));
        lock(&state.engine).as_mut().unwrap().play_context(vec![0, 1], 0);
        thread::sleep(Duration::from_millis(30)); // seconds into the song, at test speed
        let before = lock(&state.engine).as_ref().unwrap().position();

        let done = AtomicBool::new(false);
        thread::scope(|s| {
            s.spawn(|| {
                while !done.load(Ordering::SeqCst) {
                    if let Some(engine) = lock(&state.engine).as_mut() {
                        engine.tick();
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            });
            change_photo(&state, &album(&[0, 1], 1), Some(&image(dir.path()))).unwrap();
            done.store(true, Ordering::SeqCst);
        });

        let engine = lock(&state.engine);
        let engine = engine.as_ref().unwrap();
        assert_eq!(engine.current(), Some(0));
        assert!(!engine.is_paused());
        assert!(engine.position() + Duration::from_millis(500) >= before);
    }

    #[test]
    fn album_photo_from_before_a_rescan_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let music = dir.path().join("music");
        write_wav(&music.join("a.wav"), 0.2, 440.0);
        let state = test_state(scan(&music, None, |_, _| {}), 3);

        let result = change_photo(&state, &album(&[0], 2), Some(&image(dir.path())));

        assert_eq!(result, Err("The library was rescanned. Select the songs again".into()));
        assert_eq!(find_cover(&music.join("a.wav")), None);
    }

    #[test]
    fn removing_an_album_photo_counts_only_changed_songs() {
        let dir = tempfile::tempdir().unwrap();
        let music = dir.path().join("music");
        write_wav(&music.join("a.wav"), 0.2, 440.0);
        tag(
            &music.join("a.wav"),
            &TestTags {
                title: Some("A"),
                pictures: vec![(PictureType::CoverFront, solid_png(4, [1, 2, 3]))],
                ..Default::default()
            },
        );
        write_wav(&music.join("b.wav"), 0.2, 440.0);
        let state = test_state(scan(&music, None, |_, _| {}), 1);

        let report = change_photo(&state, &album(&[0, 1], 1), None).unwrap();

        assert_eq!(report, EditReport { updated: 1, failed: vec![] });
        assert_eq!(find_cover(&music.join("a.wav")), None);
    }

    #[test]
    fn artist_photo_is_saved_served_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let music = dir.path().join("music");
        write_wav(&music.join("a.wav"), 0.2, 440.0);
        let state = test_state(scan(&music, None, |_, _| {}), 1);
        let artist = |name: &str| PhotoTarget::Artist { name: name.into() };

        change_photo(&state, &artist("Yorushika"), Some(&image(dir.path()))).unwrap();

        assert_eq!(photos_dto(&state).artists, ["yorushika"]);
        let response = artwork_response(Some(&music), "/artist/yorushika");
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["content-type"], "image/jpeg");

        change_photo(&state, &artist("YORUSHIKA"), None).unwrap();

        assert!(photos_dto(&state).artists.is_empty());
        assert_eq!(artwork_response(Some(&music), "/artist/yorushika").status(), 404);
    }

    #[test]
    fn artwork_response_only_serves_photos() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("music");
        fs::create_dir_all(root.join(".artwork")).unwrap();
        fs::write(dir.path().join("x"), b"secret").unwrap();
        for path in ["/unknown/x", "/artist/", "/artist/..%2F..%2F..%2Fx", "/x"] {
            assert_eq!(artwork_response(Some(&root), path).status(), 404, "{path}");
        }
        assert_eq!(artwork_response(None, "/artist/x").status(), 404);
    }

    #[test]
    fn an_unreadable_image_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let music = dir.path().join("music");
        write_wav(&music.join("a.wav"), 0.2, 440.0);
        let state = test_state(scan(&music, None, |_, _| {}), 1);
        let text = dir.path().join("notes.txt");
        fs::write(&text, "not an image").unwrap();
        let before = version(&state);

        let genre = PhotoTarget::Genre { name: "Rock".into() };
        let error = change_photo(&state, &genre, Some(&text)).unwrap_err();

        assert!(error.starts_with("Couldn't open that image: "), "{error}");
        assert_eq!(version(&state), before);
        assert!(photos_dto(&state).genres.is_empty());
    }
}
