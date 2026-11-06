//! Settings remembered between launches.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use music_core::Repeat;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub library_dir: Option<PathBuf>,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub views: Views,
    pub appearance: Appearance,
    /// Play through the sound device exclusively, bit-perfect (Windows).
    #[serde(deserialize_with = "or_default")]
    pub lossless: bool,
    /// Look lyrics up on LRCLIB.
    #[serde(deserialize_with = "or_true")]
    pub lyrics_online: bool,
    /// Also look synced lyrics up on NetEase when LRCLIB has none.
    #[serde(deserialize_with = "or_true")]
    pub lyrics_netease: bool,
    /// Save lyrics as `.lrc` files beside the songs.
    #[serde(deserialize_with = "or_true")]
    pub lyrics_files: bool,
    /// The language names show in, through aliases (System follows Windows).
    #[serde(deserialize_with = "or_default")]
    pub language: Language,
    /// The window's size and place, as the egui app left it (its own; the Tauri app keeps its own).
    #[serde(deserialize_with = "or_default", skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowPlace>,
    /// The now-playing panel's tab: Up next or Lyrics (the web UI kept it in the window's storage).
    #[serde(deserialize_with = "or_default")]
    pub panel_tab: PanelTab,
    /// The library's tab (the web UI kept it in the window's storage, main.js TAB_KEY).
    #[serde(deserialize_with = "or_default")]
    pub library_tab: LibraryTab,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            library_dir: None,
            volume: 0.7,
            shuffle: false,
            repeat: Repeat::Off,
            views: Views::default(),
            appearance: Appearance::default(),
            lossless: false,
            lyrics_online: true,
            lyrics_netease: true,
            lyrics_files: true,
            language: Language::System,
            window: None,
            panel_tab: PanelTab::UpNext,
            library_tab: LibraryTab::Songs,
        }
    }
}

/// A window's inner size, and its outer position where the system gives one (not Wayland).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowPlace {
    pub width: f32,
    pub height: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    /// Maximized (the size and position are where it goes back to).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub maximized: bool,
}

/// The now-playing panel's tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelTab {
    #[default]
    UpNext,
    Lyrics,
}

/// The library's tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LibraryTab {
    #[default]
    Songs,
    Albums,
    Artists,
    Genres,
    Playlists,
}

/// The language names show in: Windows' own, or one chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    System,
    En,
    Kr,
    Jp,
}

/// How a grouped tab shows its albums, artists, genres or playlists.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum View {
    Cards,
    List,
}

/// The view of each grouped tab.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Views {
    pub albums: View,
    pub artists: View,
    pub genres: View,
    pub playlists: View,
}

/// A tab missing, or with a view this version doesn't know, gets its default.
impl<'de> Deserialize<'de> for Views {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(d)?;
        let defaults = Views::default();
        let tab = |name: &str, default: View| {
            let view = value.get(name).cloned().map(serde_json::from_value);
            view.and_then(Result::ok).unwrap_or(default)
        };
        Ok(Views {
            albums: tab("albums", defaults.albums),
            artists: tab("artists", defaults.artists),
            genres: tab("genres", defaults.genres),
            playlists: tab("playlists", defaults.playlists),
        })
    }
}

impl Default for Views {
    fn default() -> Self {
        Views {
            albums: View::Cards,
            artists: View::Cards,
            genres: View::List,
            playlists: View::Cards,
        }
    }
}

/// Light, dark, or whatever the system uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorMode {
    #[default]
    System,
    Light,
    Dark,
}

/// The accent color: the look's own, or one of the swatches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Accent {
    #[default]
    Own,
    Rose,
    Red,
    Orange,
    Amber,
    Lime,
    Green,
    Teal,
    Sky,
    Blue,
    Violet,
}

/// One of the designed looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    Glass,
    Studio,
    Vinyl,
    Neon,
    Future,
    Dj,
    /// The default; it also took the place of Dusk ("dusk" in older settings).
    #[default]
    #[serde(alias = "dusk")]
    Material,
    /// Replaced Japanese Anime ("anime" in older settings).
    #[serde(alias = "anime")]
    Konosuba,
    Bluearchive,
}

/// Konosuba's character: her colors, effects and picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Character {
    #[default]
    Megumin,
    Aqua,
    Darkness,
}

/// How the app looks. A value another version wrote that this one doesn't
/// know falls back to that field's default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Appearance {
    #[serde(deserialize_with = "or_default")]
    pub color_mode: ColorMode,
    #[serde(deserialize_with = "or_default")]
    pub accent: Accent,
    #[serde(deserialize_with = "or_default")]
    pub look: Look,
    #[serde(deserialize_with = "or_default")]
    pub character: Character,
}

/// A field's value, or its default when the value doesn't fit.
fn or_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// A flag that is on unless the file says `false`.
fn or_true<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(value.as_bool().unwrap_or(true))
}

/// The appearance these ids name, or "Unknown appearance".
pub fn parse_appearance(
    color_mode: &str,
    accent: &str,
    look: &str,
    character: &str,
) -> Result<Appearance, String> {
    fn id<T: DeserializeOwned>(text: &str) -> Result<T, String> {
        serde_json::from_value(serde_json::Value::String(text.into()))
            .map_err(|_| "Unknown appearance".to_string())
    }
    Ok(Appearance {
        color_mode: id(color_mode)?,
        accent: id(accent)?,
        look: id(look)?,
        character: id(character)?,
    })
}

/// Show `tab` ("albums", "artists", "genres" or "playlists") as `view`.
pub fn set_view(views: &mut Views, tab: &str, view: View) -> Result<(), String> {
    let slot = match tab {
        "albums" => &mut views.albums,
        "artists" => &mut views.artists,
        "genres" => &mut views.genres,
        "playlists" => &mut views.playlists,
        _ => return Err("Unknown tab".into()),
    };
    *slot = view;
    Ok(())
}

/// Saved settings, or the defaults when the file is missing or unreadable.
pub fn load(path: &Path) -> Settings {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Write via a temporary file so a crash never leaves half a settings file.
pub fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(settings)?)?;
    fs::rename(&tmp, path)
}

/// The folder to open at startup: the command-line argument, else the saved
/// folder, else the default (the project's `music` folder), whichever exists first.
pub fn resolve_library_dir(
    cli: Option<PathBuf>,
    saved: Option<PathBuf>,
    default_dir: Option<PathBuf>,
) -> Option<PathBuf> {
    [cli, saved, default_dir].into_iter().flatten().find(|dir| dir.is_dir())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn saving_drops_the_old_video_settings() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        fs::write(&file, r#"{"volume":0.3,"videoFeatures":false,"showVideos":false,"geminiKey":"k"}"#).unwrap();
        save(&file, &load(&file)).unwrap();
        let saved = fs::read_to_string(&file).unwrap();
        for gone in ["videoFeatures", "showVideos", "geminiKey"] {
            assert!(!saved.contains(gone), "{gone} still saved");
        }
        assert_eq!(load(&file).volume, 0.3);
    }

    #[test]
    fn appearance_round_trips_and_defaults_to_material() {
        assert_eq!(Settings::default().appearance, Appearance::default());
        assert_eq!(Appearance::default().look, Look::Material);
        let json = r#"{"appearance":{"colorMode":"dark","accent":"teal","look":"bluearchive"}}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.appearance.look, Look::Bluearchive);
        let text = serde_json::to_string(&settings).unwrap();
        let again: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(again, settings);
    }

    #[test]
    fn an_unknown_value_falls_back_for_that_field_only() {
        let json = r#"{"volume":0.3,"appearance":{"colorMode":"dark","accent":7,"look":"sunset"},
                       "views":{"albums":"grid","genres":"cards"}}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.volume, 0.3);
        assert_eq!(settings.appearance.color_mode, ColorMode::Dark);
        let appearance = &settings.appearance;
        assert_eq!((appearance.accent, appearance.look), (Accent::Own, Look::Material));
        assert_eq!((settings.views.albums, settings.views.genres), (View::Cards, View::Cards));
    }

    #[test]
    fn a_saved_dusk_opens_as_material() {
        let settings: Settings = serde_json::from_str(r#"{"appearance":{"look":"dusk"}}"#).unwrap();
        assert_eq!(settings.appearance.look, Look::Material);
        assert!(serde_json::to_string(&settings).unwrap().contains(r#""look":"material""#));
    }

    #[test]
    fn lyrics_online_defaults_on() {
        assert!(Settings::default().lyrics_online);
        let missing: Settings = serde_json::from_str(r#"{"volume":0.4}"#).unwrap();
        assert!(missing.lyrics_online);
        let bad: Settings = serde_json::from_str(r#"{"lyricsOnline":"yes","volume":0.4}"#).unwrap();
        assert!(bad.lyrics_online);
        assert_eq!(bad.volume, 0.4);
        let off = Settings { lyrics_online: false, ..Settings::default() };
        let again: Settings = serde_json::from_str(&serde_json::to_string(&off).unwrap()).unwrap();
        assert!(!again.lyrics_online);
    }

    #[test]
    fn language_defaults_to_system_and_round_trips() {
        assert_eq!(Settings::default().language, Language::System);
        let missing: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(missing.language, Language::System);
        let kr = Settings { language: Language::Kr, ..Settings::default() };
        let text = serde_json::to_string(&kr).unwrap();
        assert!(text.contains("\"language\":\"kr\""), "{text}");
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap().language, Language::Kr);
    }

    #[test]
    fn an_unknown_language_reads_as_system() {
        let s: Settings = serde_json::from_str(r#"{"language":"fr","volume":0.4}"#).unwrap();
        assert_eq!(s.language, Language::System);
        assert_eq!(s.volume, 0.4);
    }

    #[test]
    fn lossless_round_trips() {
        assert!(!Settings::default().lossless);
        let settings = Settings { lossless: true, ..Settings::default() };
        let text = serde_json::to_string(&settings).unwrap();
        assert!(text.contains(r#""lossless": true"#) || text.contains(r#""lossless":true"#));
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), settings);
    }

    #[test]
    fn a_bad_lossless_value_reads_as_off() {
        let json = r#"{"libraryDir":"D:\\Music","lossless":"yes","views":{"albums":"list"}}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert!(!settings.lossless);
        assert_eq!(settings.library_dir, Some(PathBuf::from(r"D:\Music")));
        assert_eq!(settings.views.albums, View::List);
    }

    #[test]
    fn parse_appearance_refuses_unknown_ids() {
        let parsed = parse_appearance("light", "violet", "dj", "megumin").unwrap();
        let ids = (parsed.color_mode, parsed.accent, parsed.look);
        assert_eq!(ids, (ColorMode::Light, Accent::Violet, Look::Dj));
        assert_eq!(parse_appearance("dim", "own", "material", "megumin"), Err("Unknown appearance".into()));
    }

    #[test]
    fn anime_is_read_as_konosuba_with_megumin() {
        let s: Settings = serde_json::from_str(r#"{"appearance":{"look":"anime"}}"#).unwrap();
        assert_eq!((s.appearance.look, s.appearance.character), (Look::Konosuba, Character::Megumin));
        assert_eq!(serde_json::to_value(s.appearance).unwrap()["look"], "konosuba");
    }

    #[test]
    fn character_round_trips_and_falls_back_to_megumin() {
        let s: Settings =
            serde_json::from_str(r#"{"appearance":{"look":"konosuba","character":"aqua"}}"#).unwrap();
        assert_eq!(s.appearance.character, Character::Aqua);
        let s: Settings = serde_json::from_str(r#"{"appearance":{"character":"bard"}}"#).unwrap();
        assert_eq!(s.appearance.character, Character::Megumin);
    }

    #[test]
    fn parse_appearance_takes_a_character() {
        let a = parse_appearance("system", "own", "konosuba", "darkness").unwrap();
        assert_eq!((a.look, a.character), (Look::Konosuba, Character::Darkness));
        assert_eq!(parse_appearance("system", "own", "konosuba", "bard").unwrap_err(), "Unknown appearance");
    }

    #[test]
    fn views_default_to_cards_except_genres() {
        assert_eq!(
            Settings::default().views,
            Views {
                albums: View::Cards,
                artists: View::Cards,
                genres: View::List,
                playlists: View::Cards,
            }
        );
    }

    #[test]
    fn old_settings_files_get_default_views() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        fs::write(&file, r#"{"volume": 0.5}"#).unwrap();
        let settings = load(&file);
        assert_eq!((settings.volume, settings.views), (0.5, Views::default()));
    }

    #[test]
    fn set_view_changes_one_tab_and_rejects_unknown_tabs() {
        let mut views = Views::default();
        set_view(&mut views, "artists", View::List).unwrap();
        assert_eq!(
            views,
            Views {
                artists: View::List,
                ..Views::default()
            }
        );
        assert_eq!(set_view(&mut views, "songs", View::List), Err("Unknown tab".into()));
    }

    #[test]
    fn missing_or_corrupt_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(&dir.path().join("nope.json")), Settings::default());
        let file = dir.path().join("settings.json");
        fs::write(&file, "{oops").unwrap();
        assert_eq!(load(&file), Settings::default());
    }

    #[test]
    fn save_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config/settings.json");
        let settings = Settings {
            library_dir: Some(dir.path().to_path_buf()),
            volume: 0.3,
            shuffle: true,
            repeat: Repeat::One,
            views: Views {
                artists: View::List,
                ..Views::default()
            },
            appearance: Appearance {
                look: Look::Vinyl,
                ..Appearance::default()
            },
            lossless: true,
            lyrics_online: false,
            lyrics_netease: false,
            lyrics_files: false,
            language: Language::Jp,
            window: Some(WindowPlace { width: 1000.0, height: 640.0, x: Some(5.0), y: None, maximized: true }),
            panel_tab: PanelTab::Lyrics,
            library_tab: LibraryTab::Genres,
        };
        save(&file, &settings).unwrap();
        assert_eq!(load(&file), settings);
        assert!(fs::read_to_string(&file).unwrap().contains("\"libraryDir\""));
    }

    #[test]
    fn resolve_priority_and_skips_missing() {
        let dir = tempfile::tempdir().unwrap();
        let mkdir = |name: &str| {
            let path = dir.path().join(name);
            fs::create_dir(&path).unwrap();
            path
        };
        let (a, b, c) = (mkdir("a"), mkdir("b"), mkdir("c"));
        let gone = dir.path().join("gone");
        assert_eq!(
            resolve_library_dir(Some(a.clone()), Some(b.clone()), Some(c.clone())),
            Some(a)
        );
        assert_eq!(
            resolve_library_dir(Some(gone.clone()), Some(b.clone()), Some(c.clone())),
            Some(b)
        );
        assert_eq!(
            resolve_library_dir(None, Some(gone.clone()), Some(c.clone())),
            Some(c)
        );
        assert_eq!(resolve_library_dir(None, Some(gone), None), None);
    }

    #[test]
    fn lyrics_netease_defaults_on() {
        assert!(Settings::default().lyrics_netease);
        let missing: Settings = serde_json::from_str(r#"{"volume":0.4}"#).unwrap();
        assert!(missing.lyrics_netease);
        let bad: Settings = serde_json::from_str(r#"{"lyricsNetease":"no","volume":0.4}"#).unwrap();
        assert!(bad.lyrics_netease);
        let off = Settings { lyrics_netease: false, ..Settings::default() };
        let again: Settings = serde_json::from_str(&serde_json::to_string(&off).unwrap()).unwrap();
        assert!(!again.lyrics_netease);
        assert!(serde_json::to_string(&off).unwrap().contains(r#""lyricsNetease":false"#));
    }

    #[test]
    fn lyrics_files_defaults_on() {
        assert!(Settings::default().lyrics_files);
        let missing: Settings = serde_json::from_str(r#"{"volume":0.4}"#).unwrap();
        assert!(missing.lyrics_files);
        let off = Settings { lyrics_files: false, ..Settings::default() };
        assert!(serde_json::to_string(&off).unwrap().contains(r#""lyricsFiles":false"#));
    }

    #[test]
    fn the_ids_are_the_web_uis() {
        // A new variant must be added here too: these matches fail to compile until it is.
        let _ = |m: ColorMode| match m { ColorMode::System | ColorMode::Light | ColorMode::Dark => () };
        let _ = |a: Accent| match a {
            Accent::Own | Accent::Rose | Accent::Red | Accent::Orange | Accent::Amber | Accent::Lime => (),
            Accent::Green | Accent::Teal | Accent::Sky | Accent::Blue | Accent::Violet => (),
        };
        let _ = |l: Look| match l {
            Look::Glass | Look::Studio | Look::Vinyl | Look::Neon | Look::Future | Look::Dj | Look::Material | Look::Konosuba | Look::Bluearchive => (),
        };
        let _ = |c: Character| match c { Character::Megumin | Character::Aqua | Character::Darkness => () };
        let ids = |values: Vec<serde_json::Value>| values.iter().map(|v| v.as_str().unwrap().to_string()).collect::<Vec<_>>();
        // The lists in desktop/ui/js/appearance.js: COLOR_MODES, ACCENTS, LOOKS, CHARACTERS.
        assert_eq!(ids([ColorMode::System, ColorMode::Light, ColorMode::Dark].iter().map(|v| serde_json::to_value(v).unwrap()).collect()), ["system", "light", "dark"]);
        let accents = [Accent::Own, Accent::Rose, Accent::Red, Accent::Orange, Accent::Amber, Accent::Lime, Accent::Green, Accent::Teal, Accent::Sky, Accent::Blue, Accent::Violet];
        assert_eq!(
            ids(accents.iter().map(|v| serde_json::to_value(v).unwrap()).collect()),
            ["own", "rose", "red", "orange", "amber", "lime", "green", "teal", "sky", "blue", "violet"]
        );
        let looks = [Look::Glass, Look::Studio, Look::Vinyl, Look::Neon, Look::Future, Look::Dj, Look::Material, Look::Konosuba, Look::Bluearchive];
        assert_eq!(
            ids(looks.iter().map(|v| serde_json::to_value(v).unwrap()).collect()),
            ["glass", "studio", "vinyl", "neon", "future", "dj", "material", "konosuba", "bluearchive"]
        );
        let characters = [Character::Megumin, Character::Aqua, Character::Darkness];
        assert_eq!(ids(characters.iter().map(|v| serde_json::to_value(v).unwrap()).collect()), ["megumin", "aqua", "darkness"]);
    }

    #[test]
    fn the_window_place_round_trips_and_old_files_open() {
        let old: Settings = serde_json::from_str(r#"{"volume":0.4}"#).unwrap();
        assert_eq!(old.window, None);
        let sized: Settings = serde_json::from_str(r#"{"window":{"width":1000,"height":700}}"#).unwrap();
        assert_eq!(sized.window, Some(WindowPlace { width: 1000.0, height: 700.0, x: None, y: None, maximized: false }));
        let placed = Settings { window: Some(WindowPlace { width: 900.0, height: 600.0, x: Some(10.0), y: Some(20.0), maximized: false }), ..Settings::default() };
        let again: Settings = serde_json::from_str(&serde_json::to_string(&placed).unwrap()).unwrap();
        assert_eq!(again.window, placed.window);
        assert!(!serde_json::to_string(&Settings::default()).unwrap().contains("window"), "left out until set");
        let broken: Settings = serde_json::from_str(r#"{"window":"big","volume":0.4}"#).unwrap();
        assert_eq!((broken.window, broken.volume), (None, 0.4), "a broken value doesn't lose the rest");
    }

    #[test]
    fn the_panel_tab_round_trips_and_old_files_open() {
        assert_eq!(Settings::default().panel_tab, PanelTab::UpNext);
        let old: Settings = serde_json::from_str(r#"{"volume":0.4}"#).unwrap();
        assert_eq!(old.panel_tab, PanelTab::UpNext);
        let lyrics = Settings { panel_tab: PanelTab::Lyrics, ..Settings::default() };
        let json = serde_json::to_string(&lyrics).unwrap();
        assert!(json.contains(r#""panelTab":"lyrics""#), "{json}");
        let again: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(again.panel_tab, PanelTab::Lyrics);
        let broken: Settings = serde_json::from_str(r#"{"panelTab":"queue"}"#).unwrap();
        assert_eq!(broken.panel_tab, PanelTab::UpNext);
    }

    #[test]
    fn a_maximized_window_is_kept_and_old_files_open() {
        // tauri-plugin-window-state kept it; files from before say nothing: not maximized.
        let old: Settings = serde_json::from_str(r#"{"window":{"width":1000,"height":700,"x":5,"y":6}}"#).unwrap();
        assert!(!old.window.unwrap().maximized);
        let big = Settings { window: Some(WindowPlace { width: 900.0, height: 600.0, x: None, y: None, maximized: true }), ..Settings::default() };
        let json = serde_json::to_string(&big).unwrap();
        assert!(json.contains(r#""maximized":true"#), "{json}");
        let again: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(again.window, big.window);
        let normal = Settings { window: Some(WindowPlace { maximized: false, ..big.window.unwrap() }), ..Settings::default() };
        assert!(!serde_json::to_string(&normal).unwrap().contains("maximized"), "left out unless maximized");
    }

    #[test]
    fn the_library_tab_round_trips_and_old_files_open() {
        assert_eq!(Settings::default().library_tab, LibraryTab::Songs);
        let old: Settings = serde_json::from_str(r#"{"volume":0.4}"#).unwrap();
        assert_eq!(old.library_tab, LibraryTab::Songs);
        let albums = Settings { library_tab: LibraryTab::Albums, ..Settings::default() };
        let json = serde_json::to_string(&albums).unwrap();
        assert!(json.contains(r#""libraryTab":"albums""#), "{json}");
        let again: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(again.library_tab, LibraryTab::Albums);
        let broken: Settings = serde_json::from_str(r#"{"libraryTab":"videos","volume":0.4}"#).unwrap();
        assert_eq!((broken.library_tab, broken.volume), (LibraryTab::Songs, 0.4), "a broken value doesn't lose the rest");
    }
}
