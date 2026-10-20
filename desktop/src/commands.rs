//! Commands the UI calls through `invoke`. They are `async` so they run off
//! the main thread; engine operations go through [`with_engine`], which also
//! reports the new state.

use std::path::Path;
use std::time::Duration;

use music_core::artwork::photo_key;
use music_core::{Jump, PlayerState, Repeat, TagEdit, TrackId};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use serde::Serialize;
use tauri::{Emitter, Manager};

use crate::backend::{self, AppState, EditReport, LibraryDto, ScanOrigin, lock, with_engine};
use crate::media;
use crate::photos::{self, PhotoTarget, PhotosDto};
use crate::playlists::{self, AddReport, PlaylistsDto};
use crate::settings::{self, Appearance, View, Views};

#[tauri::command]
pub async fn get_library(state: State<'_, AppState>) -> Result<LibraryDto, String> {
    Ok(backend::library_dto(&state))
}

/// Ask for a music folder and scan it. Returns `false` if the dialog was cancelled.
#[tauri::command]
pub async fn choose_folder(app: AppHandle) -> Result<bool, String> {
    let Some(picked) = app.dialog().file().blocking_pick_folder() else {
        return Ok(false);
    };
    let folder = picked.into_path().map_err(|e| e.to_string())?;
    backend::start_scan(&app, folder, ScanOrigin::Chosen);
    Ok(true)
}

#[tauri::command]
pub async fn rescan(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let root = lock(&state.root).clone();
    match root {
        Some(root) => {
            backend::start_scan(&app, root, ScanOrigin::Rescan);
            Ok(())
        }
        None => Err("Choose a music folder first".into()),
    }
}

/// Write title/artist/album/genre changes into the songs' files.
/// `generation` is that of the library the track ids were taken from.
#[tauri::command]
pub async fn edit_tracks(
    app: AppHandle,
    track_ids: Vec<TrackId>,
    edit: TagEdit,
    generation: u64,
) -> Result<EditReport, String> {
    backend::edit_tracks(&app, &track_ids, &edit, generation)
}

/// Ask for an image file. Returns its path, or `None` if the dialog was cancelled.
#[tauri::command]
pub async fn pick_image(app: AppHandle) -> Result<Option<String>, String> {
    let picked = app
        .dialog()
        .file()
        .add_filter("Images", &["jpg", "jpeg", "png", "webp", "gif", "bmp"])
        .blocking_pick_file();
    Ok(picked
        .and_then(|file| file.into_path().ok())
        .map(|path| path.display().to_string()))
}

#[tauri::command]
pub async fn get_photos(state: State<'_, AppState>) -> Result<PhotosDto, String> {
    Ok(photos::photos_dto(&state))
}

/// Set the photo of `target` from the image file at `image_path`.
#[tauri::command]
pub async fn set_photo(
    app: AppHandle,
    target: PhotoTarget,
    image_path: String,
) -> Result<EditReport, String> {
    let image = Path::new(&image_path);
    let report = photos::change_photo(&app.state::<AppState>(), &target, Some(image))?;
    photo_changed(&app, &target);
    Ok(report)
}

#[tauri::command]
pub async fn remove_photo(app: AppHandle, target: PhotoTarget) -> Result<EditReport, String> {
    let report = photos::change_photo(&app.state::<AppState>(), &target, None)?;
    photo_changed(&app, &target);
    Ok(report)
}

fn photo_changed(app: &AppHandle, target: &PhotoTarget) {
    let _ = app.emit("photos-changed", ());
    // An album's photo is its songs' cover, which the OS media controls show.
    if matches!(target, PhotoTarget::Album { .. }) {
        media::cover_changed(app);
    }
}

#[tauri::command]
pub async fn get_playlists(state: State<'_, AppState>) -> Result<PlaylistsDto, String> {
    Ok(playlists::playlists_dto(&state))
}

/// Make a playlist of `track_ids`, taken from library `generation`.
#[tauri::command]
pub async fn create_playlist(
    app: AppHandle,
    name: String,
    track_ids: Vec<TrackId>,
    generation: u64,
) -> Result<PlaylistsDto, String> {
    let result = playlists::create(&app.state::<AppState>(), &name, &track_ids, generation);
    // Even a refusal can have found another app's playlist to show.
    let _ = app.emit("playlists-changed", ());
    result
}

/// Add `track_ids` (from library `generation`) to the end, skipping songs already there.
#[tauri::command]
pub async fn add_to_playlist(
    app: AppHandle,
    name: String,
    track_ids: Vec<TrackId>,
    generation: u64,
) -> Result<AddReport, String> {
    let result = playlists::add(&app.state::<AppState>(), &name, &track_ids, generation);
    // Even a refusal can have read another app's change to show.
    let _ = app.emit("playlists-changed", ());
    result
}

/// Remove the entries at `positions` from the playlist shown at `revision`.
#[tauri::command]
pub async fn remove_from_playlist(
    app: AppHandle,
    name: String,
    positions: Vec<usize>,
    revision: u64,
) -> Result<PlaylistsDto, String> {
    let result = playlists::remove(&app.state::<AppState>(), &name, &positions, revision);
    // Even a refusal can have read another app's change to show.
    let _ = app.emit("playlists-changed", ());
    result
}

/// Move the entries at `positions` to index `to` of the list without them.
#[tauri::command]
pub async fn move_in_playlist(
    app: AppHandle,
    name: String,
    positions: Vec<usize>,
    to: usize,
    revision: u64,
) -> Result<PlaylistsDto, String> {
    let result = playlists::move_in(&app.state::<AppState>(), &name, &positions, to, revision);
    // Even a refusal can have read another app's change to show.
    let _ = app.emit("playlists-changed", ());
    result
}

#[tauri::command]
pub async fn rename_playlist(
    app: AppHandle,
    name: String,
    new_name: String,
) -> Result<PlaylistsDto, String> {
    let state = app.state::<AppState>();
    let had_photo = has_photo(&state, &name);
    let result = playlists::rename(&state, &name, &new_name);
    // Even a refusal can have found another app's playlist to show.
    let _ = app.emit("playlists-changed", ());
    if had_photo {
        let _ = app.emit("photos-changed", ());
    }
    result
}

/// Delete a playlist and its photo; its songs stay.
#[tauri::command]
pub async fn delete_playlist(app: AppHandle, name: String) -> Result<PlaylistsDto, String> {
    let state = app.state::<AppState>();
    let had_photo = has_photo(&state, &name);
    let result = playlists::delete(&state, &name);
    let _ = app.emit("playlists-changed", ());
    // The photo goes first, so it may be gone even if the playlist couldn't go.
    if had_photo {
        let _ = app.emit("photos-changed", ());
    }
    result
}

fn has_photo(state: &AppState, playlist: &str) -> bool {
    photos::photos_dto(state).playlists.contains(&photo_key(playlist))
}

/// `name` trimmed if a playlist can be called that (when renaming the playlist
/// `renaming`), else why not.
#[tauri::command]
pub async fn check_playlist_name(
    state: State<'_, AppState>,
    name: String,
    renaming: Option<String>,
) -> Result<String, String> {
    playlists::check_name(&state, &name, renaming.as_deref())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    pub views: Views,
    pub appearance: Appearance,
    pub lossless: bool,
    /// Exclusive output exists only on Windows for now.
    pub lossless_available: bool,
}

fn settings_dto(state: &AppState) -> SettingsDto {
    let settings = lock(&state.settings);
    SettingsDto {
        views: settings.views.clone(),
        appearance: settings.appearance,
        lossless: settings.lossless,
        lossless_available: cfg!(windows),
    }
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<SettingsDto, String> {
    Ok(settings_dto(&state))
}

/// Use the color mode, accent and look with these ids.
#[tauri::command]
pub async fn set_appearance(
    app: AppHandle,
    color_mode: String,
    accent: String,
    look: String,
) -> Result<SettingsDto, String> {
    let appearance = settings::parse_appearance(&color_mode, &accent, &look)?;
    let state = app.state::<AppState>();
    update_settings(&state, |settings| settings.appearance = appearance);
    backend::apply_color_mode(&app, appearance.color_mode);
    backend::save_settings_now(&state).map_err(|e| format!("Couldn't save the appearance: {e}"))?;
    Ok(settings_dto(&state))
}

/// Play exclusively and bit-perfect, or through the system mixer. Saved at once.
#[tauri::command]
pub async fn set_lossless(app: AppHandle, on: bool) -> Result<SettingsDto, String> {
    let state = app.state::<AppState>();
    update_settings(&state, |settings| settings.lossless = on);
    // Without a sound output there is nothing to switch, but the choice is kept.
    let _ = with_engine(&app, |e| e.set_lossless(on));
    let saved = backend::save_settings_now(&state);
    saved.map_err(|_| "Couldn't save the Lossless setting".to_string())?;
    Ok(settings_dto(&state))
}

/// Show `tab` ("albums", "artists", "genres" or "playlists") as cards or a list.
#[tauri::command]
pub async fn set_view(
    state: State<'_, AppState>,
    tab: String,
    view: View,
) -> Result<SettingsDto, String> {
    let mut views = lock(&state.settings).views.clone();
    settings::set_view(&mut views, &tab, view)?;
    update_settings(&state, |settings| settings.views = views);
    Ok(settings_dto(&state))
}

#[tauri::command]
pub async fn get_state(state: State<'_, AppState>) -> Result<PlayerState, String> {
    match lock(&state.engine).as_ref() {
        Some(engine) => Ok(engine.state()),
        None => Err(backend::no_audio_message(&state)),
    }
}

#[tauri::command]
pub async fn play_context(
    app: AppHandle,
    track_ids: Vec<TrackId>,
    start_index: usize,
) -> Result<(), String> {
    with_engine(&app, |e| e.play_context(track_ids, start_index))
}

#[tauri::command]
pub async fn toggle_play(app: AppHandle) -> Result<(), String> {
    with_engine(&app, |e| {
        e.toggle_play();
    })
}

#[tauri::command]
pub async fn next_track(app: AppHandle) -> Result<(), String> {
    with_engine(&app, |e| e.next())
}

#[tauri::command]
pub async fn previous_track(app: AppHandle) -> Result<(), String> {
    with_engine(&app, |e| e.previous())
}

#[tauri::command]
pub async fn stop(app: AppHandle) -> Result<(), String> {
    with_engine(&app, |e| e.stop())
}

#[tauri::command]
pub async fn seek(app: AppHandle, position_ms: u64) -> Result<(), String> {
    with_engine(&app, |e| e.seek(Duration::from_millis(position_ms)))
}

#[tauri::command]
pub async fn set_volume(
    app: AppHandle,
    state: State<'_, AppState>,
    volume: f32,
) -> Result<(), String> {
    let volume = with_engine(&app, |e| {
        e.set_volume(volume);
        e.volume()
    })?;
    update_settings(&state, |s| s.volume = volume);
    Ok(())
}

#[tauri::command]
pub async fn set_shuffle(app: AppHandle, state: State<'_, AppState>, on: bool) -> Result<(), String> {
    with_engine(&app, |e| e.set_shuffle(on))?;
    update_settings(&state, |s| s.shuffle = on);
    Ok(())
}

#[tauri::command]
pub async fn set_repeat(
    app: AppHandle,
    state: State<'_, AppState>,
    mode: Repeat,
) -> Result<(), String> {
    with_engine(&app, |e| e.set_repeat(mode))?;
    update_settings(&state, |s| s.repeat = mode);
    Ok(())
}

#[tauri::command]
pub async fn play_next(app: AppHandle, track_ids: Vec<TrackId>) -> Result<(), String> {
    with_engine(&app, |e| e.play_next(&track_ids))
}

#[tauri::command]
pub async fn add_to_queue(app: AppHandle, track_ids: Vec<TrackId>) -> Result<(), String> {
    with_engine(&app, |e| e.add_to_queue(&track_ids))
}

#[tauri::command]
pub async fn remove_from_queue(app: AppHandle, index: usize) -> Result<(), String> {
    with_engine(&app, |e| e.remove_from_queue(index))
}

#[tauri::command]
pub async fn clear_queue(app: AppHandle) -> Result<(), String> {
    with_engine(&app, |e| e.clear_queue())
}

#[tauri::command]
pub async fn jump_to_queue(app: AppHandle, index: usize) -> Result<(), String> {
    with_engine(&app, |e| e.jump(Jump::Queue(index)))
}

#[tauri::command]
pub async fn jump_to_context(app: AppHandle, order_index: usize) -> Result<(), String> {
    with_engine(&app, |e| e.jump(Jump::Context(order_index)))
}

fn update_settings(state: &AppState, change: impl FnOnce(&mut backend::Settings)) {
    change(&mut lock(&state.settings));
    state
        .settings_dirty
        .store(true, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use music_core::Library;

    use super::*;

    #[test]
    fn settings_dto_reports_lossless() {
        let state = backend::test_state(Library::default(), 1);
        lock(&state.settings).lossless = true;
        let v = serde_json::to_value(settings_dto(&state)).unwrap();
        assert_eq!(v["lossless"], true);
        assert_eq!(v["losslessAvailable"], cfg!(windows));
        assert!(v["appearance"].is_object());
    }
}
