//! OS media controls: media keys, headset buttons, the Windows media flyout
//! and macOS Now Playing, through souvlaki.
//!
//! The controls are created by [`init`] on the main thread and only ever
//! touched there; updates from other threads are sent there through the
//! window's [`MediaUi::run_on_main`].

use std::cell::RefCell;
use std::ffi::c_void;
use std::fs;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use music_core::{Engine, PlayerState, TrackId, TrackMeta, find_cover};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use crate::backend::{self, Backend, lock};
use crate::view::groups::shown_credit;

/// How far the OS's plain "seek forward/backward" buttons jump.
const SEEK_STEP: Duration = Duration::from_secs(10);

thread_local! {
    static CONTROLS: RefCell<Option<MediaControls>> = const { RefCell::new(None) };
}

/// A song's title, artist and album as the OS is told them.
type Names = (String, Option<String>, Option<String>);

/// The song (and its names) the OS was last told about, so metadata is only sent on changes.
#[derive(Default)]
pub struct MediaState {
    shown: Mutex<Option<(Option<TrackId>, Option<Names>)>>,
    /// The window's part, once [`init`] made the controls.
    ui: OnceLock<MediaUi>,
}

/// The title, artist and album to tell the OS for a song: its tags, the
/// artists listed as the window lists them ("Tak feat. Ui" → "Tak, Ui").
pub fn names_for(meta: &TrackMeta) -> Names {
    (meta.title.clone(), meta.artist.as_deref().map(shown_credit), meta.album.clone())
}

impl MediaState {
    /// Whether `current` with `names` isn't what the OS was last told about (another song, or the
    /// same one renamed by Edit or a rescan); remembers it.
    fn changed(&self, current: Option<TrackId>, names: Option<Names>) -> bool {
        let now = Some((current, names));
        let mut shown = lock(&self.shown);
        if *shown == now {
            return false;
        }
        *shown = now;
        true
    }

    /// Make the next update tell the OS about the playing song again.
    fn refresh(&self) {
        *lock(&self.shown) = None;
    }
}

/// The playing song's cover may have changed: tell the OS about it again.
pub fn cover_changed(backend: &Backend) {
    backend.media.refresh();
    backend::emit_state(backend);
}

struct NowPlaying {
    title: String,
    artist: Option<String>,
    album: Option<String>,
    cover_url: Option<String>,
    duration: Option<Duration>,
}

/// What only the window can do for the media controls.
pub struct MediaUi {
    /// Run this on the thread [`init`] was called on (the controls live there).
    pub run_on_main: Box<dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync>,
    /// The OS asked to show the window.
    pub raise: Box<dyn Fn() + Send + Sync>,
}

/// Create the controls, on the main thread; `hwnd` is the window's on Windows
/// (they need it there). Without them the app works as before, so failures
/// are only logged.
pub fn init(backend: &Backend, hwnd: Option<*mut c_void>, ui: MediaUi) {
    if backend.media.ui.set(ui).is_err() {
        return; // already made
    }
    let controls = create(backend, hwnd);
    CONTROLS.with(|cell| *cell.borrow_mut() = controls);
}

fn create(backend: &Backend, hwnd: Option<*mut c_void>) -> Option<MediaControls> {
    if cfg!(windows) && hwnd.is_none() {
        eprintln!("Media controls unavailable: no window handle");
        return None;
    }
    let config = PlatformConfig {
        display_name: "Music Player",
        dbus_name: "com.musicplayer.desktop",
        hwnd,
    };
    let mut controls = MediaControls::new(config)
        .map_err(|e| eprintln!("Media controls unavailable: {e:?}"))
        .ok()?;
    let backend = backend.arc();
    controls
        .attach(move |event| on_event(&backend, event))
        .map_err(|e| eprintln!("Media controls unavailable: {e:?}"))
        .ok()?;
    Some(controls)
}

/// A media key or OS control was used.
fn on_event(backend: &Backend, event: MediaControlEvent) {
    if let MediaControlEvent::Raise = event {
        if let Some(ui) = backend.media.ui.get() {
            (ui.raise)();
        }
        return;
    }
    let _ = backend::with_engine(backend, |engine| match event {
        MediaControlEvent::Play if engine.is_paused() => {
            engine.toggle_play();
        }
        MediaControlEvent::Pause if !engine.is_paused() => {
            engine.toggle_play();
        }
        MediaControlEvent::Toggle => {
            engine.toggle_play();
        }
        MediaControlEvent::Next => engine.next(),
        MediaControlEvent::Previous => engine.previous(),
        MediaControlEvent::Stop => engine.stop(),
        MediaControlEvent::SetPosition(MediaPosition(position)) => engine.seek(position),
        MediaControlEvent::Seek(direction) => seek_by(engine, direction, SEEK_STEP),
        MediaControlEvent::SeekBy(direction, amount) => seek_by(engine, direction, amount),
        MediaControlEvent::SetVolume(volume) => engine.set_volume(volume as f32),
        _ => {}
    });
}

fn seek_by(engine: &mut Engine, direction: SeekDirection, amount: Duration) {
    let position = engine.position();
    let target = match direction {
        SeekDirection::Forward => position + amount,
        SeekDirection::Backward => position.saturating_sub(amount),
    };
    engine.seek(target);
}

/// Tell the OS what is playing. Call without holding the engine lock.
pub fn update(backend: &Backend, state: &PlayerState) {
    let media = &backend.media;
    let Some(ui) = media.ui.get() else {
        return; // no controls yet
    };
    // The names as the library has them now: an edit keeps the song's id but not its names.
    let names = state.current.and_then(|id| backend::loaded_library(backend).get(id).map(|t| names_for(&t.meta)));
    let changed = media.changed(state.current, names);
    let now_playing = match state.current {
        Some(id) if changed => now_playing(backend, id),
        _ => None,
    };

    let progress = Some(MediaPosition(Duration::from_millis(state.position_ms)));
    let playback = match (state.current, state.playing) {
        (None, _) => MediaPlayback::Stopped,
        (Some(_), true) => MediaPlayback::Playing { progress },
        (Some(_), false) => MediaPlayback::Paused { progress },
    };

    (ui.run_on_main)(Box::new(move || {
        CONTROLS.with(|cell| {
            let mut cell = cell.borrow_mut();
            let Some(controls) = cell.as_mut() else {
                return;
            };
            if let Some(info) = &now_playing {
                let metadata = MediaMetadata {
                    title: Some(&info.title),
                    artist: info.artist.as_deref(),
                    album: info.album.as_deref(),
                    cover_url: info.cover_url.as_deref(),
                    duration: info.duration,
                };
                if let Err(e) = controls.set_metadata(metadata) {
                    eprintln!("Couldn't update media controls: {e:?}");
                }
            }
            if let Err(e) = controls.set_playback(playback) {
                eprintln!("Couldn't update media controls: {e:?}");
            }
        });
    }));
}

fn now_playing(backend: &Backend, id: TrackId) -> Option<NowPlaying> {
    let state = backend;
    let library = backend::loaded_library(state);
    let track = library.get(id)?;
    let cover_url = find_cover(&track.path).and_then(|cover| {
        let ext = if cover.mime == "image/png" { "png" } else { "jpg" };
        let path = state.paths.cache_dir.join(format!("now-playing.{ext}"));
        fs::create_dir_all(&state.paths.cache_dir).ok()?;
        fs::write(&path, &cover.data).ok()?;
        Some(cover_file_url(&path))
    });
    let (title, artist, album) = names_for(&track.meta);
    Some(NowPlaying {
        title,
        artist,
        album,
        cover_url,
        duration: track.meta.duration_ms.map(Duration::from_millis),
    })
}

/// `file://` URL for the cover image handed to the OS. souvlaki strips the
/// prefix on Windows and opens the rest as a path, so it stays raw there.
pub fn cover_file_url(path: &Path) -> String {
    if cfg!(windows) {
        format!("file://{}", path.display())
    } else {
        encode_file_url(&path.to_string_lossy())
    }
}

/// `file://` plus `path` with everything except unreserved characters and
/// `/` percent-encoded as UTF-8, which is what macOS expects.
pub fn encode_file_url(path: &str) -> String {
    let mut url = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            url.push(byte as char);
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_os_is_told_the_songs_tags_with_its_artists_listed() {
        let meta = TrackMeta { title: "忘れてください".into(), artist: Some("Yorushika feat. n-buna".into()), album: Some("LIVE".into()), ..TrackMeta::default() };
        assert_eq!(names_for(&meta), ("忘れてください".into(), Some("Yorushika, n-buna".into()), Some("LIVE".into())));
        assert_eq!(names_for(&TrackMeta { title: "Rain".into(), ..TrackMeta::default() }), ("Rain".into(), None, None));
    }

    #[test]
    fn a_refresh_tells_the_os_about_the_playing_song_again() {
        // After a new album photo, the media controls need the new cover.
        let media = MediaState::default();
        let names = Some(("Rain".to_string(), None, None));
        assert!(media.changed(Some(3), names.clone()));
        assert!(!media.changed(Some(3), names.clone()));
        media.refresh();
        assert!(media.changed(Some(3), names));
    }

    #[test]
    fn encodes_unicode_and_spaces() {
        assert_eq!(
            encode_file_url("/Users/음악/My Covers/now-playing.png"),
            "file:///Users/%EC%9D%8C%EC%95%85/My%20Covers/now-playing.png"
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_url_is_raw_path() {
        assert_eq!(
            cover_file_url(Path::new(r"C:\Users\PC\now-playing.png")),
            r"file://C:\Users\PC\now-playing.png"
        );
    }

    #[test]
    fn new_names_for_the_same_song_are_told_to_the_os() {
        // Edit renames the playing song (its id stays): the media controls hear the new title.
        let media = MediaState::default();
        let names = |title: &str| Some((title.to_string(), Some("Ada Lin".to_string()), None));
        assert!(media.changed(Some(3), names("Rain")));
        assert!(!media.changed(Some(3), names("Rain")), "nothing new");
        assert!(media.changed(Some(3), names("Rain (Live)")), "renamed");
        assert!(media.changed(Some(4), names("Rain (Live)")), "another song");
        assert!(media.changed(None, None), "stopped");
    }
}