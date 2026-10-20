//! Settings remembered between launches.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use music_core::Repeat;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub library_dir: Option<PathBuf>,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub views: Views,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            library_dir: None,
            volume: 0.7,
            shuffle: false,
            repeat: Repeat::Off,
            views: Views::default(),
        }
    }
}

/// How a grouped tab shows its albums, artists, genres or playlists.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum View {
    Cards,
    List,
}

/// The view of each grouped tab.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Views {
    pub albums: View,
    pub artists: View,
    pub genres: View,
    pub playlists: View,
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
}
