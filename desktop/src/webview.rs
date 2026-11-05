//! The Tauri side of the backend: its events go to the webview, the window's
//! light or dark follows the setting, and the media controls reach the window.

use std::ffi::c_void;

use tauri::{AppHandle, Emitter, Manager, Theme};

use crate::events::{Event, Events};
use crate::media::MediaUi;
use crate::settings::ColorMode;

/// Sends each event to the page under its name, with its JSON.
pub struct TauriEvents(pub AppHandle);

impl Events for TauriEvents {
    fn send(&self, event: Event) {
        let _ = self.0.emit(event.name(), event.payload());
    }
}

/// The window's light or dark (or the system's, followed live). The web view
/// reports it to the page as `prefers-color-scheme`.
pub fn apply_color_mode(app: &AppHandle, mode: ColorMode) {
    app.set_theme(match mode {
        ColorMode::System => None,
        ColorMode::Light => Some(Theme::Light),
        ColorMode::Dark => Some(Theme::Dark),
    });
}

/// What the media controls need from the window: its main thread, and a way to show it.
pub fn media_ui(app: &AppHandle) -> MediaUi {
    let main = app.clone();
    let shown = app.clone();
    MediaUi {
        run_on_main: Box::new(move |f| {
            let _ = main.run_on_main_thread(f);
        }),
        raise: Box::new(move || {
            if let Some(window) = shown.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }),
    }
}

#[cfg(windows)]
pub fn window_handle(app: &AppHandle) -> Option<*mut c_void> {
    Some(app.get_webview_window("main")?.hwnd().ok()?.0)
}

#[cfg(not(windows))]
pub fn window_handle(_app: &AppHandle) -> Option<*mut c_void> {
    None
}
