//! The Tauri side of the backend: its events go to the webview, the window's
//! light or dark follows the setting, and the media controls reach the window.

use std::ffi::c_void;

use tauri::{AppHandle, Emitter, Manager, Theme};

use music_backend::events::{Event, Events};
use music_backend::media::MediaUi;
use music_backend::settings::ColorMode;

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

#[cfg(test)]
mod tests {
    use music_backend::Paths;

    #[test]
    fn paths_match_tauris_folders() {
        use tauri::Manager;

        let mut context = tauri::test::mock_context(tauri::test::noop_assets());
        context.config_mut().identifier = "com.musicplayer.desktop".into();
        let app = tauri::test::mock_builder().build(context).unwrap();
        let paths = Paths::for_identifier(&app.config().identifier).unwrap();
        assert_eq!(paths.config_dir, app.path().app_config_dir().unwrap());
        assert_eq!(paths.cache_dir, app.path().app_cache_dir().unwrap());
        assert_eq!(paths.settings_file, paths.config_dir.join("settings.json"));
        assert_eq!(paths.cache_file, paths.cache_dir.join("library-cache.json"));
        assert_eq!(paths.aliases_file, paths.config_dir.join("aliases.json"));
    }
}
