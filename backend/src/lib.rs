//! Music Player's backend: the library, playback, lyrics, playlists and
//! photos. A UI starts it with
//! [`start`], calls its methods (api/) and listens to its [`Event`]s.

pub mod aliases;
pub mod api;
pub mod backend;
pub mod events;
pub mod genres;
pub mod lyrics;
pub mod media;
pub mod photos;
pub mod playlists;
pub mod settings;
pub mod textmatch;
pub mod view;

pub use backend::{AppState, Backend, Paths, start, start_with_output};
pub use events::{Event, Events};
