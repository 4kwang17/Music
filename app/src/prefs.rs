//! The Settings dialog's state and words (settings.js, appearance.js,
//! aliases.js `aliasesText`): drawn by `ui::settings`, changed by the app.

use eframe::egui::Color32;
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

/// A look tile's small drawing (looks/previews.css): a window with a panel, a title, a line, a
/// play button and the playback line, in the look's colours and corners.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    /// The window's background: gradient stops (offset 0–1, colour); one stop is a plain colour.
    pub bg: Vec<(f32, Color32)>,
    /// The gradient runs corner to corner (135deg) rather than top to bottom.
    pub diagonal: bool,
    pub surface: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    /// The panel's corners, in CSS pixels.
    pub radius: f32,
    /// The play button's corners as a share of its width (0.5: round).
    pub play_round: f32,
    pub horizon: Horizon,
    /// Studio: two VU meters on the bridge (light centre to rim), the title and line lower.
    pub meters: Option<[Color32; 3]>,
}

/// The playback line along the bottom.
#[derive(Clone, Debug, PartialEq)]
pub enum Horizon {
    Solid(Color32),
    /// DJ: 2-pixel dashes.
    Dashed(Color32),
    /// Konosuba: three colours in thirds.
    Thirds([Color32; 3]),
}

/// A look's tile drawing in light or dark.
pub fn preview(look: Look, dark: bool) -> Preview {
    let c = |rgb: u32| Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
    let plain = |rgb: u32| vec![(0.0, c(rgb))];
    // bg, surface, line, text, muted, accent: light, then dark (previews.css).
    let pick = |light: u32, dark_rgb: u32| c(if dark { dark_rgb } else { light });
    let base = |bg: Vec<(f32, Color32)>, colors: [(u32, u32); 5], radius: f32| {
        let [surface, line, text, muted, accent] = colors.map(|(l, d)| pick(l, d));
        Preview { bg, diagonal: false, surface, line, text, muted, accent, radius, play_round: 0.5, horizon: Horizon::Solid(accent), meters: None }
    };
    match look {
        Look::Glass => {
            let bg = if dark { vec![(0.0, c(0x2b2f6b)), (0.55, c(0x11131a)), (1.0, c(0x4a2342))] } else { vec![(0.0, c(0xb8c4ff)), (0.55, c(0xe9ecf4)), (1.0, c(0xf6d6e8))] };
            let mut p = base(bg, [(0, 0), (0xd9deea, 0x2e3342), (0x14161c, 0xf4f6fb), (0x4b5261, 0xb3bacb), (0x4a55c8, 0xa8b1ff)], 9.0);
            p.surface = if dark { Color32::from_rgba_unmultiplied(27, 30, 39, 153) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 158) };
            p.diagonal = true;
            p
        }
        Look::Studio => {
            let mut p = base(plain(if dark { 0x121212 } else { 0xe7e6e2 }), [(0xf4f3f0, 0x1a1a1a), (0xc8c5bd, 0x313131), (0x1a1a1a, 0xececec), (0x545250, 0xa9a9a9), (0x8a4b00, 0xffb020)], 2.0);
            // 2px corners on a play button about 16 px wide.
            p.play_round = 0.125;
            p.meters = Some(if dark { [c(0xffcf73), c(0xe39a2c), c(0x9a5d12)] } else { [c(0xfff3d2), c(0xf2d79c), c(0xd9b56b)] });
            p
        }
        Look::Vinyl => base(plain(if dark { 0x18120e } else { 0xf2ebe0 }), [(0xfaf6ef, 0x211912), (0xdccfbb, 0x3a2c20), (0x2a1f17, 0xf3e9da), (0x6b5a4a, 0xb9a58c), (0x8c2a2a, 0xe0b04a)], 1.0),
        Look::Neon => base(plain(if dark { 0x07060b } else { 0xffffff }), [(0xf6f4fb, 0x0f0d16), (0xdcd5ee, 0x2a2540), (0x0d0a14, 0xf7f3ff), (0x5a5370, 0xa59cc0), (0xc8006f, 0xff2e97)], 5.0),
        Look::Future => {
            let mut p = base(plain(if dark { 0x050b14 } else { 0xf2f7fa }), [(0xffffff, 0x0a1422), (0xc9dbe6, 0x17304a), (0x0b1a26, 0xe6f6ff), (0x4d6577, 0x8fb3c9), (0x00719f, 0x00e5ff)], 0.0);
            p.play_round = 0.0;
            p
        }
        Look::Dj => {
            let mut p = base(plain(if dark { 0x0d0e10 } else { 0xe9ebee }), [(0xf6f7f9, 0x15171a), (0xc9ced6, 0x2a2e33), (0x121418, 0xeceff3), (0x4f5661, 0x9aa2ad), (0xb44800, 0xff6a00)], 3.0);
            p.horizon = Horizon::Dashed(p.accent);
            p
        }
        Look::Material => {
            let mut p = base(plain(if dark { 0x131313 } else { 0xf9f9f9 }), [(0xe8e8e8, 0x2a2a2a), (0, 0), (0x1b1b1b, 0xe3e3e3), (0x474747, 0xc4c7c5), (0x5d5f5f, 0xc6c6c7)], 10.0);
            p.line = Color32::TRANSPARENT;
            p.play_round = 0.3;
            p
        }
        Look::Konosuba => {
            let mut p = base(plain(if dark { 0x1a120c } else { 0xf3ead6 }), [(0xfbf5e6, 0x241911), (0xd8c6a0, 0x44321f), (0x2b1d10, 0xf5e9d3), (0x5e4a33, 0xc2ab88), (0xa3122a, 0xff5470)], 6.0);
            p.horizon = Horizon::Thirds(if dark { [c(0xff5470), c(0x5cc8ff), c(0xe3b93c)] } else { [c(0xa3122a), c(0x0b65a8), c(0x7a5c0a)] });
            p
        }
        Look::Bluearchive => {
            let bg = if dark { vec![(0.0, c(0x16294a)), (1.0, c(0x0e1a2e))] } else { vec![(0.0, c(0xcfeaff)), (0.6, c(0xeaf6ff)), (1.0, c(0xffffff))] };
            base(bg, [(0xffffff, 0x15243b), (0xc4def3, 0x27405f), (0x1d2b45, 0xeef6ff), (0x536580, 0xa6bdd6), (0x0a72c2, 0x4cb8ff)], 4.0)
        }
    }
}

/// The background's colour at (x, y) in a `w`×`h` tile, as CSS draws the gradient: top to bottom,
/// or at 135deg (top-left to bottom-right, the gradient line as long as the box's diagonal reach).
pub fn gradient_at(p: &Preview, x: f32, y: f32, w: f32, h: f32) -> Color32 {
    let at = if p.diagonal {
        // CSS: the line runs through the centre at 135deg; its length reaches both far corners.
        let along = ((x - w / 2.0) + (y - h / 2.0)) * std::f32::consts::FRAC_1_SQRT_2;
        let length = (w + h) * std::f32::consts::FRAC_1_SQRT_2;
        along / length + 0.5
    } else {
        y / h
    };
    let at = at.clamp(0.0, 1.0);
    let Some(next) = p.bg.iter().position(|(offset, _)| *offset >= at) else { return p.bg.last().map_or(Color32::TRANSPARENT, |s| s.1) };
    if next == 0 {
        return p.bg[0].1;
    }
    let ((o0, c0), (o1, c1)) = (p.bg[next - 1], p.bg[next]);
    let share = if o1 > o0 { (at - o0) / (o1 - o0) } else { 1.0 };
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * share).round() as u8;
    Color32::from_rgba_unmultiplied(mix(c0.r(), c1.r()), mix(c0.g(), c1.g()), mix(c0.b(), c1.b()), mix(c0.a(), c1.a()))
}

/// An accent swatch's colour (previews.css); `None` for the look's own, drawn from the look's tokens.
pub fn swatch(accent: Accent, dark: bool) -> Option<Color32> {
    crate::theme::accent_colors(accent, dark).map(|(color, _)| color)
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

    fn hex(rgb: u32) -> Color32 {
        Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
    }

    #[test]
    fn previews_match_the_css() {
        let glass = preview(Look::Glass, false);
        assert_eq!(glass.bg, vec![(0.0, hex(0xb8c4ff)), (0.55, hex(0xe9ecf4)), (1.0, hex(0xf6d6e8))]);
        assert!(glass.diagonal);
        assert_eq!((glass.surface, glass.accent, glass.radius), (Color32::from_rgba_unmultiplied(255, 255, 255, 158), hex(0x4a55c8), 9.0));
        let material = preview(Look::Material, true);
        assert_eq!((material.bg, material.surface, material.line), (vec![(0.0, hex(0x131313))], hex(0x2a2a2a), Color32::TRANSPARENT));
        assert_eq!((material.radius, material.play_round), (10.0, 0.3), "dark keeps light's corners");
        assert_eq!(preview(Look::Dj, true).horizon, Horizon::Dashed(hex(0xff6a00)));
        assert_eq!(preview(Look::Konosuba, false).horizon, Horizon::Thirds([hex(0xa3122a), hex(0x0b65a8), hex(0x7a5c0a)]));
        assert_eq!(preview(Look::Studio, false).meters, Some([hex(0xfff3d2), hex(0xf2d79c), hex(0xd9b56b)]));
        assert_eq!(preview(Look::Neon, false).meters, None);
        let future = preview(Look::Future, true);
        assert_eq!((future.radius, future.play_round, future.accent, future.horizon), (0.0, 0.0, hex(0x00e5ff), Horizon::Solid(hex(0x00e5ff))));
        let blue = preview(Look::Bluearchive, true);
        assert_eq!((blue.bg.len(), blue.diagonal), (2, false));
        assert_eq!(swatch(Accent::Amber, false), Some(hex(0x955200)));
        assert_eq!(swatch(Accent::Amber, true), Some(hex(0xffb547)));
        assert_eq!(swatch(Accent::Own, true), None);
    }

    #[test]
    fn the_glass_gradient_runs_corner_to_corner() {
        let glass = preview(Look::Glass, false);
        let (w, h) = (100.0, 100.0);
        assert_eq!(gradient_at(&glass, 0.0, 0.0, w, h), hex(0xb8c4ff), "top left: the first stop");
        assert_eq!(gradient_at(&glass, w, h, w, h), hex(0xf6d6e8), "bottom right: the last");
        // Bottom left of a square is halfway, between the stops at 0 and 0.55 (10/11 of the way).
        let mid = gradient_at(&glass, 0.0, h, w, h);
        let expect = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * (0.5 / 0.55)).round() as u8;
        assert_eq!((mid.r(), mid.g(), mid.b()), (expect(0xb8, 0xe9), expect(0xc4, 0xec), expect(0xff, 0xf4)));
        assert_eq!(gradient_at(&glass, w, 0.0, w, h), mid, "top right too");
        let blue = preview(Look::Bluearchive, false);
        assert_eq!(gradient_at(&blue, 37.0, 60.0, w, h), hex(0xeaf6ff), "top to bottom: 60% down is the middle stop");
    }

    #[test]
    fn names_match_appearance_js() {
        let looks: Vec<&str> = LOOKS.iter().map(|l| l.1).collect();
        assert_eq!(looks, ["Glass", "Studio", "Vinyl", "Neon", "Future", "DJ", "Material Grey", "Konosuba", "Blue Archive"]);
        assert_eq!((ACCENTS[0].1, ACCENTS[10].1), ("Look's own", "Violet"));
        assert_eq!(CHARACTERS.map(|c| c.1), ["Megumin", "Aqua", "Darkness"]);
    }
}
