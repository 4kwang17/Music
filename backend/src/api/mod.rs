//! What the window can ask the backend: one method per question, grouped as the
//! window's parts are. Methods that wait on the network or the disk block; the
//! app calls them off its UI thread.

use std::sync::atomic::Ordering;

use crate::backend::{AppState, Settings, lock};

pub(crate) mod library;
pub mod lyrics;
pub(crate) mod photos;
mod player;
mod playlists;
pub mod settings;

/// Change the settings; the ticker saves them within a second.
pub(crate) fn update_settings(state: &AppState, change: impl FnOnce(&mut Settings)) {
    change(&mut lock(&state.settings));
    state.settings_dirty.store(true, Ordering::SeqCst);
}
