//! Library scanning and playback logic shared by the terminal and desktop players.

mod cache;
pub mod artwork;
pub mod cover;
pub mod deck;
pub mod fingerprint;
pub mod format;
pub mod engine;
pub mod exclusive;
pub mod library;
pub mod lyrics;
pub mod opus;
pub mod output;
pub mod playlists;
pub mod queue;
pub mod tags;
#[cfg(any(test, feature = "test-util"))]
pub mod testutil;

pub use cover::{Cover, find_cover};
pub use engine::{
    Engine, MAX_VOLUME, OutputInfo, OutputMode, PlayerState, RESTART_THRESHOLD, SharedOpener,
    UP_NEXT_LIMIT,
};
pub use exclusive::ExclusiveOutput;
pub use library::{Library, Track, TrackMeta, project_music_dir, read_meta, scan};
pub use output::AudioOutput;
pub use queue::{Jump, PlayQueue, Repeat, UpNext};
pub use tags::{TagEdit, write_cover, write_tags};

/// Index of a track in the scanned library.
pub type TrackId = u32;
