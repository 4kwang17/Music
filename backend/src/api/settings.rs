//! Settings the window shows and changes, aliases, and Find genres.

use std::collections::BTreeMap;

use super::update_settings;
use crate::aliases;
use crate::backend::{self, AppState, Backend, lock};
use crate::cutter::GalleryDto;
use crate::genres::{GenreFound, GenreQuery};
use crate::pictures;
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
    pub lyrics_recognize: bool,
    /// Songs Shazam named, of those it was asked about.
    pub lyrics_recognized_named: usize,
    pub lyrics_recognized_asked: usize,
    pub lyrics_timing: bool,
    /// Songs timed on this PC, of those that are or were plain.
    pub lyrics_timed: usize,
    pub lyrics_timing_total: usize,
    pub lyrics_timing_left: usize,
    pub language: Language,
    /// Songs whose lyrics have been looked up, of all songs.
    pub lyrics_checked: usize,
    pub lyrics_total: usize,
    /// The looks' picture galleries, by slot (pictures.rs).
    pub pictures: BTreeMap<String, GalleryDto>,
}

pub fn settings_dto(state: &AppState) -> SettingsDto {
    let progress = state.lyrics.pass.progress();
    let (named, asked) = state.lyrics.recognizer.progress();
    let (timed, timing_total, timing_left) = state.lyrics.timer.progress();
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
        lyrics_recognize: settings.lyrics_recognize,
        lyrics_recognized_named: named,
        lyrics_recognized_asked: asked,
        lyrics_timing: settings.lyrics_timing,
        lyrics_timed: timed,
        lyrics_timing_total: timing_total,
        lyrics_timing_left: timing_left,
        language: settings.language,
        lyrics_checked: progress.checked,
        lyrics_total: progress.total,
        pictures: pictures::SLOTS
            .iter()
            .filter_map(|slot| state.cutter.gallery(slot).ok().map(|gallery| (slot.to_string(), gallery)))
            .collect(),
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
    use std::sync::Arc;

    use music_core::Library;

    use super::*;

    #[test]
    fn settings_dto_lists_pictures() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = crate::backend::test_state(Library::default(), 1);
        let pictures = Arc::new(crate::pictures::Pictures::new(dir.path().join("pictures")));
        state.cutter = crate::cutter::Cutter::start(
            Arc::clone(&pictures),
            Box::new(|_| Err("no model".into())),
            Arc::new(crate::backend::Silent),
        );
        state.pictures = Arc::clone(&pictures);
        let png = music_core::testutil::solid_png(4, [1, 2, 3]);
        let id = pictures.add("darkness", &png).unwrap();
        let dto = settings_dto(&state).pictures;
        assert_eq!(dto.keys().collect::<Vec<_>>(), ["aqua", "bluearchive", "darkness", "megumin"]);
        assert!(dto["bluearchive"].items.is_empty() && dto["bluearchive"].chosen.is_none());
        assert_eq!(dto["darkness"].chosen.as_deref(), Some(id.as_str()));
        assert_eq!(dto["darkness"].items[0].state, "ready");
    }

    #[test]
    fn settings_dto_says_nothing_about_videos() {
        let json = serde_json::to_string(&settings_dto(&backend::test_state(music_core::Library::default(), 1))).unwrap();
        for gone in ["videoFeatures", "showVideos", "mpv", "geminiKeySaved"] {
            assert!(!json.contains(&format!("\"{gone}\"")), "{gone}");
        }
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
