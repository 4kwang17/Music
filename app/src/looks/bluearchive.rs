//! Blue Archive (looks/bluearchive.css): inspired by the game's interface, drawing only what the
//! CSS draws (no logos, characters or artwork). A sky with clouds behind see-through white
//! panels, a lobby bar with a stat chip, the library tabs as the Tasks screen's category column,
//! songs as task cards with a yellow ▶, blue title strips, the player as the bottom menu, slanted
//! buttons and tabs, a halo under the active tab and around Play, the playing title on yellow and
//! green checkmarks in Settings.
//! Its three widths: from 860 points the tabs stand in a column down the left (min-width 860px);
//! above 980 the panel stands on the right too (styles.css hides it at max-width 980px); below
//! 860 the tabs are back in the header (max-width 859px).
//! Nothing moves (spec §6.2): the clouds stand where the CSS puts them, the halos don't pulse.

use eframe::egui::{self, Color32, Pos2, Rect, pos2, vec2};

use crate::theme::{Tokens, hex};

/// --halo: the yellow of the halos, ▶ and the playing title's plate; --on-halo on it.
pub const HALO: Color32 = Color32::from_rgb(0xff, 0xd4, 0x3b);
pub const ON_HALO: Color32 = Color32::from_rgb(0x1d, 0x2b, 0x45);
/// The MomoTalk strip over the lyrics view, and its words.
pub const CHAT: Color32 = Color32::from_rgb(0xf4, 0xa6, 0xc0);
pub const ON_CHAT: Color32 = Color32::from_rgb(0x2b, 0x14, 0x20);

/// A box shadow (CSS `0 y blur color`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shade {
    pub y: f32,
    pub blur: f32,
    pub color: Color32,
}

/// Blue Archive's own colours (bluearchive.css `:root`), from the look's tokens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    /// --sky: top to bottom.
    pub sky: [(f32, Color32); 3],
    /// --stripe: the header's diagonal stripes.
    pub stripe: Color32,
    /// --check: Settings' checkmarks.
    pub check: Color32,
    /// The clouds' colour and each puff's opacity.
    pub cloud: Color32,
    pub cloud_opacity: f32,
    /// --pane: the surface at 90 %, the sky showing through.
    pub pane: Color32,
    /// --horizon's start (it ends in the accent), --thumb and --thumb-ring.
    pub horizon_from: Color32,
    pub thumb: Color32,
    pub thumb_ring: Color32,
    /// --note's colour (the look's own blue).
    pub note: Color32,
    /// The library's and the panel's shadow; a card's and a column tab's; the chosen header tab's;
    /// a picture's.
    pub panel_shade: Shade,
    pub card_shade: Shade,
    pub tab_shade: Shade,
    pub picture_shade: Shade,
    /// --backdrop: behind a dialog.
    pub backdrop: Color32,
}

pub fn colors(t: &Tokens) -> Colors {
    let faded = |c: Color32, a: f32| Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * 255.0).round() as u8);
    let shade = |y: f32, blur: f32, c: Color32| Shade { y, blur, color: c };
    let night = shade(2.0, 10.0, faded(Color32::BLACK, 0.3));
    let ink = |a: f32| faded(hex(0x1d2b45), a);
    Colors {
        sky: if t.dark { [(0.0, hex(0x16294a)), (0.55, hex(0x0e1a2e)), (1.0, hex(0x0b1424))] } else { [(0.0, hex(0xcfeaff)), (0.45, hex(0xeaf6ff)), (1.0, hex(0xf8fcff))] },
        stripe: if t.dark { faded(hex(0x4cb8ff), 0.06) } else { faded(hex(0x0a72c2), 0.07) },
        check: hex(if t.dark { 0x3ddc84 } else { 0x23a55a }),
        cloud: if t.dark { hex(0x284066) } else { Color32::WHITE },
        cloud_opacity: if t.dark { 0.85 } else { 0.9 },
        pane: faded(t.surface, 0.9),
        horizon_from: hex(if t.dark { 0x1f5f99 } else { 0x7fd0ff }),
        thumb: hex(if t.dark { 0xeef6ff } else { 0xffffff }),
        thumb_ring: faded(t.accent, 0.35),
        note: hex(if t.dark { 0x4cb8ff } else { 0x0a72c2 }),
        panel_shade: if t.dark { night } else { shade(6.0, 18.0, ink(0.1)) },
        card_shade: if t.dark { night } else { shade(2.0, 8.0, ink(0.1)) },
        tab_shade: if t.dark { night } else { shade(2.0, 8.0, ink(0.12)) },
        picture_shade: shade(6.0, 18.0, ink(0.14)),
        backdrop: if t.dark { faded(Color32::BLACK, 0.5) } else { ink(0.35) },
    }
}

/// From 860 points the tabs stand in a column down the left (bluearchive.css min-width 860px).
pub const WIDE: f32 = 860.0;
/// Wider than 980 the panel shows (styles.css hides it at max-width 980px).
pub const PANEL_FROM: f32 = 980.0;
/// The grid's rows and columns (styles.css .app; bluearchive.css 168px … 320px).
pub const TOP: f32 = 56.0;
pub const PLAYER: f32 = 80.0;
pub const COLUMN: f32 = 168.0;
pub const PANEL: f32 = 320.0;

/// Where the lobby's parts go in the window `area`: the header, the tabs' column (from 860), the
/// library pane, the panel pane (above 980) and the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lobby {
    pub top: Rect,
    pub column: Option<Rect>,
    pub library: Rect,
    pub panel: Option<Rect>,
    pub player: Rect,
}

pub fn lobby(area: Rect) -> Lobby {
    let w = area.width();
    let top = Rect::from_min_size(area.min, vec2(w, TOP));
    let player = Rect::from_min_max(pos2(area.left(), area.bottom() - PLAYER), area.max);
    let rows = egui::Rangef::new(top.bottom(), player.top());
    let column = (w >= WIDE).then(|| Rect::from_x_y_ranges(egui::Rangef::new(area.left(), area.left() + COLUMN), rows));
    let panel = (w > PANEL_FROM).then(|| egui::Rangef::new(area.right() - PANEL, area.right()));
    // .library: margin 4 0 10 12, its left margin 0 beside the column; .panel: margin 4 12 10 10.
    let left = column.map_or(area.left() + 12.0, |c| c.right());
    let right = panel.map_or(area.right(), |p| p.min);
    let library = Rect::from_min_max(pos2(left, rows.min + 4.0), pos2(right, rows.max - 10.0));
    let panel = panel.map(|p| Rect::from_min_max(pos2(p.min + 10.0, rows.min + 4.0), pos2(p.max - 12.0, rows.max - 10.0)));
    Lobby { top, column, library, panel, player }
}

/// The tabs in the column (bluearchive.css .tabs, wide: fixed 64 from the top, 12 from the left,
/// 144 wide, each 44 tall, 10 apart).
pub fn column_tabs(area: Rect, count: usize) -> Vec<Rect> {
    (0..count).map(|i| Rect::from_min_size(area.min + vec2(12.0, 64.0 + 54.0 * i as f32), vec2(144.0, 44.0))).collect()
}

/// `rect` slanted (clip-path: polygon(a 0, 100% 0, calc(100% - b) 100%, 0 100%)): its top edge
/// starts `a` in, its bottom edge ends `b` short. Clockwise from the top left.
pub fn slant(rect: Rect, a: f32, b: f32) -> [Pos2; 4] {
    [pos2(rect.left() + a, rect.top()), rect.right_top(), pos2(rect.right() - b, rect.bottom()), rect.left_bottom()]
}

/// Whether `p` is inside [`slant`]`(rect, a, b)` (what a click on a slanted thing answers to).
pub fn inside_slant(rect: Rect, a: f32, b: f32, p: Pos2) -> bool {
    if !rect.contains(p) {
        return false;
    }
    let down = (p.y - rect.top()) / rect.height().max(1e-3);
    p.x >= rect.left() + a * (1.0 - down) && p.x <= rect.right() - b * down
}

/// `p` skewed as CSS `skewX(degrees)` skews `rect` (about its middle).
pub fn skew(rect: Rect, degrees: f32, p: Pos2) -> Pos2 {
    pos2(p.x + degrees.to_radians().tan() * (p.y - rect.center().y), p.y)
}

/// `rect` with corners `radius` round, skewed `degrees` (the tabs' layer, -14°).
pub fn skewed(rect: Rect, radius: f32, degrees: f32) -> Vec<Pos2> {
    crate::looks::neon::contour(rect, radius, 4).into_iter().map(|p| skew(rect, degrees, p)).collect()
}

/// Whether `p` is inside [`skewed`]`(rect, radius, degrees)`.
pub fn inside_skewed(rect: Rect, radius: f32, degrees: f32, p: Pos2) -> bool {
    crate::looks::neon::inside_rounded(rect, radius, skew(rect, -degrees, p))
}

/// The halo under the chosen tab (.tabs [role=tab][aria-selected]::after): the middle 40 % of the
/// tab's width, 7 tall under it, a 2-point border on its sides and bottom with the bottom corners
/// half its width and half its height round. The border's middle line, left top to right top.
pub fn halo_arc(tab: Rect) -> Vec<Pos2> {
    let (left, right) = (tab.left() + 0.3 * tab.width(), tab.right() - 0.3 * tab.width());
    let (top, bottom) = (tab.bottom(), tab.bottom() + 7.0);
    // The middle of a 2-point border: 1 in from the box; the corners' radii 1 less.
    let center = pos2((left + right) / 2.0, bottom - 3.5);
    let (rx, ry) = ((right - left) / 2.0 - 1.0, 3.5 - 1.0);
    let mut points = vec![pos2(left + 1.0, top)];
    points.extend((0..=16).map(|i| {
        let angle = std::f32::consts::PI * (1.0 - i as f32 / 16.0);
        pos2(center.x + rx * angle.cos(), center.y + ry * angle.sin())
    }));
    points.push(pos2(right - 1.0, top));
    points
}

/// The clouds on the sky (body's background: x %, y %, width; the SVG 200 × 80).
pub const CLOUDS: [(f32, f32, f32); 5] = [(0.06, 0.09, 240.0), (0.58, 0.04, 180.0), (0.88, 0.22, 300.0), (0.30, 0.70, 260.0), (0.96, 0.88, 200.0)];
/// A cloud's three puffs in its 200 × 80 viewBox: centre and radii.
pub const PUFFS: [(f32, f32, f32, f32); 3] = [(60.0, 52.0, 50.0, 22.0), (105.0, 38.0, 42.0, 30.0), (150.0, 54.0, 40.0, 20.0)];

/// Where the clouds stand in `area` (CSS background-position: x % of the room left over).
pub fn clouds(area: Rect) -> [Rect; 5] {
    CLOUDS.map(|(x, y, width)| {
        let size = vec2(width, width * 0.4);
        Rect::from_min_size(area.min + vec2((area.width() - size.x) * x, (area.height() - size.y) * y), size)
    })
}

/// How opaque a cloud is at (`x`, `y`) of its viewBox: each puff covering it adds `opacity` over
/// the others (`fill-opacity` per ellipse).
pub fn cloud_alpha(x: f32, y: f32, opacity: f32) -> f32 {
    let over = PUFFS.iter().filter(|&&(cx, cy, rx, ry)| ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) <= 1.0).count();
    1.0 - (1.0 - opacity).powi(over as i32)
}

/// A cloud's alpha, `width` × `width` × 0.4 pixels, each averaged over 4 × 4 samples.
pub fn cloud_pixels(width: usize, opacity: f32) -> Vec<f32> {
    let height = width * 2 / 5;
    let unit = 200.0 / width as f32;
    (0..width * height)
        .map(|i| {
            let (px, py) = ((i % width) as f32, (i / width) as f32);
            let mut sum = 0.0;
            for sy in 0..4 {
                for sx in 0..4 {
                    sum += cloud_alpha((px + (sx as f32 + 0.5) / 4.0) * unit, (py + (sy as f32 + 0.5) / 4.0) * unit, opacity);
                }
            }
            sum / 16.0
        })
        .collect()
}

/// The header's stripes (.topbar::before: repeating-linear-gradient(-55deg, stripe 0 10px,
/// transparent 10px 26px)): each stripe across `bar` from its top edge to its bottom edge,
/// clockwise from the top left (cut by the bar's sides when drawn).
pub fn stripe_bands(bar: Rect) -> Vec<[Pos2; 4]> {
    let angle = (-55f32).to_radians();
    // The gradient line runs this way (CSS angles: 0deg up, clockwise), through the middle.
    let dir = vec2(angle.sin(), -angle.cos());
    let length = (bar.width() * angle.sin()).abs() + (bar.height() * angle.cos()).abs();
    let start = bar.center() - dir * length / 2.0;
    // Where the line `s` along the gradient crosses the height `y`.
    let x_at = |s: f32, y: f32| start.x + (s - (y - start.y) * dir.y) / dir.x;
    let (top, bottom) = (bar.top(), bar.bottom());
    let mut bands = Vec::new();
    let mut s = 0.0;
    while s < length {
        let end = s + 10.0;
        // Further along the gradient is further left: the stripe's end is its left edge.
        bands.push([pos2(x_at(end, top), top), pos2(x_at(s, top), top), pos2(x_at(s, bottom), bottom), pos2(x_at(end, bottom), bottom)]);
        s += 26.0;
    }
    // Left to right.
    bands.reverse();
    bands
}

/// How much of a stripe shows at `x` (mask-image: linear-gradient(90deg, transparent 30%, #000)).
pub fn stripe_mask(bar: Rect, x: f32) -> f32 {
    (((x - bar.left()) / bar.width().max(1.0) - 0.3) / 0.7).clamp(0.0, 1.0)
}

/// A song row: 72 points, the card 64 tall with 8 under it (bluearchive.css .row).
pub const ROW: f32 = 72.0;
pub const CARD: f32 = 64.0;
/// The two lines' heights: the title (14 points) and the artist and album (12.5), at 1.45.
pub const LINES: [f32; 2] = [14.0 * 1.45, 12.5 * 1.45];
/// The genre chip's height (11.5 points at 1.45, padded 2).
pub const CHIP: f32 = 11.5 * 1.45 + 4.0;

/// A task card's parts (.row: padded 0 12 0 6, columns 28 | words | genre | 40 | 48 | 44, 12
/// apart; the two lines of words in the middle, 2 apart).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub card: Rect,
    pub mark: Rect,
    /// Where the words go across, and each line's height range.
    pub text: egui::Rangef,
    pub lines: [egui::Rangef; 2],
    pub genre: Option<Rect>,
    pub cover: Rect,
    pub time: egui::Rangef,
    pub go: Rect,
}

/// The card in a row `row` (72 tall) whose genre chip is `genre` wide (0: no genre).
pub fn card(row: Rect, genre: f32) -> Card {
    let card = Rect::from_min_size(row.min, vec2(row.width(), CARD));
    let (left, right, middle) = (card.left() + 6.0, card.right() - 12.0, card.center().y);
    let go = Rect::from_min_max(pos2(right - 44.0, middle - 16.0), pos2(right, middle + 16.0));
    let time = egui::Rangef::new(go.left() - 12.0 - 48.0, go.left() - 12.0);
    let cover = Rect::from_min_max(pos2(time.min - 12.0 - 40.0, middle - 20.0), pos2(time.min - 12.0, middle + 20.0));
    let genre_right = cover.left() - 12.0;
    let chip = (genre > 0.0).then(|| Rect::from_min_max(pos2(genre_right - genre, middle - CHIP / 2.0), pos2(genre_right, middle + CHIP / 2.0)));
    let mark = Rect::from_x_y_ranges(egui::Rangef::new(left, left + 28.0), card.y_range());
    let start = mark.right() + 12.0;
    let text = egui::Rangef::new(start, (genre_right - genre - 12.0).max(start));
    let top = middle - (LINES[0] + 2.0 + LINES[1]) / 2.0;
    let lines = [egui::Rangef::new(top, top + LINES[0]), egui::Rangef::new(top + LINES[0] + 2.0, top + LINES[0] + 2.0 + LINES[1])];
    Card { card, mark, text, lines, genre: chip, cover, time, go }
}

/// The genre chip's width round words `text` wide (padded 10 a side, at most 140).
pub fn chip_width(text: f32) -> f32 {
    (text + 20.0).min(140.0)
}

/// The second line: the artist as wide as it needs (`artist`, minmax(0, max-content)), then the
/// album 4 after it (its "· " included); with no artist the album starts where it would have.
pub fn second_line(text: egui::Rangef, artist: f32, has_artist: bool) -> (egui::Rangef, egui::Rangef) {
    if !has_artist {
        return (egui::Rangef::new(text.min, text.min), text);
    }
    // The artist's column, then the 12-point gap; the album pulled 8 back into it.
    let width = artist.min((text.span() - 12.0).max(0.0));
    let album = (text.min + width + 4.0).min(text.max);
    (egui::Rangef::new(text.min, text.min + width), egui::Rangef::new(album, text.max))
}

/// A card's fill: raised when its song wasn't found, else the surface with the accent mixed in
/// (14 % selected, 6 % hovered).
pub fn card_fill(t: &Tokens, selected: bool, hovered: bool, missing: bool) -> Color32 {
    if missing {
        t.raised
    } else if selected {
        crate::theme::mix(t.accent, 0.14, t.surface)
    } else if hovered {
        crate::theme::mix(t.accent, 0.06, t.surface)
    } else {
        t.surface
    }
}

/// The player's segments (.player-controls: padded 3 30 round the transport and the times; the
/// volume padded 10 26 round Mute and the slider).
pub const CONTROLS: egui::Vec2 = vec2(30.0 + 4.0 * 36.0 + 42.0 + 12.0 + 4.0 * 6.0 + 30.0, 3.0 + 42.0 + 2.0 + 12.0 * 1.45 + 3.0);
pub const VOLUME: egui::Vec2 = vec2(26.0 + 36.0 + 4.0 + 112.0 + 26.0, 56.0);
/// The song's segment's height (padded 5 round the 48-point cover).
pub const TRACK_HEIGHT: f32 = 58.0;

/// The bottom menu in `player` (.player: padded 6 20 4 12, three columns 16 apart, the middle
/// one as wide as the controls): the horizon across the top edge (14 tall), the song's segment
/// `track` wide at the left, the controls in the middle, the volume at the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Menu {
    pub horizon: Rect,
    pub track: Rect,
    pub controls: Rect,
    pub volume: Rect,
}

pub fn bottom_menu(player: Rect, track: f32) -> Menu {
    let content = Rect::from_min_max(player.min + vec2(12.0, 6.0), player.max - vec2(20.0, 4.0));
    let side = ((content.width() - CONTROLS.x - 32.0) / 2.0).max(0.0);
    let middle = content.center().y;
    let controls = Rect::from_min_size(pos2(content.left() + side + 16.0, middle - CONTROLS.y / 2.0), CONTROLS);
    let track = Rect::from_min_size(pos2(content.left(), middle - TRACK_HEIGHT / 2.0), vec2(track.min(side), TRACK_HEIGHT));
    let width = VOLUME.x.min(side);
    let volume = Rect::from_min_size(pos2(content.right() - width, middle - VOLUME.y / 2.0), vec2(width, VOLUME.y));
    let horizon = Rect::from_min_size(pos2(player.left(), player.top() - 7.0), vec2(player.width(), 14.0));
    Menu { horizon, track, controls, volume }
}

/// A lyric as a MomoTalk bubble (.lyrics-lines.synced .lyric): its box, its tail and its corners
/// (top left, top right, bottom right, bottom left).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bubble {
    pub rect: Rect,
    pub tail: [Pos2; 3],
    pub radii: [f32; 4],
}

/// The bubble round words `size` big, padded `padding`, on its line from `top` in `lane`: on the
/// left 8 in (the tail at its bottom left), or for the line being sung on the right 8 in (the
/// tail at its bottom right).
pub fn bubble(lane: egui::Rangef, top: f32, size: egui::Vec2, padding: egui::Vec2, sung: bool) -> Bubble {
    let whole = size + 2.0 * padding;
    if sung {
        let rect = Rect::from_min_size(pos2(lane.max - 8.0 - whole.x, top), whole);
        let tail = [pos2(rect.right() + 7.0, rect.bottom()), pos2(rect.right() - 1.0, rect.bottom()), pos2(rect.right() - 1.0, rect.bottom() - 8.0)];
        Bubble { rect, tail, radii: [14.0, 14.0, 4.0, 14.0] }
    } else {
        let rect = Rect::from_min_size(pos2(lane.min + 8.0, top), whole);
        let tail = [pos2(rect.left() - 7.0, rect.bottom()), pos2(rect.left() + 1.0, rect.bottom()), pos2(rect.left() + 1.0, rect.bottom() - 8.0)];
        Bubble { rect, tail, radii: [14.0, 14.0, 14.0, 4.0] }
    }
}

/// Whether `p` is on the bubble (inside its rounded box or its tail).
pub fn inside_bubble(b: &Bubble, p: Pos2) -> bool {
    let r = b.rect;
    if r.contains(p) {
        // Each corner's circle: outside it, in the corner's square, is off the bubble.
        let [tl, tr, br, bl] = b.radii;
        let corners = [(pos2(r.left() + tl, r.top() + tl), tl), (pos2(r.right() - tr, r.top() + tr), tr), (pos2(r.right() - br, r.bottom() - br), br), (pos2(r.left() + bl, r.bottom() - bl), bl)];
        return corners.iter().all(|&(c, radius)| {
            let in_square = (p.x - c.x).abs() <= radius && (p.y - c.y).abs() <= radius && (p.x - c.x).signum() == (p.x - r.center().x).signum() && (p.y - c.y).signum() == (p.y - r.center().y).signum();
            let beyond = (p.x < c.x) == (c.x < r.center().x) && (p.y < c.y) == (c.y < r.center().y);
            !(in_square && beyond) || p.distance(c) <= radius
        });
    }
    // The tail: a right triangle.
    let [a, b2, c] = b.tail;
    let side = |p1: Pos2, p2: Pos2| (p2.x - p1.x) * (p.y - p1.y) - (p2.y - p1.y) * (p.x - p1.x);
    let (d1, d2, d3) = (side(a, b2), side(b2, c), side(c, a));
    !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
}

// ---- Painting ----

pub fn is_bluearchive(t: &Tokens) -> bool {
    t.look == music_backend::settings::Look::Bluearchive
}

/// `color` at `alpha` (CSS `color-mix(in srgb, color a%, transparent)`).
fn faded(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (alpha * 255.0).round() as u8)
}

/// A box shadow under `rect` with corners `radius` round.
pub fn paint_shade(painter: &egui::Painter, rect: Rect, radius: f32, s: Shade) {
    let shadow = egui::epaint::Shadow { offset: [0, s.y.round() as i8], blur: s.blur.round() as u8, spread: 0, color: s.color };
    painter.add(shadow.as_shape(rect, radius));
}

/// A picture's shadow in Blue Archive (.card-picture, .np-cover, .page-cover); nothing elsewhere.
pub fn picture_shade(painter: &egui::Painter, t: &Tokens, rect: Rect, radius: f32) {
    if is_bluearchive(t) {
        paint_shade(painter, rect, radius, colors(t).picture_shade);
    }
}

/// A convex outline filled.
fn fill(painter: &egui::Painter, points: impl Into<Vec<Pos2>>, color: Color32) {
    painter.add(egui::Shape::convex_polygon(points.into(), color, egui::Stroke::NONE));
}

/// The cloud's picture, made once for day or night and kept (400 pixels across: the biggest
/// cloud, 300 points, at 1.33).
fn cloud_texture(ctx: &egui::Context, c: &Colors) -> egui::TextureHandle {
    let id = egui::Id::unique(("bluearchive-cloud", c.cloud_opacity.to_bits()));
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    const WIDTH: usize = 400;
    let pixels = cloud_pixels(WIDTH, c.cloud_opacity).into_iter().map(|a| Color32::from_white_alpha((a * 255.0).round() as u8)).collect();
    let image = egui::ColorImage::new([WIDTH, WIDTH * 2 / 5], pixels);
    let texture = ctx.load_texture("bluearchive-cloud", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

/// The sky over `area` (body: --sky, top to bottom) and the five clouds where the CSS puts them.
pub fn paint_sky(ui: &egui::Ui, area: Rect, c: &Colors) {
    crate::looks::studio::gradient(ui.painter(), area, &c.sky, true);
    let texture = cloud_texture(ui.ctx(), c);
    let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    for cloud in clouds(area) {
        ui.painter().image(texture.id(), cloud, uv, c.cloud);
    }
}

/// The header's diagonal stripes, fading in from 30 % of its width, as one mesh.
pub fn paint_stripes(painter: &egui::Painter, bar: Rect, c: &Colors) {
    let painter = painter.with_clip_rect(bar.intersect(painter.clip_rect()));
    let mut mesh = egui::Mesh::default();
    let at = |p: Pos2| faded(c.stripe, c.stripe.a() as f32 / 255.0 * stripe_mask(bar, p.x));
    for band in stripe_bands(bar) {
        if band.iter().all(|p| p.x <= bar.left() + 0.3 * bar.width()) {
            continue;
        }
        let i = mesh.vertices.len() as u32;
        for p in band {
            mesh.colored_vertex(p, Color32::from_rgba_unmultiplied(c.stripe.r(), c.stripe.g(), c.stripe.b(), at(p).a()));
        }
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i, i + 2, i + 3);
    }
    painter.add(mesh);
}

/// The blue triangle in a panel's top left corner (::after: 14 points of the accent, its corner
/// as round as the panel's).
pub fn paint_corner(painter: &egui::Painter, rect: Rect, radius: f32, accent: Color32) {
    let r = radius.min(14.0);
    let mut points = vec![pos2(rect.left(), rect.top() + 14.0)];
    points.extend((0..=6).map(|i| {
        let angle = std::f32::consts::PI * (1.0 + 0.5 * i as f32 / 6.0);
        pos2(rect.left() + r + r * angle.cos(), rect.top() + r + r * angle.sin())
    }));
    points.push(pos2(rect.left() + 14.0, rect.top()));
    fill(painter, points, accent);
}

/// A see-through white panel (.library, .panel): its shadow, the pane, 8 round (its corner is
/// drawn over what's in it, with [`paint_corner`]).
pub fn paint_pane(painter: &egui::Painter, rect: Rect, t: &Tokens, c: &Colors) {
    paint_shade(painter, rect, t.radius_dialog, c.panel_shade);
    painter.rect_filled(rect, t.radius_dialog, c.pane);
}

/// The halo under the chosen tab: its yellow border.
pub fn paint_halo(painter: &egui::Painter, tab: Rect) {
    painter.add(egui::Shape::line(halo_arc(tab), egui::Stroke::new(2.0, HALO)));
}

/// The tabs' leaning layer (-14°, 4 round) in `fill` with `shade` under it.
fn paint_layer(painter: &egui::Painter, rect: Rect, fill_color: Color32, shade: Option<Shade>) {
    if let Some(s) = shade {
        let mut mesh = crate::looks::neon::glow_mesh(rect.translate(vec2(0.0, s.y)), 4.0, crate::looks::neon::Glow { blur: s.blur, color: s.color }, true);
        for v in &mut mesh.vertices {
            v.pos = skew(rect, -14.0, v.pos);
        }
        painter.add(mesh);
    }
    fill(painter, skewed(rect, 4.0, -14.0), fill_color);
}

/// A tab in the column (.tabs [role=tab], wide): 44 tall, its name 22 in at 600 on the leaning
/// layer (the pane, the surface hovered, the accent chosen, in the on-accent colour), the halo
/// under the chosen one. Only the layer answers.
pub fn column_tab(ui: &mut egui::Ui, t: &Tokens, c: &Colors, rect: Rect, label: &str, selected: bool, index: usize) -> egui::Response {
    let mut response = ui.interact(rect.expand2(vec2(6.0, 0.0)), ui.scope_id().with(("ba-column-tab", index)), egui::Sense::click());
    crate::looks::future::trim(&mut response, |p| inside_skewed(rect, 4.0, -14.0, p));
    let hovered = response.hovered();
    let layer = if selected {
        t.accent
    } else if hovered {
        t.surface
    } else {
        c.pane
    };
    paint_layer(ui.painter(), rect, layer, Some(c.card_shade));
    let ink = if selected { t.on_accent } else if hovered { t.text } else { t.muted };
    let galley = crate::looks::neon::line(ui.painter(), label, egui::FontId::new(14.0, crate::fonts::bold()), 0.0, false, rect.width() - 38.0);
    ui.painter().galley_with_override_text_color(pos2(rect.left() + 22.0, rect.center().y - galley.size().y / 2.0), galley, ink);
    if selected {
        paint_halo(ui.painter(), rect);
    }
    response
}

/// The words of a tab in the header and its width (.tabs [role=tab]: padded 0 12; the chosen
/// one at 600).
pub fn header_tab_galley(painter: &egui::Painter, label: &str, selected: bool) -> std::sync::Arc<egui::Galley> {
    let family = if selected { crate::fonts::bold() } else { egui::FontFamily::Proportional };
    painter.layout_no_wrap(label.to_string(), egui::FontId::new(14.0, family), Color32::PLACEHOLDER)
}

/// A tab in the header (narrow): 32 tall, the chosen one on the surface's leaning layer with
/// its shadow and the halo under it, in the text colour; the others muted (the text colour
/// hovered). Only the layer answers.
pub fn header_tab(ui: &mut egui::Ui, t: &Tokens, c: &Colors, label: &str, selected: bool) -> egui::Response {
    let galley = header_tab_galley(ui.painter(), label, selected);
    let (rect, mut response) = ui.allocate_exact_size(vec2(galley.size().x + 24.0, 32.0), egui::Sense::click());
    crate::looks::future::trim(&mut response, |p| inside_skewed(rect, 4.0, -14.0, p));
    if selected {
        paint_layer(ui.painter(), rect, t.surface, Some(c.tab_shade));
        paint_halo(ui.painter(), rect);
    }
    let ink = if selected || response.hovered() { t.text } else { t.muted };
    ui.painter().galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, ink);
    response
}

/// A slanted button (.button-primary, .button-secondary: the parallelogram 8 in, padded 18
/// across) filled with `fill` (brighter hovered: 1.06 the accent, 1.08 the raised). Only the
/// slant answers.
pub fn slant_button(ui: &mut egui::Ui, t: &Tokens, button: egui::Button, fill_color: Color32, enabled: bool) -> egui::Response {
    let slot = ui.painter().add(egui::Shape::Noop);
    let mut response = ui.scope(|ui| {
        ui.spacing_mut().button_padding.x = 18.0;
        ui.add_enabled(enabled, button.fill(Color32::TRANSPARENT).corner_radius(0.0))
    }).inner;
    let rect = response.rect;
    crate::looks::future::trim(&mut response, |p| inside_slant(rect, 8.0, 8.0, p));
    let color = if !enabled {
        fill_color.gamma_multiply(ui.visuals().disabled_alpha())
    } else if response.hovered() {
        let k = if fill_color == t.accent { 1.06 } else { 1.08 };
        let up = |c: u8| (c as f32 * k).round().min(255.0) as u8;
        Color32::from_rgba_premultiplied(up(fill_color.r()), up(fill_color.g()), up(fill_color.b()), fill_color.a())
    } else {
        fill_color
    };
    ui.painter().set(slot, egui::Shape::convex_polygon(slant(rect, 8.0, 8.0).to_vec(), color, egui::Stroke::NONE));
    response
}

/// --note: a beamed pair of notes in `color` filling `rect` (its 12 × 12 viewBox).
pub fn paint_note(painter: &egui::Painter, rect: Rect, color: Color32) {
    let k = rect.width() / 12.0;
    let at = |x: f32, y: f32| rect.min + vec2(x * k, y * k);
    fill(painter, vec![at(4.0, 1.5), at(11.0, 0.0), at(11.0, 2.17), at(4.0, 3.33)], color);
    painter.rect_filled(Rect::from_min_max(at(4.0, 1.5), at(5.4, 9.2)), 0.0, color);
    painter.rect_filled(Rect::from_min_max(at(9.6, 0.3), at(11.0, 8.2)), 0.0, color);
    painter.circle_filled(at(9.0, 8.21), 2.0 * k, color);
    painter.circle_filled(at(3.4, 9.21), 2.0 * k, color);
}

/// The status as a stat chip (.library-status: the note 13 in, the words 30 in at 600 in the
/// text colour, padded 5 16, on the pane, slanted 8). Its size round `galley`.
pub fn chip_size(galley: &egui::Galley) -> egui::Vec2 {
    vec2(30.0 + galley.size().x + 16.0, 5.0 + 12.5 * 1.45 + 5.0)
}

pub fn paint_chip(painter: &egui::Painter, rect: Rect, t: &Tokens, c: &Colors, galley: std::sync::Arc<egui::Galley>) {
    fill(painter, slant(rect, 8.0, 8.0).to_vec(), c.pane);
    paint_note(painter, Rect::from_min_size(pos2(rect.left() + 13.0, rect.center().y - 6.0), vec2(12.0, 12.0)), c.note);
    painter.galley_with_override_text_color(pos2(rect.left() + 30.0, rect.center().y - galley.size().y / 2.0), galley, t.text);
}

/// Play (.play-button: round, 42 across, the text colour, the surface's mark) with its halo: a
/// 3-point ring of the yellow and a soft glow of it at 55 %; 4 % bigger hovered. The button and
/// its ring answer.
pub fn play_button(ui: &mut egui::Ui, t: &Tokens, playing: bool) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(42.0, 42.0), egui::Sense::hover());
    let center = rect.center();
    // The ring reaches 3 beyond the button's square: it answers too.
    let mut response = ui.interact(rect.expand(3.0), ui.scope_id().with("ba-play"), egui::Sense::click());
    crate::looks::future::trim(&mut response, |p| p.distance(center) <= 24.0);
    let scale = if response.hovered() { 1.04 } else { 1.0 };
    let radius = 21.0 * scale;
    let painter = ui.painter();
    let disc = Rect::from_center_size(center, vec2(2.0 * radius, 2.0 * radius));
    crate::looks::neon::paint_glow(painter, disc, radius, crate::looks::neon::Glow { blur: 12.0 * scale, color: faded(HALO, 0.55) }, true);
    painter.circle_filled(center, radius + 3.0 * scale, HALO);
    painter.circle_filled(center, radius, t.text);
    let icon = if playing { crate::ui::icons::Icon::Pause } else { crate::ui::icons::Icon::Play };
    crate::ui::icons::paint(painter, icon, Rect::from_center_size(center, vec2(22.0, 22.0)), t.surface);
    let clicked = response.clicked();
    if response.hovered() {
        response.on_hover_text(if playing { "Pause" } else { "Play" });
    }
    clicked
}

/// The horizon across the top of the bottom menu (.horizon): a 3-point line (5 hovered), the
/// played part showing --horizon (light blue to the accent across the whole line), the rest the
/// line colour; the white thumb with its ring of the accent on hover. `share`: how far (`None`:
/// nothing to play, a plain line).
pub fn paint_horizon(ui: &egui::Ui, response: &egui::Response, t: &Tokens, c: &Colors, share: Option<f32>) {
    let rect = response.rect;
    let painter = ui.painter();
    let Some(share) = share else {
        painter.rect_filled(Rect::from_center_size(rect.center(), vec2(rect.width(), 3.0)), 0.0, t.line);
        return;
    };
    let hot = response.hovered() || response.dragged();
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), if hot { 5.0 } else { 3.0 }));
    let x = crate::looks::neon::thumb_x(rect, 6.5, share);
    let along = |x: f32| crate::theme::mix(t.accent, ((x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0), c.horizon_from);
    let mut mesh = egui::Mesh::default();
    for (p, color) in [(track.left_top(), along(track.left())), (pos2(x, track.top()), along(x)), (pos2(x, track.bottom()), along(x)), (track.left_bottom(), along(track.left()))] {
        mesh.colored_vertex(p, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(mesh);
    painter.rect_filled(track.with_min_x(x), 0.0, t.line);
    if hot {
        let at = pos2(x, track.center().y);
        painter.circle_filled(at, 6.5 + 3.0, c.thumb_ring);
        painter.circle_filled(at, 6.5, c.thumb);
    }
}

/// A slanted segment of the bottom menu (.player-track, .player-controls, .player-volume: the
/// pane, slanted 14).
pub fn paint_segment(painter: &egui::Painter, rect: Rect, color: Color32) {
    fill(painter, slant(rect, 14.0, 14.0).to_vec(), color);
}

/// What a task card shows.
pub struct Task<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub genre: &'a str,
    pub time: &'a str,
    pub cover: Option<&'a egui::TextureHandle>,
    pub playing: bool,
    pub selected: bool,
    pub hovered: bool,
    pub found: bool,
    /// How far the playing song is (0–1).
    pub progress: f32,
    /// ▶ is hovered.
    pub go_hovered: bool,
}

/// The genre chip's words (11.5 points at 600), cut at the chip's widest.
pub fn genre_galley(painter: &egui::Painter, genre: &str) -> Option<std::sync::Arc<egui::Galley>> {
    (!genre.is_empty()).then(|| crate::looks::neon::line(painter, genre, egui::FontId::new(11.5, crate::fonts::bold()), 0.0, false, 120.0))
}

/// A song as a task card (bluearchive.css .row) in its row `row`: the card with its shadow, the
/// playing one's still bars, its title bold (the accent while playing), the artist · album
/// under it, the genre chip, the cover (else the note on a tile), the length and the yellow ▶;
/// the playing card with a blue edge at its left and a gauge along its bottom. A song not found
/// is raised, muted, its title in italics, without ▶. Gives where each name cut short with … is
/// and its whole words (shown on hover).
pub fn paint_card(painter: &egui::Painter, row: Rect, t: &Tokens, c: &Colors, task: &Task) -> Vec<(Rect, String)> {
    let mut cut = Vec::new();
    let mut note_cut = |at: Pos2, galley: &egui::Galley, text: &str| {
        if galley.elided {
            cut.push((Rect::from_min_size(at, galley.size()), text.to_string()));
        }
    };
    let genre = genre_galley(painter, if task.found { task.genre } else { "" });
    let k = card(row, genre.as_ref().map_or(0.0, |g| chip_width(g.size().x)));
    let rect = k.card;
    if task.found {
        paint_shade(painter, rect, t.radius, c.card_shade);
    }
    painter.rect_filled(rect, t.radius, card_fill(t, task.selected, task.hovered, !task.found));
    if task.playing {
        // The inset 4-point edge and the gauge, inside the card's rounded corners.
        painter.with_clip_rect(rect.with_max_x(rect.left() + 4.0).intersect(painter.clip_rect())).rect_filled(rect, t.radius, t.accent);
        let gauge = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 3.0), pos2(rect.left() + rect.width() * task.progress.clamp(0.0, 1.0), rect.bottom()));
        painter.with_clip_rect(gauge.intersect(painter.clip_rect())).rect_filled(rect, t.radius, t.accent);
        crate::looks::studio::paint_bars(painter, k.mark.center(), t.accent);
    }
    let words = painter.with_clip_rect(Rect::from_x_y_ranges(k.text, rect.y_range()).intersect(painter.clip_rect()));
    let (title_family, title_color) = match (task.found, task.playing) {
        (false, _) => (crate::fonts::record(), t.muted),
        (true, true) => (crate::fonts::bold(), t.accent),
        (true, false) => (crate::fonts::record(), t.text),
    };
    let title = crate::looks::neon::line(painter, task.title, egui::FontId::new(14.0, title_family), 0.0, !task.found, k.text.span());
    let at = pos2(k.text.min, k.lines[0].center() - title.size().y / 2.0);
    note_cut(at, &title, task.title);
    words.galley_with_override_text_color(at, title, title_color);
    let font = egui::FontId::new(12.5, egui::FontFamily::Proportional);
    let artist_width = if task.artist.is_empty() { 0.0 } else { painter.layout_no_wrap(task.artist.to_string(), font.clone(), Color32::PLACEHOLDER).size().x };
    let (artist, album) = second_line(k.text, artist_width, !task.artist.is_empty());
    let middle = k.lines[1].center();
    if !task.artist.is_empty() {
        let galley = crate::looks::neon::line(painter, task.artist, font.clone(), 0.0, false, artist.span());
        let at = pos2(artist.min, middle - galley.size().y / 2.0);
        note_cut(at, &galley, task.artist);
        words.galley_with_override_text_color(at, galley, t.muted);
    }
    let album_text = if !task.found { "Not found" } else { task.album };
    if !album_text.is_empty() && album.span() > 0.0 {
        let text = if task.artist.is_empty() { album_text.to_string() } else { format!("· {album_text}") };
        let galley = crate::looks::neon::line(painter, &text, font, 0.0, false, album.span());
        let at = pos2(album.min, middle - galley.size().y / 2.0);
        note_cut(at, &galley, album_text);
        words.galley_with_override_text_color(at, galley, t.muted);
    }
    if let (Some(chip), Some(galley)) = (k.genre, genre) {
        fill(painter, slant(chip, 5.0, 5.0).to_vec(), t.raised);
        if galley.elided {
            cut.push((chip, task.genre.to_string()));
        }
        painter.galley_with_override_text_color(chip.center() - galley.size() / 2.0, galley, t.text);
    }
    match task.cover {
        Some(texture) => {
            let uv = crate::app::cover_uv(texture.size_vec2(), k.cover.size());
            painter.add(egui::epaint::RectShape::filled(k.cover, t.radius_small, Color32::WHITE).with_texture(texture.id(), uv));
        }
        None => {
            painter.rect_filled(k.cover, t.radius_small, t.raised);
            paint_note(painter, Rect::from_center_size(k.cover.center(), vec2(14.0, 14.0)), c.note);
        }
    }
    let time = crate::looks::neon::line(painter, task.time, egui::FontId::new(14.0, egui::FontFamily::Proportional), 0.0, false, k.time.span());
    painter.galley_with_override_text_color(pos2(k.time.max - time.size().x, rect.center().y - time.size().y / 2.0), time, t.muted);
    if task.found {
        let yellow = if task.go_hovered { Color32::from_rgb(255, 225, 63) } else { HALO };
        fill(painter, slant(k.go, 7.0, 7.0).to_vec(), yellow);
        painter.text(k.go.center(), egui::Align2::CENTER_CENTER, "▶", egui::FontId::new(12.0, egui::FontFamily::Proportional), ON_HALO);
    }
    cut
}

/// The column heads as slanted chips (.tl-head .sort: 24 tall, padded 0 12, 6 apart, 20 in; the
/// raised colour, the accent sorted with the on-accent colour; the words muted, the text colour
/// hovered). Each chip and its place across.
pub fn head_chip(ui: &mut egui::Ui, t: &Tokens, at: Pos2, label: &str, arrow: &str, index: usize) -> (egui::Response, f32) {
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(label.to_string(), egui::FontId::new(12.5, egui::FontFamily::Proportional), Color32::PLACEHOLDER);
    let marker = (!arrow.is_empty()).then(|| painter.layout_no_wrap(arrow.to_string(), egui::FontId::new(8.0, egui::FontFamily::Proportional), Color32::PLACEHOLDER));
    let width = 12.0 + galley.size().x + marker.as_ref().map_or(0.0, |m| 4.0 + m.size().x) + 12.0;
    let rect = Rect::from_min_size(at, vec2(width, 24.0));
    let mut response = ui.interact(rect, ui.scope_id().with(("ba-head", index)), egui::Sense::click());
    crate::looks::future::trim(&mut response, |p| inside_slant(rect, 6.0, 6.0, p));
    let sorted = marker.is_some();
    fill(ui.painter(), slant(rect, 6.0, 6.0).to_vec(), if sorted { t.accent } else { t.raised });
    let ink = if sorted { t.on_accent } else if response.hovered() { t.text } else { t.muted };
    let y = rect.center().y;
    let x = rect.left() + 12.0;
    let after = x + galley.size().x + 4.0;
    ui.painter().galley_with_override_text_color(pos2(x, y - galley.size().y / 2.0), galley, ink);
    if let Some(m) = marker {
        ui.painter().galley_with_override_text_color(pos2(after, y - m.size().y / 2.0), m, ink);
    }
    (response, width)
}

/// A dialog's title as a blue strip (.dialog-title: across the dialog's top, padded 13 24 13 40,
/// the accent with the on-accent colour, a yellow slash 20 in) in place of its plain title;
/// `margin`: the dialog's padding (the strip reaches its edges).
pub fn title_strip(ui: &mut egui::Ui, t: &Tokens, text: &str, margin: egui::Margin) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::new(22.0, crate::fonts::record()), Color32::PLACEHOLDER);
    let top = ui.cursor().top() - margin.top as f32;
    let x = ui.max_rect().x_range();
    let strip = Rect::from_min_max(pos2(x.min - margin.left as f32, top), pos2(x.max + margin.right as f32, top + 13.0 + 22.0 * 1.2 + 13.0));
    ui.allocate_space(vec2(x.span(), strip.bottom() - ui.cursor().top()));
    let r = (t.radius_dialog - 1.0).max(0.0) as u8;
    ui.painter().rect_filled(strip, egui::CornerRadius { nw: r, ne: r, sw: 0, se: 0 }, t.accent);
    paint_slash(ui.painter(), strip, 20.0, 6.0);
    let room = strip.right() - 24.0 - (strip.left() + 40.0);
    let shown = crate::looks::neon::line(ui.painter(), text, egui::FontId::new(22.0, crate::fonts::record()), 0.0, false, room);
    let _ = galley;
    ui.painter().galley_with_override_text_color(pos2(strip.left() + 40.0, strip.center().y - shown.size().y / 2.0), shown, t.on_accent);
    ui.add_space(18.0);
}

/// The blue triangle in a dialog's top left corner (.dialog::after), over what's in it; in Blue
/// Archive only. `margin`: the dialog's padding round `ui`'s content.
pub fn dialog_corner(ui: &egui::Ui, t: &Tokens, margin: egui::Margin) {
    if is_bluearchive(t) {
        let rect = ui.min_rect() + margin;
        paint_corner(ui.painter(), rect, t.radius_dialog - 1.0, t.accent);
    }
}

/// The yellow slash on a blue strip or the chosen panel tab: `left` in, `width` wide, the middle
/// half of its height, leaning 20°.
pub fn paint_slash(painter: &egui::Painter, strip: Rect, left: f32, width: f32) {
    let bar = Rect::from_min_size(pos2(strip.left() + left, strip.top() + strip.height() / 4.0), vec2(width, strip.height() / 2.0));
    fill(painter, [bar.left_top(), bar.right_top(), bar.right_bottom(), bar.left_bottom()].map(|p| skew(bar, -20.0, p)).to_vec(), HALO);
}

/// A panel tab (.panel-tab: 28 tall, padded 0 10 0 22, 13 points at 600, slanted 8): the chosen
/// one blue with the on-accent colour and the yellow slash, the others muted (the text colour
/// hovered). Only the slant answers.
pub fn panel_tab(ui: &mut egui::Ui, t: &Tokens, label: &str, selected: bool) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::new(13.0, crate::fonts::bold()), Color32::PLACEHOLDER);
    let (rect, mut response) = ui.allocate_exact_size(vec2(22.0 + galley.size().x + 10.0, 28.0), egui::Sense::click());
    crate::looks::future::trim(&mut response, |p| inside_slant(rect, 8.0, 8.0, p));
    if selected {
        fill(ui.painter(), slant(rect, 8.0, 8.0).to_vec(), t.accent);
        paint_slash(ui.painter(), rect, 11.0, 4.0);
    }
    let ink = if selected { t.on_accent } else if response.hovered() { t.text } else { t.muted };
    ui.painter().galley_with_override_text_color(pos2(rect.left() + 22.0, rect.center().y - galley.size().y / 2.0), galley, ink);
    response
}

/// The playing title on yellow (.np-title: 700 22 points, padded 2 10 on the yellow, slanted 6,
/// as wide as its words, at most the panel's), centred; the whole title on hover when cut short.
pub fn np_title(ui: &mut egui::Ui, title: &str) {
    let room = (ui.available_width() - 20.0).max(1.0);
    let galley = crate::looks::neon::line(ui.painter(), title, egui::FontId::new(22.0, crate::fonts::record()), 0.0, false, room);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 20.0, 22.0 * 1.25 + 4.0), egui::Sense::hover());
    fill(ui.painter(), slant(rect, 6.0, 6.0).to_vec(), HALO);
    let elided = galley.elided;
    ui.painter().galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, ON_HALO);
    if elided {
        response.on_hover_text(title);
    }
}

/// A radio choice in Settings with a green checkmark (accent-color: --check): the chosen one a
/// ring and a dot of the green. Answers as egui's radio does.
pub fn radio(ui: &mut egui::Ui, t: &Tokens, checked: bool, label: &str) -> egui::Response {
    let response = ui.radio(checked, label);
    if checked {
        let icon = ui.spacing().icon_width;
        let (_, big) = ui.spacing().icon_rectangles(response.rect);
        let center = pos2(response.rect.left() + icon / 2.0, response.rect.center().y);
        let check = colors(t).check;
        ui.painter().circle(center, big.width() / 2.0 - 1.0, t.surface, egui::Stroke::new(2.0, check));
        ui.painter().circle_filled(center, big.width() / 2.0 - 4.0, check);
    }
    response
}

/// The panel's lyrics as chat bubbles (.lyrics-lines.synced .lyric: 14 points, padded 7 14; the
/// lines' box 24 in, 14 more than the panel's list).
pub const PANEL_LYRICS: crate::ui::lyrics::Size = crate::ui::lyrics::Size { text: 14.0, gap: 8.0, bubbles: Some(crate::ui::lyrics::Bubbles { padding: vec2(14.0, 7.0), inset: 14.0, rest: 1.0 }), ..crate::ui::lyrics::PANEL };
/// The view's (.lv-lines: 700 22 points of the record font, padded 10 18; lines not sung at 94 %).
pub const VIEW_LYRICS: crate::ui::lyrics::Size = crate::ui::lyrics::Size { text: 22.0, gap: 8.0, face: crate::ui::lyrics::Face::Record, bubbles: Some(crate::ui::lyrics::Bubbles { padding: vec2(18.0, 10.0), inset: 12.0, rest: 0.94 }), ..crate::ui::lyrics::VIEW };

/// A lyric's bubble: its shape in `fill`.
pub fn paint_bubble(painter: &egui::Painter, b: &Bubble, fill_color: Color32) {
    let [tl, tr, br, bl] = b.radii.map(|r| r as u8);
    painter.rect_filled(b.rect, egui::CornerRadius { nw: tl, ne: tr, se: br, sw: bl }, fill_color);
    fill(painter, b.tail.to_vec(), fill_color);
}

/// The MomoTalk strip over the lyrics view (.lv-chathead: padded 14 24, pink; the title at 700,
/// the artist 10 after it at 13 points) across the top of `pane`. Its height.
pub fn paint_chathead(ui: &egui::Ui, pane: Rect, radius: f32, title: &str, artist: &str) -> f32 {
    let height = 14.0 + 14.0 * 1.45 + 14.0;
    let strip = Rect::from_min_size(pane.min, vec2(pane.width(), height));
    let r = radius as u8;
    let painter = ui.painter();
    painter.rect_filled(strip, egui::CornerRadius { nw: r, ne: r, sw: 0, se: 0 }, CHAT);
    let artist_galley = painter.layout_no_wrap(artist.to_string(), egui::FontId::new(13.0, egui::FontFamily::Proportional), ON_CHAT);
    let room = (strip.width() - 48.0 - if artist.is_empty() { 0.0 } else { 10.0 + artist_galley.size().x }).max(1.0);
    let title_galley = crate::looks::neon::line(painter, title, egui::FontId::new(14.0, crate::fonts::bold()), 0.0, false, room);
    let base = strip.center().y;
    let at = pos2(strip.left() + 24.0, base - title_galley.size().y / 2.0);
    let width = title_galley.size().x;
    crate::looks::dj::whole_on_hover(ui, &title_galley, at, title, "ba-chat-title");
    painter.galley_with_override_text_color(at, title_galley, ON_CHAT);
    if !artist.is_empty() {
        let x = (at.x + width + 10.0).min(strip.right() - 24.0 - artist_galley.size().x);
        painter.galley(pos2(x, base - artist_galley.size().y / 2.0 + 1.0), artist_galley, ON_CHAT);
    }
    height
}


#[cfg(test)]
mod tests {
    use super::*;
    use music_backend::settings::{Accent, Look};

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    fn near(a: Pos2, b: Pos2) -> bool {
        close(a.x, b.x) && close(a.y, b.y)
    }

    fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
        Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0).round() as u8)
    }

    fn click_at(at: Pos2) -> Vec<Vec<egui::Event>> {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        vec![vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]]
    }

    /// Whether a click at `at` on what `draw` draws (at the window's top left) lands.
    fn lands(at: Pos2, mut draw: impl FnMut(&mut egui::Ui) -> bool) -> bool {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx, Look::Bluearchive);
        let mut clicked = false;
        for events in click_at(at) {
            let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))), ..Default::default() };
            ctx.run_ui(input, |ui| clicked |= draw(ui)).textures_delta.clear();
        }
        clicked
    }

    #[test]
    fn a_column_tab_answers_only_on_its_leaning_layer() {
        let t = crate::theme::tokens(Look::Bluearchive, false, Accent::Own);
        let c = colors(&t);
        let rect = Rect::from_min_size(pos2(12.0, 64.0), vec2(144.0, 44.0));
        let tab = |ui: &mut egui::Ui| column_tab(ui, &t, &c, rect, "Songs", false, 0).clicked();
        assert!(lands(rect.center(), tab));
        assert!(!lands(rect.min + vec2(1.0, 1.0), tab), "the box's top left is off the layer");
        assert!(lands(pos2(rect.right() + 3.0, rect.top() + 2.0), tab), "the layer leans out past the box's top right");
        assert!(!lands(pos2(rect.center().x, rect.bottom() + 4.0), tab), "the halo's gap under it");
    }

    #[test]
    fn play_answers_on_its_circle_and_ring() {
        let t = crate::theme::tokens(Look::Bluearchive, false, Accent::Own);
        let play = |ui: &mut egui::Ui| {
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                play_button(ui, &t, false)
            })
            .inner
        };
        // The button's square, where the layout put it.
        let ctx = egui::Context::default();
        let mut square = Rect::NOTHING;
        ctx.run_ui(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))), ..Default::default() }, |ui| {
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                square = ui.allocate_exact_size(vec2(42.0, 42.0), egui::Sense::hover()).0;
            });
        })
        .textures_delta
        .clear();
        let center = square.center();
        assert!(lands(center, play));
        assert!(lands(center + vec2(0.0, -22.5), play), "the yellow ring, past the square's edge");
        assert!(!lands(square.min + vec2(1.0, 1.0), play), "the square's corner");
    }

    #[test]
    fn the_colours_match_the_css_by_day_and_night() {
        let day = colors(&crate::theme::tokens(Look::Bluearchive, false, Accent::Own));
        assert_eq!(day.sky, [(0.0, hex(0xcfeaff)), (0.45, hex(0xeaf6ff)), (1.0, hex(0xf8fcff))]);
        assert_eq!((day.stripe, day.check), (rgba(10, 114, 194, 0.07), hex(0x23a55a)));
        assert_eq!((day.cloud, day.cloud_opacity), (Color32::WHITE, 0.9));
        assert_eq!(day.pane, rgba(255, 255, 255, 0.9), "the surface at 90 %");
        assert_eq!((day.horizon_from, day.thumb, day.note), (hex(0x7fd0ff), hex(0xffffff), hex(0x0a72c2)));
        assert_eq!(day.thumb_ring, rgba(0x0a, 0x72, 0xc2, 0.35));
        assert_eq!(day.panel_shade, Shade { y: 6.0, blur: 18.0, color: rgba(29, 43, 69, 0.1) });
        assert_eq!(day.card_shade, Shade { y: 2.0, blur: 8.0, color: rgba(29, 43, 69, 0.1) });
        assert_eq!(day.tab_shade, Shade { y: 2.0, blur: 8.0, color: rgba(29, 43, 69, 0.12) });
        assert_eq!(day.picture_shade, Shade { y: 6.0, blur: 18.0, color: rgba(29, 43, 69, 0.14) });
        assert_eq!(day.backdrop, rgba(29, 43, 69, 0.35));
        let night = colors(&crate::theme::tokens(Look::Bluearchive, true, Accent::Own));
        assert_eq!(night.sky, [(0.0, hex(0x16294a)), (0.55, hex(0x0e1a2e)), (1.0, hex(0x0b1424))]);
        assert_eq!((night.stripe, night.check), (rgba(76, 184, 255, 0.06), hex(0x3ddc84)));
        assert_eq!((night.cloud, night.cloud_opacity), (hex(0x284066), 0.85));
        assert_eq!(night.pane, rgba(0x15, 0x24, 0x3b, 0.9));
        assert_eq!((night.horizon_from, night.thumb, night.note), (hex(0x1f5f99), hex(0xeef6ff), hex(0x4cb8ff)));
        let dark = Shade { y: 2.0, blur: 10.0, color: rgba(0, 0, 0, 0.3) };
        assert_eq!((night.panel_shade, night.card_shade, night.tab_shade), (dark, dark, dark), "every pane's shadow is darker at night");
        assert_eq!(night.picture_shade, day.picture_shade, "the pictures keep theirs");
        assert_eq!(night.backdrop, rgba(0, 0, 0, 0.5));
        // The yellow and the chat strip are the same day and night.
        assert_eq!((HALO, ON_HALO, CHAT, ON_CHAT), (hex(0xffd43b), hex(0x1d2b45), hex(0xf4a6c0), hex(0x2b1420)));
        // A chosen accent: the thumb's ring follows it, the note keeps the look's blue.
        let teal = colors(&crate::theme::tokens(Look::Bluearchive, false, Accent::Teal));
        assert_eq!((teal.thumb_ring, teal.note), (rgba(0x0f, 0x76, 0x6e, 0.35), hex(0x0a72c2)));
    }

    #[test]
    fn blue_archive_rows_are_72() {
        assert_eq!(crate::theme::tokens(Look::Bluearchive, false, Accent::Own).row_height, ROW, "--row-height: 72px");
        assert_eq!(ROW, CARD + 8.0);
    }

    #[test]
    fn the_three_widths() {
        let at = |w: f32| lobby(Rect::from_min_size(Pos2::ZERO, vec2(w, 720.0)));
        // Below 860: the tabs in the header, the library 12 in from the left, no panel.
        let narrow = at(859.0);
        assert_eq!((narrow.column, narrow.panel), (None, None));
        assert_eq!(narrow.library, Rect::from_min_max(pos2(12.0, 60.0), pos2(859.0, 630.0)), "margin 4 0 10 12");
        // 860–980: the column, the library beside it, still no panel.
        for w in [860.0, 900.0, 980.0] {
            let mid = at(w);
            assert_eq!(mid.column, Some(Rect::from_min_max(pos2(0.0, 56.0), pos2(168.0, 640.0))), "{w}");
            assert_eq!(mid.panel, None, "{w}");
            assert_eq!(mid.library, Rect::from_min_max(pos2(168.0, 60.0), pos2(w, 630.0)), "{w}: margin-left 0 beside the column");
        }
        // Above 980: the panel too.
        let wide = at(1180.0);
        assert_eq!(wide.library, Rect::from_min_max(pos2(168.0, 60.0), pos2(860.0, 630.0)));
        assert_eq!(wide.panel, Some(Rect::from_min_max(pos2(870.0, 60.0), pos2(1168.0, 630.0))), "margin 4 12 10 10");
        assert!(at(981.0).panel.is_some());
        assert_eq!((wide.top, wide.player), (Rect::from_min_max(pos2(0.0, 0.0), pos2(1180.0, 56.0)), Rect::from_min_max(pos2(0.0, 640.0), pos2(1180.0, 720.0))));
    }

    #[test]
    fn the_shortest_window_keeps_the_column_and_a_page() {
        // The window's least size (820 × 520): the column's tabs end above the player, and a
        // page's header, its chips and a card fit in the library.
        let l = lobby(Rect::from_min_size(Pos2::ZERO, vec2(1100.0, 520.0)));
        let tabs = column_tabs(Rect::from_min_size(Pos2::ZERO, vec2(1100.0, 520.0)), 5);
        assert!(tabs[4].bottom() + 7.0 <= l.player.top(), "the halo under the last tab too");
        assert!(l.library.height() >= 168.0 + 4.0 + 34.0 + 8.0 + ROW, "{}", l.library.height());
        assert!(lobby(Rect::from_min_size(Pos2::ZERO, vec2(860.0, 520.0))).library.width() - 20.0 >= 440.0, "a page's header beside the column");
    }

    #[test]
    fn the_column_tabs_stand_10_apart() {
        let tabs = column_tabs(Rect::from_min_size(pos2(0.0, 0.0), vec2(1180.0, 720.0)), 5);
        assert_eq!(tabs.len(), 5);
        assert_eq!(tabs[0], Rect::from_min_size(pos2(12.0, 64.0), vec2(144.0, 44.0)));
        assert_eq!(tabs[4], Rect::from_min_size(pos2(12.0, 64.0 + 4.0 * 54.0), vec2(144.0, 44.0)));
    }

    #[test]
    fn slanted_things_answer_inside_their_slant() {
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 36.0));
        assert_eq!(slant(r, 8.0, 8.0), [pos2(8.0, 0.0), pos2(100.0, 0.0), pos2(92.0, 36.0), pos2(0.0, 36.0)]);
        assert_eq!(slant(r, 0.0, 12.0), [pos2(0.0, 0.0), pos2(100.0, 0.0), pos2(88.0, 36.0), pos2(0.0, 36.0)], "the folder's plate");
        assert!(inside_slant(r, 8.0, 8.0, pos2(50.0, 18.0)));
        assert!(!inside_slant(r, 8.0, 8.0, pos2(2.0, 2.0)), "the cut at the top left");
        assert!(inside_slant(r, 8.0, 8.0, pos2(2.0, 34.0)), "the bottom left is in");
        assert!(!inside_slant(r, 8.0, 8.0, pos2(98.0, 34.0)), "the cut at the bottom right");
        assert!(inside_slant(r, 8.0, 8.0, pos2(98.0, 2.0)));
        assert!(inside_slant(r, 8.0, 8.0, pos2(4.0, 18.0)), "the slant's middle is 4 in");
        assert!(!inside_slant(r, 8.0, 8.0, pos2(3.9, 18.0)));
        assert!(!inside_slant(r, 8.0, 8.0, pos2(50.0, 37.0)), "nothing outside the box");
        assert!(inside_slant(r, 0.0, 12.0, pos2(0.5, 0.5)), "the plate's left edge is straight");
    }

    #[test]
    fn the_tabs_lean_14_degrees() {
        let r = Rect::from_min_max(pos2(0.0, 0.0), pos2(144.0, 44.0));
        let k = 14f32.to_radians().tan() * 22.0;
        // skewX(-14deg) about the middle: the top edge moves right, the bottom edge left.
        assert!(near(skew(r, -14.0, pos2(0.0, 0.0)), pos2(k, 0.0)));
        assert!(near(skew(r, -14.0, pos2(0.0, 44.0)), pos2(-k, 44.0)));
        assert!(near(skew(r, -14.0, pos2(72.0, 22.0)), pos2(72.0, 22.0)), "the middle stays");
        let outline = skewed(r, 4.0, -14.0);
        assert!(outline.iter().all(|p| p.x >= -k - 1e-3 && p.x <= 144.0 + k + 1e-3));
        assert!(inside_skewed(r, 4.0, -14.0, pos2(144.0 + k - 1.0, 4.0)), "past the box's top right, on the leaning layer");
        assert!(!inside_skewed(r, 4.0, -14.0, pos2(2.0, 4.0)), "the box's top left is off it");
        assert!(inside_skewed(r, 4.0, -14.0, pos2(-k + 2.0, 40.0)), "the bottom left leans out");
        assert!(!inside_skewed(r, 4.0, -14.0, pos2(72.0, 45.0)));
    }

    #[test]
    fn the_halo_hangs_under_the_middle_of_the_tab() {
        let tab = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 44.0));
        let arc = halo_arc(tab);
        assert!(near(arc[0], pos2(31.0, 44.0)), "{:?}", arc[0]);
        assert!(near(*arc.last().unwrap(), pos2(69.0, 44.0)));
        // The border's middle: 1 in from the box (30 % in, 7 tall).
        let lowest = arc.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        assert!(close(lowest, 50.0), "{lowest}");
        assert!(arc.iter().all(|p| p.x >= 31.0 - 1e-3 && p.x <= 69.0 + 1e-3 && p.y >= 44.0 - 1e-3));
        let bottom = arc.iter().find(|p| close(p.y, 50.0)).unwrap();
        assert!(close(bottom.x, 50.0), "the lowest point in the middle");
        // Straight sides down to half its height, then the rounded bottom.
        assert!(near(arc[1], pos2(31.0, 47.5)));
        assert_eq!(halo_arc(tab), arc, "the same every frame: nothing pulses");
    }

    #[test]
    fn the_clouds_stand_where_the_css_puts_them() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(1180.0, 720.0));
        let c = clouds(area);
        assert_eq!(c[0], Rect::from_min_size(pos2((1180.0 - 240.0) * 0.06, (720.0 - 96.0) * 0.09), vec2(240.0, 96.0)));
        assert_eq!(c[2].size(), vec2(300.0, 120.0));
        assert!(close(c[4].left(), (1180.0 - 200.0) * 0.96) && close(c[4].top(), (720.0 - 80.0) * 0.88));
        assert_eq!(clouds(area), c, "they never drift");
    }

    #[test]
    fn a_cloud_is_three_puffs() {
        assert_eq!(cloud_alpha(0.0, 0.0, 0.9), 0.0, "the corner is clear");
        assert!(close(cloud_alpha(20.0, 52.0, 0.9), 0.9), "one puff");
        assert!(close(cloud_alpha(90.0, 45.0, 0.9), 0.99), "two puffs overlap");
        assert!(close(cloud_alpha(105.0, 9.0, 0.85), 0.85), "the middle puff's top");
        assert_eq!(cloud_alpha(105.0, 7.0, 0.9), 0.0);
        let pixels = cloud_pixels(100, 0.9);
        assert_eq!(pixels.len(), 100 * 40);
        assert_eq!(pixels, cloud_pixels(100, 0.9), "the same every time");
        assert_eq!(pixels[0], 0.0);
        // The middle of the left puff (60, 52) is at pixel (30, 26).
        assert!(close(pixels[26 * 100 + 30], 0.9) || pixels[26 * 100 + 30] > 0.9);
        assert!(pixels.iter().all(|&a| (0.0..=1.0).contains(&a)));
    }

    #[test]
    fn the_header_stripes_lean_at_55_degrees_and_fade_in() {
        let bar = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 56.0));
        let bands = stripe_bands(bar);
        assert!(!bands.is_empty());
        for band in &bands {
            // Along the bar: each 10 wide across the gradient, 12.2 across the bar.
            assert!(close(band[1].x - band[0].x, 10.0 / 55f32.to_radians().sin()), "{band:?}");
            // Leaning right: the bottom edge is 56 / tan 55° left of the top's.
            assert!(close(band[0].x - band[3].x, 56.0 / 55f32.to_radians().tan()));
            assert!(close(band[0].y, 0.0) && close(band[3].y, 56.0));
        }
        // One every 26 across the gradient.
        assert!(close(bands[1][0].x - bands[0][0].x, 26.0 / 55f32.to_radians().sin()));
        assert_eq!(stripe_mask(bar, 0.0), 0.0);
        assert_eq!(stripe_mask(bar, 300.0), 0.0, "clear up to 30 %");
        assert!(close(stripe_mask(bar, 650.0), 0.5));
        assert_eq!(stripe_mask(bar, 1000.0), 1.0);
    }

    #[test]
    fn a_task_card_has_its_columns() {
        let row = Rect::from_min_max(pos2(0.0, 100.0), pos2(600.0, 172.0));
        let c = card(row, 60.0);
        assert_eq!(c.card, Rect::from_min_max(pos2(0.0, 100.0), pos2(600.0, 164.0)), "64 tall, 8 under it");
        assert_eq!(c.go, Rect::from_min_max(pos2(544.0, 116.0), pos2(588.0, 148.0)), "44 × 32, 12 in from the right");
        assert_eq!(c.time, egui::Rangef::new(484.0, 532.0));
        assert_eq!(c.cover, Rect::from_min_max(pos2(432.0, 112.0), pos2(472.0, 152.0)));
        let genre = c.genre.unwrap();
        assert!(close(genre.left(), 360.0) && close(genre.right(), 420.0) && close(genre.center().y, 132.0));
        assert_eq!(c.mark, Rect::from_min_max(pos2(6.0, 100.0), pos2(34.0, 164.0)));
        assert_eq!(c.text, egui::Rangef::new(46.0, 348.0));
        let total = LINES[0] + 2.0 + LINES[1];
        assert!(close(c.lines[0].min, 132.0 - total / 2.0) && close(c.lines[1].max, 132.0 + total / 2.0));
        assert!(close(c.lines[1].min - c.lines[0].max, 2.0));
        // No genre: its column is empty but the gaps stay.
        let bare = card(row, 0.0);
        assert_eq!(bare.genre, None);
        assert_eq!(bare.text, egui::Rangef::new(46.0, 408.0));
        assert_eq!((chip_width(30.0), chip_width(200.0)), (50.0, 140.0));
    }

    #[test]
    fn the_album_follows_the_artist() {
        let text = egui::Rangef::new(46.0, 348.0);
        let (artist, album) = second_line(text, 80.0, true);
        assert_eq!(artist, egui::Rangef::new(46.0, 126.0));
        assert_eq!(album, egui::Rangef::new(130.0, 348.0), "4 after the artist, its dot included");
        let (artist, album) = second_line(text, 900.0, true);
        assert_eq!(artist, egui::Rangef::new(46.0, 336.0), "a long artist leaves the gap");
        assert!(album.span() <= 8.0 + 1e-3);
        let (_, album) = second_line(text, 0.0, false);
        assert_eq!(album, text, "no artist: the album starts where it would have");
    }

    #[test]
    fn card_colours() {
        let t = crate::theme::tokens(Look::Bluearchive, false, Accent::Own);
        assert_eq!(card_fill(&t, false, false, false), t.surface);
        assert_eq!(card_fill(&t, false, true, false), crate::theme::mix(t.accent, 0.06, t.surface));
        assert_eq!(card_fill(&t, true, false, false), crate::theme::mix(t.accent, 0.14, t.surface));
        assert_eq!(card_fill(&t, true, true, false), card_fill(&t, true, false, false), "selected wins over hovered");
        assert_eq!(card_fill(&t, true, true, true), t.raised, "a song not found is raised");
    }

    #[test]
    fn the_bottom_menu_has_three_segments() {
        let player = Rect::from_min_max(pos2(0.0, 640.0), pos2(1180.0, 720.0));
        let m = bottom_menu(player, 300.0);
        assert_eq!(m.horizon, Rect::from_min_max(pos2(0.0, 633.0), pos2(1180.0, 647.0)), "across the top edge");
        // The content box: 12 to 1160 across, 646 to 716 down; the middle column 282 wide.
        assert!(close(CONTROLS.x, 282.0));
        let side = (1148.0 - 282.0 - 32.0) / 2.0;
        assert!(close(m.controls.left(), 12.0 + side + 16.0) && close(m.controls.width(), 282.0));
        assert!(close(m.controls.center().y, 681.0));
        assert_eq!(m.track, Rect::from_min_size(pos2(12.0, 681.0 - 29.0), vec2(300.0, TRACK_HEIGHT)));
        assert!(close(m.volume.right(), 1160.0) && close(m.volume.width(), 204.0) && close(m.volume.center().y, 681.0));
        // A long song's segment is cut at its column.
        assert!(close(bottom_menu(player, 2000.0).track.width(), side));
    }

    #[test]
    fn bubbles_sit_left_and_the_sung_one_right() {
        let lane = egui::Rangef::new(0.0, 300.0);
        let b = bubble(lane, 10.0, vec2(100.0, 20.0), vec2(14.0, 7.0), false);
        assert_eq!(b.rect, Rect::from_min_size(pos2(8.0, 10.0), vec2(128.0, 34.0)));
        assert_eq!(b.tail, [pos2(1.0, 44.0), pos2(9.0, 44.0), pos2(9.0, 36.0)], "at its bottom left");
        assert_eq!(b.radii, [14.0, 14.0, 14.0, 4.0]);
        let s = bubble(lane, 10.0, vec2(100.0, 20.0), vec2(14.0, 7.0), true);
        assert_eq!(s.rect, Rect::from_min_size(pos2(164.0, 10.0), vec2(128.0, 34.0)));
        assert_eq!(s.tail, [pos2(299.0, 44.0), pos2(291.0, 44.0), pos2(291.0, 36.0)], "at its bottom right");
        assert_eq!(s.radii, [14.0, 14.0, 4.0, 14.0]);
        assert!(inside_bubble(&b, pos2(60.0, 27.0)));
        assert!(!inside_bubble(&b, pos2(9.0, 11.0)), "the rounded corner");
        assert!(inside_bubble(&b, pos2(3.0, 43.5)), "the tail");
        assert!(!inside_bubble(&b, pos2(150.0, 27.0)));
        assert!(inside_bubble(&s, pos2(297.0, 43.5)));
    }
}
