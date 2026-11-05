//! Settings the window shows and changes, aliases, and Find genres.

use super::update_settings;
use crate::aliases;
use crate::backend::{self, AppState, Backend, lock};
use crate::genres::{GenreFound, GenreQuery};
use crate::settings::{self, Appearance, Language, View, Views};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    pub views: Views,
    pub appearance: Appearance,
    pub lossless: bool,
    /// Exclusive output exists only on Windows for now.
    pub lossless_available: bool,
    pub lyrics_online: bool,
    pub lyrics_netease: bool,
    pub lyrics_files: bool,
    /// Songs whose `.lrc` the last sweep saved, and couldn't.
    pub lyrics_files_saved: usize,
    pub lyrics_files_failed: usize,
    pub language: Language,
    /// Songs whose lyrics have been looked up, of all songs.
    pub lyrics_checked: usize,
    pub lyrics_total: usize,
}

pub fn settings_dto(state: &AppState) -> SettingsDto {
    let progress = state.lyrics.pass.progress();
    let settings = lock(&state.settings);
    SettingsDto {
        views: settings.views.clone(),
        appearance: settings.appearance,
        lossless: settings.lossless,
        lossless_available: cfg!(windows),
        lyrics_online: settings.lyrics_online,
        lyrics_netease: settings.lyrics_netease,
        lyrics_files: settings.lyrics_files,
        lyrics_files_saved: state.lyrics.sidecars.counts().0,
        lyrics_files_failed: state.lyrics.sidecars.counts().1,
        language: settings.language,
        lyrics_checked: progress.checked,
        lyrics_total: progress.total,
    }
}

impl Backend {
    pub fn get_settings(&self) -> Result<SettingsDto, String> {
        Ok(settings_dto(self))
    }

    /// Use the color mode, accent, look and (Konosuba) character with these ids.
    /// Saved at once; the window applies the color mode.
    pub fn set_appearance(&self, color_mode: String, accent: String, look: String, character: String) -> Result<SettingsDto, String> {
        let appearance = settings::parse_appearance(&color_mode, &accent, &look, &character)?;
        self.save_appearance(appearance)
    }

    /// Use `appearance` (a UI that has it as values, not names). Saved at once.
    pub fn save_appearance(&self, appearance: settings::Appearance) -> Result<SettingsDto, String> {
        update_settings(self, |settings| settings.appearance = appearance);
        backend::save_settings_now(self).map_err(|e| format!("Couldn't save the appearance: {e}"))?;
        Ok(settings_dto(self))
    }

    /// Play exclusively and bit-perfect, or through the system mixer. Saved at once.
    pub fn set_lossless(&self, on: bool) -> Result<SettingsDto, String> {
        update_settings(self, |settings| settings.lossless = on);
        // Without a sound output there is nothing to switch, but the choice is kept.
        let _ = backend::with_engine(self, |e| e.set_lossless(on));
        let saved = backend::save_settings_now(self);
        saved.map_err(|_| "Couldn't save the Lossless setting".to_string())?;
        Ok(settings_dto(self))
    }

    /// The language names show in. Saved at once.
    pub fn set_language(&self, language: Language) -> Result<SettingsDto, String> {
        update_settings(self, |settings| settings.language = language);
        backend::save_settings_now(self).map_err(|_| "Couldn't save the Language setting".to_string())?;
        Ok(settings_dto(self))
    }

    /// Show `tab` ("albums", "artists", "genres" or "playlists") as cards or a list.
    pub fn set_view(&self, tab: String, view: View) -> Result<SettingsDto, String> {
        let mut views = lock(&self.settings).views.clone();
        settings::set_view(&mut views, &tab, view)?;
        update_settings(self, |settings| settings.views = views);
        Ok(settings_dto(self))
    }

    /// Other-language names for search and display.
    pub fn get_aliases(&self) -> Vec<aliases::Alias> {
        aliases::load(&self.paths.aliases_file)
    }

    /// Save every alias (the Edit aliases dialog's rows): checked, then saved and
    /// used for lyrics lookups; what was saved comes back.
    pub fn save_aliases(&self, rows: Vec<aliases::Alias>) -> Result<Vec<aliases::Alias>, String> {
        backend::apply_aliases(self, rows)
    }

    /// Start a run of Find genres lookups; lookups of earlier runs stop asking.
    pub fn new_genre_run(&self) -> u64 {
        self.genres.new_run()
    }

    /// Look up the genre of one album or song for Find genres run `run`. Blocks.
    pub fn find_genre(&self, query: GenreQuery, run: u64) -> Result<Option<GenreFound>, String> {
        self.genres.find(&query, run)
    }
}

#[cfg(test)]
mod tests {
    use music_core::Library;

    use super::*;

    #[test]
    fn settings_dto_says_nothing_about_removed_features() {
        let json = serde_json::to_string(&settings_dto(&backend::test_state(music_core::Library::default(), 1))).unwrap();
        let videos = ["videoFeatures", "showVideos", "mpv", "geminiKeySaved"];
        let extras = ["lyricsRecognize", "lyricsTiming", "lyricsTimed", "pictures", "hostOn", "host"];
        for gone in videos.into_iter().chain(extras) {
            assert!(!json.contains(&format!("\"{gone}\"")), "{gone}");
        }
    }

    #[test]
    fn save_appearance_keeps_and_saves_the_choice() {
        use crate::settings::{Accent, Appearance, Character, ColorMode, Look};
        let (dir, backend, _) = crate::backend::testing::started();
        let chosen = Appearance { color_mode: ColorMode::Dark, accent: Accent::Teal, look: Look::Konosuba, character: Character::Aqua };
        let dto = backend.save_appearance(chosen).unwrap();
        assert_eq!(dto.appearance, chosen);
        let saved = std::fs::read_to_string(dir.path().join("config").join("settings.json")).unwrap();
        assert!(saved.contains("\"konosuba\"") && saved.contains("\"aqua\""), "{saved}");
    }

    #[test]
    fn settings_saved_at_once_from_many_threads_all_succeed_and_the_last_wins() {
        use crate::settings::{Accent, Appearance};
        let (dir, backend, _) = crate::backend::testing::started();
        let accents = [Accent::Rose, Accent::Teal, Accent::Sky, Accent::Lime];
        let threads: Vec<_> = (0..8)
            .map(|i| {
                let backend = std::sync::Arc::clone(&backend);
                std::thread::spawn(move || (0..40).all(|_| backend.save_appearance(Appearance { accent: accents[i % 4], ..Appearance::default() }).is_ok()))
            })
            .collect();
        assert!(threads.into_iter().all(|t| t.join().unwrap()), "every save succeeded");
        let last = backend.save_appearance(Appearance { accent: Accent::Violet, ..Appearance::default() }).unwrap();
        assert_eq!(last.appearance.accent, Accent::Violet);
        let saved = std::fs::read_to_string(dir.path().join("config").join("settings.json")).unwrap();
        assert!(saved.contains("\"violet\""), "the file has the last choice");
    }

    #[test]
    fn settings_dto_reports_lossless() {
        let state = backend::test_state(Library::default(), 1);
        lock(&state.settings).lossless = true;
        let v = serde_json::to_value(settings_dto(&state)).unwrap();
        assert_eq!(v["lossless"], true);
        assert_eq!(v["losslessAvailable"], cfg!(windows));
        assert!(v["appearance"].is_object());
    }
}
