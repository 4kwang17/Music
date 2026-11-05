//! How the window looks: a look's colours, corners and sizes for light and
//! dark, the chosen accent, and whether the window is dark. Every look draws
//! with Material Grey's tokens until it gets its own (phase 5).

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

/// The tokens of `look` in light or dark, with `accent` (its own when `Accent::Own`).
pub fn tokens(look: Look, dark: bool, accent: Accent) -> Tokens {
    match look {
        Look::Glass => glass(dark, accent),
        // Every other look is Material Grey's until phase 5.
        _ => material(dark, accent),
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
    }
}

fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// CSS `color-mix(in srgb, a share, b)`.
fn mix(a: Color32, share: f32, b: Color32) -> Color32 {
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

/// Draw the window with `t`: surfaces told apart by tone, no lines, pill-round corners.
pub fn apply(ctx: &egui::Context, t: &Tokens, dark: bool) {
    // The app decides light or dark itself (Settings → Color), so egui never switches on its own.
    ctx.options_mut(|o| o.theme_preference = if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
    let mut visuals = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let round = |r: f32| egui::CornerRadius::same(r.min(255.0) as u8);
    visuals.panel_fill = t.bg;
    visuals.window_fill = t.surface;
    visuals.window_stroke = egui::Stroke::NONE;
    visuals.window_corner_radius = round(28.0);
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
        corner_radius: round(999.0),
        fg_stroke: egui::Stroke::new(1.5, text),
        expansion: 0.0,
    };
    visuals.widgets.noninteractive = egui::style::WidgetVisuals { corner_radius: round(t.radius), ..widget(t.bg, t.text) };
    visuals.widgets.inactive = widget(t.raised, t.text);
    visuals.widgets.hovered = widget(t.container, t.text);
    visuals.widgets.active = widget(t.accent, t.on_accent);
    visuals.widgets.open = widget(t.container, t.text);
    ctx.set_visuals(visuals);
    crate::app::still_style(ctx);
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
