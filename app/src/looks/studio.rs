//! Studio (looks/studio.css): a home producer's desk. On wide windows the top bar is the meter
//! bridge (two VU meters and an ON AIR lamp, the tabs as scribble strips of console tape),
//! monitors stand at both edges, now playing and Up next are rack units and the player is the
//! mixing console. At every width each song is a lane of the DAW's arrangement: a clip as long
//! as the song, coloured by its genre, and a playhead in the playing one. The meters are
//! decoration, standing still (spec §6.2).

use eframe::egui::{self, Color32, Pos2, Rect, pos2, vec2};

use crate::theme::{Tokens, hex, mix};

/// Studio's gear, light (pale grey gear on a birch desk) or dark (the night session).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gear {
    /// The meter bridge and the rack: top to bottom.
    pub gear: [Color32; 2],
    pub gear_edge: Color32,
    /// The console's desk: top, at 60 %, bottom.
    pub desk: [Color32; 3],
    pub on_desk: Color32,
    pub on_desk_muted: Color32,
    /// A rack unit's face: top to bottom.
    pub unit: [Color32; 2],
    /// A screw's head and its rim.
    pub screw: [Color32; 2],
    pub lcd: Color32,
    pub lcd_text: Color32,
    pub lcd_muted: Color32,
    /// A VU meter's lit face: centre, at 70 %, edge.
    pub meter_face: [Color32; 3],
    pub meter_ink: Color32,
    pub needle: Color32,
    /// A transport key: top to bottom, and its edge.
    pub key: [Color32; 2],
    pub key_edge: Color32,
    pub tape: Color32,
    pub on_tape: Color32,
    /// The monitors' cabinet: edge, middle.
    pub cabinet: [Color32; 2],
    /// A clip is its channel colour mixed into this.
    pub clip_base: Color32,
    /// The channel colours, picked by a song's genre (its cue, 0–7).
    pub channels: [Color32; 8],
    /// The channel of a song without a genre.
    pub no_channel: Color32,
}

/// Studio's gear in light or dark (studio.css `:root`).
pub fn gear(dark: bool) -> Gear {
    let two = |a, b| [hex(a), hex(b)];
    let three = |a, b, c| [hex(a), hex(b), hex(c)];
    let channels = |values: [u32; 8]| values.map(hex);
    if dark {
        Gear {
            gear: two(0x1d1d1d, 0x141414),
            gear_edge: hex(0x000000),
            // Two stops in the CSS: the middle one is 60 % of the way between them.
            desk: three(0x1b1916, 0x161412, 0x12110f),
            on_desk: hex(0xececec),
            on_desk_muted: hex(0xb3ab9f),
            unit: two(0x202020, 0x171717),
            screw: two(0x5d5d5d, 0x2c2c2c),
            lcd: hex(0x0b0d0c),
            lcd_text: hex(0xffc061),
            lcd_muted: hex(0xd49a4a),
            meter_face: three(0xffcf73, 0xe39a2c, 0x9a5d12),
            meter_ink: hex(0x2a1a05),
            needle: hex(0x1a0d00),
            key: two(0x2c2c2c, 0x1d1d1d),
            key_edge: hex(0x000000),
            tape: hex(0xe9e3d2),
            on_tape: hex(0x1d1b17),
            cabinet: two(0x0b0b0b, 0x1a1a1a),
            clip_base: hex(0x0d0d0d),
            channels: channels([0xfb923c, 0xfbbf24, 0xa3e635, 0x34d399, 0x22d3ee, 0x60a5fa, 0xa78bfa, 0xf472b6]),
            no_channel: hex(0x7a7a7a),
        }
    } else {
        Gear {
            gear: two(0xd9d8d4, 0xc9c7c1),
            gear_edge: hex(0xa9a69e),
            desk: three(0xdcc39b, 0xcaa977, 0xbf9d6b),
            on_desk: hex(0x22180c),
            on_desk_muted: hex(0x3d2e18),
            unit: two(0xecebe8, 0xdcdad5),
            screw: two(0x8d8a83, 0xc5c2bb),
            lcd: hex(0x13201a),
            lcd_text: hex(0xc8f5d2),
            lcd_muted: hex(0x8fc7a0),
            meter_face: three(0xfff3d2, 0xf2d79c, 0xd9b56b),
            meter_ink: hex(0x3a2a12),
            needle: hex(0xb3261e),
            key: two(0xf5f4f1, 0xdddbd6),
            key_edge: hex(0xa6a39b),
            tape: hex(0xf6f2e6),
            on_tape: hex(0x1d1b17),
            cabinet: two(0x2b2b2b, 0x3a3a3a),
            clip_base: hex(0xffffff),
            channels: channels([0xc2410c, 0xb45309, 0x4d7c0f, 0x047857, 0x0e7490, 0x1d4ed8, 0x7c3aed, 0xbe185d]),
            no_channel: hex(0x8a8780),
        }
    }
}

/// A song's channel colour: its genre's cue's, grey without a genre.
pub fn channel(g: &Gear, cue: Option<u8>) -> Color32 {
    cue.and_then(|c| g.channels.get(c as usize).copied()).unwrap_or(g.no_channel)
}

/// A clip's fill: its channel colour, 16 % into the clip base (opaque, so text keeps its contrast).
pub fn clip_fill(g: &Gear, channel: Color32) -> Color32 {
    mix(channel, 0.16, g.clip_base)
}

/// The clip on a lane `row`: from `start` (where the lane number ends) as long as the song's
/// share of ten minutes (`length`, 0–1) of the lane up to `end` (where the time begins); 18 %
/// of the row clear above and below. At least its 3-point channel edge wide.
pub fn clip(row: Rect, start: f32, end: f32, length: f32) -> Rect {
    let inset = row.height() * 0.18;
    let width = ((end - start) * length.clamp(0.0, 1.0)).max(3.0);
    Rect::from_min_max(pos2(start, row.top() + inset), pos2(start + width, row.bottom() - inset))
}

/// The playhead in the playing song's clip: 2 points wide, `progress` (0–1) through the clip,
/// 8 % of the row clear above and below.
pub fn playhead(row: Rect, start: f32, end: f32, length: f32, progress: f32) -> Rect {
    let inset = row.height() * 0.08;
    let x = start + (end - start) * length.clamp(0.0, 1.0) * progress.clamp(0.0, 1.0);
    Rect::from_min_max(pos2(x, row.top() + inset), pos2(x + 2.0, row.bottom() - inset))
}

/// Where each part of the desk goes in the window `area` (studio.css: columns 56px, the
/// library, 340px, 56px; rows 64px, the rest, 92px).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Desk {
    pub top: Rect,
    pub left_monitor: Rect,
    pub library: Rect,
    pub panel: Rect,
    pub right_monitor: Rect,
    pub player: Rect,
}

pub const TOP: f32 = 64.0;
pub const CONSOLE: f32 = 92.0;
pub const MONITOR: f32 = 56.0;
pub const RACK: f32 = 340.0;
/// The meter bridge's room for the meters and the lamp, before the folder (`padding-left`).
pub const BRIDGE: f32 = 214.0;

pub fn desk(area: Rect) -> Desk {
    let middle = (area.top() + TOP, area.bottom() - CONSOLE);
    let column = |left: f32, right: f32| Rect::from_min_max(pos2(left, middle.0), pos2(right, middle.1));
    let (left, right) = (area.left() + MONITOR, area.right() - MONITOR);
    Desk {
        top: Rect::from_min_max(area.min, pos2(area.right(), middle.0)),
        left_monitor: column(area.left(), left),
        library: column(left, right - RACK),
        panel: column(right - RACK, right),
        right_monitor: column(right, area.right()),
        player: Rect::from_min_max(pos2(area.left(), middle.1), area.max),
    }
}

/// The two VU meters' faces in the top bar (each 58×48, 8 points apart, at 12, 8).
pub fn meters(top: Rect) -> [Rect; 2] {
    let face = |x: f32| Rect::from_min_size(top.min + vec2(x, 8.0), vec2(58.0, 48.0));
    [face(12.0), face(78.0)]
}

/// The ON AIR lamp in the top bar.
pub fn lamp(top: Rect) -> Rect {
    Rect::from_min_size(top.min + vec2(146.0, 21.0), vec2(56.0, 22.0))
}

/// The needles' angles in degrees from straight up, clockwise (left, right): resting at -45°
/// when stopped; while playing, standing at the swing's first peak (studio-needles at 14 %).
pub fn needles(playing: bool) -> [f32; 2] {
    if playing { [8.0, -2.0] } else { [-45.0, -45.0] }
}

/// A needle on `face`: a thin wedge from the pivot at the face's bottom middle, 1.6° wide,
/// starting `degrees` from straight up (conic-gradient from that angle), reaching past the face
/// (the caller clips it to the face).
pub fn needle(face: Rect, degrees: f32) -> [Pos2; 3] {
    let pivot = face.center_bottom();
    let reach = face.width() + face.height();
    let at = |deg: f32| {
        let (sin, cos) = deg.to_radians().sin_cos();
        pivot + vec2(sin, -cos) * reach
    };
    [pivot, at(degrees), at(degrees + 1.6)]
}

/// The rack rails' marks on the panel's edges: a line every 44 points, 43 points down.
pub fn rails(panel: Rect) -> Vec<f32> {
    (0..).map(|k| panel.top() + 43.0 + 44.0 * k as f32).take_while(|&y| y < panel.bottom()).collect()
}

/// The four screws of a rack unit: 9 points in from each corner.
pub fn screws(unit: Rect) -> [Pos2; 4] {
    let (l, r, t, b) = (unit.left() + 9.0, unit.right() - 9.0, unit.top() + 9.0, unit.bottom() - 9.0);
    [pos2(l, t), pos2(r, t), pos2(l, b), pos2(r, b)]
}

/// A scribble strip's tilt in radians: the first, third, … lean left (-0.8°), the others right.
pub fn tilt(index: usize) -> f32 {
    if index % 2 == 0 { -0.8_f32.to_radians() } else { 0.7_f32.to_radians() }
}

/// A queue item's patch-bay label: its place, two digits ("01").
pub fn patch(n: usize) -> String {
    format!("{n:02}")
}

/// A ruler's tick marks across `rail`: one at the start of every `every` (a share of the width).
pub fn ticks(rail: Rect, every: f32) -> Vec<f32> {
    let count = (1.0 / every).round() as usize;
    (0..count).map(|k| rail.left() + rail.width() * every * k as f32).collect()
}

/// The ON AIR lamp's fill, its letters and its glow: lit (and glowing at its brightest) while
/// playing.
pub fn lamp_colors(playing: bool) -> (Color32, Color32, Option<Color32>) {
    if playing {
        (hex(0xd4252a), Color32::WHITE, Some(Color32::from_rgba_unmultiplied(255, 60, 60, 230)))
    } else {
        (hex(0x2a1414), hex(0xd9a8a8), None)
    }
}

/// Whether the window is wide enough for the desk (studio.css `min-width: 981px`) in Studio.
pub fn on_desk_at(t: &Tokens, width: f32) -> bool {
    t.look == music_backend::settings::Look::Studio && width >= 981.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> Rect {
        Rect::from_min_size(pos2(0.0, 100.0), vec2(800.0, 50.0))
    }

    #[test]
    fn gear_matches_the_css() {
        let day = gear(false);
        assert_eq!(day.gear, [hex(0xd9d8d4), hex(0xc9c7c1)]);
        assert_eq!(day.desk, [hex(0xdcc39b), hex(0xcaa977), hex(0xbf9d6b)]);
        assert_eq!((day.lcd, day.lcd_text, day.needle, day.tape), (hex(0x13201a), hex(0xc8f5d2), hex(0xb3261e), hex(0xf6f2e6)));
        assert_eq!((day.clip_base, day.channels[0], day.channels[7], day.no_channel), (hex(0xffffff), hex(0xc2410c), hex(0xbe185d), hex(0x8a8780)));
        let night = gear(true);
        assert_eq!(night.gear, [hex(0x1d1d1d), hex(0x141414)]);
        assert_eq!((night.gear_edge, night.lcd_text, night.needle, night.clip_base), (hex(0x000000), hex(0xffc061), hex(0x1a0d00), hex(0x0d0d0d)));
        assert_eq!(night.meter_face, [hex(0xffcf73), hex(0xe39a2c), hex(0x9a5d12)]);
        assert_eq!((night.channels[3], night.no_channel), (hex(0x34d399), hex(0x7a7a7a)));
        assert_eq!(night.cabinet, [hex(0x0b0b0b), hex(0x1a1a1a)]);
    }

    #[test]
    fn a_songs_channel_is_its_genres_cue() {
        let g = gear(false);
        assert_eq!(channel(&g, Some(2)), hex(0x4d7c0f));
        assert_eq!(channel(&g, None), hex(0x8a8780), "grey without a genre");
        // color-mix(in srgb, #c2410c 16%, #ffffff)
        assert_eq!(clip_fill(&g, hex(0xc2410c)), Color32::from_rgb(245, 225, 216));
    }

    #[test]
    fn a_clip_is_as_long_as_the_song() {
        // A ten-minute song fills the lane from the lane number to the time.
        let full = clip(row(), 40.0, 708.0, 1.0);
        assert_eq!((full.left(), full.right()), (40.0, 708.0));
        assert_eq!((full.top(), full.bottom()), (109.0, 141.0), "18 % clear above and below");
        let half = clip(row(), 40.0, 708.0, 0.5);
        assert_eq!(half.width(), 334.0);
        // Unknown or very short: still its channel edge.
        assert_eq!(clip(row(), 40.0, 708.0, 0.0).width(), 3.0);
    }

    #[test]
    fn the_playhead_is_as_far_through_the_clip_as_the_song() {
        let head = playhead(row(), 40.0, 708.0, 0.5, 0.5);
        assert_eq!((head.left(), head.width()), (40.0 + 167.0, 2.0));
        assert_eq!((head.top(), head.bottom()), (104.0, 146.0), "8 % clear above and below");
        assert_eq!(playhead(row(), 40.0, 708.0, 0.5, 0.0).left(), 40.0);
    }

    #[test]
    fn the_desk_has_monitors_at_both_edges() {
        let d = desk(Rect::from_min_size(Pos2::ZERO, vec2(1573.0, 960.0)));
        assert_eq!(d.top, Rect::from_min_max(pos2(0.0, 0.0), pos2(1573.0, 64.0)));
        assert_eq!(d.player, Rect::from_min_max(pos2(0.0, 868.0), pos2(1573.0, 960.0)));
        assert_eq!(d.left_monitor, Rect::from_min_max(pos2(0.0, 64.0), pos2(56.0, 868.0)));
        assert_eq!(d.right_monitor, Rect::from_min_max(pos2(1517.0, 64.0), pos2(1573.0, 868.0)));
        assert_eq!(d.panel, Rect::from_min_max(pos2(1177.0, 64.0), pos2(1517.0, 868.0)));
        assert_eq!(d.library, Rect::from_min_max(pos2(56.0, 64.0), pos2(1177.0, 868.0)));
    }

    #[test]
    fn the_meter_bridge_has_two_meters_then_the_lamp() {
        let top = Rect::from_min_size(Pos2::ZERO, vec2(1573.0, 64.0));
        let [left, right] = meters(top);
        assert_eq!(left, Rect::from_min_size(pos2(12.0, 8.0), vec2(58.0, 48.0)));
        assert_eq!(right, Rect::from_min_size(pos2(78.0, 8.0), vec2(58.0, 48.0)));
        assert_eq!(lamp(top), Rect::from_min_size(pos2(146.0, 21.0), vec2(56.0, 22.0)));
        assert!(lamp(top).right() < BRIDGE, "the folder starts after the lamp");
    }

    #[test]
    fn needles_rest_and_stand_at_a_peak_while_playing() {
        assert_eq!(needles(false), [-45.0, -45.0]);
        assert_eq!(needles(true), [8.0, -2.0]);
        let face = Rect::from_min_size(Pos2::ZERO, vec2(58.0, 48.0));
        let [pivot, a, b] = needle(face, 0.0);
        assert_eq!(pivot, pos2(29.0, 48.0));
        assert!((a.x - 29.0).abs() < 1e-3 && a.y < 0.0, "straight up from the pivot: {a:?}");
        assert!(b.x > a.x, "the wedge opens clockwise");
        let [_, left, _] = needle(face, -45.0);
        assert!(left.x < 0.0 && left.y < 0.0, "up and to the left: {left:?}");
    }

    #[test]
    fn rack_rails_screws_and_tape() {
        let panel = Rect::from_min_size(pos2(0.0, 64.0), vec2(340.0, 100.0));
        assert_eq!(rails(panel), vec![64.0 + 43.0, 64.0 + 87.0]);
        let unit = Rect::from_min_size(pos2(10.0, 10.0), vec2(100.0, 50.0));
        assert_eq!(screws(unit), [pos2(19.0, 19.0), pos2(101.0, 19.0), pos2(19.0, 51.0), pos2(101.0, 51.0)]);
        assert_eq!(tilt(0), -0.8_f32.to_radians());
        assert_eq!(tilt(1), 0.7_f32.to_radians());
        assert_eq!(tilt(2), tilt(0));
        assert_eq!((patch(1), patch(12), patch(100)), ("01".to_string(), "12".to_string(), "100".to_string()));
    }

    #[test]
    fn rulers_tick_every_share_of_their_width() {
        let rail = Rect::from_min_size(pos2(100.0, 0.0), vec2(200.0, 6.0));
        let volume = ticks(rail, 0.1);
        assert_eq!(volume.len(), 10);
        assert_eq!((volume[0], volume[1], volume[9]), (100.0, 120.0, 280.0));
        assert_eq!(ticks(rail, 0.025).len(), 40);
    }

    #[test]
    fn the_lamp_is_lit_only_while_playing() {
        assert_eq!(lamp_colors(false), (hex(0x2a1414), hex(0xd9a8a8), None));
        let (fill, text, glow) = lamp_colors(true);
        assert_eq!((fill, text), (hex(0xd4252a), Color32::WHITE));
        assert_eq!(glow, Some(Color32::from_rgba_unmultiplied(255, 60, 60, 230)), "the glow at its brightest (0.9)");
    }

    #[test]
    fn the_desk_is_only_on_wide_windows() {
        use music_backend::settings::{Accent, Look};
        let studio = crate::theme::tokens(Look::Studio, false, Accent::Own);
        assert!(on_desk_at(&studio, 981.0));
        assert!(!on_desk_at(&studio, 980.0));
        assert!(!on_desk_at(&crate::theme::tokens(Look::Vinyl, false, Accent::Own), 1573.0));
    }
}
