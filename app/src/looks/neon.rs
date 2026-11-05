//! Neon (looks/neon.css): a jukebox under a marquee. On wide windows the now-playing panel is a
//! lit sign across the top (the title in neon tube letters), the tabs are signs that light up
//! when chosen, the library is a centred column and the player is a chrome console with a neon
//! ring around Play, all on a brick wall at night or white tile by day. At every width the songs
//! are jukebox title strips numbered from 100. By day the tubes show their colour but don't glow.
//! Nothing blinks, flickers or pulses (spec §6.2): the tubes are lit and steady, and Play's ring
//! is drawn at its brightest while a song plays.

use eframe::egui::{self, Color32, Pos2, Rect, pos2, vec2};

use crate::theme::{Tokens, hex, mix};

/// `color` at `alpha` (CSS `color-mix(in srgb, color a%, transparent)`).
fn faded(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (alpha * 255.0).round() as u8)
}

/// Neon's own colours (neon.css `:root`), light (white tile) or dark (the brick wall at night).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    /// The lit sign's letters (--tube-color): the accent by day, a white core at night.
    pub tube: Color32,
    /// A title strip, its text and its quieter text.
    pub strip: Color32,
    pub strip_text: Color32,
    pub strip_muted: Color32,
    /// A selected strip: 12 % of the accent in the strip.
    pub strip_selected: Color32,
    /// The jukebox number on a strip.
    pub number: Color32,
    /// The dashed line after the number, and a hovered strip's outline.
    pub dashes: Color32,
    pub hover: Color32,
    /// The marquee's border, Up next's edge in it, the lyrics glass's border.
    pub marquee_edge: Color32,
    pub upnext_edge: Color32,
    pub glass_edge: Color32,
    /// The chrome console: its gradient's stops, top to bottom, and its text.
    pub chrome: [(f32, Color32); 4],
    pub on_chrome: Color32,
    pub on_chrome_muted: Color32,
    /// The playback line's thumb ring.
    pub thumb_ring: Color32,
}

pub fn colors(dark: bool, accent: Color32) -> Colors {
    let strip = hex(0xfdfbf6);
    let chrome = if dark {
        [(0.0, hex(0x4a4d57)), (0.5, hex(0x24252c)), (0.52, hex(0x1a1b20)), (1.0, hex(0x34363e))]
    } else {
        [(0.0, hex(0xfbfbfc)), (0.46, hex(0xc9ccd3)), (0.54, hex(0xa7abb4)), (1.0, hex(0xe3e5ea))]
    };
    Colors {
        tube: if dark { hex(0xfff4fa) } else { accent },
        strip,
        strip_text: hex(0x17121f),
        strip_muted: hex(0x5d566b),
        strip_selected: mix(accent, 0.12, strip),
        number: hex(0xb0005f),
        dashes: faded(accent, 0.45),
        hover: faded(accent, 0.40),
        marquee_edge: faded(accent, 0.7),
        upnext_edge: faded(accent, 0.35),
        glass_edge: faded(accent, 0.6),
        chrome,
        on_chrome: hex(if dark { 0xf3f3f7 } else { 0x121318 }),
        on_chrome_muted: hex(if dark { 0xc4c6cf } else { 0x3c3f48 }),
        thumb_ring: faded(accent, 0.45),
    }
}

/// A soft glow: a box-shadow or text-shadow `0 0 blur color`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    pub blur: f32,
    pub color: Color32,
}

/// --glow: lit things glow at night; by day nothing does.
pub fn glow(dark: bool, accent: Color32) -> Option<Glow> {
    dark.then(|| Glow { blur: 18.0, color: faded(accent, 0.65) })
}

/// --glow-text: a lit word's glow at night.
pub fn glow_text(dark: bool, accent: Color32) -> Option<Glow> {
    dark.then(|| Glow { blur: 12.0, color: faded(accent, 0.7) })
}

/// --tube-text: the tube letters' layers, innermost first. At night a white core and three
/// layers of coloured glow; by day only a faint 1-point edge of the accent.
pub fn tube_text(dark: bool, accent: Color32) -> Vec<Glow> {
    if !dark {
        return vec![Glow { blur: 1.0, color: faded(accent, 0.6) }];
    }
    vec![
        Glow { blur: 2.0, color: Color32::WHITE },
        Glow { blur: 8.0, color: accent },
        Glow { blur: 18.0, color: accent },
        Glow { blur: 36.0, color: faded(accent, 0.7) },
    ]
}

/// Play's ring and glow while a song plays: the pulse at its brightest (neon-pulse at 50 %:
/// a 4-point ring and 26 points of the accent), standing still. Else the 3-point ring and --glow.
pub fn play_ring(dark: bool, accent: Color32, playing: bool) -> (f32, Option<Glow>) {
    if playing { (4.0, Some(Glow { blur: 26.0, color: accent })) } else { (3.0, glow(dark, accent)) }
}

/// The complementary error function (Abramowitz and Stegun 7.1.26, to 1.5e-7).
fn erfc(x: f32) -> f32 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * z);
    let poly = t * (0.254_829_6 + t * (-0.284_496_74 + t * (1.421_413_7 + t * (-1.453_152 + t * 1.061_405_4))));
    let value = poly * (-z * z).exp();
    if x >= 0.0 { value } else { 2.0 - value }
}

/// How much of a glow's colour shows `d` points from the edge of what glows (a Gaussian blur's
/// edge, as CSS draws a shadow's `blur`): half at the edge, almost nothing `blur` away.
pub fn falloff(d: f32, blur: f32) -> f32 {
    if blur <= 0.0 {
        return if d <= 0.0 { 1.0 } else { 0.0 };
    }
    let sigma = blur / 2.0;
    0.5 * erfc(d / (sigma * std::f32::consts::SQRT_2))
}

/// neon.css's breakpoint: the club from 980 points.
pub const WIDE: f32 = 980.0;
/// The marquee's row, the top bar's (6 + a 40-point sign + 6) and the console's.
pub const MARQUEE: f32 = 216.0;
pub const TOP: f32 = 52.0;
pub const CONSOLE: f32 = 92.0;
/// A title strip and the gap under it (--row-height: 64px).
pub const STRIP: f32 = 56.0;
pub const STRIP_GAP: f32 = 8.0;
pub const ROW: f32 = STRIP + STRIP_GAP;

/// Whether the window is the club: Neon, 980 points wide or more.
pub fn in_club_at(t: &Tokens, width: f32) -> bool {
    t.look == music_backend::settings::Look::Neon && width >= WIDE
}

pub fn in_club(t: &Tokens, ctx: &egui::Context) -> bool {
    in_club_at(t, ctx.viewport_rect().width())
}

/// Where the club's parts go in `area` (the window above the console): the marquee along the
/// top, the top bar under it, the library as a centred column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Club {
    pub marquee: Rect,
    pub top: Rect,
    pub library: Rect,
}

/// `min(cap, 100% - 48px)` of `rect`'s width, centred in it.
fn column(rect: Rect, cap: f32) -> egui::Rangef {
    let width = cap.min(rect.width() - 48.0);
    let left = rect.left() + (rect.width() - width) / 2.0;
    egui::Rangef::new(left, left + width)
}

pub fn club(area: Rect) -> Club {
    let marquee = Rect::from_min_max(area.min + vec2(24.0, 14.0), pos2(area.right() - 24.0, area.top() + MARQUEE - 4.0));
    let top = Rect::from_min_max(pos2(area.left(), area.top() + MARQUEE), pos2(area.right(), area.top() + MARQUEE + TOP));
    let x = column(area, 860.0);
    let library = Rect::from_x_y_ranges(x, egui::Rangef::new(top.bottom() + 6.0, area.bottom()));
    Club { marquee, top, library }
}

/// The console in its row: `min(820px, 100% - 48px)` wide, centred, 8 down and 10 up.
pub fn console(row: Rect) -> Rect {
    Rect::from_x_y_ranges(column(row, 820.0), egui::Rangef::new(row.top() + 8.0, row.bottom() - 10.0))
}

/// The marquee's parts: now playing on the left (the cover, the words beside it), Up next on the
/// right (340 wide, its 2-point edge on its left).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marquee {
    /// Inside the 2-point border.
    pub inner: Rect,
    pub cover: Rect,
    /// Where the words start, and how far they may go.
    pub words: Rect,
    pub upnext: Rect,
}

/// The cover's size and the words' rows: NOW PLAYING, the title, the artist, the album.
pub const COVER: f32 = 150.0;
pub const WORDS: [f32; 4] = [15.0, 60.6, 22.0, 17.0];

pub fn marquee(rect: Rect) -> Marquee {
    let inner = rect.shrink(2.0);
    let upnext = Rect::from_min_max(pos2(inner.right() - 340.0, inner.top()), inner.max);
    let content = Rect::from_min_max(inner.min + vec2(28.0, 16.0), pos2(upnext.left() - 28.0, inner.bottom() - 16.0));
    let cover = Rect::from_min_size(pos2(content.left(), content.center().y - COVER / 2.0), vec2(COVER, COVER));
    let words = Rect::from_min_max(pos2(cover.right() + 24.0, content.top()), content.max);
    Marquee { inner, cover, words, upnext }
}

/// The tops of the words' rows from `top`: their `heights`, the cover's height shared out
/// evenly among them when they're shorter together than it (the grid's rows grow to fit it).
pub fn word_rows(top: f32, heights: [f32; 4], cover: f32) -> [f32; 4] {
    let extra = ((cover - heights.iter().sum::<f32>()) / 4.0).max(0.0);
    let mut y = top;
    heights.map(|h| {
        let at = y;
        y += h + extra;
        at
    })
}

/// A title strip's parts (neon.css .row: `70px 1fr 56px` columns 14 apart, `1fr 22px 1fr` rows,
/// 14 in on the right): the number's box, the title, the length, the coloured band the artist is
/// on (from the number's box to the strip's right edge).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    pub number: Rect,
    pub title: Rect,
    pub time: Rect,
    pub band: Rect,
}

pub fn strip(rect: Rect) -> Strip {
    let half = (rect.height() - 22.0) / 2.0;
    let line = egui::Rangef::new(rect.top(), rect.top() + half);
    let number = Rect::from_min_size(rect.min, vec2(70.0, rect.height()));
    let right = rect.right() - 14.0;
    let time = Rect::from_x_y_ranges(egui::Rangef::new(right - 56.0, right), line);
    let title = Rect::from_x_y_ranges(egui::Rangef::new(number.right() + 14.0, time.left() - 14.0), line);
    let band = Rect::from_min_max(pos2(number.right(), line.max), pos2(rect.right(), line.max + 22.0));
    Strip { number, title, time, band }
}

/// The strip's jukebox number: its place in the list from 100.
pub fn strip_number(index: usize) -> String {
    music_backend::view::songs::row_numbers(index, None).sel.to_string()
}

/// A dashed line's dashes from `from` to `to` for a border `width` wide: dashes 3 widths long,
/// starting and ending with one, the gaps evened out between them (as browsers draw `dashed`).
pub fn dashes(from: f32, to: f32, width: f32) -> Vec<(f32, f32)> {
    let (length, dash) = (to - from, 3.0 * width);
    if length <= dash + width {
        return vec![(from, to)];
    }
    let count = (((length + dash) / (2.0 * dash)).round() as usize).max(2);
    let gap = (length - dash * count as f32) / (count - 1) as f32;
    (0..count).map(|i| from + i as f32 * (dash + gap)).map(|at| (at, (at + dash).min(to))).collect()
}

/// The wall's tile in points: brick (104 × 52) at night, tile (48 × 48) by day.
pub fn tile(dark: bool) -> egui::Vec2 {
    if dark { vec2(104.0, 52.0) } else { vec2(48.0, 48.0) }
}

/// The wall's colour at `p` in its tile (neon.css --wall's SVG): bricks with 3-point mortar
/// lines, every other row shifted half a brick; or white tile with a 1-point line along its
/// top and left.
pub fn wall_at(dark: bool, p: Pos2) -> Color32 {
    if !dark {
        return if p.x < 1.0 || p.y < 1.0 { hex(0xe6e2ee) } else { hex(0xffffff) };
    }
    let near = |a: f32, b: f32| (a - b).abs() <= 1.5;
    let upper = p.y <= 26.0 && (near(p.x, 1.0) || near(p.x, 53.0));
    let lower = p.y >= 26.0 && (near(p.x, 27.0) || near(p.x, 79.0));
    if near(p.y, 1.0) || near(p.y, 27.0) || upper || lower { hex(0x140a0c) } else { hex(0x291417) }
}

/// The night wall's shade at `p` in `rect` (radial-gradient(ellipse at 50% 20%, transparent 30%,
/// rgba(4, 2, 6, 0.75) 90%)): how dark, 0–0.75.
pub fn shade(rect: Rect, p: Pos2) -> f32 {
    // The ellipse through the farthest corner, shaped as the one to the nearest sides.
    let k = 17f32.sqrt();
    let center = rect.min + vec2(0.5 * rect.width(), 0.2 * rect.height());
    let (rx, ry) = (k * 0.5 * rect.width(), k * 0.2 * rect.height());
    let d = (((p.x - center.x) / rx).powi(2) + ((p.y - center.y) / ry).powi(2)).sqrt();
    0.75 * ((d - 0.3) / 0.6).clamp(0.0, 1.0)
}

/// The chrome's colour `at` (0 top – 1 bottom) of its gradient.
pub fn chrome_at(stops: &[(f32, Color32); 4], at: f32) -> Color32 {
    let mut previous = stops[0];
    for &(stop, color) in stops {
        if at <= stop {
            let span = stop - previous.0;
            return if span <= 0.0 { color } else { mix(color, (at - previous.0) / span, previous.1) };
        }
        previous = (stop, color);
    }
    previous.1
}

/// The outline of `rect` with corners `radius` round, clockwise from the top left corner's
/// start, `steps` segments a corner.
pub fn contour(rect: Rect, radius: f32, steps: usize) -> Vec<Pos2> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let corners = [(rect.left() + r, rect.top() + r, 180.0), (rect.right() - r, rect.top() + r, 270.0), (rect.right() - r, rect.bottom() - r, 0.0), (rect.left() + r, rect.bottom() - r, 90.0)];
    corners
        .iter()
        .flat_map(|&(cx, cy, from)| {
            (0..=steps).map(move |i| {
                let (sin, cos) = (from + 90.0 * i as f32 / steps as f32).to_radians().sin_cos();
                pos2(cx + cos * r, cy + sin * r)
            })
        })
        .collect()
}

/// Whether `p` is inside `rect` with corners `radius` round (what a click on a rounded or round
/// thing answers to).
pub fn inside_rounded(rect: Rect, radius: f32, p: Pos2) -> bool {
    if !rect.contains(p) {
        return false;
    }
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let inner = rect.shrink(r);
    let nearest = pos2(p.x.clamp(inner.left(), inner.right()), p.y.clamp(inner.top(), inner.bottom()));
    p.distance(nearest) <= r
}

/// Where a slider's thumb stands: `margin` in from each end, `share` of the way.
pub fn thumb_x(rect: Rect, margin: f32, share: f32) -> f32 {
    rect.left() + margin + (rect.width() - 2.0 * margin) * share.clamp(0.0, 1.0)
}

/// The space before a row `width` wide to centre it in `room` (none when it doesn't fit).
pub fn centred(room: f32, width: f32) -> f32 {
    ((room - width) / 2.0).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_backend::settings::{Accent, Look};

    const PINK: Color32 = Color32::from_rgb(0xc8, 0x00, 0x6f);
    const HOT_PINK: Color32 = Color32::from_rgb(0xff, 0x2e, 0x97);

    #[test]
    fn the_colours_match_the_css() {
        let day = colors(false, PINK);
        assert_eq!(day.tube, PINK, "by day the tubes are their colour");
        assert_eq!((day.strip, day.strip_text, day.strip_muted), (hex(0xfdfbf6), hex(0x17121f), hex(0x5d566b)));
        assert_eq!(day.number, hex(0xb0005f));
        // color-mix(in srgb, #c8006f 12%, #fdfbf6)
        assert_eq!(day.strip_selected, Color32::from_rgb(247, 221, 230));
        assert_eq!(day.dashes, faded(PINK, 0.45));
        assert_eq!(day.hover, faded(PINK, 0.40));
        assert_eq!((day.marquee_edge, day.upnext_edge, day.glass_edge), (faded(PINK, 0.7), faded(PINK, 0.35), faded(PINK, 0.6)));
        assert_eq!(day.chrome, [(0.0, hex(0xfbfbfc)), (0.46, hex(0xc9ccd3)), (0.54, hex(0xa7abb4)), (1.0, hex(0xe3e5ea))]);
        assert_eq!((day.on_chrome, day.on_chrome_muted), (hex(0x121318), hex(0x3c3f48)));
        assert_eq!(day.thumb_ring, faded(PINK, 0.45));
        let night = colors(true, HOT_PINK);
        assert_eq!(night.tube, hex(0xfff4fa), "at night the tubes have a white core");
        assert_eq!((night.strip, night.strip_text), (hex(0xfdfbf6), hex(0x17121f)), "the strips are the same paper at night");
        assert_eq!(night.number, hex(0xb0005f));
        assert_eq!(night.chrome, [(0.0, hex(0x4a4d57)), (0.5, hex(0x24252c)), (0.52, hex(0x1a1b20)), (1.0, hex(0x34363e))]);
        assert_eq!((night.on_chrome, night.on_chrome_muted), (hex(0xf3f3f7), hex(0xc4c6cf)));
    }

    #[test]
    fn tubes_glow_only_at_night() {
        assert_eq!(glow(false, PINK), None);
        assert_eq!(glow(true, HOT_PINK), Some(Glow { blur: 18.0, color: faded(HOT_PINK, 0.65) }));
        assert_eq!(glow_text(false, PINK), None);
        assert_eq!(glow_text(true, HOT_PINK), Some(Glow { blur: 12.0, color: faded(HOT_PINK, 0.7) }));
        assert_eq!(tube_text(false, PINK), vec![Glow { blur: 1.0, color: faded(PINK, 0.6) }], "by day: a faint edge, no glow");
        let night = tube_text(true, HOT_PINK);
        let expected = [Glow { blur: 2.0, color: Color32::WHITE }, Glow { blur: 8.0, color: HOT_PINK }, Glow { blur: 18.0, color: HOT_PINK }, Glow { blur: 36.0, color: faded(HOT_PINK, 0.7) }];
        assert_eq!(night, expected);
    }

    #[test]
    fn play_rings_at_its_brightest_while_playing() {
        assert_eq!(play_ring(false, PINK, false), (3.0, None));
        assert_eq!(play_ring(true, HOT_PINK, false), (3.0, Some(Glow { blur: 18.0, color: faded(HOT_PINK, 0.65) })));
        // The pulse's brightest frame glows by day too (neon-pulse uses the accent itself).
        assert_eq!(play_ring(false, PINK, true), (4.0, Some(Glow { blur: 26.0, color: PINK })));
        assert_eq!(play_ring(true, HOT_PINK, true), (4.0, Some(Glow { blur: 26.0, color: HOT_PINK })));
    }

    #[test]
    fn a_glow_fades_out_from_its_edge() {
        assert!((falloff(0.0, 18.0) - 0.5).abs() < 1e-3, "half at the edge");
        assert!(falloff(18.0, 18.0) < 0.03, "almost nothing a blur away: {}", falloff(18.0, 18.0));
        assert!(falloff(4.0, 18.0) > falloff(8.0, 18.0) && falloff(8.0, 18.0) > falloff(12.0, 18.0));
        assert!(falloff(4.0, 36.0) > falloff(4.0, 8.0), "a wider blur reaches further");
        assert_eq!(falloff(3.0, 0.0), 0.0, "no blur, nothing beyond the edge");
    }

    #[test]
    fn the_club_is_only_neon_on_wide_windows() {
        let neon = crate::theme::tokens(Look::Neon, true, Accent::Own);
        assert!(in_club_at(&neon, 980.0));
        assert!(!in_club_at(&neon, 979.0));
        assert!(!in_club_at(&crate::theme::tokens(Look::Vinyl, true, Accent::Own), 1573.0));
    }

    #[test]
    fn the_club_stacks_the_marquee_the_signs_and_a_centred_column() {
        let c = club(Rect::from_min_size(Pos2::ZERO, vec2(1573.0, 868.0)));
        assert_eq!(c.marquee, Rect::from_min_max(pos2(24.0, 14.0), pos2(1549.0, 212.0)), "margin 14 24 4");
        assert_eq!(c.top, Rect::from_min_max(pos2(0.0, 216.0), pos2(1573.0, 268.0)));
        // min(860px, 100% - 48px) wide, centred, 6 down.
        assert_eq!(c.library, Rect::from_min_max(pos2(356.5, 274.0), pos2(1216.5, 868.0)));
        let narrow = club(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0)));
        assert_eq!(narrow.library.x_range(), egui::Rangef::new(24.0, 876.0), "100% - 48px when that's less");
    }

    #[test]
    fn the_console_is_a_centred_pill() {
        let row = Rect::from_min_max(pos2(0.0, 868.0), pos2(1573.0, 960.0));
        assert_eq!(console(row), Rect::from_min_max(pos2(376.5, 876.0), pos2(1196.5, 950.0)));
        let narrow = Rect::from_min_max(pos2(0.0, 600.0), pos2(850.0, 692.0));
        assert_eq!(console(narrow).x_range(), egui::Rangef::new(24.0, 826.0));
    }

    #[test]
    fn the_marquee_has_now_playing_and_up_next() {
        let m = marquee(Rect::from_min_max(pos2(24.0, 14.0), pos2(1549.0, 212.0)));
        assert_eq!(m.inner, Rect::from_min_max(pos2(26.0, 16.0), pos2(1547.0, 210.0)));
        assert_eq!(m.upnext, Rect::from_min_max(pos2(1207.0, 16.0), pos2(1547.0, 210.0)), "340 wide on the right");
        // padding 16 28; the 150-point cover centred in the 162 left.
        assert_eq!(m.cover, Rect::from_min_size(pos2(54.0, 38.0), vec2(150.0, 150.0)));
        assert_eq!(m.words, Rect::from_min_max(pos2(228.0, 32.0), pos2(1179.0, 194.0)), "24 after the cover, to the padding");
    }

    #[test]
    fn the_words_grow_to_the_covers_height() {
        // Shorter than the cover: 40 more shared out, 10 each.
        assert_eq!(word_rows(0.0, [10.0, 50.0, 30.0, 20.0], 150.0), [0.0, 20.0, 80.0, 120.0]);
        // Taller: as they are.
        assert_eq!(word_rows(5.0, [20.0, 80.0, 40.0, 30.0], 150.0), [5.0, 25.0, 105.0, 145.0]);
    }

    #[test]
    fn a_strip_has_its_number_title_time_and_band() {
        let s = strip(Rect::from_min_size(pos2(10.0, 100.0), vec2(600.0, 56.0)));
        assert_eq!(s.number, Rect::from_min_size(pos2(10.0, 100.0), vec2(70.0, 56.0)));
        assert_eq!(s.title, Rect::from_min_max(pos2(94.0, 100.0), pos2(526.0, 117.0)), "14 after the number, to 14 before the time; the top 17");
        assert_eq!(s.time, Rect::from_min_max(pos2(540.0, 100.0), pos2(596.0, 117.0)), "56 wide, 14 in from the right");
        assert_eq!(s.band, Rect::from_min_max(pos2(80.0, 117.0), pos2(610.0, 139.0)), "22 tall across the middle, to the strip's edge");
    }

    #[test]
    fn strips_are_numbered_from_100() {
        assert_eq!(strip_number(0), "100");
        assert_eq!(strip_number(41), "141");
        assert_eq!(strip_number(1234), "1334");
    }

    #[test]
    fn dashes_start_and_end_the_line() {
        let d = dashes(0.0, 56.0, 2.0);
        assert_eq!(d.len(), 5);
        assert_eq!(d[0], (0.0, 6.0));
        assert_eq!(d[4], (50.0, 56.0));
        assert!((d[1].0 - 12.5).abs() < 1e-4, "gaps of 6.5: {d:?}");
        assert_eq!(dashes(0.0, 4.0, 2.0), vec![(0.0, 4.0)], "too short for a gap: one dash");
    }

    #[test]
    fn the_wall_is_brick_at_night_and_tile_by_day() {
        assert_eq!(tile(true), vec2(104.0, 52.0));
        assert_eq!(tile(false), vec2(48.0, 48.0));
        let (brick, mortar) = (hex(0x291417), hex(0x140a0c));
        assert_eq!(wall_at(true, pos2(27.0, 13.0)), brick);
        assert_eq!(wall_at(true, pos2(27.0, 1.0)), mortar, "a row's top line");
        assert_eq!(wall_at(true, pos2(53.0, 13.0)), mortar, "between bricks");
        assert_eq!(wall_at(true, pos2(53.0, 40.0)), brick, "the next row is shifted half a brick");
        assert_eq!(wall_at(true, pos2(79.0, 40.0)), mortar);
        assert_eq!(wall_at(true, pos2(103.5, 13.0)), brick, "the tile's right edge has no line");
        let (white, line) = (hex(0xffffff), hex(0xe6e2ee));
        assert_eq!(wall_at(false, pos2(24.0, 24.0)), white);
        assert_eq!(wall_at(false, pos2(24.0, 0.5)), line);
        assert_eq!(wall_at(false, pos2(0.5, 24.0)), line);
        assert_eq!(wall_at(false, pos2(47.5, 24.0)), white);
    }

    #[test]
    fn the_night_is_darker_away_from_the_top_middle() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0));
        assert_eq!(shade(rect, pos2(500.0, 160.0)), 0.0, "clear where the light is");
        assert!((shade(rect, pos2(0.0, 800.0)) - 0.75).abs() < 0.02, "darkest in the bottom corners: {}", shade(rect, pos2(0.0, 800.0)));
        assert!(shade(rect, pos2(500.0, 600.0)) > 0.0 && shade(rect, pos2(500.0, 600.0)) < shade(rect, pos2(0.0, 800.0)));
        assert_eq!(shade(rect, pos2(0.0, 160.0)), 0.0, "the sides at the light's height stay clear");
    }

    #[test]
    fn chrome_is_a_four_stop_gradient() {
        let c = colors(false, PINK).chrome;
        assert_eq!(chrome_at(&c, 0.0), hex(0xfbfbfc));
        assert_eq!(chrome_at(&c, 0.46), hex(0xc9ccd3));
        assert_eq!(chrome_at(&c, 1.0), hex(0xe3e5ea));
        assert_eq!(chrome_at(&c, 0.5), mix(hex(0xc9ccd3), 0.5, hex(0xa7abb4)), "halfway through the dip");
    }

    #[test]
    fn rounded_outlines_and_what_answers_inside_them() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 40.0));
        let c = contour(rect, 10.0, 4);
        assert_eq!(c.len(), 4 * 5);
        assert!(c.iter().all(|p| rect.expand(1e-3).contains(*p)));
        assert!((c[0] - pos2(0.0, 10.0)).length() < 1e-4, "it starts at the top left corner's start");
        assert!((c[4] - pos2(10.0, 0.0)).length() < 1e-4);
        assert!(inside_rounded(rect, 10.0, pos2(50.0, 20.0)));
        assert!(inside_rounded(rect, 10.0, pos2(2.0, 20.0)), "the straight sides");
        assert!(!inside_rounded(rect, 10.0, pos2(1.0, 1.0)), "not the corners' outsides");
        assert!(inside_rounded(rect, 10.0, pos2(4.0, 4.0)));
        let round = Rect::from_min_size(Pos2::ZERO, vec2(42.0, 42.0));
        assert!(!inside_rounded(round, 21.0, pos2(4.0, 4.0)), "a round button's square corners");
        assert!(!inside_rounded(rect, 10.0, pos2(101.0, 20.0)));
    }

    #[test]
    fn thumbs_stand_where_the_slider_reads() {
        let rect = Rect::from_min_size(pos2(100.0, 0.0), vec2(213.0, 14.0));
        assert_eq!(thumb_x(rect, 6.5, 0.0), 106.5);
        assert_eq!(thumb_x(rect, 6.5, 1.0), 306.5);
        assert_eq!(thumb_x(rect, 6.5, 0.5), 206.5);
        assert_eq!(thumb_x(rect, 6.5, 2.0), 306.5, "never past the end");
    }

    #[test]
    fn rows_centre() {
        assert_eq!(centred(1000.0, 600.0), 200.0);
        assert_eq!(centred(500.0, 600.0), 0.0);
    }

    #[test]
    fn neon_rows_are_strips_64_apart() {
        assert_eq!(crate::theme::tokens(Look::Neon, false, Accent::Own).row_height, ROW);
        assert_eq!(ROW, 64.0);
        assert_eq!(crate::theme::tokens(Look::Vinyl, false, Accent::Own).row_height, 32.0, "other looks keep theirs");
    }
}
