//! What the window can ask the backend: one method per command (commands.rs
//! wraps each for Tauri), grouped as the window's parts are. Methods that wait
//! on the network or the disk block; Tauri's wrappers run them off its threads.

use std::sync::atomic::Ordering;

use crate::backend::{AppState, Settings, lock};

mod host;
mod library;
pub mod lyrics;
mod photos;
mod player;
mod playlists;
pub mod settings;

/// Change the settings; the ticker saves them within a second.
pub(crate) fn update_settings(state: &AppState, change: impl FnOnce(&mut Settings)) {
    change(&mut lock(&state.settings));
    state.settings_dirty.store(true, Ordering::SeqCst);
}
