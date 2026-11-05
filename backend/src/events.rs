//! What the backend tells the window: one [`Event`] per event name the web UI
//! listens for, with the same JSON. The UI side supplies [`Events`] (Tauri's
//! forwards each to the webview; a native UI can read them directly).

use music_core::{PlayerState, TrackId};
use serde::Serialize;


#[derive(Clone, Debug)]
pub enum Event {
    PlayerState(PlayerState),
    PlayerPosition(Position),
    PlayerError(PlayerError),
    LibraryScan(ScanProgress),
    LibraryChanged,
    PlaylistsChanged,
    PhotosChanged,
    LyricsChanged(LyricsChanged),
    LyricsProgress(LyricsProgress),
    LyricsFiles(LyricsFiles),
}

impl Event {
    /// The name the web UI listens for.
    pub fn name(&self) -> &'static str {
        match self {
            Event::PlayerState(_) => "player-state",
            Event::PlayerPosition(_) => "player-position",
            Event::PlayerError(_) => "player-error",
            Event::LibraryScan(_) => "library-scan",
            Event::LibraryChanged => "library-changed",
            Event::PlaylistsChanged => "playlists-changed",
            Event::PhotosChanged => "photos-changed",
            Event::LyricsChanged(_) => "lyrics-changed",
            Event::LyricsProgress(_) => "lyrics-progress",
            Event::LyricsFiles(_) => "lyrics-files",
        }
    }

    /// Its JSON, as the web UI receives it; `null` for the ones that carry nothing.
    pub fn payload(&self) -> serde_json::Value {
        match self {
            Event::PlayerState(p) => json(p),
            Event::PlayerPosition(p) => json(p),
            Event::PlayerError(p) => json(p),
            Event::LibraryScan(p) => json(p),
            Event::LibraryChanged | Event::PlaylistsChanged | Event::PhotosChanged => serde_json::Value::Null,
            Event::LyricsChanged(p) => json(p),
            Event::LyricsProgress(p) => json(p),
            Event::LyricsFiles(p) => json(p),
        }
    }
}

/// A payload as JSON.
fn json<T: Serialize>(payload: &T) -> serde_json::Value {
    serde_json::to_value(payload).expect("event payloads serialize")
}

/// Where the backend's events go.
pub trait Events: Send + Sync + 'static {
    fn send(&self, event: Event);
}

/// Keeps every event sent (tests).
#[cfg(any(test, feature = "test-util"))]
#[derive(Default)]
pub struct Recorder(std::sync::Mutex<Vec<Event>>);

#[cfg(any(test, feature = "test-util"))]
impl Recorder {
    /// The names of the events sent so far, in order.
    pub fn names(&self) -> Vec<&'static str> {
        self.0.lock().unwrap().iter().map(Event::name).collect()
    }
}

#[cfg(any(test, feature = "test-util"))]
impl Events for Recorder {
    fn send(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

/// A scan's progress: files read of those found.
#[derive(Clone, Debug, Serialize)]
pub struct ScanProgress {
    pub done: usize,
    pub total: usize,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub position_ms: u64,
    pub duration_ms: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PlayerError {
    pub message: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsChanged {
    pub track_id: TrackId,
}

/// The lyrics pass's progress: songs checked of all of them.
#[derive(Clone, Debug, Serialize)]
pub struct LyricsProgress {
    pub checked: usize,
    pub total: usize,
}

/// How the last sweep of `.lrc` files went.
#[derive(Clone, Debug, Serialize)]
pub struct LyricsFiles {
    pub saved: usize,
    pub failed: usize,
}

#[cfg(test)]
mod tests {
    use music_core::{PlayerState, Repeat};
    use serde_json::json;

    use super::*;

    #[test]
    fn each_event_keeps_its_name_and_json() {
        let state = PlayerState {
            current: Some(4),
            playing: true,
            position_ms: 1000,
            duration_ms: Some(2000),
            volume: 0.5,
            shuffle: false,
            repeat: Repeat::All,
            queue: vec![7],
            up_next: Vec::new(),
            output: None,
        };
        let cases: Vec<(Event, &str, serde_json::Value)> = vec![
            (
                Event::PlayerState(state),
                "player-state",
                json!({"current": 4, "playing": true, "positionMs": 1000, "durationMs": 2000, "volume": 0.5,
                       "shuffle": false, "repeat": "all", "queue": [7], "upNext": [], "output": null}),
            ),
            (
                Event::PlayerPosition(Position { position_ms: 1500, duration_ms: None }),
                "player-position",
                json!({"positionMs": 1500, "durationMs": null}),
            ),
            (Event::PlayerError(PlayerError { message: "gone".into() }), "player-error", json!({"message": "gone"})),
            (Event::LibraryScan(ScanProgress { done: 3, total: 10 }), "library-scan", json!({"done": 3, "total": 10})),
            (Event::LibraryChanged, "library-changed", json!(null)),
            (Event::PlaylistsChanged, "playlists-changed", json!(null)),
            (Event::PhotosChanged, "photos-changed", json!(null)),
            (Event::LyricsChanged(LyricsChanged { track_id: 7 }), "lyrics-changed", json!({"trackId": 7})),
            (
                Event::LyricsProgress(LyricsProgress { checked: 5, total: 9 }),
                "lyrics-progress",
                json!({"checked": 5, "total": 9}),
            ),
            (Event::LyricsFiles(LyricsFiles { saved: 2, failed: 1 }), "lyrics-files", json!({"saved": 2, "failed": 1})),
        ];
        for (event, name, payload) in cases {
            assert_eq!(event.name(), name);
            assert_eq!(event.payload(), payload, "{name}");
        }
    }

    #[test]
    fn the_recorder_keeps_the_names_in_order() {
        let recorder = Recorder::default();
        recorder.send(Event::LibraryChanged);
        recorder.send(Event::PhotosChanged);
        assert_eq!(recorder.names(), ["library-changed", "photos-changed"]);
    }
}
