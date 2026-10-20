//! Library scanning and playback logic shared by the terminal and desktop players.

pub mod queue;

pub use queue::{Jump, PlayQueue, Repeat, UpNext};

/// Index of a track in the scanned library.
pub type TrackId = u32;
