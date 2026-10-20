//! Library scanning and playback logic shared by the terminal and desktop players.

mod cache;
pub mod cover;
pub mod engine;
pub mod library;
pub mod output;
pub mod queue;
#[cfg(any(test, feature = "test-util"))]
pub mod testutil;

pub use cover::{Cover, find_cover};
pub use engine::{Engine, MAX_VOLUME, PlayerState, RESTART_THRESHOLD, UP_NEXT_LIMIT};
pub use library::{Library, Track, TrackMeta, project_music_dir, read_meta, scan};
pub use output::AudioOutput;
pub use queue::{Jump, PlayQueue, Repeat, UpNext};

/// Index of a track in the scanned library.
pub type TrackId = u32;
