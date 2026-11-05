//! Music Player's backend: the library, playback, lyrics, playlists, photos,
//! the looks' pictures and the web page for phones. A UI starts it with
//! [`start`], calls its methods (api/) and listens to its [`Event`]s.

pub mod aliases;
pub mod api;
pub mod audio16k;
pub mod backend;
pub mod cutout;
pub mod cutter;
pub mod events;
pub mod genres;
pub mod host;
pub mod lobby;
pub mod lyrics;
pub mod media;
pub mod model;
pub mod photos;
pub mod pictures;
pub mod playlists;
pub mod recognize;
pub mod settings;
pub mod textmatch;
pub mod timing;

pub use backend::{AppState, Backend, Paths, start, start_with_output};
pub use events::{Event, Events};
