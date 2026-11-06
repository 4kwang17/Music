//! How the window looks: a look's colours, corners and sizes for light and
//! dark, the chosen accent, and whether the window is dark.

use eframe::egui::{self, Color32};
use music_backend::settings::{Accent, ColorMode, Look};

/// A look's design tokens (desktop/ui/looks/*.css `:root`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    pub bg: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    /// Selected rows: the accent, see-through.
    pub select: Color32,
    /// Tonal pills (the chosen tab, the selected row): the accent mixed into the surface.
    pub container: Color32,
    pub radius_small: f32,
    pub radius: f32,
    pub radius_large: f32,
    pub row_height: f32,
    /// How the window is laid out.
    pub shape: Shape,
    /// The frosted panes, for looks made of glass.
    pub glass: Option<Glass>,
    /// Buttons and fields are pills (Material, Glass); else they have the look's corners.
    pub pills: bool,
    /// A dialog's corners (`--radius-dialog`).
    pub radius_dialog: f32,
    /// The look these are.
    pub look: Look,
    /// The window is dark (the look's night palette).
    pub dark: bool,
    /// Konosuba's character, whose colours and motifs it draws (the default in other looks).
    pub character: music_backend::settings::Character,
}

impl Tokens {
    /// The corners of what's a pill in Material and Glass (tabs, chips): the look's own elsewhere.
    pub fn pill(&self) -> f32 {
        if self.pills { 999.0 } else { self.radius }
    }
}

/// How a look lays the window out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// The top bar, the library and the panel side by side, the player bar along the bottom.
    Standard,
    /// Windows floating over the backdrop on wide windows (Glass): a tab pill on the left, the
    /// library and the panel as rounded panes, the player as a pill under them.
    Floating,
}

/// A glass look's panes over the blurred cover (glass.css).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glass {
    /// A pane's see-through fill.
    pub pane: Color32,
    /// Its rim.
    pub edge: Color32,
    /// Over the blurred cover, so text stays readable over any cover.
    pub veil: Color32,
    /// Behind everything, where there's no cover: top-left, middle, bottom-right.
    pub gradient: [Color32; 3],
}

/// The tokens of `look` in light or dark, with `accent` (its own when `Accent::Own`), for
/// Konosuba's default character.
#[cfg(test)]
pub fn tokens(look: Look, dark: bool, accent: Accent) -> Tokens {
    tokens_of(music_backend::settings::Appearance { look, accent, ..Default::default() }, dark)
}

/// The tokens of an appearance in light or dark (Konosuba's character picks its palette).
pub fn tokens_of(a: music_backend::settings::Appearance, dark: bool) -> Tokens {
    let mut t = match a.look {
        Look::Glass => glass(dark, a.accent),
        Look::Material => material(dark, a.accent),
        look => from_palette(palette(look, a.character, dark), dark, a.accent),
    };
    t.look = a.look;
    t.dark = dark;
    if a.look == Look::Konosuba {
        t.character = a.character;
        // Songs are quest notices pinned to the board (konosuba.css .tl-scroll --row-height: 64px).
        t.row_height = crate::looks::konosuba::ROW;
    }
    // Neon's songs are jukebox title strips (neon.css .tl-scroll --row-height: 64px).
    if a.look == Look::Neon {
        t.row_height = crate::looks::neon::ROW;
    }
    // Blue Archive's songs are task cards (bluearchive.css .tl-scroll --row-height: 72px).
    if a.look == Look::Bluearchive {
        t.row_height = crate::looks::bluearchive::ROW;
    }
    t.radius_dialog = match a.look {
        Look::Material => 28.0,
        Look::Glass => 16.0,
        Look::Vinyl => 3.0,
        Look::Neon | Look::Konosuba => 10.0,
        Look::Future => 0.0,
        Look::Studio => 4.0,
        Look::Dj => 6.0,
        Look::Bluearchive => 8.0,
    };
    t
}

/// A look's colours (hex), `--select`'s share of the accent, and its corners (looks/*.css `:root`).
struct Palette {
    colors: [u32; 8],
    select: f32,
    radii: [f32; 3],
}

/// bg, surface, raised, line, text, muted, accent, on-accent.
fn palette(look: Look, character: music_backend::settings::Character, dark: bool) -> Palette {
    use music_backend::settings::Character;
    let p = |colors, select, radii| Palette { colors, select, radii };
    match (look, dark) {
        (Look::Vinyl, false) => p([0xf2ebe0, 0xfaf6ef, 0xe8dfd1, 0xdccfbb, 0x2a1f17, 0x6b5a4a, 0x8c2a2a, 0xfff6ea], 0.11, [2.0, 2.0, 2.0]),
        (Look::Vinyl, true) => p([0x18120e, 0x211912, 0x2b2118, 0x3a2c20, 0xf3e9da, 0xb9a58c, 0xe0b04a, 0x1e1508], 0.14, [2.0, 2.0, 2.0]),
        (Look::Neon, false) => p([0xffffff, 0xf6f4fb, 0xece8f7, 0xdcd5ee, 0x0d0a14, 0x5a5370, 0xc8006f, 0xffffff], 0.10, [6.0, 8.0, 8.0]),
        (Look::Neon, true) => p([0x07060b, 0x0f0d16, 0x18152a, 0x2a2540, 0xf7f3ff, 0xa59cc0, 0xff2e97, 0x14000b], 0.16, [6.0, 8.0, 8.0]),
        (Look::Future, false) => p([0xf2f7fa, 0xffffff, 0xe5eef4, 0xc9dbe6, 0x0b1a26, 0x4d6577, 0x00719f, 0xffffff], 0.12, [0.0, 0.0, 0.0]),
        (Look::Future, true) => p([0x050b14, 0x0a1422, 0x0f1d30, 0x17304a, 0xe6f6ff, 0x8fb3c9, 0x00e5ff, 0x001820], 0.12, [0.0, 0.0, 0.0]),
        (Look::Studio, false) => p([0xe7e6e2, 0xf4f3f0, 0xdddbd5, 0xc8c5bd, 0x1a1a1a, 0x545250, 0x8a4b00, 0xffffff], 0.12, [2.0, 3.0, 3.0]),
        (Look::Studio, true) => p([0x121212, 0x1a1a1a, 0x252525, 0x313131, 0xececec, 0xa9a9a9, 0xffb020, 0x1a1205], 0.14, [2.0, 3.0, 3.0]),
        (Look::Dj, false) => p([0xe9ebee, 0xf6f7f9, 0xdde1e6, 0xc9ced6, 0x121418, 0x4f5661, 0xb44800, 0xffffff], 0.12, [3.0, 4.0, 4.0]),
        (Look::Dj, true) => p([0x0d0e10, 0x15171a, 0x1e2125, 0x2a2e33, 0xeceff3, 0x9aa2ad, 0xff6a00, 0x160800], 0.14, [3.0, 4.0, 4.0]),
        (Look::Bluearchive, false) => p([0xeaf6ff, 0xffffff, 0xe3f1fc, 0xc4def3, 0x1d2b45, 0x536580, 0x0a72c2, 0xffffff], 0.12, [4.0, 6.0, 6.0]),
        (Look::Bluearchive, true) => p([0x0e1a2e, 0x15243b, 0x1c2f4b, 0x27405f, 0xeef6ff, 0xa6bdd6, 0x4cb8ff, 0x04121f], 0.16, [4.0, 6.0, 6.0]),
        (Look::Konosuba, _) => {
            let colors = match (character, dark) {
                // Megumin (the default): crimson on parchment; at night, crimson on black.
                (Character::Megumin, false) => [0xf3ead6, 0xfbf5e6, 0xece0c4, 0xd8c6a0, 0x2b1d10, 0x5e4a33, 0xa3122a, 0xffffff],
                (Character::Megumin, true) => [0x120a0c, 0x1c1013, 0x26161a, 0x3a2026, 0xf8eef0, 0xc9a8ae, 0xff5470, 0x1a0007],
                // Aqua: water blue on pale water.
                (Character::Aqua, false) => [0xe8f3fb, 0xf7fbff, 0xdcecf8, 0xb9d6ee, 0x0d2235, 0x3e5a73, 0x0b65a8, 0xffffff],
                (Character::Aqua, true) => [0x071726, 0x0c2033, 0x132b42, 0x1f3d5a, 0xe8f5ff, 0x9fc0dc, 0x5cc8ff, 0x04121d],
                // Darkness: gold on steel.
                (Character::Darkness, false) => [0xeceef2, 0xf8f9fb, 0xe1e4ea, 0xc4c9d3, 0x141a26, 0x475166, 0x7a5c0a, 0xffffff],
                (Character::Darkness, true) => [0x0b1120, 0x111a2e, 0x18243d, 0x26375a, 0xeef2fa, 0xa7b4cc, 0xe3b93c, 0x1a1200],
            };
            p(colors, 0.12, [4.0, 6.0, 8.0])
        }
        (Look::Material | Look::Glass, _) => unreachable!("drawn by their own functions"),
    }
}

fn from_palette(p: Palette, dark: bool, accent: Accent) -> Tokens {
    let [bg, surface, raised, line, text, muted, look_accent, look_on_accent] = p.colors.map(hex);
    let (accent, on_accent) = accent_colors(accent, dark).unwrap_or((look_accent, look_on_accent));
    Tokens {
        bg,
        surface,
        raised,
        line,
        text,
        muted,
        accent,
        on_accent,
        select: rgba(accent.r(), accent.g(), accent.b(), p.select),
        container: mix(accent, 0.16, surface),
        radius_small: p.radii[0],
        radius: p.radii[1],
        radius_large: p.radii[2],
        row_height: 32.0,
        shape: Shape::Standard,
        glass: None,
        pills: false,
        radius_dialog: 0.0,
        look: Look::Material,
        dark,
        character: Default::default(),
    }
}

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0).round() as u8)
}

/// Glass: floating frosted windows over the playing song's cover (looks/glass.css).
fn glass(dark: bool, accent: Accent) -> Tokens {
    let c = |light: u32, dark_value: u32| hex(if dark { dark_value } else { light });
    let surface = c(0xf7f8fb, 0x1b1e27);
    let (accent, on_accent) = accent_colors(accent, dark).unwrap_or((c(0x4a55c8, 0xa8b1ff), c(0xffffff, 0x14163a)));
    let select_alpha = if dark { 0.18 } else { 0.14 };
    let glass = if dark {
        Glass { pane: rgba(27, 30, 39, 0.58), edge: rgba(255, 255, 255, 0.08), veil: rgba(10, 11, 16, 0.75), gradient: [hex(0x283070), hex(0x11131a), hex(0x4a2342)] }
    } else {
        Glass { pane: rgba(255, 255, 255, 0.6), edge: rgba(255, 255, 255, 0.7), veil: rgba(246, 247, 251, 0.78), gradient: [hex(0xc3cbff), hex(0xe9ecf4), hex(0xf4d3e6)] }
    };
    Tokens {
        bg: c(0xe9ecf4, 0x11131a),
        surface,
        raised: c(0xeceff6, 0x242834),
        line: c(0xd9deea, 0x2e3342),
        text: c(0x14161c, 0xf4f6fb),
        muted: c(0x4b5261, 0xb3bacb),
        accent,
        on_accent,
        select: rgba(accent.r(), accent.g(), accent.b(), select_alpha),
        container: mix(accent, 0.16, surface),
        radius_small: 8.0,
        radius: 10.0,
        radius_large: 14.0,
        row_height: 32.0,
        shape: Shape::Floating,
        glass: Some(glass),
        pills: true,
        radius_dialog: 0.0,
        look: Look::Material,
        dark,
        character: Default::default(),
    }
}

/// Material Grey (looks/material.css).
fn material(dark: bool, accent: Accent) -> Tokens {
    let c = |light: u32, dark_value: u32| hex(if dark { dark_value } else { light });
    let (look_accent, look_on_accent) = (c(0x5d5f5f, 0xc6c6c7), c(0xffffff, 0x2f3131));
    let surface = c(0xf3f3f3, 0x1f1f1f);
    let (accent, on_accent) = accent_colors(accent, dark).unwrap_or((look_accent, look_on_accent));
    let select_alpha = if dark { 0.16 } else { 0.14 };
    Tokens {
        bg: c(0xf9f9f9, 0x131313),
        surface,
        raised: c(0xe8e8e8, 0x2a2a2a),
        line: c(0xc4c7c5, 0x444746),
        text: c(0x1b1b1b, 0xe3e3e3),
        muted: c(0x474747, 0xc4c7c5),
        accent,
        on_accent,
        select: Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (select_alpha * 255.0_f32).round() as u8),
        container: mix(accent, 0.16, surface),
        radius_small: 8.0,
        radius: 12.0,
        radius_large: 16.0,
        row_height: 32.0,
        shape: Shape::Standard,
        glass: None,
        pills: true,
        radius_dialog: 0.0,
        look: Look::Material,
        dark,
        character: Default::default(),
    }
}

pub(crate) fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// CSS `color-mix(in srgb, a share, b)`.
pub(crate) fn mix(a: Color32, share: f32, b: Color32) -> Color32 {
    let channel = |x: u8, y: u8| (x as f32 * share + y as f32 * (1.0 - share)).round() as u8;
    Color32::from_rgb(channel(a.r(), b.r()), channel(a.g(), b.g()), channel(a.b(), b.b()))
}

/// An accent swatch's colour and the colour on it (looks/accents.css); `None` for the look's own.
pub(crate) fn accent_colors(accent: Accent, dark: bool) -> Option<(Color32, Color32)> {
    let (light, dark_pair) = match accent {
        Accent::Own => return None,
        Accent::Rose => ((0xc2185b, 0xffffff), (0xff7aa8, 0x2a0716)),
        Accent::Red => ((0xc62828, 0xffffff), (0xff6b6b, 0x2a0505)),
        Accent::Orange => ((0xc2410c, 0xffffff), (0xff8a3d, 0x2a1203)),
        Accent::Amber => ((0x955200, 0xffffff), (0xffb547, 0x2a1a03)),
        Accent::Lime => ((0x4b7a0e, 0xffffff), (0xa3e635, 0x142004)),
        Accent::Green => ((0x1b7f3b, 0xffffff), (0x4ade80, 0x04210f)),
        Accent::Teal => ((0x0f766e, 0xffffff), (0x2dd4bf, 0x03211e)),
        Accent::Sky => ((0x0369a1, 0xffffff), (0x38bdf8, 0x04182a)),
        Accent::Blue => ((0x2952cc, 0xffffff), (0x7aa2ff, 0x0a1533)),
        Accent::Violet => ((0x6d3fd1, 0xffffff), (0xb294ff, 0x1c0d3d)),
    };
    let (color, on) = if dark { dark_pair } else { light };
    Some((hex(color), hex(on)))
}

/// Whether the window is dark: the system's choice for `System` (light when it doesn't say).
pub fn is_dark(mode: ColorMode, system: Option<egui::Theme>) -> bool {
    match mode {
        ColorMode::Dark => true,
        ColorMode::Light => false,
        ColorMode::System => system == Some(egui::Theme::Dark),
    }
}

/// The window's title bar for the Color setting: the system's for System, else light or dark
/// (webview.rs apply_color_mode).
pub fn title_bar(mode: ColorMode) -> egui::SystemTheme {
    match mode {
        ColorMode::System => egui::SystemTheme::SystemDefault,
        ColorMode::Light => egui::SystemTheme::Light,
        ColorMode::Dark => egui::SystemTheme::Dark,
    }
}

/// Draw the window with `t`: surfaces told apart by tone, no lines, pill-round corners.
pub fn apply(ctx: &egui::Context, t: &Tokens, dark: bool) {
    // The app decides light or dark itself (Settings → Color), so egui never switches on its own.
    ctx.options_mut(|o| o.theme_preference = if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
    let mut visuals = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let round = |r: f32| egui::CornerRadius::same(r.min(255.0) as u8);
    visuals.panel_fill = t.bg;
    visuals.window_fill = t.surface;
    visuals.window_stroke = egui::Stroke::NONE;
    visuals.window_corner_radius = round(t.radius_dialog);
    visuals.menu_corner_radius = round(t.radius);
    visuals.extreme_bg_color = t.raised;
    visuals.faint_bg_color = t.surface;
    visuals.text_edit_bg_color = Some(t.raised);
    visuals.override_text_color = Some(t.text);
    visuals.hyperlink_color = t.accent;
    visuals.selection.bg_fill = t.select;
    visuals.selection.stroke = egui::Stroke::new(1.0, t.accent);
    let widget = |fill: Color32, text: Color32| egui::style::WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: egui::Stroke::NONE,
        corner_radius: round(if t.pills { 999.0 } else { t.radius }),
        fg_stroke: egui::Stroke::new(1.5, text),
        expansion: 0.0,
    };
    visuals.widgets.noninteractive = egui::style::WidgetVisuals { corner_radius: round(t.radius), ..widget(t.bg, t.text) };
    visuals.widgets.inactive = widget(t.raised, t.text);
    visuals.widgets.hovered = widget(t.container, t.text);
    visuals.widgets.active = widget(t.accent, t.on_accent);
    visuals.widgets.open = widget(t.container, t.text);
    if t.look == Look::Konosuba {
        // --menu-shadow, under menus and dialogs.
        let shadow = crate::looks::konosuba::menu_shadow(dark);
        visuals.popup_shadow = shadow;
        visuals.window_shadow = shadow;
    }
    ctx.set_visuals(visuals);
    crate::app::still_style(ctx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_bar_follows_the_color_setting() {
        // As the Tauri app's window did (webview.rs): System follows the system, live.
        assert_eq!(title_bar(ColorMode::System), egui::SystemTheme::SystemDefault);
        assert_eq!(title_bar(ColorMode::Light), egui::SystemTheme::Light);
        assert_eq!(title_bar(ColorMode::Dark), egui::SystemTheme::Dark);
    }

    #[test]
    fn material_tokens_match_the_css() {
        let light = tokens(Look::Material, false, Accent::Own);
        assert_eq!((light.bg, light.surface, light.text, light.accent), (hex(0xf9f9f9), hex(0xf3f3f3), hex(0x1b1b1b), hex(0x5d5f5f)));
        assert_eq!((light.raised, light.line, light.muted, light.on_accent), (hex(0xe8e8e8), hex(0xc4c7c5), hex(0x474747), hex(0xffffff)));
        let dark = tokens(Look::Material, true, Accent::Own);
        assert_eq!((dark.bg, dark.surface, dark.text, dark.accent), (hex(0x131313), hex(0x1f1f1f), hex(0xe3e3e3), hex(0xc6c6c7)));
        assert_eq!((light.radius, light.radius_large, light.radius_small, light.row_height), (12.0, 16.0, 8.0, 32.0));
    }

    #[test]
    fn an_accent_replaces_the_looks_own() {
        assert_eq!(tokens(Look::Material, false, Accent::Teal).accent, hex(0x0f766e));
        assert_eq!(tokens(Look::Material, true, Accent::Teal).accent, hex(0x2dd4bf));
        assert_eq!(tokens(Look::Material, true, Accent::Teal).on_accent, hex(0x03211e));
        assert_eq!(tokens(Look::Material, false, Accent::Own).accent, hex(0x5d5f5f));
    }

    #[test]
    fn container_mixes_accent_into_surface() {
        // color-mix(in srgb, #5d5f5f 16%, #f3f3f3)
        assert_eq!(tokens(Look::Material, false, Accent::Own).container, Color32::from_rgb(219, 219, 219));
        let select = tokens(Look::Material, false, Accent::Own).select;
        assert_eq!(select, Color32::from_rgba_unmultiplied(0x5d, 0x5f, 0x5f, 36), "14% of the accent");
    }

    #[test]
    fn system_colour_mode_follows_the_system() {
        assert!(is_dark(ColorMode::System, Some(egui::Theme::Dark)));
        assert!(!is_dark(ColorMode::System, None));
        assert!(is_dark(ColorMode::Dark, None));
        assert!(!is_dark(ColorMode::Light, Some(egui::Theme::Dark)));
    }

    #[test]
    fn glass_tokens_match_the_css() {
        let rgba = |r, g, b, a: f32| Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0).round() as u8);
        let light = tokens(Look::Glass, false, Accent::Own);
        assert_eq!((light.bg, light.surface, light.text, light.muted, light.accent), (hex(0xe9ecf4), hex(0xf7f8fb), hex(0x14161c), hex(0x4b5261), hex(0x4a55c8)));
        assert_eq!((light.radius_small, light.radius, light.radius_large), (8.0, 10.0, 14.0));
        let glass = light.glass.expect("Glass has glass");
        assert_eq!((glass.pane, glass.edge, glass.veil), (rgba(255, 255, 255, 0.6), rgba(255, 255, 255, 0.7), rgba(246, 247, 251, 0.78)));
        assert_eq!(glass.gradient, [hex(0xc3cbff), hex(0xe9ecf4), hex(0xf4d3e6)]);
        let dark = tokens(Look::Glass, true, Accent::Own);
        assert_eq!((dark.bg, dark.surface, dark.text, dark.accent, dark.on_accent), (hex(0x11131a), hex(0x1b1e27), hex(0xf4f6fb), hex(0xa8b1ff), hex(0x14163a)));
        let glass = dark.glass.unwrap();
        assert_eq!((glass.pane, glass.edge, glass.veil), (rgba(27, 30, 39, 0.58), rgba(255, 255, 255, 0.08), rgba(10, 11, 16, 0.75)));
        assert_eq!(dark.select.a(), (0.18_f32 * 255.0).round() as u8, "Glass's dark select is 18%");
    }

    #[test]
    fn glass_floats_and_material_doesnt() {
        assert_eq!(tokens(Look::Glass, false, Accent::Own).shape, Shape::Floating);
        assert_eq!(tokens(Look::Material, false, Accent::Own).shape, Shape::Standard);
        assert!(tokens(Look::Material, true, Accent::Own).glass.is_none());
    }

    #[test]
    fn every_looks_tokens_match_the_css() {
        use music_backend::settings::Character;
        // (look, character, dark): bg, surface, raised, line, text, muted, accent, on-accent; select alpha; radii.
        type Case = (Look, Character, bool, [u32; 8], f32, [f32; 3]);
        let cases: [Case; 20] = [
            (Look::Vinyl, Character::Megumin, false, [0xf2ebe0, 0xfaf6ef, 0xe8dfd1, 0xdccfbb, 0x2a1f17, 0x6b5a4a, 0x8c2a2a, 0xfff6ea], 0.11, [2.0, 2.0, 2.0]),
            (Look::Vinyl, Character::Megumin, true, [0x18120e, 0x211912, 0x2b2118, 0x3a2c20, 0xf3e9da, 0xb9a58c, 0xe0b04a, 0x1e1508], 0.14, [2.0, 2.0, 2.0]),
            (Look::Neon, Character::Megumin, false, [0xffffff, 0xf6f4fb, 0xece8f7, 0xdcd5ee, 0x0d0a14, 0x5a5370, 0xc8006f, 0xffffff], 0.10, [6.0, 8.0, 8.0]),
            (Look::Neon, Character::Megumin, true, [0x07060b, 0x0f0d16, 0x18152a, 0x2a2540, 0xf7f3ff, 0xa59cc0, 0xff2e97, 0x14000b], 0.16, [6.0, 8.0, 8.0]),
            (Look::Future, Character::Megumin, false, [0xf2f7fa, 0xffffff, 0xe5eef4, 0xc9dbe6, 0x0b1a26, 0x4d6577, 0x00719f, 0xffffff], 0.12, [0.0, 0.0, 0.0]),
            (Look::Future, Character::Megumin, true, [0x050b14, 0x0a1422, 0x0f1d30, 0x17304a, 0xe6f6ff, 0x8fb3c9, 0x00e5ff, 0x001820], 0.12, [0.0, 0.0, 0.0]),
            (Look::Studio, Character::Megumin, false, [0xe7e6e2, 0xf4f3f0, 0xdddbd5, 0xc8c5bd, 0x1a1a1a, 0x545250, 0x8a4b00, 0xffffff], 0.12, [2.0, 3.0, 3.0]),
            (Look::Studio, Character::Megumin, true, [0x121212, 0x1a1a1a, 0x252525, 0x313131, 0xececec, 0xa9a9a9, 0xffb020, 0x1a1205], 0.14, [2.0, 3.0, 3.0]),
            (Look::Dj, Character::Megumin, false, [0xe9ebee, 0xf6f7f9, 0xdde1e6, 0xc9ced6, 0x121418, 0x4f5661, 0xb44800, 0xffffff], 0.12, [3.0, 4.0, 4.0]),
            (Look::Dj, Character::Megumin, true, [0x0d0e10, 0x15171a, 0x1e2125, 0x2a2e33, 0xeceff3, 0x9aa2ad, 0xff6a00, 0x160800], 0.14, [3.0, 4.0, 4.0]),
            (Look::Bluearchive, Character::Megumin, false, [0xeaf6ff, 0xffffff, 0xe3f1fc, 0xc4def3, 0x1d2b45, 0x536580, 0x0a72c2, 0xffffff], 0.12, [4.0, 6.0, 6.0]),
            (Look::Bluearchive, Character::Megumin, true, [0x0e1a2e, 0x15243b, 0x1c2f4b, 0x27405f, 0xeef6ff, 0xa6bdd6, 0x4cb8ff, 0x04121f], 0.16, [4.0, 6.0, 6.0]),
            (Look::Konosuba, Character::Megumin, false, [0xf3ead6, 0xfbf5e6, 0xece0c4, 0xd8c6a0, 0x2b1d10, 0x5e4a33, 0xa3122a, 0xffffff], 0.12, [4.0, 6.0, 8.0]),
            (Look::Konosuba, Character::Megumin, true, [0x120a0c, 0x1c1013, 0x26161a, 0x3a2026, 0xf8eef0, 0xc9a8ae, 0xff5470, 0x1a0007], 0.12, [4.0, 6.0, 8.0]),
            (Look::Konosuba, Character::Aqua, false, [0xe8f3fb, 0xf7fbff, 0xdcecf8, 0xb9d6ee, 0x0d2235, 0x3e5a73, 0x0b65a8, 0xffffff], 0.12, [4.0, 6.0, 8.0]),
            (Look::Konosuba, Character::Aqua, true, [0x071726, 0x0c2033, 0x132b42, 0x1f3d5a, 0xe8f5ff, 0x9fc0dc, 0x5cc8ff, 0x04121d], 0.12, [4.0, 6.0, 8.0]),
            (Look::Konosuba, Character::Darkness, false, [0xeceef2, 0xf8f9fb, 0xe1e4ea, 0xc4c9d3, 0x141a26, 0x475166, 0x7a5c0a, 0xffffff], 0.12, [4.0, 6.0, 8.0]),
            (Look::Konosuba, Character::Darkness, true, [0x0b1120, 0x111a2e, 0x18243d, 0x26375a, 0xeef2fa, 0xa7b4cc, 0xe3b93c, 0x1a1200], 0.12, [4.0, 6.0, 8.0]),
            (Look::Material, Character::Aqua, false, [0xf9f9f9, 0xf3f3f3, 0xe8e8e8, 0xc4c7c5, 0x1b1b1b, 0x474747, 0x5d5f5f, 0xffffff], 0.14, [8.0, 12.0, 16.0]),
            (Look::Glass, Character::Aqua, true, [0x11131a, 0x1b1e27, 0x242834, 0x2e3342, 0xf4f6fb, 0xb3bacb, 0xa8b1ff, 0x14163a], 0.18, [8.0, 10.0, 14.0]),
        ];
        for (look, character, dark, colors, select, radii) in cases {
            let a = music_backend::settings::Appearance { look, character, accent: Accent::Own, ..Default::default() };
            let t = tokens_of(a, dark);
            let got = [t.bg, t.surface, t.raised, t.line, t.text, t.muted, t.accent, t.on_accent];
            assert_eq!(got, colors.map(hex), "{look:?} {character:?} dark={dark}");
            assert_eq!(t.select.a(), (select * 255.0_f32).round() as u8, "{look:?} select");
            assert_eq!([t.radius_small, t.radius, t.radius_large], radii, "{look:?} radii");
        }
        // A chosen accent replaces the look's own in every look.
        let a = music_backend::settings::Appearance { look: Look::Neon, accent: Accent::Teal, ..Default::default() };
        assert_eq!(tokens_of(a, false).accent, hex(0x0f766e));
    }

    #[test]
    fn konosuba_keeps_its_character_and_pins_notices_64_apart() {
        use music_backend::settings::Character;
        let a = music_backend::settings::Appearance { look: Look::Konosuba, character: Character::Aqua, ..Default::default() };
        let t = tokens_of(a, true);
        assert_eq!((t.character, t.row_height), (Character::Aqua, 64.0));
        // Another look keeps the default, so a character chosen there changes nothing.
        let other = tokens_of(music_backend::settings::Appearance { look: Look::Vinyl, ..a }, true);
        assert_eq!((other.character, other.row_height), (Character::Megumin, 32.0));
    }

    #[test]
    fn dialogs_have_each_looks_corners() {
        let radius = |look| tokens(look, false, Accent::Own).radius_dialog;
        let looks = [(Look::Material, 28.0), (Look::Glass, 16.0), (Look::Vinyl, 3.0), (Look::Neon, 10.0), (Look::Future, 0.0), (Look::Studio, 4.0), (Look::Dj, 6.0), (Look::Bluearchive, 8.0), (Look::Konosuba, 10.0)];
        for (look, want) in looks {
            assert_eq!(radius(look), want, "{look:?}");
        }
        assert_eq!(tokens(Look::Material, false, Accent::Own).pill(), 999.0);
        assert_eq!(tokens(Look::Future, false, Accent::Own).pill(), 0.0);
        assert_eq!(tokens(Look::Neon, true, Accent::Own).look, Look::Neon);
    }
}