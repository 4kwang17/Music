//! App state shared by the commands, the scan thread and the ticker thread.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use music_core::{
    AudioOutput, Engine, Library, PlayerState, TagEdit, Track, TrackId, find_cover, write_tags,
};
use serde::Serialize;
use tauri::http::Response;
use tauri::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use tauri::{AppHandle, Emitter, Manager, Theme};

use crate::cutout::{OrtSegmenter, Segmenter};
use crate::cutter::{Cutter, GalleryDto, MakeSegmenter, Notify};
use crate::model::{self, MODEL_SHA256, MODEL_SIZE, MODEL_URL};
use crate::pictures::Pictures;
use crate::videomatch::run::VideoMatcher;
use crate::youtube::jobs::{JobDto, JobsNotify};
use crate::youtube::tools::Sources;
use crate::youtube::{ToolsDto, ToolsNotify, YouTube};
use crate::genres::{self, GenreFinder};
use crate::aliases::{Alias, AliasBook};
use crate::lyrics::names::uses_names;
use crate::lyrics::{self, Lyricist, Progress, SystemClock, TrackInfo};
use crate::playlists::Playlists;
pub use crate::settings::Settings;
use crate::settings::{self, ColorMode};

const TICK: Duration = Duration::from_millis(200);
/// At most 10 `library-scan` events per second.
const SCAN_EVENT_INTERVAL: Duration = Duration::from_millis(100);
const SETTINGS_SAVE_INTERVAL: Duration = Duration::from_secs(1);
const LYRICS_EVENT_INTERVAL: Duration = Duration::from_millis(500);

pub struct Paths {
    pub settings_file: PathBuf,
    pub cache_file: PathBuf,
    /// Also holds the cover image handed to the OS media controls.
    pub cache_dir: PathBuf,
    /// The app's config folder: settings.json and the looks' pictures (lobby.rs).
    pub config_dir: PathBuf,
    /// Which songs play which YouTube videos (videomatch::links).
    pub video_links_file: PathBuf,
    /// Other-language names for search and display (aliases.rs).
    pub aliases_file: PathBuf,
    /// Match videos' fingerprints of songs (videomatch::run).
    pub fingerprints_dir: PathBuf,
}

pub struct AppState {
    /// `None` when no audio output device could be opened.
    pub engine: Mutex<Option<Engine>>,
    pub library: RwLock<Arc<Library>>,
    /// Scan generation of the loaded library; changes whenever track ids do.
    pub library_generation: AtomicU64,
    /// Folder being shown or scanned.
    pub root: Mutex<Option<PathBuf>>,
    pub scanning: AtomicBool,
    /// Latest scan started; results of older scans are dropped.
    pub scan_generation: AtomicU64,
    pub settings: Mutex<Settings>,
    pub settings_dirty: AtomicBool,
    pub audio_error: Option<String>,
    pub paths: Paths,
    /// Goes up whenever a photo changes; image addresses carry it.
    pub photo_version: AtomicU64,
    /// Held while music files are written, so two writes never meet.
    pub file_writes: Mutex<()>,
    /// The playlists in the music folder, matched to `library`.
    pub playlists: RwLock<Playlists>,
    pub lyrics: Lyricist,
    /// Looks genres up for Find genres.
    pub genres: Arc<GenreFinder>,
    /// The looks' picture galleries (pictures.rs).
    pub pictures: Arc<Pictures>,
    /// Cuts the galleries' pictures out in the background (cutter.rs).
    pub cutter: Cutter,
    /// The YouTube tab: its tools and download queue (youtube/).
    pub youtube: Arc<YouTube>,
    /// Match videos (videomatch::run).
    pub video_match: Arc<VideoMatcher>,
    /// Songs Match videos replaced (YouTube copy → the person's song, offset
    /// ms), for the next refresh to carry playback over.
    pub pending_moves: Mutex<HashMap<PathBuf, (PathBuf, i64)>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackDto {
    pub id: TrackId,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub duration_ms: Option<u64>,
    pub genre: Option<String>,
    /// File name, so search can match it.
    pub file: String,
    pub folder: String,
    /// Whether a video plays in place of its cover (video.rs).
    pub has_video: bool,
    /// The video's time at the song's start (a matched video; 0 beside its song).
    pub video_offset_ms: i64,
    /// The YouTube video it was downloaded from (`[<id>]` in its file name).
    pub youtube_id: Option<String>,
}

impl From<&Track> for TrackDto {
    fn from(track: &Track) -> Self {
        let meta = track.meta.clone();
        TrackDto {
            id: track.id,
            title: meta.title,
            artist: meta.artist,
            album: meta.album,
            album_artist: meta.album_artist,
            track_no: meta.track_no,
            disc_no: meta.disc_no,
            duration_ms: meta.duration_ms,
            genre: meta.genre,
            file: file_name(&track.path),
            folder: track.folder.clone(),
            has_video: track.video.is_some(),
            video_offset_ms: track.video_offset_ms,
            // A song matched to a YouTube video counts as that video In library.
            youtube_id: crate::youtube::jobs::youtube_id(&track.path)
                .or_else(|| track.video.as_deref().and_then(crate::youtube::jobs::youtube_id)),
        }
    }
}

/// What an edit changed: how many songs were saved and which failed.
#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditReport {
    pub updated: usize,
    pub failed: Vec<EditFailure>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditFailure {
    pub file: String,
    pub error: String,
}

/// Run `write`, which rewrites the file at `path`. If that file is playing,
/// the engine stays locked until the song is reopened (see
/// [`Engine::rewrite_current`]), so playback can't move on from it meanwhile.
pub(crate) fn write_track<T>(
    engine: &Mutex<Option<Engine>>,
    path: &Path,
    write: impl FnOnce() -> T,
) -> T {
    let playing = |e: &&mut Engine| {
        let current = e.current().and_then(|id| e.library().get(id));
        current.is_some_and(|track| track.path == path)
    };
    let mut guard = lock(engine);
    if let Some(engine) = guard.as_mut().filter(playing) {
        return engine.rewrite_current(write);
    }
    drop(guard);
    write()
}

/// Write `edit` into the files of `ids`. Returns a copy of `library` with
/// their re-read metadata (same order, same ids) and what saved or failed.
pub fn apply_edits(
    library: &Library,
    ids: &[TrackId],
    edit: &TagEdit,
    engine: &Mutex<Option<Engine>>,
) -> (Library, EditReport) {
    let mut edited = library.clone();
    let mut report = EditReport::default();
    for &id in ids {
        let Some(track) = edited.tracks.get_mut(id as usize) else {
            report.failed.push(EditFailure {
                file: format!("track {id}"),
                error: "it is not in the library".into(),
            });
            continue;
        };
        match write_track(engine, &track.path, || write_tags(&track.path, edit)) {
            Ok(meta) => {
                track.meta = meta;
                report.updated += 1;
            }
            Err(e) => report.failed.push(EditFailure {
                file: path_in(&library.root, &track.path),
                error: format!("{e:#}"),
            }),
        }
    }
    (edited, report)
}

/// Save tag edits and show them without interrupting playback. `generation`
/// is the library generation the track ids come from.
pub fn edit_tracks(
    app: &AppHandle,
    ids: &[TrackId],
    edit: &TagEdit,
    generation: u64,
) -> Result<EditReport, String> {
    let report = edit_library(&app.state::<AppState>(), ids, edit, generation)?;
    let _ = app.emit("library-changed", ());
    emit_state(app);
    Ok(report)
}

/// [`edit_tracks`] without the events: write the files, then swap in the
/// library with their new metadata.
fn edit_library(
    state: &AppState,
    ids: &[TrackId],
    edit: &TagEdit,
    generation: u64,
) -> Result<EditReport, String> {
    if state.scanning.load(Ordering::SeqCst) {
        return Err("Wait for the scan to finish before editing".into());
    }
    // Every scan numbers the songs anew, so older ids may be other songs now.
    if state.library_generation.load(Ordering::SeqCst) != generation {
        return Err("The library was rescanned. Select the songs again".into());
    }
    let writing = lock(&state.file_writes);
    // A scan that started while this waited for the lock reads these files.
    if state.scanning.load(Ordering::SeqCst) {
        return Err("Wait for the scan to finish before editing".into());
    }
    let (edited, report) = apply_edits(&loaded_library(state), ids, edit, &state.engine);
    drop(writing);

    // A scan that finished meanwhile has newer track ids; keep its library.
    if state.library_generation.load(Ordering::SeqCst) == generation {
        let edited = Arc::new(edited);
        *state.library.write().unwrap_or_else(PoisonError::into_inner) = edited.clone();
        // Lyrics are looked up by title, artist and album: use the new ones.
        let changed: Vec<TrackInfo> = ids.iter().filter_map(|&id| edited.get(id)).map(lyrics::track_info).collect();
        state.lyrics.sidecars.set_names(&changed);
        state.lyrics.pass.update_tracks(changed);
        if let Some(engine) = lock(&state.engine).as_mut() {
            engine.swap_library(edited);
        }
    }
    Ok(report)
}

/// Where `path` is inside the music folder `root`, e.g. `Yorushika\Elma\Rain.flac`.
pub(crate) fn path_in(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).display().to_string()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryDto {
    pub root: Option<String>,
    pub root_name: Option<String>,
    pub scanning: bool,
    pub generation: u64,
    pub audio_error: Option<String>,
    pub tracks: Vec<TrackDto>,
}

#[derive(Clone, Serialize)]
pub struct ScanProgress {
    pub done: usize,
    pub total: usize,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub position_ms: u64,
    pub duration_ms: Option<u64>,
}

#[derive(Clone, Serialize)]
pub struct PlayerError {
    pub message: String,
}

/// Lock a mutex even if a thread panicked while holding it; the data is
/// still usable for a music player.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn loaded_library(state: &AppState) -> Arc<Library> {
    state
        .library
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Load settings, open the audio device, then start the ticker and the first scan.
/// The window's light or dark (or the system's, followed live). The web view
/// reports it to the page as `prefers-color-scheme`.
pub fn apply_color_mode(app: &AppHandle, mode: ColorMode) {
    app.set_theme(match mode {
        ColorMode::System => None,
        ColorMode::Light => Some(Theme::Light),
        ColorMode::Dark => Some(Theme::Dark),
    });
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let cache_dir = app.path().app_cache_dir()?;
    let config_dir = app.path().app_config_dir()?;
    let paths = Paths {
        settings_file: config_dir.join("settings.json"),
        cache_file: cache_dir.join("library-cache.json"),
        video_links_file: config_dir.join("video-links.json"),
        aliases_file: config_dir.join("aliases.json"),
        fingerprints_dir: cache_dir.join("fingerprints"),
        cache_dir,
        config_dir,
    };
    let settings = settings::load(&paths.settings_file);
    let fingerprints_dir = paths.fingerprints_dir.clone();
    let pictures = Arc::new(Pictures::new(paths.config_dir.join("pictures")));
    let paths_models = paths.cache_dir.join("models");
    // Earlier versions kept one picture per look; they become each gallery's first.
    if let Err(e) = pictures.migrate(&paths.config_dir) {
        eprintln!("pictures: {e}");
    }
    pictures.tidy();
    let youtube = start_youtube(app, &paths);
    let lyrics_cache = paths.cache_dir.join("lyrics-cache.json");
    let aliases = crate::aliases::load(&paths.aliases_file);
    apply_color_mode(app, settings.appearance.color_mode);
    let root = settings::resolve_library_dir(
        std::env::args().nth(1).map(PathBuf::from),
        settings.library_dir.clone(),
        Some(music_core::project_music_dir()),
    );

    let (engine, audio_error) = match AudioOutput::open_default() {
        Ok(output) => {
            let mut engine = with_exclusive(Engine::new(Arc::new(Library::default()), output));
            engine.set_lossless(settings.lossless);
            engine.set_volume(settings.volume);
            engine.set_shuffle(settings.shuffle);
            engine.set_repeat(settings.repeat);
            (Some(engine), None)
        }
        Err(e) => (None, Some(format!("{e:#}"))),
    };

    app.manage(AppState {
        engine: Mutex::new(engine),
        library: RwLock::new(Arc::new(Library::default())),
        library_generation: AtomicU64::new(0),
        root: Mutex::new(None),
        scanning: AtomicBool::new(false),
        scan_generation: AtomicU64::new(0),
        settings: Mutex::new(settings),
        settings_dirty: AtomicBool::new(false),
        audio_error,
        paths,
        photo_version: AtomicU64::new(crate::photos::start_version()),
        file_writes: Mutex::new(()),
        playlists: RwLock::new(Playlists::default()),
        lyrics: start_lyrics(app, &lyrics_cache, &paths_models, aliases),
        genres: Arc::new(GenreFinder::new(genres::ITUNES, genres::DEEZER, Arc::new(SystemClock))),
        cutter: start_cutter(app, &pictures, paths_models),
        pictures,
        youtube,
        video_match: Arc::new(VideoMatcher::new(fingerprints_dir)),
        pending_moves: Mutex::new(HashMap::new()),
    });
    let state = app.state::<AppState>();
    let netease = lock(&state.settings).lyrics_netease;
    state.lyrics.netease_on.store(netease, std::sync::atomic::Ordering::Relaxed);
    lock(&state.lyrics.cache).set_netease(netease);
    state.lyrics.sidecars.set_enabled(lock(&state.settings).lyrics_files);
    state.lyrics.pass.set_enabled(lock(&state.settings).lyrics_online);
    let recognize = { let s = lock(&state.settings); s.lyrics_online && s.lyrics_recognize };
    state.lyrics.recognizer.set_enabled(recognize);
    let timing = { let s = lock(&state.settings); s.lyrics_online && s.lyrics_timing };
    if timing {
        start_timing(app);
    }
    start_ticker(app.clone());
    if let Some(root) = root {
        start_scan(app, root, ScanOrigin::Startup);
    }
    Ok(())
}

#[derive(Clone, Serialize)]
struct LyricsProgress {
    checked: usize,
    total: usize,
}

/// The lyrics pass, reporting its progress (at most every 500 ms) and each
/// song whose lyrics it found.
fn start_lyrics(app: &AppHandle, cache_file: &Path, models: &Path, aliases: Vec<Alias>) -> Lyricist {
    let (progress_app, found_app) = (app.clone(), app.clone());
    let last = Mutex::new(None::<Instant>);
    let on_progress = Box::new(move |p: Progress| {
        let mut last = lock(&last);
        if p.checked == p.total || last.is_none_or(|at| at.elapsed() >= LYRICS_EVENT_INTERVAL) {
            *last = Some(Instant::now());
            let progress = LyricsProgress { checked: p.checked, total: p.total };
            let _ = progress_app.emit("lyrics-progress", progress);
        }
    });
    let on_found = Arc::new(move |path: &Path| {
        let state = found_app.state::<AppState>();
        let library = state.library.read().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(track) = library.tracks.iter().find(|t| t.path == path) {
            let changed = crate::commands::LyricsChanged { track_id: track.id };
            let _ = found_app.emit("lyrics-changed", changed);
        }
    });
    let files_app = app.clone();
    let on_files = Box::new(move |saved: usize, failed: usize| {
        let _ = files_app.emit("lyrics-files", crate::commands::LyricsFiles { saved, failed });
    });
    let recognized_app = app.clone();
    let on_recognized = Box::new(move |named: usize, asked: usize| {
        let _ = recognized_app.emit("lyrics-recognized", crate::commands::LyricsRecognized { named, asked });
    });
    let timing_app = app.clone();
    let on_timing = Box::new(move |timed: usize, total: usize, left: usize| {
        let _ = timing_app.emit("timing-progress", crate::commands::TimingProgress { timed, total, left });
    });
    Lyricist::start(
        cache_file,
        lyrics::LRCLIB,
        lyrics::NETEASE,
        lyrics::SHAZAM,
        models,
        aliases,
        on_progress,
        on_found,
        on_files,
        on_recognized,
        on_timing,
    )
}

/// The timing models, downloaded if needed (with `timing-model` events);
/// then the timing pass runs. In the background.
pub fn start_timing(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        let state = app.state::<AppState>();
        let mut last = -1i64;
        let mut progress = |done: u64, total: u64| {
            let percent = (done * 100 / total.max(1)) as i64;
            if percent != last {
                last = percent;
                let event = crate::commands::TimingModel { state: "downloading", progress: done as f64 / total.max(1) as f64, error: None };
                let _ = app.emit("timing-model", event);
            }
        };
        match state.lyrics.engine.ensure(&mut progress) {
            Ok(_) => {
                let _ = app.emit("timing-model", crate::commands::TimingModel { state: "ready", progress: 1.0, error: None });
                let on = { let s = lock(&state.settings); s.lyrics_online && s.lyrics_timing };
                state.lyrics.timer.set_enabled(on);
            }
            Err(e) => {
                let _ = app.emit("timing-model", crate::commands::TimingModel { state: "failed", progress: 0.0, error: Some(e) });
            }
        }
    });
}

/// Save the aliases (checked), use them for lyrics lookups at once, and look
/// the songs without lyrics whose names they changed up again.
pub fn apply_aliases(state: &AppState, rows: Vec<Alias>) -> Result<Vec<Alias>, String> {
    let rows = crate::aliases::check(rows)?;
    crate::aliases::save(&state.paths.aliases_file, &rows).map_err(|_| "Couldn't save the aliases".to_string())?;
    let touched = {
        let mut book = state.lyrics.aliases.write().unwrap_or_else(PoisonError::into_inner);
        let touched = crate::aliases::touched(book.rows(), &rows);
        *book = AliasBook::new(&rows);
        touched
    };
    if !touched.is_empty() {
        let library = loaded_library(state);
        let uses = |t: &&music_core::Track| uses_names(&t.meta.title, t.meta.artist.as_deref(), &touched);
        state.lyrics.pass.recheck(library.tracks.iter().filter(uses).map(|t| t.path.clone()).collect());
    }
    Ok(rows)
}

/// Keep the person's own lyrics (pasted or from a .lrc file) for the song,
/// never replaced by lookups.
pub fn keep_own_lyrics(state: &AppState, track_id: TrackId, text: &str) -> Result<crate::commands::LyricsDto, String> {
    let track = track_info(state, track_id).ok_or("That song is no longer in the library")?;
    let lyrics = music_core::lyrics::parse_lrc(text);
    if lyrics == music_core::lyrics::Lyrics::None {
        return Err("Add some lyrics first".into());
    }
    let dto = crate::commands::lyrics_dto(track_id, &lyrics, Some(&lyrics::Source::Own));
    let mut cache = lock(&state.lyrics.cache);
    cache.record(&track.path, lyrics, Some(lyrics::Source::Own), lyrics::Clock::now_ms(&SystemClock), true);
    let _ = cache.save();
    Ok(dto)
}

/// A library song as a lyrics lookup sees it.
pub fn track_info(state: &AppState, id: TrackId) -> Option<TrackInfo> {
    let library = state.library.read().unwrap_or_else(PoisonError::into_inner);
    library.get(id).map(lyrics::track_info)
}

/// Why a folder is scanned. Only a folder the user picked is remembered: a
/// startup fallback (say, to ~/Music while an external drive is unplugged)
/// must not replace the saved choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanOrigin {
    Startup,
    Chosen,
    Rescan,
    /// A download added songs: playback carries on (Engine::refresh_library).
    Refresh,
}

/// Scan `root` on a background thread, then swap in the new library.
pub fn start_scan(app: &AppHandle, root: PathBuf, origin: ScanOrigin) {
    let state = app.state::<AppState>();
    let generation = state.scan_generation.fetch_add(1, Ordering::SeqCst) + 1;
    *lock(&state.root) = Some(root.clone());
    state.scanning.store(true, Ordering::SeqCst);
    let _ = app.emit("library-scan", ScanProgress { done: 0, total: 0 });

    let app = app.clone();
    thread::spawn(move || {
        let state = app.state::<AppState>();
        let mut last_event = Instant::now();
        let cache = Some(state.paths.cache_file.as_path());
        let library = scan_after_writes(&state, &root, cache, |done, total| {
            if done == total || last_event.elapsed() >= SCAN_EVENT_INTERVAL {
                last_event = Instant::now();
                let _ = app.emit("library-scan", ScanProgress { done, total });
            }
        });
        if state.scan_generation.load(Ordering::SeqCst) != generation {
            return; // a newer scan replaced this one
        }

        let library = Arc::new(library);
        {
            // Together, so readers holding the lock see a library with its own generation.
            let mut loaded = state.library.write().unwrap_or_else(PoisonError::into_inner);
            *loaded = library.clone();
            state.library_generation.store(generation, Ordering::SeqCst);
        }
        if let Some(engine) = lock(&state.engine).as_mut() {
            let moved = take_moves(&mut lock(&state.pending_moves), &library);
            if origin == ScanOrigin::Refresh {
                engine.refresh_library_moving(library, &moved);
            } else {
                engine.set_library(library);
            }
        }
        if origin == ScanOrigin::Chosen {
            lock(&state.settings).library_dir = Some(root);
            state.settings_dirty.store(true, Ordering::SeqCst);
        }
        // A scan numbers the songs anew; match the playlists to them again.
        crate::playlists::reload(&state);
        let tracks = state.library.read().unwrap_or_else(PoisonError::into_inner).clone();
        let infos: Vec<TrackInfo> = tracks.tracks.iter().map(lyrics::track_info).collect();
        state.lyrics.sidecars.set_names(&infos);
        state.lyrics.sweep.set_library(tracks.root.clone(), infos.iter().map(|t| t.path.clone()).collect());
        state.lyrics.recognizer.set_library(infos.clone());
        state.lyrics.timer.set_library(infos.clone());
        state.lyrics.pass.set_library(infos);
        state.scanning.store(false, Ordering::SeqCst);

        let _ = app.emit("library-changed", ());
        let _ = app.emit("playlists-changed", ());
        // Photos are kept in the library's folder, and the scan may have tidied them.
        let _ = app.emit("photos-changed", ());
        emit_state(&app);
    });
}

/// The moves (Match videos) a refreshed `library` carries playback over:
/// those whose old file it no longer has. A scan that read the folder before
/// a file went leaves that move for the refresh after it.
fn take_moves(
    pending: &mut HashMap<PathBuf, (PathBuf, i64)>,
    library: &Library,
) -> HashMap<PathBuf, (PathBuf, i64)> {
    let present: std::collections::HashSet<&Path> = library.tracks.iter().map(|t| t.path.as_path()).collect();
    let gone: Vec<PathBuf> = pending.keys().filter(|from| !present.contains(from.as_path())).cloned().collect();
    gone.into_iter().filter_map(|from| pending.remove_entry(&from)).collect()
}

/// Scan `root` once no music file is being written, since the scan reads
/// them. `scanning` is already set, and writes check it once they hold the
/// lock, so none starts meanwhile.
fn scan_after_writes(
    state: &AppState,
    root: &Path,
    cache: Option<&Path>,
    progress: impl FnMut(usize, usize),
) -> Library {
    drop(lock(&state.file_writes));
    let mut library = music_core::scan(root, cache, progress);
    crate::videomatch::links::apply(&mut library, &crate::videomatch::links::load(&state.paths.video_links_file));
    library
}

/// Every [`TICK`]: advance finished tracks, report the position and save
/// changed settings. Runs independently of the window, so playback keeps
/// moving on while it is minimized.
pub fn start_ticker(app: AppHandle) {
    thread::spawn(move || {
        let state = app.state::<AppState>();
        let mut last_save = Instant::now();
        loop {
            thread::sleep(TICK);
            let (changed, position) = match lock(&state.engine).as_mut() {
                Some(engine) => {
                    let changed = engine.tick();
                    let s = engine.state();
                    let position = s.playing.then_some(Position {
                        position_ms: s.position_ms,
                        duration_ms: s.duration_ms,
                    });
                    (changed, position)
                }
                None => (false, None),
            };
            if changed {
                emit_state(&app);
            }
            if let Some(position) = position {
                let _ = app.emit("player-position", position);
            }
            if last_save.elapsed() >= SETTINGS_SAVE_INTERVAL {
                last_save = Instant::now();
                save_settings_if_dirty(&state);
            }
        }
    });
}

/// Let the engine play exclusively when Lossless is on (Windows only).
#[cfg(windows)]
fn with_exclusive(engine: Engine) -> Engine {
    use music_core::ExclusiveOutput;
    use music_core::exclusive::wasapi_opener;

    let exclusive = ExclusiveOutput::new(wasapi_opener());
    engine.with_exclusive(exclusive, Box::new(AudioOutput::open_default))
}

#[cfg(not(windows))]
fn with_exclusive(engine: Engine) -> Engine {
    engine
}

pub fn save_settings_if_dirty(state: &AppState) {
    if state.settings_dirty.load(Ordering::SeqCst) {
        let _ = save_settings_now(state);
    }
}

/// Write the settings now. When that fails they stay marked unsaved, so a
/// later save tries again.
pub fn save_settings_now(state: &AppState) -> std::io::Result<()> {
    state.settings_dirty.store(false, Ordering::SeqCst);
    let settings = lock(&state.settings).clone();
    let saved = settings::save(&state.paths.settings_file, &settings);
    if saved.is_err() {
        state.settings_dirty.store(true, Ordering::SeqCst);
    }
    saved
}

/// Send the player state (and any playback error) to the UI and the OS media controls.
pub fn emit_state(app: &AppHandle) {
    let state = app.state::<AppState>();
    let (snapshot, error) = match lock(&state.engine).as_mut() {
        Some(engine) => (engine.state(), engine.take_error()),
        None => return,
    };
    if let Some(message) = error {
        let _ = app.emit("player-error", PlayerError { message });
    }
    let _ = app.emit("player-state", &snapshot);
    crate::media::update(app, &snapshot);
    prioritize_lyrics(&state, &snapshot);
}

/// Look up the playing song's lyrics and the next ten's first.
fn prioritize_lyrics(state: &AppState, snapshot: &PlayerState) {
    let library = state.library.read().unwrap_or_else(PoisonError::into_inner).clone();
    let upcoming = snapshot.queue.iter().copied().chain(snapshot.up_next.iter().map(|u| u.track));
    let paths = snapshot
        .current
        .into_iter()
        .chain(upcoming)
        .take(11)
        .filter_map(|id| library.get(id).map(|t| t.path.clone()))
        .collect();
    state.lyrics.pass.prioritize(paths);
}

/// Run `f` on the engine, then report the new state. The engine lock is
/// released before anything is emitted.
pub fn with_engine<T>(app: &AppHandle, f: impl FnOnce(&mut Engine) -> T) -> Result<T, String> {
    let state = app.state::<AppState>();
    let result = match lock(&state.engine).as_mut() {
        Some(engine) => f(engine),
        None => return Err(no_audio_message(&state)),
    };
    emit_state(app);
    Ok(result)
}

pub fn no_audio_message(state: &AppState) -> String {
    match &state.audio_error {
        Some(e) => format!("No audio output device: {e}"),
        None => "No audio output device".into(),
    }
}

pub fn library_dto(state: &AppState) -> LibraryDto {
    let library = loaded_library(state);
    let root = lock(&state.root).clone();
    LibraryDto {
        root: root.as_ref().map(|r| r.display().to_string()),
        root_name: root
            .as_ref()
            .and_then(|r| r.file_name())
            .map(|n| n.to_string_lossy().into_owned()),
        scanning: state.scanning.load(Ordering::SeqCst),
        generation: state.library_generation.load(Ordering::SeqCst),
        audio_error: state.audio_error.clone(),
        tracks: library.tracks.iter().map(TrackDto::from).collect(),
    }
}

/// Serve `cover://localhost/<track id>` from the loaded library.
pub fn cover_response_for(app: &AppHandle, request_path: &str) -> Response<Vec<u8>> {
    cover_response(&loaded_library(&app.state::<AppState>()), request_path)
}

/// The cover of the track whose id is the request path (`/<id>`), or 404.
/// URLs carry the library generation, so caching them for long is safe.
pub fn cover_response(library: &Library, request_path: &str) -> Response<Vec<u8>> {
    let cover = request_path
        .trim_start_matches('/')
        .parse::<TrackId>()
        .ok()
        .and_then(|id| library.get(id))
        .and_then(|track| find_cover(&track.path));
    let response = match cover {
        Some(cover) => Response::builder()
            .header(CONTENT_TYPE, cover.mime)
            .header(CACHE_CONTROL, "max-age=31536000, immutable")
            .body(cover.data),
        None => Response::builder().status(404).body(Vec::new()),
    };
    response.expect("static response parts are valid")
}

/// What the cutout worker says, sent to the window as events.
struct WindowNotify(AppHandle);

#[derive(Clone, Serialize)]
struct PictureChanged {
    slot: String,
    gallery: GalleryDto,
}

#[derive(Clone, Serialize)]
struct CutoutModel<'a> {
    state: &'a str,
    progress: f64,
    error: Option<&'a str>,
}

impl Notify for WindowNotify {
    fn picture_changed(&self, slot: &str) {
        let Some(state) = self.0.try_state::<AppState>() else { return };
        if let Ok(gallery) = state.cutter.gallery(slot) {
            let _ = self.0.emit("picture-changed", PictureChanged { slot: slot.to_string(), gallery });
        }
    }

    fn model(&self, state: &str, progress: f64, error: Option<&str>) {
        let _ = self.0.emit("cutout-model", CutoutModel { state, progress, error });
    }
}

/// Start the cutout worker; the model downloads into `models` the first time
/// a picture needs cutting.
fn start_cutter(app: &AppHandle, pictures: &Arc<Pictures>, models: PathBuf) -> Cutter {
    let make: MakeSegmenter = Box::new(move |progress| {
        let file = model::ensure_model(&models, MODEL_URL, MODEL_SIZE, MODEL_SHA256, progress)?;
        Ok(Box::new(OrtSegmenter::load(&file)?) as Box<dyn Segmenter>)
    });
    Cutter::start(Arc::clone(pictures), make, Arc::new(WindowNotify(app.clone())))
}

/// What the YouTube tab's backend says, sent to the window as events; a
/// finished download rescans the music folder.
struct YouTubeNotify(AppHandle);

#[derive(Clone, Serialize)]
struct YouTubeJobs {
    jobs: Vec<JobDto>,
}

impl ToolsNotify for YouTubeNotify {
    fn tools(&self, status: ToolsDto) {
        let _ = self.0.emit("youtube-tools", status);
    }
}

impl JobsNotify for YouTubeNotify {
    fn jobs(&self, jobs: Vec<JobDto>) {
        let _ = self.0.emit("youtube-jobs", YouTubeJobs { jobs });
    }

    fn finished(&self) {
        let Some(state) = self.0.try_state::<AppState>() else { return };
        let root = lock(&state.root).clone();
        if let Some(root) = root {
            start_scan(&self.0, root, ScanOrigin::Refresh);
        }
    }
}

/// Start the YouTube tab's backend: tools in the cache folder, the queue in
/// the config folder, downloads under the music folder.
fn start_youtube(app: &AppHandle, paths: &Paths) -> Arc<YouTube> {
    let handle = app.clone();
    let root = Box::new(move || handle.try_state::<AppState>().and_then(|state| lock(&state.root).clone()));
    let notify = Arc::new(YouTubeNotify(app.clone()));
    Arc::new(YouTube::start(
        paths.cache_dir.join("tools"),
        Sources::official(),
        paths.config_dir.join("youtube").join("jobs.json"),
        root,
        Arc::clone(&notify) as Arc<dyn ToolsNotify>,
        notify as Arc<dyn JobsNotify>,
    ))
}

/// Tells nobody (tests).
#[cfg(test)]
pub(crate) struct Silent;

#[cfg(test)]
impl ToolsNotify for Silent {
    fn tools(&self, _status: ToolsDto) {}
}

#[cfg(test)]
impl JobsNotify for Silent {
    fn jobs(&self, _jobs: Vec<JobDto>) {}
    fn finished(&self) {}
}

#[cfg(test)]
impl Notify for Silent {
    fn picture_changed(&self, _slot: &str) {}
    fn model(&self, _state: &str, _progress: f64, _error: Option<&str>) {}
}

/// A number no other test state has used.
#[cfg(test)]
fn generation_stamp() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{nanos}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst))
}

/// App state for tests: `library` loaded as scan `generation`, from its root,
/// and no sound output.
#[cfg(test)]
pub(crate) fn test_state(library: Library, generation: u64) -> AppState {
    let pictures = Arc::new(Pictures::new(std::env::temp_dir().join("music-test-pictures-unused")));
    AppState {
        engine: Mutex::new(None),
        root: Mutex::new(Some(library.root.clone())),
        library: RwLock::new(Arc::new(library)),
        library_generation: AtomicU64::new(generation),
        scanning: AtomicBool::new(false),
        scan_generation: AtomicU64::new(generation),
        settings: Mutex::new(Settings::default()),
        settings_dirty: AtomicBool::new(false),
        audio_error: None,
        photo_version: AtomicU64::new(1),
        file_writes: Mutex::new(()),
        playlists: RwLock::new(Playlists::default()),
        // Nothing listens there; the pass stays off in tests.
        lyrics: Lyricist::start(
            &PathBuf::new(),
            "http://127.0.0.1:9",
            "http://127.0.0.1:9",
            "http://127.0.0.1:9",
            &PathBuf::new(),
            Vec::new(),
            Box::new(|_| {}),
            Arc::new(|_| {}),
            Box::new(|_, _| {}),
            Box::new(|_, _| {}),
            Box::new(|_, _, _| {}),
        ),
        genres: Arc::new(GenreFinder::new("http://127.0.0.1:9", "http://127.0.0.1:9", Arc::new(SystemClock))),
        pictures: Arc::clone(&pictures),
        cutter: Cutter::start(pictures, Box::new(|_| Err("no model in tests".into())), Arc::new(Silent)),
        youtube: {
            // Its own folder per test: the queue keeps a file.
            let dir = std::env::temp_dir().join(format!("music-test-youtube-{}", generation_stamp()));
            let nowhere = || "http://127.0.0.1:9/x".to_string();
            let sources = Sources {
                ytdlp_url: nowhere(),
                ytdlp_sums_url: nowhere(),
                ffmpeg_release_url: nowhere(),
                deno_zip_url: nowhere(),
                deno_sums_url: nowhere(),
            };
            Arc::new(YouTube::start(dir.join("tools"), sources, dir.join("jobs.json"), Box::new(|| None), Arc::new(Silent), Arc::new(Silent)))
        },
        video_match: Arc::new(VideoMatcher::new(
            std::env::temp_dir().join(format!("music-test-fingerprints-{}", generation_stamp())),
        )),
        pending_moves: Mutex::new(HashMap::new()),
        paths: Paths {
            settings_file: PathBuf::new(),
            cache_file: PathBuf::new(),
            cache_dir: PathBuf::new(),
            config_dir: PathBuf::new(),
            video_links_file: PathBuf::new(),
            aliases_file: PathBuf::new(),
            fingerprints_dir: PathBuf::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use music_core::lyrics::Lyrics;
    use music_core::testutil::{TestTags, solid_png, tag, virtual_output, write_wav};
    use music_core::{read_meta, scan};

    use super::*;
    use crate::lyrics::Clock;

    #[test]
    fn saving_settings_now_reports_a_failure_and_keeps_them_unsaved() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("not-a-folder");
        fs::write(&blocker, "").unwrap();
        let mut state = test_state(Library::default(), 1);
        state.paths.settings_file = blocker.join("settings.json");
        state.settings_dirty.store(true, Ordering::SeqCst);

        assert!(save_settings_now(&state).is_err());
        assert!(state.settings_dirty.load(Ordering::SeqCst));

        state.paths.settings_file = dir.path().join("settings.json");
        save_settings_now(&state).unwrap();
        assert!(!state.settings_dirty.load(Ordering::SeqCst));
        assert!(state.paths.settings_file.exists());
    }

    #[test]
    fn track_dto_is_camel_case_with_file_name() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("Album/one.wav");
        write_wav(&wav, 0.2, 440.0);
        tag(
            &wav,
            &TestTags {
                title: Some("One"),
                album_artist: Some("Various"),
                ..Default::default()
            },
        );
        let library = scan(dir.path(), None, |_, _| {});

        let v = serde_json::to_value(TrackDto::from(&library.tracks[0])).unwrap();
        assert_eq!(v["file"], "one.wav");
        assert_eq!(v["title"], "One");
        assert_eq!(v["albumArtist"], "Various");
        assert_eq!(v["folder"], "Album");
        assert!(v["durationMs"].as_u64().unwrap() > 0);
        assert_eq!(v["hasVideo"], false);
        std::fs::write(dir.path().join("Album/one.video.webm"), b"webm").unwrap();
        let library = scan(dir.path(), None, |_, _| {});
        assert_eq!(serde_json::to_value(TrackDto::from(&library.tracks[0])).unwrap()["hasVideo"], true);
    }

    #[test]
    fn a_refresh_takes_only_the_moves_whose_old_file_it_no_longer_has() {
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("still.wav"), 0.2, 440.0);
        let library = scan(dir.path(), None, |_, _| {});
        let (still, gone) = (dir.path().join("still.wav"), dir.path().join("gone.wav"));
        let mut pending = HashMap::from([
            (still.clone(), (dir.path().join("x.wav"), 0)),
            (gone.clone(), (dir.path().join("y.wav"), 1500)),
        ]);
        // A refresh that scanned before still.wav was recycled leaves its move for the next one.
        let taken = take_moves(&mut pending, &library);
        assert_eq!(taken.keys().collect::<Vec<_>>(), vec![&gone]);
        assert_eq!(pending.keys().collect::<Vec<_>>(), vec![&still]);
    }

    /// `Album/a.wav`, a YouTube video, and a link file between them (offset 3.1 s).
    fn linked_library(dir: &Path) -> PathBuf {
        write_wav(&dir.join("Album/a.wav"), 0.2, 440.0);
        let video = dir.join("YouTube/Chan/A [aaaaaaaaaaa].video.mp4");
        fs::create_dir_all(video.parent().unwrap()).unwrap();
        fs::write(&video, b"mp4").unwrap();
        let links_file = dir.join("config/video-links.json");
        let link = crate::videomatch::links::Link { song: dir.join("Album/a.wav"), video, offset_ms: 3100 };
        crate::videomatch::links::save(&links_file, &[link]).unwrap();
        links_file
    }

    #[test]
    fn a_scan_gives_linked_songs_their_video() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = test_state(Library::default(), 1);
        state.paths.video_links_file = linked_library(dir.path());
        let library = scan_after_writes(&state, dir.path(), None, |_, _| {});
        let v = serde_json::to_value(TrackDto::from(&library.tracks[0])).unwrap();
        assert_eq!(v["hasVideo"], true);
        assert_eq!(v["videoOffsetMs"], 3100);
        assert_eq!(v["youtubeId"], "aaaaaaaaaaa", "a matched video counts as In library");
    }

    #[test]
    fn an_edit_keeps_a_linked_songs_video() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = test_state(Library::default(), 3);
        state.paths.video_links_file = linked_library(dir.path());
        let library = scan_after_writes(&state, dir.path(), None, |_, _| {});
        *state.library.write().unwrap() = Arc::new(library);
        state.library_generation.store(3, Ordering::SeqCst);
        edit_library(&state, &[0], &rock(), 3).unwrap();
        let track = &loaded_library(&state).tracks[0];
        assert!(track.video.is_some());
        assert_eq!(track.video_offset_ms, 3100);
    }

    #[test]
    fn track_dto_includes_genre() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        write_wav(&wav, 0.2, 440.0);
        tag(
            &wav,
            &TestTags {
                genre: Some("Piano"),
                ..Default::default()
            },
        );
        let library = scan(dir.path(), None, |_, _| {});
        let v = serde_json::to_value(TrackDto::from(&library.tracks[0])).unwrap();
        assert_eq!(v["genre"], "Piano");
    }

    #[test]
    fn apply_edits_updates_only_the_given_ids() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.wav", "b.wav", "c.wav"] {
            write_wav(&dir.path().join(name), 0.2, 440.0);
        }
        let library = scan(dir.path(), None, |_, _| {});
        let rock = TagEdit {
            genre: Some("Rock".into()),
            ..Default::default()
        };

        let (edited, report) = apply_edits(&library, &[0, 2], &rock, &Mutex::new(None));

        assert_eq!(report, EditReport { updated: 2, failed: vec![] });
        let genres: Vec<_> = edited.tracks.iter().map(|t| t.meta.genre.clone()).collect();
        assert_eq!(genres, [Some("Rock".to_string()), None, Some("Rock".to_string())]);
        assert!(
            edited
                .tracks
                .iter()
                .zip(&library.tracks)
                .all(|(a, b)| a.id == b.id && a.path == b.path)
        );
        assert_eq!(read_meta(&library.tracks[2].path).genre.as_deref(), Some("Rock"));
    }

    #[test]
    fn apply_edits_reports_failures_and_keeps_going() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("Sub").join("a.wav"), dir.path().join("b.wav"));
        write_wav(&a, 0.2, 440.0);
        write_wav(&b, 0.2, 440.0);
        let library = scan(dir.path(), None, |_, _| {});
        let mut permissions = fs::metadata(&a).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&a, permissions.clone()).unwrap();
        let rock = TagEdit {
            genre: Some("Rock".into()),
            ..Default::default()
        };

        let (edited, report) = apply_edits(&library, &[0, 1, 99], &rock, &Mutex::new(None));

        assert_eq!(report.updated, 1);
        let failed: Vec<_> = report.failed.iter().map(|f| f.file.as_str()).collect();
        // Where in the music folder, since names repeat across albums.
        let a_shown = Path::new("Sub").join("a.wav").display().to_string();
        assert_eq!(failed, [a_shown.as_str(), "track 99"]);
        assert_eq!(edited.tracks[0].meta.genre, None);
        assert_eq!(edited.tracks[1].meta.genre.as_deref(), Some("Rock"));

        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(&a, permissions).unwrap();
    }

    fn rock() -> TagEdit {
        TagEdit {
            genre: Some("Rock".into()),
            ..Default::default()
        }
    }

    #[test]
    fn edit_library_saves_and_shows_the_edit() {
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("a.wav"), 0.2, 440.0);
        let state = test_state(scan(dir.path(), None, |_, _| {}), 3);

        let report = edit_library(&state, &[0], &rock(), 3).unwrap();

        assert_eq!(report, EditReport { updated: 1, failed: vec![] });
        assert_eq!(loaded_library(&state).tracks[0].meta.genre.as_deref(), Some("Rock"));
    }

    #[test]
    fn an_edit_gives_the_lyrics_pass_the_new_tags() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("a.wav");
        write_wav(&song, 0.2, 440.0);
        let state = test_state(scan(dir.path(), None, |_, _| {}), 3);
        // As a finished scan does.
        let tracks = loaded_library(&state).tracks.iter().map(lyrics::track_info).collect();
        state.lyrics.pass.set_library(tracks);
        let fixed = TagEdit { title: Some("Real Title".into()), ..Default::default() };

        edit_library(&state, &[0], &fixed, 3).unwrap();

        let known = state.lyrics.pass.track(&song).map(|t| t.title);
        assert_eq!(known.as_deref(), Some("Real Title"));
    }

    #[test]
    fn edits_from_before_a_rescan_are_refused() {
        // Every scan numbers the songs anew, so old ids could be other songs.
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        write_wav(&wav, 0.2, 440.0);
        let state = test_state(scan(dir.path(), None, |_, _| {}), 3);

        let result = edit_library(&state, &[0], &rock(), 2);

        assert!(result.is_err());
        assert_eq!(read_meta(&wav).genre, None);
    }

    #[test]
    fn music_file_writes_wait_for_each_other() {
        // Edits and album photos write the same files, so they take turns.
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("a.wav"), 0.2, 440.0);
        let state = test_state(scan(dir.path(), None, |_, _| {}), 3);
        let done = AtomicBool::new(false);
        let writing = lock(&state.file_writes);

        thread::scope(|s| {
            let edit = s.spawn(|| {
                let result = edit_library(&state, &[0], &rock(), 3);
                done.store(true, Ordering::SeqCst);
                result
            });
            thread::sleep(Duration::from_millis(100));
            assert!(!done.load(Ordering::SeqCst));
            drop(writing);
            assert!(edit.join().unwrap().is_ok());
        });
    }

    #[test]
    fn an_edit_waiting_for_a_write_refuses_if_a_scan_starts_meanwhile() {
        // The scan reads the files, so it mustn't run while they're written.
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("a.wav"), 0.2, 440.0);
        let state = test_state(scan(dir.path(), None, |_, _| {}), 3);
        let writing = lock(&state.file_writes);

        thread::scope(|s| {
            let edit = s.spawn(|| edit_library(&state, &[0], &rock(), 3));
            thread::sleep(Duration::from_millis(100)); // the edit waits for the write
            state.scanning.store(true, Ordering::SeqCst);
            drop(writing);
            let refused = "Wait for the scan to finish before editing";
            assert_eq!(edit.join().unwrap().unwrap_err(), refused);
        });
    }

    #[test]
    fn a_scan_waits_for_music_file_writes() {
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("a.wav"), 0.2, 440.0);
        let state = test_state(scan(dir.path(), None, |_, _| {}), 3);
        let writing = lock(&state.file_writes);

        thread::scope(|s| {
            let scanned = s.spawn(|| scan_after_writes(&state, dir.path(), None, |_, _| {}));
            thread::sleep(Duration::from_millis(100));
            assert!(!scanned.is_finished());
            drop(writing);
            assert_eq!(scanned.join().unwrap().tracks.len(), 1);
        });
    }

    #[test]
    fn rewriting_the_playing_file_keeps_it_playing() {
        // A rewrite can leave the file without audio for a moment (lofty
        // rewrites a whole M4A whose tags grew). Playback mustn't move on
        // meanwhile, and goes on from where it was.
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("a.wav"), 60.0, 440.0);
        write_wav(&dir.path().join("b.wav"), 60.0, 440.0);
        let library = Arc::new(scan(dir.path(), None, |_, _| {}));
        let path = library.tracks[0].path.clone();
        let wav = fs::read(&path).unwrap();
        let engine = Mutex::new(Some(Engine::new(library, virtual_output())));
        lock(&engine).as_mut().unwrap().play_context(vec![0, 1], 0);
        thread::sleep(Duration::from_millis(30)); // seconds into the song, at test speed
        let before = lock(&engine).as_ref().unwrap().position();

        let done = AtomicBool::new(false);
        thread::scope(|s| {
            s.spawn(|| {
                while !done.load(Ordering::SeqCst) {
                    if let Some(engine) = lock(&engine).as_mut() {
                        engine.tick();
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            });
            write_track(&engine, &path, || {
                fs::write(&path, &wav[..44]).unwrap();
                thread::sleep(Duration::from_millis(300));
                fs::write(&path, &wav).unwrap();
            });
            done.store(true, Ordering::SeqCst);
        });

        let engine = lock(&engine);
        let engine = engine.as_ref().unwrap();
        assert_eq!(engine.current(), Some(0));
        assert!(!engine.is_paused());
        let after = engine.position();
        assert!(after + Duration::from_millis(500) >= before, "{before:?} → {after:?}");
        assert!(after < before + Duration::from_secs(10), "{before:?} → {after:?}");
    }

    #[test]
    fn cover_response_codes() {
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("a.wav"), 0.2, 440.0);
        fs::write(dir.path().join("cover.png"), solid_png(4, [1, 2, 3])).unwrap();
        let library = scan(dir.path(), None, |_, _| {});

        assert_eq!(cover_response(&library, "/999").status(), 404);
        assert_eq!(cover_response(&library, "/abc").status(), 404);
        let response = cover_response(&library, "/0");
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["content-type"], "image/png");
        assert_eq!(response.body(), &solid_png(4, [1, 2, 3]));
    }

    #[test]
    fn saving_aliases_rechecks_songs_that_use_them() {
        let dir = tempfile::tempdir().unwrap();
        let named = [("a.wav", "10. 설국", "Yorushika"), ("b.wav", "Other", "Someone"), ("c.wav", "설국", "X")];
        for (file, title, artist) in named {
            let song = dir.path().join(file);
            write_wav(&song, 0.2, 440.0);
            tag(&song, &TestTags { title: Some(title), artist: Some(artist), ..Default::default() });
        }
        let mut state = test_state(scan(dir.path(), None, |_, _| {}), 3);
        state.paths.aliases_file = dir.path().join("aliases.json");
        let tracks = loaded_library(&state).tracks.iter().map(lyrics::track_info).collect();
        state.lyrics.pass.set_library(tracks);
        let now = SystemClock.now_ms();
        let (a, b, c) = (dir.path().join("a.wav"), dir.path().join("b.wav"), dir.path().join("c.wav"));
        {
            let mut cache = lock(&state.lyrics.cache);
            cache.record(&a, Lyrics::None, None, now, false);
            cache.record(&b, Lyrics::None, None, now, false);
            cache.record(&c, Lyrics::None, None, now, true);
        }
        let row = Alias { en: Some("Snow Country".into()), kr: Some("설국".into()), jp: Some("雪国".into()) };

        apply_aliases(&state, vec![row]).unwrap();

        let cache = lock(&state.lyrics.cache);
        let needs = |path: &Path| cache.needs_check(path, crate::lyrics::file_stamp(path), now);
        assert!(needs(&a), "its title is in the new alias");
        assert!(!needs(&b), "untouched");
        assert!(!needs(&c), "a person's choice is kept (alias_change_skips_pinned)");
        assert!(state.lyrics.aliases.read().unwrap().row("雪国").is_some(), "lookups use the new aliases");
        assert_eq!(crate::aliases::load(&state.paths.aliases_file).len(), 1, "saved");
    }

    #[test]
    fn own_lyrics_are_pinned_and_synced() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("a.wav");
        write_wav(&song, 0.2, 440.0);
        let state = test_state(scan(dir.path(), None, |_, _| {}), 3);
        let id = loaded_library(&state).tracks[0].id;

        let dto = keep_own_lyrics(&state, id, "[00:01.00]First\n[00:02.00]Second").unwrap();
        assert_eq!((dto.state, dto.source, dto.lines.len()), ("synced", Some("own"), 2));
        let entry = lock(&state.lyrics.cache).current(&song, crate::lyrics::file_stamp(&song)).cloned().unwrap();
        assert!(entry.pinned);
        assert_eq!(entry.source, Some(crate::lyrics::Source::Own));

        assert_eq!(keep_own_lyrics(&state, id, "  \n ").err().as_deref(), Some("Add some lyrics first"));
    }
}
