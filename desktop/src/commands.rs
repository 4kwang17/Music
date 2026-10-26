//! Commands the UI calls through `invoke`. They are `async` so they run off
//! the main thread; engine operations go through [`with_engine`], which also
//! reports the new state.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use music_core::artwork::photo_key;
use music_core::lyrics::{LyricLine, Lyrics, parse_lrc};
use music_core::{Jump, PlayerState, Repeat, TagEdit, TrackId};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager};

use crate::aliases;
use crate::backend::{self, AppState, EditReport, LibraryDto, ScanOrigin, lock, with_engine};
use crate::cutout::is_transparent;
use crate::cutter::GalleryDto;
use crate::youtube::jobs::JobDto;
use crate::youtube::ytdlp::{self, Found as YouTubeFound};
use crate::youtube::ToolsDto;
use crate::videomatch::apply::{self as video_apply, MatchReport, MatchRow};
use crate::videomatch::links;
use crate::videomatch::run::{Suggestion, VideoMatchSummary};
use crate::genres::{GenreFound, GenreQuery};
use crate::pictures;
use crate::lyrics::names::Names;
use crate::lyrics::netease::{Netease, NeteaseSong, clean_credits};
use crate::lyrics::Lrclib;
use crate::lyrics::{self, Clock, Found, Source, SystemClock, file_stamp, to_lyrics};
use crate::media;
use crate::photos::{self, PhotoTarget, PhotosDto};
use crate::playlists::{self, AddReport, PlaylistsDto};
use crate::settings::{self, Appearance, Language, View, Views};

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
    pub lyrics_online: bool,
    pub lyrics_netease: bool,
    pub lyrics_files: bool,
    /// Songs whose `.lrc` the last sweep saved, and couldn't.
    pub lyrics_files_saved: usize,
    pub lyrics_files_failed: usize,
    pub lyrics_recognize: bool,
    /// Songs Shazam named, of those it was asked about.
    pub lyrics_recognized_named: usize,
    pub lyrics_recognized_asked: usize,
    pub lyrics_timing: bool,
    /// Songs timed on this PC, of those that are or were plain.
    pub lyrics_timed: usize,
    pub lyrics_timing_total: usize,
    pub lyrics_timing_left: usize,
    pub show_videos: bool,
    pub language: Language,
    /// Songs whose lyrics have been looked up, of all songs.
    pub lyrics_checked: usize,
    pub lyrics_total: usize,
    /// The looks' picture galleries, by slot (pictures.rs).
    pub pictures: BTreeMap<String, GalleryDto>,
}

fn settings_dto(state: &AppState) -> SettingsDto {
    let progress = state.lyrics.pass.progress();
    let (named, asked) = state.lyrics.recognizer.progress();
    let (timed, timing_total, timing_left) = state.lyrics.timer.progress();
    let settings = lock(&state.settings);
    SettingsDto {
        views: settings.views.clone(),
        appearance: settings.appearance,
        lossless: settings.lossless,
        lossless_available: cfg!(windows),
        lyrics_online: settings.lyrics_online,
        lyrics_netease: settings.lyrics_netease,
        lyrics_files: settings.lyrics_files,
        lyrics_files_saved: state.lyrics.sidecars.counts().0,
        lyrics_files_failed: state.lyrics.sidecars.counts().1,
        lyrics_recognize: settings.lyrics_recognize,
        lyrics_recognized_named: named,
        lyrics_recognized_asked: asked,
        lyrics_timing: settings.lyrics_timing,
        lyrics_timed: timed,
        lyrics_timing_total: timing_total,
        lyrics_timing_left: timing_left,
        show_videos: settings.show_videos,
        language: settings.language,
        lyrics_checked: progress.checked,
        lyrics_total: progress.total,
        pictures: pictures::SLOTS
            .iter()
            .filter_map(|slot| state.cutter.gallery(slot).ok().map(|gallery| (slot.to_string(), gallery)))
            .collect(),
    }
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<SettingsDto, String> {
    Ok(settings_dto(&state))
}

/// Use the color mode, accent, look and (Konosuba) character with these ids.
#[tauri::command]
pub async fn set_appearance(
    app: AppHandle,
    color_mode: String,
    accent: String,
    look: String,
    character: String,
) -> Result<SettingsDto, String> {
    let appearance = settings::parse_appearance(&color_mode, &accent, &look, &character)?;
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

const UNREACHABLE: &str = "Couldn't reach the lyrics service";
const GONE: &str = "That song is no longer in the library";
/// How long to wait for the background pass's answer for the song on screen.
const IN_FLIGHT_WAIT: Duration = Duration::from_secs(20);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineDto {
    pub at_ms: u64,
    pub text: String,
}

/// A song's lyrics as the UI shows them.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsDto {
    pub track_id: TrackId,
    /// "synced", "plain", "instrumental", "none", "unreachable" or "off".
    pub state: &'static str,
    pub lines: Vec<LineDto>,
    pub text: String,
    /// "file", "lrclib" or "own".
    pub source: Option<&'static str>,
    /// The name Shazam heard the song as, when its lyrics were found under it ("LOCO — ITZY").
    pub recognized: Option<String>,
}

pub fn lyrics_dto(track_id: TrackId, lyrics: &Lyrics, source: Option<&Source>) -> LyricsDto {
    let mut dto = state_dto(track_id, "none");
    dto.source = source.map(|s| match s {
        Source::File => "file",
        Source::Lrclib(_) => "lrclib",
        Source::Own => "own",
        Source::Netease(_) => "netease",
        Source::Timed => "timed",
    });
    match lyrics {
        Lyrics::Synced { lines } => {
            dto.state = "synced";
            let line = |l: &LyricLine| LineDto { at_ms: l.at_ms, text: l.text.clone() };
            dto.lines = lines.iter().map(line).collect();
        }
        Lyrics::Plain { text } => {
            dto.state = "plain";
            dto.text = text.clone();
        }
        Lyrics::Instrumental => dto.state = "instrumental",
        Lyrics::None => dto.source = None,
    }
    dto
}

/// Lyrics that couldn't be shown: `state` is "unreachable" or "off".
pub fn state_dto(track_id: TrackId, state: &'static str) -> LyricsDto {
    LyricsDto { track_id, state, lines: Vec::new(), text: String::new(), source: None, recognized: None }
}

/// "LOCO — ITZY": the name Shazam heard the song as, when lyrics were found under it.
pub fn recognized_credit(entry: &lyrics::cache::Entry) -> Option<String> {
    let heard = entry.recognized.as_ref().filter(|h| h.credited)?;
    let title = heard.title.as_deref().filter(|_| entry.lyrics != Lyrics::None && entry.source != Some(Source::Own))?;
    Some(match heard.artist.as_deref() {
        Some(artist) => format!("{title} — {artist}"),
        None => title.to_string(),
    })
}

/// Find lyrics…'s queries: the name Shazam heard first, then the song's other names.
pub fn queries_with(heard: Option<&lyrics::cache::Recognition>, others: Vec<(String, Option<String>)>) -> Vec<QueryDto> {
    let heard = heard.and_then(|h| h.title.clone().map(|title| (title, h.artist.clone())));
    let key = |(title, artist): &(String, Option<String>)| (title.to_lowercase(), artist.as_deref().map(str::to_lowercase));
    let first = heard.clone().into_iter();
    let others = others.into_iter().filter(|q| heard.as_ref().is_none_or(|h| key(h) != key(q)));
    first.chain(others).map(|(title, artist)| QueryDto { title, artist }).collect()
}

/// An LRCLIB search result for Find lyrics.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundDto {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub synced: bool,
    /// The first lines, without times (empty for NetEase until previewed).
    pub preview: Vec<String>,
    /// "lrclib" or "netease".
    pub source: &'static str,
}

pub fn found_dto(found: &Found) -> FoundDto {
    let lyrics = to_lyrics(found);
    let preview = preview_lines(&lyrics);
    FoundDto {
        id: found.id,
        title: found.title.clone(),
        artist: found.artist.clone(),
        album: found.album.clone(),
        duration_ms: found.duration_s.map(|s| (s * 1000.0).round() as u64),
        synced: matches!(lyrics, Lyrics::Synced { .. }),
        preview,
        source: "lrclib",
    }
}

/// A NetEase search result for Find lyrics…; its lyrics come with `lyrics_preview`.
pub fn netease_dto(song: NeteaseSong) -> FoundDto {
    FoundDto {
        id: song.id,
        title: song.name,
        artist: song.artists.join(", "),
        album: None,
        duration_ms: song.duration_ms,
        synced: false,
        preview: Vec::new(),
        source: "netease",
    }
}

/// The first lines of lyrics, without times.
fn preview_lines(lyrics: &Lyrics) -> Vec<String> {
    match lyrics {
        Lyrics::Synced { lines } => lines.iter().map(|l| l.text.clone()).take(6).collect(),
        Lyrics::Plain { text } => text.lines().map(str::to_string).take(6).collect(),
        Lyrics::Instrumental => vec!["Instrumental".to_string()],
        Lyrics::None => Vec::new(),
    }
}

/// What Find lyrics… chose: a result from LRCLIB or NetEase.
#[derive(Clone, Debug, Deserialize)]
pub struct Choice {
    pub source: String,
    pub id: u64,
}

/// The lyrics a choice stands for (none for "No lyrics for this song").
pub fn chosen_lyrics(lrclib: &Lrclib, netease: &Netease, choice: Option<Choice>) -> Result<(Lyrics, Option<Source>), String> {
    let Some(choice) = choice else { return Ok((Lyrics::None, None)) };
    if choice.source == "netease" {
        let lrc = netease.lyric(choice.id).map_err(|_| UNREACHABLE.to_string())?;
        let lyrics = parse_lrc(&clean_credits(&lrc.unwrap_or_default()));
        if lyrics == Lyrics::None {
            return Err("Those lyrics are no longer on NetEase".into());
        }
        return Ok((lyrics, Some(Source::Netease(choice.id))));
    }
    let found = lrclib
        .get_by_id(choice.id)
        .map_err(|_| UNREACHABLE.to_string())?
        .ok_or("Those lyrics are no longer on LRCLIB")?;
    Ok((to_lyrics(&found), Some(Source::Lrclib(choice.id))))
}

/// The first lines of a Find lyrics… result whose lyrics weren't in the search.
#[tauri::command]
pub async fn lyrics_preview(state: State<'_, AppState>, source: String, id: u64) -> Result<Vec<String>, String> {
    let (lrclib, netease) = (Arc::clone(&state.lyrics.client), Arc::clone(&state.lyrics.netease));
    let choice = Choice { source, id };
    let chosen = tauri::async_runtime::spawn_blocking(move || chosen_lyrics(&lrclib, &netease, Some(choice)));
    Ok(preview_lines(&chosen.await.map_err(|e| e.to_string())??.0))
}

/// Results closest to the song's length first (those without a length last).
pub fn closest_first(results: &mut [FoundDto], duration_ms: Option<u64>) {
    let Some(want) = duration_ms else { return };
    results.sort_by_key(|r| r.duration_ms.map_or(u64::MAX, |have| have.abs_diff(want)));
}

/// The song's lyrics: from the cache, else looked up now (unless lookups are off).
#[tauri::command]
pub async fn get_lyrics(app: AppHandle, track_id: TrackId) -> Result<LyricsDto, String> {
    let state = app.state::<AppState>();
    let track = backend::track_info(&state, track_id).ok_or(GONE)?;
    let stamp = file_stamp(&track.path);
    let (cached, needs_check) = {
        let cache = lock(&state.lyrics.cache);
        let now = SystemClock.now_ms();
        (cache.current(&track.path, stamp).cloned(), cache.needs_check(&track.path, stamp, now))
    };
    let shown = |entry: Option<&lyrics::cache::Entry>, otherwise| match entry {
        Some(e) => LyricsDto { recognized: recognized_credit(e), ..lyrics_dto(track_id, &e.lyrics, e.source.as_ref()) },
        None => state_dto(track_id, otherwise),
    };
    if cached.is_some() && !needs_check {
        return Ok(shown(cached.as_ref(), "none"));
    }
    if !lock(&state.settings).lyrics_online {
        // Lookups are off, but lyrics on the PC itself (tags, .lrc beside the song) still show.
        let own_names = cached.is_none().then_some((track.title.as_str(), track.artist.as_deref()));
        if let Some((lyrics, source)) = lyrics::sidecar::local(&track.path, own_names) {
            let mut cache = lock(&state.lyrics.cache);
            cache.record(&track.path, lyrics, Some(source), SystemClock.now_ms(), false);
            let _ = cache.save();
            return Ok(shown(cache.current(&track.path, file_stamp(&track.path)), "off"));
        }
        return Ok(shown(cached.as_ref(), "off"));
    }
    let client = Arc::clone(&state.lyrics.client);
    let cache = Arc::clone(&state.lyrics.cache);
    let flight = Arc::clone(state.lyrics.pass.in_flight());
    let book = state.lyrics.aliases.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    let netease = state.lyrics.netease_on.load(std::sync::atomic::Ordering::Relaxed).then(|| Arc::clone(&state.lyrics.netease));
    let lookup = track.clone();
    let fetched = tauri::async_runtime::spawn_blocking(move || {
        // The background pass is fetching this song already: use its answer.
        if !flight.begin(&lookup.path) {
            flight.wait(&lookup.path, IN_FLIGHT_WAIT);
            return Ok(());
        }
        let tried = lock(&cache).tried(&lookup.path, file_stamp(&lookup.path));
        let found = lyrics::find(&client, netease.as_deref(), &lookup, &book, tried);
        if let Ok((found, source)) = &found {
            let mut cache = lock(&cache);
            cache.record(&lookup.path, found.clone(), source.clone(), SystemClock.now_ms(), false);
            let _ = cache.save();
        }
        flight.end(&lookup.path);
        found.map(|_| ())
    })
    .await
    .map_err(|e| e.to_string())?;
    let cache = lock(&state.lyrics.cache);
    match (fetched, cache.current(&track.path, file_stamp(&track.path))) {
        (_, Some(entry)) => Ok(shown(Some(entry), "none")),
        (Ok(()), None) | (Err(_), None) => Ok(shown(cached.as_ref(), "unreachable")),
    }
}

/// Start a run of Find genres lookups; lookups of earlier runs stop asking.
#[tauri::command]
pub fn new_genre_run(state: State<'_, AppState>) -> u64 {
    state.genres.new_run()
}

/// Look up the genre of one album or song for Find genres run `run`.
#[tauri::command]
pub async fn find_genre(
    state: State<'_, AppState>,
    query: GenreQuery,
    run: u64,
) -> Result<Option<GenreFound>, String> {
    let finder = Arc::clone(&state.genres);
    tauri::async_runtime::spawn_blocking(move || finder.find(&query, run)).await.map_err(|e| e.to_string())?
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

/// Add the images at `paths` to `slot`'s gallery, in order, and cut them out
/// in the background. Images that can't be read (or don't fit) are skipped
/// and said in `skipped`; an error only when none was added.
#[tauri::command]
pub async fn add_pictures(app: AppHandle, slot: String, paths: Vec<String>) -> Result<GalleryDto, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut skipped = Vec::new();
        let mut added = 0;
        for path in &paths {
            let png = match music_core::artwork::prepare_lobby(Path::new(path)) {
                Ok(png) => png,
                Err(e) => {
                    skipped.push(format!("{e:#}"));
                    continue;
                }
            };
            let id = match state.pictures.add(&slot, &png) {
                Ok(id) => id,
                Err(e) => {
                    // Full (or unwritable): the rest won't fit either.
                    skipped.push(e);
                    break;
                }
            };
            added += 1;
            let see_through = image::load_from_memory(&png).is_ok_and(|img| is_transparent(&img.to_rgba8()));
            if !see_through {
                state.cutter.queue(&slot, &id);
            }
        }
        if added == 0 && !skipped.is_empty() {
            return Err(skipped.join("\n"));
        }
        let mut gallery = state.cutter.gallery(&slot)?;
        gallery.skipped = skipped;
        Ok(gallery)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Remove picture `id` from `slot`'s gallery.
#[tauri::command]
pub async fn remove_picture(state: State<'_, AppState>, slot: String, id: String) -> Result<GalleryDto, String> {
    state.pictures.remove(&slot, &id)?;
    state.cutter.forget(&slot, &id);
    state.cutter.gallery(&slot)
}

/// Show picture `id` of `slot`'s gallery.
#[tauri::command]
pub async fn choose_picture(state: State<'_, AppState>, slot: String, id: String) -> Result<GalleryDto, String> {
    state.pictures.choose(&slot, &id)?;
    state.cutter.gallery(&slot)
}

/// Show picture `id`'s cutout (`on`) or its original.
#[tauri::command]
pub async fn set_cutout(state: State<'_, AppState>, slot: String, id: String, on: bool) -> Result<GalleryDto, String> {
    state.pictures.set_cutout(&slot, &id, on)?;
    state.cutter.gallery(&slot)
}

/// Cut picture `id` out again (after a failed or interrupted cut).
#[tauri::command]
pub async fn retry_cutout(state: State<'_, AppState>, slot: String, id: String) -> Result<GalleryDto, String> {
    if !state.pictures.load(&slot)?.items.iter().any(|item| item.id == id) {
        return Err("That picture is gone".into());
    }
    state.cutter.queue(&slot, &id);
    state.cutter.gallery(&slot)
}

/// The YouTube tab when it opens: where the tools stand (getting them in the
/// background when missing) and the downloads.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YouTubeStatus {
    pub tools: ToolsDto,
    pub jobs: Vec<JobDto>,
}

#[tauri::command]
pub async fn youtube_status(state: State<'_, AppState>) -> Result<YouTubeStatus, String> {
    state.youtube.tools.prepare();
    Ok(YouTubeStatus { tools: state.youtube.tools.status(), jobs: state.youtube.queue.jobs() })
}

/// Search YouTube (20 results).
#[tauri::command]
pub async fn youtube_search(state: State<'_, AppState>, query: String) -> Result<Vec<YouTubeFound>, String> {
    let youtube = Arc::clone(&state.youtube);
    tauri::async_runtime::spawn_blocking(move || {
        let tools = youtube.tools.get()?;
        ytdlp::search(&tools, &query)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Queue downloads: search results (`found`) and pasted `links` (a channel
/// gives its newest `channel_limit` videos, 1–500). Every link is checked
/// before anything is queued. Returns all downloads.
#[tauri::command]
pub async fn youtube_add(
    state: State<'_, AppState>,
    links: Vec<String>,
    found: Vec<YouTubeFound>,
    channel_limit: u32,
) -> Result<Vec<JobDto>, String> {
    let links = links
        .iter()
        .map(|link| link.trim())
        .filter(|link| !link.is_empty())
        .map(ytdlp::normalize_link)
        .collect::<Result<Vec<_>, _>>()?;
    let youtube = Arc::clone(&state.youtube);
    tauri::async_runtime::spawn_blocking(move || {
        if !found.is_empty() {
            youtube.queue.add(found, None);
        }
        if !links.is_empty() {
            let tools = youtube.tools.get()?;
            for link in &links {
                let (videos, album) = ytdlp::expand(&tools, link, channel_limit.clamp(1, 500))?;
                youtube.queue.add(videos, album);
            }
        }
        Ok(youtube.queue.jobs())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn youtube_cancel(state: State<'_, AppState>, id: String) -> Result<Vec<JobDto>, String> {
    state.youtube.queue.cancel(&id)?;
    Ok(state.youtube.queue.jobs())
}

#[tauri::command]
pub async fn youtube_retry(state: State<'_, AppState>, id: String) -> Result<Vec<JobDto>, String> {
    state.youtube.queue.retry(&id)?;
    Ok(state.youtube.queue.jobs())
}

#[tauri::command]
pub async fn youtube_clear_finished(state: State<'_, AppState>) -> Result<Vec<JobDto>, String> {
    Ok(state.youtube.queue.clear_finished())
}

/// Try getting the tools again after a failure.
#[tauri::command]
pub async fn youtube_retry_tools(state: State<'_, AppState>) -> Result<ToolsDto, String> {
    state.youtube.tools.prepare();
    Ok(state.youtube.tools.status())
}

/// Search LRCLIB for Find lyrics, closest to `duration_ms` first.
#[tauri::command]
pub async fn search_lyrics(
    state: State<'_, AppState>,
    title: String,
    artist: Option<String>,
    duration_ms: Option<u64>,
) -> Result<Vec<FoundDto>, String> {
    if !lock(&state.settings).lyrics_online {
        return Err("Lyrics lookup is off".into());
    }
    let client = Arc::clone(&state.lyrics.client);
    let netease = state.lyrics.netease_on.load(std::sync::atomic::Ordering::Relaxed).then(|| Arc::clone(&state.lyrics.netease));
    let search = move || {
        let found = lyrics::search_or_text(&client, &title, artist.as_deref())?;
        // NetEase after LRCLIB; it failing leaves LRCLIB's results.
        let text = artist.as_deref().map_or(title.clone(), |artist| format!("{artist} {title}"));
        let more = netease.map(|n| n.search(&text).unwrap_or_default()).unwrap_or_default();
        Ok::<_, lyrics::LookupError>((found, more))
    };
    let (found, more) = tauri::async_runtime::spawn_blocking(search)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|_| UNREACHABLE.to_string())?;
    let mut results: Vec<FoundDto> = found.iter().map(found_dto).collect();
    closest_first(&mut results, duration_ms);
    let mut from_netease: Vec<FoundDto> = more.into_iter().map(netease_dto).collect();
    closest_first(&mut from_netease, duration_ms);
    results.extend(from_netease);
    Ok(results)
}

/// One of a song's other names, for Find lyrics…'s Also try.
#[derive(Serialize)]
pub struct QueryDto {
    pub title: String,
    pub artist: Option<String>,
}

/// The song's other names to search Find lyrics… with (names.rs).
#[tauri::command]
pub fn lyrics_queries(state: State<'_, AppState>, track_id: TrackId) -> Result<Vec<QueryDto>, String> {
    let track = backend::track_info(&state, track_id).ok_or(GONE)?;
    let book = state.lyrics.aliases.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    let names = Names::of(&track.title, track.artist.as_deref(), &book);
    let heard = lock(&state.lyrics.cache).recognized(&track.path, file_stamp(&track.path)).cloned();
    Ok(queries_with(heard.as_ref(), names.other_names()))
}

/// Keep the person's own lyrics (pasted, or from a .lrc file) for the song.
#[tauri::command]
pub fn own_lyrics(app: AppHandle, track_id: TrackId, text: String) -> Result<LyricsDto, String> {
    let dto = backend::keep_own_lyrics(&app.state::<AppState>(), track_id, &text)?;
    let _ = app.emit("lyrics-changed", LyricsChanged { track_id });
    Ok(dto)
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

/// Keep these lyrics for the song (or none, with `choice` null); never
/// replaced by automatic lookups.
#[tauri::command]
pub async fn choose_lyrics(app: AppHandle, track_id: TrackId, choice: Option<Choice>) -> Result<LyricsDto, String> {
    let state = app.state::<AppState>();
    let track = backend::track_info(&state, track_id).ok_or(GONE)?;
    let (lrclib, netease) = (Arc::clone(&state.lyrics.client), Arc::clone(&state.lyrics.netease));
    let (chosen, source) = tauri::async_runtime::spawn_blocking(move || chosen_lyrics(&lrclib, &netease, choice))
        .await
        .map_err(|e| e.to_string())??;
    let dto = lyrics_dto(track_id, &chosen, source.as_ref());
    {
        let mut cache = lock(&state.lyrics.cache);
        cache.record(&track.path, chosen, source, SystemClock.now_ms(), true);
        let _ = cache.save();
    }
    let _ = app.emit("lyrics-changed", LyricsChanged { track_id });
    Ok(dto)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsChanged {
    pub track_id: TrackId,
}

/// Look lyrics up online, or not. Saved at once.
#[tauri::command]
pub async fn set_lyrics_online(app: AppHandle, on: bool) -> Result<SettingsDto, String> {
    let state = app.state::<AppState>();
    update_settings(&state, |settings| settings.lyrics_online = on);
    state.lyrics.pass.set_enabled(on);
    state.lyrics.recognizer.set_enabled(on && lock(&state.settings).lyrics_recognize);
    if on && lock(&state.settings).lyrics_timing {
        backend::start_timing(&app);
    } else {
        state.lyrics.timer.set_enabled(false);
    }
    let saved = backend::save_settings_now(&state);
    saved.map_err(|_| "Couldn't save the Lyrics setting".to_string())?;
    Ok(settings_dto(&state))
}

/// Look up every song without lyrics again (not ones the person chose
/// "No lyrics" for); returns how many.
#[tauri::command]
pub async fn look_again_lyrics(app: AppHandle) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let paths = backend::loaded_library(&state).tracks.iter().map(|t| t.path.clone()).collect();
        state.lyrics.pass.recheck(paths)
    })
    .await
    .map_err(|e| e.to_string())
}

/// How the last sweep of `.lrc` files went.
#[derive(Clone, Serialize)]
pub struct LyricsFiles {
    pub saved: usize,
    pub failed: usize,
}

/// The timing pass's progress: songs timed, of those that are or were plain.
#[derive(Clone, Serialize)]
pub struct TimingProgress {
    pub timed: usize,
    pub total: usize,
    /// Still waiting to be timed.
    pub left: usize,
}

/// The timing models' download: "downloading" (with `progress` 0–1), "ready" or "failed".
#[derive(Clone, Serialize)]
pub struct TimingModel {
    pub state: &'static str,
    pub progress: f64,
    pub error: Option<String>,
}

/// The recognizer's progress: songs Shazam named, of those it was asked about.
#[derive(Clone, Serialize)]
pub struct LyricsRecognized {
    pub named: usize,
    pub asked: usize,
}

/// Save lyrics as `.lrc` files beside the songs, or not. Saved at once;
/// turning it on writes the missing files in the background.
#[tauri::command]
pub async fn set_lyrics_files(app: AppHandle, on: bool) -> Result<SettingsDto, String> {
    let state = app.state::<AppState>();
    update_settings(&state, |settings| settings.lyrics_files = on);
    state.lyrics.sidecars.set_enabled(on);
    if on {
        state.lyrics.sweep.restart();
    }
    let saved = backend::save_settings_now(&state);
    saved.map_err(|_| "Couldn't save the Lyrics setting".to_string())?;
    Ok(settings_dto(&state))
}

/// Time plain lyrics on this PC, or not. Saved at once; turning it on
/// downloads the models first (`timing-model` events).
#[tauri::command]
pub async fn set_lyrics_timing(app: AppHandle, on: bool) -> Result<SettingsDto, String> {
    let state = app.state::<AppState>();
    update_settings(&state, |settings| settings.lyrics_timing = on);
    if on && lock(&state.settings).lyrics_online {
        backend::start_timing(&app);
    } else {
        state.lyrics.timer.set_enabled(false);
    }
    let saved = backend::save_settings_now(&state);
    saved.map_err(|_| "Couldn't save the Lyrics setting".to_string())?;
    Ok(settings_dto(&state))
}

/// Find lyrics… → Sync… → Time automatically: each line's start in the song
/// (ms), timed now (the models downloaded first if needed).
#[tauri::command]
pub async fn time_lyrics(app: AppHandle, track_id: TrackId, lines: Vec<String>) -> Result<Vec<u64>, String> {
    let state = app.state::<AppState>();
    let track = backend::track_info(&state, track_id).ok_or(GONE)?;
    let engine = Arc::clone(&state.lyrics.engine);
    let events = app.clone();
    let timed = tauri::async_runtime::spawn_blocking(move || {
        // The background pass makes way until this is done.
        let _wanted = engine.want();
        let models = engine.ensure(&mut |done, total| {
            let event = TimingModel { state: "downloading", progress: done as f64 / total.max(1) as f64, error: None };
            if done == total || done % (8 << 20) < 65_536 {
                let _ = events.emit("timing-model", event);
            }
        });
        let (state, error) = match &models {
            Ok(_) => ("ready", None),
            Err(e) => ("failed", Some(e.clone())),
        };
        let _ = events.emit("timing-model", TimingModel { state, progress: 1.0, error });
        models?;
        engine.time(&track.path, &lines)
    });
    match timed.await.map_err(|e| e.to_string())?? {
        Some(times) => Ok(times),
        None => Err(UNSURE_TIMING.to_string()),
    }
}

/// What Time automatically says when it isn't sure.
pub const UNSURE_TIMING: &str = "Couldn't time these lyrics confidently";

/// Recognize songs still without lyrics with Shazam, or not. Saved at once.
#[tauri::command]
pub async fn set_lyrics_recognize(app: AppHandle, on: bool) -> Result<SettingsDto, String> {
    let state = app.state::<AppState>();
    update_settings(&state, |settings| settings.lyrics_recognize = on);
    state.lyrics.recognizer.set_enabled(on && lock(&state.settings).lyrics_online);
    let saved = backend::save_settings_now(&state);
    saved.map_err(|_| "Couldn't save the Lyrics setting".to_string())?;
    Ok(settings_dto(&state))
}

/// Look synced lyrics up on NetEase too, or not. Saved at once.
#[tauri::command]
pub async fn set_lyrics_netease(app: AppHandle, on: bool) -> Result<SettingsDto, String> {
    let state = app.state::<AppState>();
    update_settings(&state, |settings| settings.lyrics_netease = on);
    state.lyrics.netease_on.store(on, std::sync::atomic::Ordering::Relaxed);
    lock(&state.lyrics.cache).set_netease(on);
    // Songs it skipped while off are owed a NetEase check now.
    if on {
        state.lyrics.pass.refresh();
    }
    let saved = backend::save_settings_now(&state);
    saved.map_err(|_| "Couldn't save the Lyrics setting".to_string())?;
    Ok(settings_dto(&state))
}

/// Match videos: the YouTube videos to match and the matched ones.
#[tauri::command]
pub async fn video_match_summary(state: State<'_, AppState>) -> Result<VideoMatchSummary, String> {
    let (generation, library) = video_apply::current_library(&state, None)?;
    let matcher = Arc::clone(&state.video_match);
    let links = links::load(&state.paths.video_links_file);
    let summary = tauri::async_runtime::spawn_blocking(move || matcher.summary(&library, &links));
    Ok(VideoMatchSummary { generation, ..summary.await.map_err(|e| e.to_string())? })
}

/// Start a run of Match videos suggestions; those of earlier runs stop.
#[tauri::command]
pub fn new_video_match_run(state: State<'_, AppState>) -> u64 {
    state.video_match.new_run()
}

/// The song the YouTube video at `video` most likely belongs to, for run
/// `run`, with the library generation its id belongs to.
#[tauri::command]
pub async fn suggest_video_match(state: State<'_, AppState>, video: String, run: u64) -> Result<Suggestion, String> {
    let (generation, library) = video_apply::current_library(&state, None)?;
    let matcher = Arc::clone(&state.video_match);
    let links = links::load(&state.paths.video_links_file);
    let found = tauri::async_runtime::spawn_blocking(move || matcher.suggest(&library, &links, Path::new(&video), run))
        .await
        .map_err(|e| e.to_string())??;
    Ok(Suggestion { generation, ..found })
}

/// How the video at `video` compares with a song the person chose (an id of
/// library `generation`).
#[tauri::command]
pub async fn compare_video(state: State<'_, AppState>, video: String, song_id: TrackId, generation: u64) -> Result<Suggestion, String> {
    let (generation, library) = video_apply::current_library(&state, Some(generation))?;
    let matcher = Arc::clone(&state.video_match);
    let found = tauri::async_runtime::spawn_blocking(move || matcher.compare_one(&library, Path::new(&video), song_id))
        .await
        .map_err(|e| e.to_string())??;
    Ok(Suggestion { generation, ..found })
}

/// Match the ticked rows (songs of library `generation`): their YouTube audio
/// goes to the Recycle Bin. The library then refreshes without stopping the music.
#[tauri::command]
pub async fn apply_video_matches(app: AppHandle, rows: Vec<MatchRow>, generation: u64) -> Result<MatchReport, String> {
    let worker = app.clone();
    let report = tauri::async_runtime::spawn_blocking(move || {
        let state = worker.state::<AppState>();
        video_apply::apply(&state, &rows, generation, &video_apply::recycle)
    })
    .await
    .map_err(|e| e.to_string())?;
    if report.files_changed() {
        refresh_library(&app);
    }
    Ok(report)
}

/// Take the matched video away from `song_id` (of library `generation`).
#[tauri::command]
pub fn unmatch_video(app: AppHandle, state: State<'_, AppState>, song_id: TrackId, generation: u64) -> Result<(), String> {
    video_apply::unmatch(&state, song_id, generation)?;
    refresh_library(&app);
    Ok(())
}

/// The names the interface shows for song `track_id`, for the OS media controls.
#[tauri::command]
pub fn set_shown_names(app: AppHandle, track_id: TrackId, title: String, artist: Option<String>, album: Option<String>) {
    media::set_shown_names(&app, media::ShownNames { track_id, title, artist, album });
}

/// Other-language names for search and display.
#[tauri::command]
pub fn get_aliases(state: State<'_, AppState>) -> Vec<aliases::Alias> {
    aliases::load(&state.paths.aliases_file)
}

/// Save every alias (the Edit aliases dialog's rows): checked, then saved and
/// used for lyrics lookups; what was saved comes back.
#[tauri::command]
pub fn save_aliases(state: State<'_, AppState>, rows: Vec<aliases::Alias>) -> Result<Vec<aliases::Alias>, String> {
    backend::apply_aliases(&state, rows)
}

/// Scan the music folder again without stopping the music.
fn refresh_library(app: &AppHandle) {
    let root = lock(&app.state::<AppState>().root).clone();
    if let Some(root) = root {
        backend::start_scan(app, root, ScanOrigin::Refresh);
    }
}

/// Play songs' videos in place of their covers, or not. Saved at once.
#[tauri::command]
pub async fn set_show_videos(state: State<'_, AppState>, on: bool) -> Result<SettingsDto, String> {
    update_settings(&state, |settings| settings.show_videos = on);
    backend::save_settings_now(&state).map_err(|_| "Couldn't save the Show videos setting".to_string())?;
    Ok(settings_dto(&state))
}

/// The language names show in. Saved at once.
#[tauri::command]
pub async fn set_language(state: State<'_, AppState>, language: Language) -> Result<SettingsDto, String> {
    update_settings(&state, |settings| settings.language = language);
    backend::save_settings_now(&state).map_err(|_| "Couldn't save the Language setting".to_string())?;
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
        .store(true, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use music_core::Library;

    use super::*;

    use crate::lyrics::{Found, Source};

    #[test]
    fn settings_dto_lists_pictures() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = crate::backend::test_state(Library::default(), 1);
        let pictures = Arc::new(crate::pictures::Pictures::new(dir.path().join("pictures")));
        state.cutter = crate::cutter::Cutter::start(
            Arc::clone(&pictures),
            Box::new(|_| Err("no model".into())),
            Arc::new(crate::backend::Silent),
        );
        state.pictures = Arc::clone(&pictures);
        let png = music_core::testutil::solid_png(4, [1, 2, 3]);
        let id = pictures.add("darkness", &png).unwrap();
        let dto = settings_dto(&state).pictures;
        assert_eq!(dto.keys().collect::<Vec<_>>(), ["aqua", "bluearchive", "darkness", "megumin"]);
        assert!(dto["bluearchive"].items.is_empty() && dto["bluearchive"].chosen.is_none());
        assert_eq!(dto["darkness"].chosen.as_deref(), Some(id.as_str()));
        assert_eq!(dto["darkness"].items[0].state, "ready");
    }

    #[test]
    fn lyrics_dto_maps_each_state() {
        let lines = vec![LyricLine { at_ms: 1500, text: "사랑".into() }];
        let dto = lyrics_dto(3, &Lyrics::Synced { lines }, Some(&Source::Lrclib(9)));
        let v = serde_json::to_value(dto).unwrap();
        assert_eq!(v["trackId"], 3);
        assert_eq!(v["state"], "synced");
        assert_eq!(v["lines"][0]["atMs"], 1500);
        assert_eq!(v["lines"][0]["text"], "사랑");
        assert_eq!(v["source"], "lrclib");

        let plain = lyrics_dto(3, &Lyrics::Plain { text: "la".into() }, Some(&Source::File));
        assert_eq!((plain.state, plain.text.as_str(), plain.source), ("plain", "la", Some("file")));
        assert_eq!(lyrics_dto(3, &Lyrics::Instrumental, None).state, "instrumental");
        let none = lyrics_dto(3, &Lyrics::None, None);
        assert_eq!((none.state, none.source), ("none", None));
        assert_eq!(state_dto(3, "unreachable").state, "unreachable");
    }

    #[test]
    fn found_dto_previews_six_lines() {
        let synced: String = (0..9).map(|i| format!("[00:0{i}.00]line {i}\n")).collect();
        let found = Found {
            id: 5,
            title: "Song".into(),
            artist: "Artist".into(),
            album: None,
            duration_s: Some(201.4),
            synced: Some(synced),
            plain: None,
            instrumental: false,
        };
        let dto = found_dto(&found);
        assert_eq!((dto.id, dto.duration_ms, dto.synced), (5, Some(201_400), true));
        assert_eq!(dto.preview, (0..6).map(|i| format!("line {i}")).collect::<Vec<_>>());
    }

    #[test]
    fn search_results_closest_length_first() {
        let at = |id, duration_s: Option<u64>| FoundDto {
            id,
            title: String::new(),
            artist: String::new(),
            album: None,
            duration_ms: duration_s.map(|s| s * 1000),
            synced: false,
            preview: Vec::new(),
            source: "lrclib",
        };
        let mut results = vec![at(1, Some(300)), at(2, None), at(3, Some(201)), at(4, Some(199))];
        closest_first(&mut results, Some(200_000));
        let ids: Vec<u64> = results.iter().map(|r| r.id).collect();
        assert_eq!(ids, [3, 4, 1, 2]);
    }

    #[test]
    fn settings_dto_reports_lossless() {
        let state = backend::test_state(Library::default(), 1);
        lock(&state.settings).lossless = true;
        let v = serde_json::to_value(settings_dto(&state)).unwrap();
        assert_eq!(v["lossless"], true);
        assert_eq!(v["losslessAvailable"], cfg!(windows));
        assert!(v["appearance"].is_object());
    }

    #[test]
    fn lyrics_dto_maps_netease() {
        let dto = lyrics_dto(3, &Lyrics::Plain { text: "a".into() }, Some(&Source::Netease(5)));
        assert_eq!(dto.source, Some("netease"));
    }

    #[test]
    fn a_netease_choice_is_its_synced_lyrics() {
        use crate::lyrics::netease::Netease;
        use crate::lyrics::testing::{FakeClock, fake_server};
        let lyric = serde_json::json!({ "lrc": { "lyric": "[00:00.00] 作词 : X\n[00:05.00]first\n[00:09.00]second" }, "code": 200 });
        let (url, requests) = fake_server(vec![(200, lyric.to_string()), (200, r#"{"code":200}"#.into())]);
        let lrclib = crate::lyrics::Lrclib::new("http://127.0.0.1:9", FakeClock::new());
        let netease = Netease::new(&url, FakeClock::new());
        let choice = Choice { source: "netease".into(), id: 77 };
        let (lyrics, source) = chosen_lyrics(&lrclib, &netease, Some(choice.clone())).unwrap();
        assert_eq!(source, Some(Source::Netease(77)));
        let Lyrics::Synced { lines } = lyrics else { panic!("synced") };
        assert_eq!(lines.len(), 2, "credits dropped");
        assert!(requests.lock().unwrap()[0].contains("id=77"));
        assert_eq!(chosen_lyrics(&lrclib, &netease, Some(choice)), Err("Those lyrics are no longer on NetEase".into()));
        assert_eq!(chosen_lyrics(&lrclib, &netease, None), Ok((Lyrics::None, None)));
    }

    fn heard_entry(lyrics: Lyrics, source: Option<Source>) -> crate::lyrics::cache::Entry {
        crate::lyrics::cache::Entry {
            mtime_ms: 1,
            size: 2,
            lyrics,
            source,
            pinned: false,
            checked_at_ms: 0,
            finder: 3,
            lrc: None,
            recognized: Some(crate::lyrics::cache::Recognition { title: Some("LOCO".into()), artist: Some("ITZY".into()), at_ms: 0, fitted: true, credited: true }),
            timing: None,
        }
    }

    #[test]
    fn the_credit_names_what_shazam_heard() {
        let found = heard_entry(Lyrics::Plain { text: "a".into() }, Some(Source::Lrclib(1)));
        assert_eq!(recognized_credit(&found).as_deref(), Some("LOCO — ITZY"));
        assert_eq!(recognized_credit(&heard_entry(Lyrics::None, None)), None, "nothing found under it");
        let own = heard_entry(Lyrics::Plain { text: "a".into() }, Some(Source::Own));
        assert_eq!(recognized_credit(&own), None, "the person's own lyrics");
        let mut other = found.clone();
        other.recognized.as_mut().unwrap().credited = false;
        assert_eq!(recognized_credit(&other), None, "lyrics from elsewhere since");
        let nothing = crate::lyrics::cache::Entry { recognized: None, ..found };
        assert_eq!(recognized_credit(&nothing), None);
    }

    #[test]
    fn find_lyrics_tries_the_recognized_name_first() {
        let heard = heard_entry(Lyrics::None, None).recognized.unwrap();
        let others = vec![("Loco".to_string(), None), ("loco".to_string(), Some("itzy".to_string()))];
        let queries = queries_with(Some(&heard), others);
        let names: Vec<(String, Option<String>)> = queries.into_iter().map(|q| (q.title, q.artist)).collect();
        assert_eq!(names, vec![("LOCO".into(), Some("ITZY".into())), ("Loco".into(), None)]);
        assert_eq!(queries_with(None, vec![("A".into(), None)]).len(), 1);
    }
}
