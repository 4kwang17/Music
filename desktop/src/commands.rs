//! Commands the UI calls through `invoke`: each calls the [`Backend`] method of
//! the same name (api/). They are `async` so they run off the main thread; the
//! ones that wait on the network or the disk run on the blocking pool. Only
//! the file pickers and the window's color mode are Tauri's own.

use std::sync::Arc;

use music_core::{PlayerState, Repeat, TagEdit, TrackId};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

use music_backend::aliases;
use music_backend::api::lyrics::{Choice, FoundDto, LyricsDto, QueryDto};
use music_backend::api::settings::SettingsDto;
use music_backend::backend::{Backend, EditReport, LibraryDto, lock};
use music_backend::cutter::GalleryDto;
use music_backend::genres::{GenreFound, GenreQuery};
use music_backend::host::control::HostDto;
use music_backend::lyrics;
use music_backend::photos::{PhotoTarget, PhotosDto};
use music_backend::playlists::{AddReport, PlaylistsDto};
use music_backend::settings::{Language, View};
use crate::webview;

type B<'a> = State<'a, Arc<Backend>>;

/// Run `work` on the blocking pool: it waits on the network or the disk.
async fn blocking<T: Send + 'static>(b: B<'_>, work: impl FnOnce(&Backend) -> T + Send + 'static) -> Result<T, String> {
    let b = Arc::clone(b.inner());
    tauri::async_runtime::spawn_blocking(move || work(&b)).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_library(b: B<'_>) -> Result<LibraryDto, String> {
    b.get_library()
}

/// Ask for a music folder and scan it. Returns `false` if the dialog was cancelled.
#[tauri::command]
pub async fn choose_folder(app: AppHandle, b: B<'_>) -> Result<bool, String> {
    let Some(picked) = app.dialog().file().blocking_pick_folder() else {
        return Ok(false);
    };
    b.open_folder(picked.into_path().map_err(|e| e.to_string())?);
    Ok(true)
}

#[tauri::command]
pub async fn rescan(b: B<'_>) -> Result<(), String> {
    b.rescan()
}

#[tauri::command]
pub async fn edit_tracks(b: B<'_>, track_ids: Vec<TrackId>, edit: TagEdit, generation: u64) -> Result<EditReport, String> {
    b.edit_tracks(track_ids, edit, generation)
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
pub async fn get_photos(b: B<'_>) -> Result<PhotosDto, String> {
    b.get_photos()
}

#[tauri::command]
pub async fn set_photo(b: B<'_>, target: PhotoTarget, image_path: String) -> Result<EditReport, String> {
    b.set_photo(target, image_path)
}

#[tauri::command]
pub async fn remove_photo(b: B<'_>, target: PhotoTarget) -> Result<EditReport, String> {
    b.remove_photo(target)
}

#[tauri::command]
pub async fn get_playlists(b: B<'_>) -> Result<PlaylistsDto, String> {
    b.get_playlists()
}

#[tauri::command]
pub async fn create_playlist(b: B<'_>, name: String, track_ids: Vec<TrackId>, generation: u64) -> Result<PlaylistsDto, String> {
    b.create_playlist(name, track_ids, generation)
}

#[tauri::command]
pub async fn add_to_playlist(b: B<'_>, name: String, track_ids: Vec<TrackId>, generation: u64) -> Result<AddReport, String> {
    b.add_to_playlist(name, track_ids, generation)
}

#[tauri::command]
pub async fn remove_from_playlist(b: B<'_>, name: String, positions: Vec<usize>, revision: u64) -> Result<PlaylistsDto, String> {
    b.remove_from_playlist(name, positions, revision)
}

#[tauri::command]
pub async fn move_in_playlist(
    b: B<'_>,
    name: String,
    positions: Vec<usize>,
    to: usize,
    revision: u64,
) -> Result<PlaylistsDto, String> {
    b.move_in_playlist(name, positions, to, revision)
}

#[tauri::command]
pub async fn rename_playlist(b: B<'_>, name: String, new_name: String) -> Result<PlaylistsDto, String> {
    b.rename_playlist(name, new_name)
}

#[tauri::command]
pub async fn delete_playlist(b: B<'_>, name: String) -> Result<PlaylistsDto, String> {
    b.delete_playlist(name)
}

#[tauri::command]
pub async fn check_playlist_name(b: B<'_>, name: String, renaming: Option<String>) -> Result<String, String> {
    b.check_playlist_name(name, renaming)
}

#[tauri::command]
pub async fn get_settings(b: B<'_>) -> Result<SettingsDto, String> {
    b.get_settings()
}

/// Saved by the backend; the window takes on the color mode (even when the save failed).
#[tauri::command]
pub async fn set_appearance(
    app: AppHandle,
    b: B<'_>,
    color_mode: String,
    accent: String,
    look: String,
    character: String,
) -> Result<SettingsDto, String> {
    let result = b.set_appearance(color_mode, accent, look, character);
    webview::apply_color_mode(&app, lock(&b.settings).appearance.color_mode);
    result
}

#[tauri::command]
pub async fn set_lossless(b: B<'_>, on: bool) -> Result<SettingsDto, String> {
    b.set_lossless(on)
}

#[tauri::command]
pub async fn lyrics_preview(b: B<'_>, source: String, id: u64) -> Result<Vec<String>, String> {
    blocking(b, move |b| b.lyrics_preview(source, id)).await?
}

#[tauri::command]
pub async fn get_lyrics(b: B<'_>, track_id: TrackId) -> Result<LyricsDto, String> {
    blocking(b, move |b| b.get_lyrics(track_id)).await?
}

#[tauri::command]
pub fn new_genre_run(b: B<'_>) -> u64 {
    b.new_genre_run()
}

#[tauri::command]
pub async fn find_genre(b: B<'_>, query: GenreQuery, run: u64) -> Result<Option<GenreFound>, String> {
    blocking(b, move |b| b.find_genre(query, run)).await?
}

/// Pick images for a gallery (several; none when cancelled). The picker
/// belongs to the window, so the window waits while it's open.
#[tauri::command]
pub async fn pick_images(app: AppHandle) -> Result<Vec<String>, String> {
    let mut dialog = app.dialog().file().add_filter("Images", &["jpg", "jpeg", "png", "webp", "gif", "bmp"]);
    if let Some(window) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&window);
    }
    let picked = dialog.blocking_pick_files();
    Ok(picked
        .unwrap_or_default()
        .into_iter()
        .filter_map(|file| file.into_path().ok())
        .map(|path| path.display().to_string())
        .collect())
}

#[tauri::command]
pub async fn add_pictures(b: B<'_>, slot: String, paths: Vec<String>) -> Result<GalleryDto, String> {
    blocking(b, move |b| b.add_pictures(slot, paths)).await?
}

#[tauri::command]
pub async fn remove_picture(b: B<'_>, slot: String, id: String) -> Result<GalleryDto, String> {
    b.remove_picture(slot, id)
}

#[tauri::command]
pub async fn choose_picture(b: B<'_>, slot: String, id: String) -> Result<GalleryDto, String> {
    b.choose_picture(slot, id)
}

#[tauri::command]
pub async fn set_cutout(b: B<'_>, slot: String, id: String, on: bool) -> Result<GalleryDto, String> {
    b.set_cutout(slot, id, on)
}

#[tauri::command]
pub async fn retry_cutout(b: B<'_>, slot: String, id: String) -> Result<GalleryDto, String> {
    b.retry_cutout(slot, id)
}

#[tauri::command]
pub async fn search_lyrics(
    b: B<'_>,
    title: String,
    artist: Option<String>,
    duration_ms: Option<u64>,
) -> Result<Vec<FoundDto>, String> {
    blocking(b, move |b| b.search_lyrics(title, artist, duration_ms)).await?
}

#[tauri::command]
pub fn lyrics_queries(b: B<'_>, track_id: TrackId) -> Result<Vec<QueryDto>, String> {
    b.lyrics_queries(track_id)
}

#[tauri::command]
pub fn own_lyrics(b: B<'_>, track_id: TrackId, text: String) -> Result<LyricsDto, String> {
    b.own_lyrics(track_id, text)
}

/// Pick a .lrc or .txt file and give its text (none when cancelled).
#[tauri::command]
pub async fn pick_lyrics_file(app: AppHandle) -> Result<Option<String>, String> {
    let mut dialog = app.dialog().file().add_filter("Lyrics", &["lrc", "txt"]);
    if let Some(window) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&window);
    }
    let Some(path) = dialog.blocking_pick_file().and_then(|file| file.into_path().ok()) else { return Ok(None) };
    let unreadable = || "Couldn't read that file as text".to_string();
    let bytes = std::fs::read(&path).map_err(|_| unreadable())?;
    lyrics::decode_text(&bytes).map(Some).ok_or_else(unreadable)
}

#[tauri::command]
pub async fn choose_lyrics(b: B<'_>, track_id: TrackId, choice: Option<Choice>) -> Result<LyricsDto, String> {
    blocking(b, move |b| b.choose_lyrics(track_id, choice)).await?
}

#[tauri::command]
pub async fn set_lyrics_online(b: B<'_>, on: bool) -> Result<SettingsDto, String> {
    b.set_lyrics_online(on)
}

#[tauri::command]
pub async fn look_again_lyrics(b: B<'_>) -> Result<usize, String> {
    blocking(b, |b| b.look_again_lyrics()).await
}

#[tauri::command]
pub async fn set_lyrics_files(b: B<'_>, on: bool) -> Result<SettingsDto, String> {
    b.set_lyrics_files(on)
}

#[tauri::command]
pub async fn set_lyrics_timing(b: B<'_>, on: bool) -> Result<SettingsDto, String> {
    b.set_lyrics_timing(on)
}

#[tauri::command]
pub async fn time_lyrics(b: B<'_>, track_id: TrackId, lines: Vec<String>) -> Result<Vec<u64>, String> {
    blocking(b, move |b| b.time_lyrics(track_id, lines)).await?
}

#[tauri::command]
pub async fn set_lyrics_recognize(b: B<'_>, on: bool) -> Result<SettingsDto, String> {
    b.set_lyrics_recognize(on)
}

#[tauri::command]
pub async fn set_lyrics_netease(b: B<'_>, on: bool) -> Result<SettingsDto, String> {
    b.set_lyrics_netease(on)
}

#[tauri::command]
pub fn set_shown_names(b: B<'_>, track_id: TrackId, title: String, artist: Option<String>, album: Option<String>) {
    b.set_shown_names(track_id, title, artist, album);
}

#[tauri::command]
pub fn get_aliases(b: B<'_>) -> Vec<aliases::Alias> {
    b.get_aliases()
}

#[tauri::command]
pub fn save_aliases(b: B<'_>, rows: Vec<aliases::Alias>) -> Result<Vec<aliases::Alias>, String> {
    b.save_aliases(rows)
}

#[tauri::command]
pub async fn get_host(b: B<'_>) -> Result<HostDto, String> {
    b.get_host()
}

#[tauri::command]
pub async fn set_hosting(b: B<'_>, on: bool) -> Result<HostDto, String> {
    b.set_hosting(on)
}

#[tauri::command]
pub async fn new_host_code(b: B<'_>) -> Result<HostDto, String> {
    b.new_host_code()
}

#[tauri::command]
pub async fn set_language(b: B<'_>, language: Language) -> Result<SettingsDto, String> {
    b.set_language(language)
}

#[tauri::command]
pub async fn set_view(b: B<'_>, tab: String, view: View) -> Result<SettingsDto, String> {
    b.set_view(tab, view)
}

#[tauri::command]
pub async fn get_state(b: B<'_>) -> Result<PlayerState, String> {
    b.get_state()
}

#[tauri::command]
pub async fn play_context(b: B<'_>, track_ids: Vec<TrackId>, start_index: usize) -> Result<(), String> {
    b.play_context(track_ids, start_index)
}

#[tauri::command]
pub async fn toggle_play(b: B<'_>) -> Result<(), String> {
    b.toggle_play()
}

#[tauri::command]
pub async fn next_track(b: B<'_>) -> Result<(), String> {
    b.next_track()
}

#[tauri::command]
pub async fn previous_track(b: B<'_>) -> Result<(), String> {
    b.previous_track()
}

#[tauri::command]
pub async fn stop(b: B<'_>) -> Result<(), String> {
    b.stop()
}

#[tauri::command]
pub async fn seek(b: B<'_>, position_ms: u64) -> Result<(), String> {
    b.seek(position_ms)
}

#[tauri::command]
pub async fn set_volume(b: B<'_>, volume: f32) -> Result<(), String> {
    b.set_volume(volume)
}

#[tauri::command]
pub async fn set_shuffle(b: B<'_>, on: bool) -> Result<(), String> {
    b.set_shuffle(on)
}

#[tauri::command]
pub async fn set_repeat(b: B<'_>, mode: Repeat) -> Result<(), String> {
    b.set_repeat(mode)
}

#[tauri::command]
pub async fn play_next(b: B<'_>, track_ids: Vec<TrackId>) -> Result<(), String> {
    b.play_next(track_ids)
}

#[tauri::command]
pub async fn add_to_queue(b: B<'_>, track_ids: Vec<TrackId>) -> Result<(), String> {
    b.add_to_queue(track_ids)
}

#[tauri::command]
pub async fn remove_from_queue(b: B<'_>, index: usize) -> Result<(), String> {
    b.remove_from_queue(index)
}

#[tauri::command]
pub async fn clear_queue(b: B<'_>) -> Result<(), String> {
    b.clear_queue()
}

#[tauri::command]
pub async fn jump_to_queue(b: B<'_>, index: usize) -> Result<(), String> {
    b.jump_to_queue(index)
}

#[tauri::command]
pub async fn jump_to_context(b: B<'_>, order_index: usize) -> Result<(), String> {
    b.jump_to_context(order_index)
}
