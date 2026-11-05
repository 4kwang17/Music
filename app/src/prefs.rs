//! The Settings dialog's state and words (settings.js, appearance.js,
//! aliases.js `aliasesText`): drawn by `ui::settings`, changed by the app.

use music_backend::api::settings::SettingsDto;
use music_backend::settings::{Accent, Character, Look};
use music_backend::view::text::{format_count, format_number};

/// The accents in the swatches' order, with their names (appearance.js ACCENTS).
pub const ACCENTS: [(Accent, &str); 11] = [
    (Accent::Own, "Look's own"),
    (Accent::Rose, "Rose"),
    (Accent::Red, "Red"),
    (Accent::Orange, "Orange"),
    (Accent::Amber, "Amber"),
    (Accent::Lime, "Lime"),
    (Accent::Green, "Green"),
    (Accent::Teal, "Teal"),
    (Accent::Sky, "Sky"),
    (Accent::Blue, "Blue"),
    (Accent::Violet, "Violet"),
];

/// The looks in the tiles' order (appearance.js LOOKS).
pub const LOOKS: [(Look, &str); 9] = [
    (Look::Glass, "Glass"),
    (Look::Studio, "Studio"),
    (Look::Vinyl, "Vinyl"),
    (Look::Neon, "Neon"),
    (Look::Future, "Future"),
    (Look::Dj, "DJ"),
    (Look::Material, "Material Grey"),
    (Look::Konosuba, "Konosuba"),
    (Look::Bluearchive, "Blue Archive"),
];

/// Konosuba's characters (appearance.js CHARACTERS).
pub const CHARACTERS: [(Character, &str); 3] = [(Character::Megumin, "Megumin"), (Character::Aqua, "Aqua"), (Character::Darkness, "Darkness")];

/// "Lyrics checked for 812 of 5,031 songs", "… for all songs", or nothing before a library.
pub fn lyrics_progress_text(checked: usize, total: usize) -> String {
    if total == 0 {
        String::new()
    } else if checked >= total {
        "Lyrics checked for all songs".into()
    } else {
        format!("Lyrics checked for {} of {} songs", format_number(checked), format_number(total))
    }
}

/// "Saved lyrics for 386 songs", with " · Couldn't save 3" when some failed.
pub fn lyrics_files_text(saved: usize, failed: usize) -> String {
    if saved == 0 && failed == 0 {
        return String::new();
    }
    let text = format!("Saved lyrics for {} {}", format_number(saved), if saved == 1 { "song" } else { "songs" });
    if failed > 0 { format!("{text} · Couldn't save {}", format_number(failed)) } else { text }
}

/// What Look again started: `count` songs (`None`: it failed; the toast says so).
pub fn look_again_text(count: Option<usize>) -> String {
    match count {
        None => String::new(),
        Some(0) => "No songs without lyrics".into(),
        Some(n) => format!("Looking again for {}", format_count(n, "song", "songs")),
    }
}

/// The Advanced row: how many songs have no genre.
pub fn genres_text(missing: usize) -> String {
    if missing == 0 { "Every song has a genre".into() } else { format!("{} no genre", format_count(missing, "song has", "songs have")) }
}

/// The Aliases row's line (aliases.js aliasesText).
pub fn aliases_text(count: usize) -> String {
    if count == 0 {
        return "No aliases yet. Add other-language names so search finds them.".into();
    }
    format!("{} {}. Search finds a name in any of its languages.", format_number(count), if count == 1 { "alias" } else { "aliases" })
}

/// The color mode's first choice: the system's name for it (settings.js).
pub fn match_system_label() -> &'static str {
    if cfg!(windows) { "Match Windows" } else { "Match system" }
}

/// What the dialog shows: the saved settings, and the counts around them.
pub struct Prefs {
    pub settings: SettingsDto,
    pub aliases: usize,
    /// Songs without a genre, and whether a scan or a save is on (Find genres waits).
    pub genres_missing: usize,
    pub busy: bool,
    /// What Look again said, once pressed.
    pub look_again: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_match_settings_js() {
        assert_eq!(lyrics_progress_text(812, 5031), "Lyrics checked for 812 of 5,031 songs");
        assert_eq!(lyrics_progress_text(5031, 5031), "Lyrics checked for all songs");
        assert_eq!(lyrics_progress_text(0, 0), "");
        assert_eq!(lyrics_files_text(386, 3), "Saved lyrics for 386 songs · Couldn't save 3");
        assert_eq!(lyrics_files_text(1, 0), "Saved lyrics for 1 song");
        assert_eq!(lyrics_files_text(0, 2), "Saved lyrics for 0 songs · Couldn't save 2");
        assert_eq!(lyrics_files_text(0, 0), "");
        assert_eq!(look_again_text(Some(0)), "No songs without lyrics");
        assert_eq!(look_again_text(Some(3)), "Looking again for 3 songs");
        assert_eq!(look_again_text(Some(1)), "Looking again for 1 song");
        assert_eq!(look_again_text(None), "");
        assert_eq!(genres_text(0), "Every song has a genre");
        assert_eq!(genres_text(1), "1 song has no genre");
        assert_eq!(genres_text(1200), "1,200 songs have no genre");
        assert_eq!(aliases_text(0), "No aliases yet. Add other-language names so search finds them.");
        assert_eq!(aliases_text(1), "1 alias. Search finds a name in any of its languages.");
        assert_eq!(aliases_text(1500), "1,500 aliases. Search finds a name in any of its languages.");
    }

    #[test]
    fn names_match_appearance_js() {
        let looks: Vec<&str> = LOOKS.iter().map(|l| l.1).collect();
        assert_eq!(looks, ["Glass", "Studio", "Vinyl", "Neon", "Future", "DJ", "Material Grey", "Konosuba", "Blue Archive"]);
        assert_eq!((ACCENTS[0].1, ACCENTS[10].1), ("Look's own", "Violet"));
        assert_eq!(CHARACTERS.map(|c| c.1), ["Megumin", "Aqua", "Darkness"]);
    }
}
