//! Library scanning and playback logic shared by the terminal and desktop players.

mod cache;
pub mod cover;
pub mod library;
pub mod queue;
#[cfg(any(test, feature = "test-util"))]
pub mod testutil;

pub use cover::{Cover, find_cover};
pub use library::{Library, Track, TrackMeta, read_meta, scan};
pub use queue::{Jump, PlayQueue, Repeat, UpNext};

/// Index of a track in the scanned library.
pub type TrackId = u32;
