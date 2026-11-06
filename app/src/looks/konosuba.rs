//! Konosuba (looks/konosuba.css): the Adventurers' Guild, in the colours of the chosen character
//! (Settings → Appearance → Character). Megumin: crimson and black; Aqua: water blue and white;
//! Darkness: gold, steel and navy. Nothing from the series is drawn or bundled: the names are
//! labels and only the motifs the CSS draws are drawn here.
//! At every width songs are quest notices pinned to the board, their length the quest's reward
//! with a gold coin. On wide windows (min-width 981px) the guild's oak: the sign board across the
//! top with the tabs as signboards hanging from short chains, the adventurer card and the quest
//! log on the wall at the left with the character's motif behind them, the quest board in the
//! middle and the controls on the counter along the bottom; the lyrics view a parchment scroll.
//! Nothing moves (spec §6.2): Megumin's magic circle doesn't turn, Aqua's bubbles don't rise;
//! the explosion, the ripple and the glint on Play end unseen, so they're left out.

use eframe::egui::{self, Color32, Pos2, Rect, pos2, vec2};
use music_backend::settings::Character;

use crate::theme::{Tokens, hex, mix};

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0).round() as u8)
}

/// konosuba.css's breakpoint: the guild from 981 points.
pub const WIDE: f32 = 981.0;
/// The grid's rows and the panel's column (konosuba.css .app, wide: 360px, 56px … 84px).
pub const TOP: f32 = 56.0;
pub const COUNTER: f32 = 84.0;
pub const PANEL: f32 = 360.0;
/// The guild's borders between its parts: 3 points of black at 35 %.
pub const EDGE: f32 = 3.0;
pub const EDGE_COLOR: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 89);
/// A song row: the notice 56 tall with 8 under it (.tl-scroll --row-height: 64px; .row).
pub const ROW: f32 = 64.0;
pub const NOTICE: f32 = 56.0;

pub fn is_konosuba(t: &Tokens) -> bool {
    t.look == music_backend::settings::Look::Konosuba
}

/// Whether the window is the guild: Konosuba, 981 points wide or more.
pub fn in_guild_at(t: &Tokens, size: egui::Vec2) -> bool {
    is_konosuba(t) && size.x >= WIDE
}

pub fn in_guild(t: &Tokens, ctx: &egui::Context) -> bool {
    in_guild_at(t, ctx.viewport_rect().size())
}

/// Where the guild's parts go in `area` (the window above the counter): the sign board along the
/// top, the wall with the card and the quest log on the left, the quest board on the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guild {
    pub top: Rect,
    pub panel: Rect,
    pub library: Rect,
}

pub fn guild(area: Rect) -> Guild {
    let middle = area.top() + TOP;
    let split = area.left() + PANEL;
    Guild {
        top: Rect::from_min_max(area.min, pos2(area.right(), middle)),
        panel: Rect::from_min_max(pos2(area.left(), middle), pos2(split, area.bottom())),
        library: Rect::from_min_max(pos2(split, middle), area.max),
    }
}

// ---- The oak ----

/// The guild's woodwork (--wood), the same oak for every character: a gradient top to bottom,
/// a 2-point dark ring every 46 from the bottom and a 1-point grain line every 13 from the left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wood {
    pub top: Color32,
    pub bottom: Color32,
    /// How dark the rings and the grain are (black at this alpha).
    pub rings: f32,
    pub grain: f32,
    pub on_wood: Color32,
    pub on_wood_muted: Color32,
}

pub const RING_EVERY: f32 = 46.0;
pub const GRAIN_EVERY: f32 = 13.0;

pub fn wood(dark: bool) -> Wood {
    let on_wood = hex(0xfdf3e2);
    if dark {
        Wood { top: hex(0x3e2918), bottom: hex(0x2a1b0f), rings: 0.18, grain: 0.1, on_wood, on_wood_muted: hex(0xe2cba8) }
    } else {
        Wood { top: hex(0x8a5a33), bottom: hex(0x6e4526), rings: 0.08, grain: 0.05, on_wood, on_wood_muted: hex(0xf0d9b6) }
    }
}

/// How dark the grain is `x` from the wood's left and `up` from its bottom (the two stripes'
/// blacks laid over each other).
pub fn grain_alpha(w: &Wood, x: f32, up: f32) -> f32 {
    let ring = if up.rem_euclid(RING_EVERY) < 2.0 { w.rings } else { 0.0 };
    let line = if x.rem_euclid(GRAIN_EVERY) < 1.0 { w.grain } else { 0.0 };
    1.0 - (1.0 - ring) * (1.0 - line)
}

/// The sign board's tokens (.topbar, wide): the wood's text colours, a light raised colour.
pub fn bar_tokens(t: &Tokens, w: &Wood) -> Tokens {
    Tokens { text: w.on_wood, muted: w.on_wood_muted, raised: rgba(255, 245, 225, 0.14), ..*t }
}

/// The counter's tokens (.player, wide): the wood's text colours, light lines and raised colour.
pub fn counter_tokens(t: &Tokens, w: &Wood) -> Tokens {
    Tokens { text: w.on_wood, muted: w.on_wood_muted, line: rgba(253, 243, 226, 0.3), raised: rgba(253, 243, 226, 0.14), ..*t }
}

/// The quest board's tokens (.library, wide): its lines darker on the wood.
pub fn board_tokens(t: &Tokens) -> Tokens {
    Tokens { line: rgba(0, 0, 0, 0.25), ..*t }
}

// ---- Signboards (the tabs on the sign board) ----

/// A signboard's height and how far it hangs below its place (.tabs [role=tab], wide: 32 tall,
/// margin-top 6).
pub const SIGN: f32 = 32.0;
pub const SIGN_DROP: f32 = 6.0;

/// A signboard round a name `label` wide: padded 12 a side, a 1-point border.
pub fn sign_width(label: f32) -> f32 {
    label + 24.0 + 2.0
}

/// The two short chains it hangs from (::before: 8 tall above its padding box, 18 % in from each
/// side, a 2-point dotted line at each end).
pub fn chains(sign: Rect) -> [Rect; 2] {
    let padding = sign.shrink(1.0);
    let k = 0.18 * padding.width();
    let y = egui::Rangef::new(padding.top() - 8.0, padding.top());
    let (left, right) = (padding.left() + k, padding.right() - k);
    [Rect::from_x_y_ranges(egui::Rangef::new(left, left + 2.0), y), Rect::from_x_y_ranges(egui::Rangef::new(right - 2.0, right), y)]
}

/// A chain's three dots (2 across, in its 8 points).
pub fn chain_dots(chain: Rect) -> [Pos2; 3] {
    let x = chain.center().x;
    [1.0, 4.0, 7.0].map(|d| pos2(x, chain.top() + d))
}

/// Whether `p` is on the signboard (its board, 3 round, or a chain).
pub fn inside_signboard(sign: Rect, p: Pos2) -> bool {
    crate::looks::neon::inside_rounded(sign, 3.0, p) || chains(sign).iter().any(|c| c.expand2(vec2(0.5, 0.0)).contains(p))
}

// ---- Quest notices (the songs) ----

/// A notice's parts in its row (.row: 56 tall with 8 under it, padded 0 16 0 0; columns 40 for the
/// pin, the words, the reward; 10 apart; the title at the bottom of the upper half, the artist at
/// the top of the lower half).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Notice {
    pub card: Rect,
    pub pin: Pos2,
    pub title: Rect,
    pub artist: Rect,
    pub reward: Rect,
}

/// The title's and the artist's line boxes' heights (600 15 points, 12.5 points, at 1.45).
pub const TITLE_LINE: f32 = 15.0 * 1.45;
pub const ARTIST_LINE: f32 = 12.5 * 1.45;

/// The notice in a row `row` whose reward is `reward` wide.
pub fn notice(row: Rect, reward: f32) -> Notice {
    let card = Rect::from_min_size(row.min, vec2(row.width(), NOTICE));
    let middle = card.top() + NOTICE / 2.0;
    let right = card.right() - 16.0;
    let reward = Rect::from_min_max(pos2(right - reward, card.top()), pos2(right, card.bottom()));
    let words = egui::Rangef::new(card.left() + 40.0 + 10.0, (reward.left() - 10.0).max(card.left() + 50.0));
    Notice {
        card,
        pin: pos2(card.left() + 20.0, card.top() + 0.3 * NOTICE),
        title: Rect::from_x_y_ranges(words, egui::Rangef::new(middle - TITLE_LINE, middle)),
        artist: Rect::from_x_y_ranges(words, egui::Rangef::new(middle, middle + ARTIST_LINE)),
        reward,
    }
}

/// The reward's width: "Reward" (`word` wide), the length (`time` wide) and the coin, 6 apart.
pub fn reward_width(word: f32, time: f32) -> f32 {
    word + 6.0 + time + 6.0 + COIN
}

/// Whether `p` is on the notice (2 round; not the gap under it).
pub fn inside_notice(n: &Notice, p: Pos2) -> bool {
    crate::looks::neon::inside_rounded(n.card, 2.0, p)
}

/// A notice's paper: the surface, with the accent mixed in (14 % selected, 6 % hovered).
pub fn notice_fill(t: &Tokens, selected: bool, hovered: bool) -> Color32 {
    if selected {
        mix(t.accent, 0.14, t.surface)
    } else if hovered {
        mix(t.accent, 0.06, t.surface)
    } else {
        t.surface
    }
}

/// The pin's head and its rim (radial-gradient: the accent to 5, the accent darkened to 60 %
/// from 5.5 to 6.5).
pub fn pin_colors(accent: Color32) -> [Color32; 2] {
    [accent, mix(accent, 0.6, Color32::BLACK)]
}

/// The coin (--coin: 13 across, radial-gradient(circle at 35% 35%, #fff3b0, #e0b02c 55%, #9a7210
/// 100%), a 1-point ring of rgba(80, 55, 0, 0.5)).
pub const COIN: f32 = 13.0;
pub const COIN_STOPS: [(f32, Color32); 3] = [(0.0, Color32::from_rgb(0xff, 0xf3, 0xb0)), (0.55, Color32::from_rgb(0xe0, 0xb0, 0x2c)), (1.0, Color32::from_rgb(0x9a, 0x72, 0x10))];
pub const COIN_RING: Color32 = Color32::from_rgba_premultiplied(40, 28, 0, 128);

/// Where the coin's gradient starts (35 % across and down) and how far it reaches (the far corner).
pub fn coin_focus(center: Pos2) -> (Pos2, f32) {
    // The gradient's box is the coin's 13; its start 35 % in, its far corner 65 % away each way.
    let focus = center + vec2(-0.15 * COIN, -0.15 * COIN);
    (focus, 0.65 * COIN * std::f32::consts::SQRT_2)
}

/// The coin's colour `d` from its gradient's start.
pub fn coin_color(d: f32) -> Color32 {
    let (_, reach) = coin_focus(Pos2::ZERO);
    let at = (d / reach).clamp(0.0, 1.0);
    let [(_, a), (m, b), (_, c)] = COIN_STOPS;
    if at <= m { mix(b, at / m, a) } else { mix(c, (at - m) / (1.0 - m), b) }
}

// ---- The adventurer card and the quest log ----

/// The card's lines' heights: the title (19 points at 1.25), the party and the guild (13 at 1.45),
/// the class (12 points, normal line height).
pub const CARD_LINES: [f32; 4] = [19.0 * 1.25, 13.0 * 1.45, 13.0 * 1.45, 12.0 * 1.2];
pub const CARD_COVER: f32 = 104.0;

/// The adventurer card (.np, wide): 16 in from the panel's padding box, a 3-point double border,
/// padded 12 14 28; the cover 104 across spanning its four lines, 14 before them; the progress bar
/// 14 in, 12 up from the padding box's bottom, 6 tall; the rivets 10 in from its corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub rect: Rect,
    pub cover: Rect,
    pub text: egui::Rangef,
    pub lines: [egui::Rangef; 4],
    pub track: Rect,
    pub rivets: [Pos2; 4],
}

/// Rows `heights` tall, `gap` apart, from `top`, at least `least` tall in all: the room left
/// shared out evenly (a grid's auto rows under an item spanning them).
pub fn grid_rows(top: f32, heights: [f32; 4], gap: f32, least: f32) -> [egui::Rangef; 4] {
    let needed: f32 = heights.iter().sum::<f32>() + 3.0 * gap;
    let extra = ((least - needed) / 4.0).max(0.0);
    let mut at = top;
    heights.map(|h| {
        let row = egui::Rangef::new(at, at + h + extra);
        at = row.max + gap;
        row
    })
}

pub fn card(panel: Rect) -> Card {
    let inner = padding_box(panel).shrink(16.0);
    let lines: f32 = CARD_LINES.iter().sum::<f32>() + 3.0 * 2.0;
    let content = lines.max(CARD_COVER);
    let rect = Rect::from_min_size(inner.min, vec2(inner.width(), EDGE + 12.0 + content + 28.0 + EDGE));
    let padding = rect.shrink(EDGE);
    let cover = Rect::from_min_size(padding.min + vec2(14.0, 12.0), vec2(CARD_COVER, CARD_COVER));
    let text = egui::Rangef::new(cover.right() + 14.0, padding.right() - 14.0);
    let lines = grid_rows(cover.top(), CARD_LINES, 2.0, CARD_COVER);
    let track = Rect::from_min_max(pos2(padding.left() + 14.0, padding.bottom() - 18.0), pos2(padding.right() - 14.0, padding.bottom() - 12.0));
    let rivets = [padding.left_top() + vec2(10.0, 10.0), padding.right_top() + vec2(-10.0, 10.0), padding.left_bottom() + vec2(10.0, -10.0), padding.right_bottom() + vec2(-10.0, -10.0)];
    Card { rect, cover, text, lines, track, rivets }
}

/// The quest log (.upnext, wide): under the card, 14 apart, to 16 above the panel's bottom.
pub fn quest_log(panel: Rect, card: &Card) -> Rect {
    Rect::from_min_max(pos2(card.rect.left(), card.rect.bottom() + 14.0), pos2(card.rect.right(), panel.bottom() - 16.0))
}

/// The class on the card (.np::after).
pub fn class_name(character: Character) -> &'static str {
    match character {
        Character::Megumin => "Arch Wizard",
        Character::Aqua => "Arch Priest",
        Character::Darkness => "Crusader",
    }
}

// ---- Each character's motif ----

/// One layer of Aqua's bubbles (radial-gradient(circle, color 0 radius, transparent fade), a
/// tile `tile` big at `x` % across and `y` points down).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bubbles {
    pub color: Color32,
    pub radius: f32,
    pub fade: f32,
    pub tile: egui::Vec2,
    pub x: f32,
    pub y: f32,
}

/// What's drawn behind the card: Megumin's magic circle, Aqua's bubbles, Darkness's shield crest
/// (with her card riveted and armoured).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motif {
    MagicCircle { stroke: Color32, opacity: f32 },
    Bubbles { layers: [Bubbles; 3], opacity: f32 },
    Crest { fill: Color32, stroke: Color32, opacity: f32, rivet: [Color32; 2], card: [Color32; 2] },
}

pub fn motif(t: &Tokens) -> Motif {
    match t.character {
        Character::Megumin => Motif::MagicCircle { stroke: hex(0xff3355), opacity: 0.4 },
        Character::Aqua => Motif::Bubbles {
            layers: [
                Bubbles { color: rgba(255, 255, 255, 0.55), radius: 3.0, fade: 4.0, tile: vec2(70.0, 90.0), x: 0.12, y: 0.0 },
                Bubbles { color: rgba(170, 225, 255, 0.5), radius: 5.0, fade: 6.0, tile: vec2(110.0, 130.0), x: 0.6, y: 20.0 },
                Bubbles { color: rgba(255, 255, 255, 0.4), radius: 2.0, fade: 3.0, tile: vec2(50.0, 70.0), x: 0.35, y: 40.0 },
            ],
            opacity: 0.8,
        },
        Character::Darkness => Motif::Crest {
            fill: CREST_FILL,
            stroke: CREST_GOLD,
            opacity: 0.35,
            rivet: [hex(0xc9ced8), hex(0x6c7486)],
            card: [mix(t.surface, 0.92, Color32::WHITE), t.surface],
        },
    }
}

/// The magic circle's square (340 across, its top 40 above the panel, centred on its padding box).
pub fn magic_circle(panel: Rect) -> Rect {
    let b = padding_box(panel);
    Rect::from_min_size(pos2(b.center().x - 170.0, b.top() - 40.0), vec2(340.0, 340.0))
}

/// The crest's box (180 × 210, 6 down, centred on the panel's padding box).
pub fn crest(panel: Rect) -> Rect {
    let b = padding_box(panel);
    Rect::from_min_size(pos2(b.center().x - 90.0, b.top() + 6.0), vec2(180.0, 210.0))
}

/// The panel's padding box (inside its 3-point border on the right).
pub fn padding_box(panel: Rect) -> Rect {
    Rect::from_min_max(panel.min, pos2(panel.right() - EDGE, panel.bottom()))
}

/// The middles of a layer's bubbles that show in `area` (each tile's middle, repeated).
pub fn bubbles(area: Rect, layer: &Bubbles) -> Vec<Pos2> {
    // background-position: x % of the room left over across, `y` down; the circle in each tile's middle.
    let first = area.min + vec2((area.width() - layer.tile.x) * layer.x, layer.y) + layer.tile / 2.0;
    let reach = area.expand(layer.fade);
    let from = |start: f32, low: f32, step: f32| start - ((start - low) / step).floor().max(0.0) * step;
    let (x0, y0) = (from(first.x, reach.left(), layer.tile.x), from(first.y, reach.top(), layer.tile.y));
    let mut at = Vec::new();
    let mut y = y0;
    while y < reach.bottom() {
        let mut x = x0;
        while x < reach.right() {
            if x > reach.left() && y > reach.top() {
                at.push(pos2(x, y));
            }
            x += layer.tile.x;
        }
        y += layer.tile.y;
    }
    at
}

/// How much of the magic circle (its 100 × 100 drawing) covers (`x`, `y`), a pixel `px` across.
pub fn circle_ink(x: f32, y: f32, px: f32) -> f32 {
    let p = pos2(x, y);
    let mut d_thin = f32::INFINITY;
    for r in [47.0, 41.0, 22.0] {
        d_thin = d_thin.min((p.distance(pos2(50.0, 50.0)) - r).abs());
    }
    for w in STAR.windows(2) {
        d_thin = d_thin.min(to_segment(p, w[0], w[1]));
    }
    // The ticks are 1.4 wide with square ends (stroke-linecap: butt).
    let tick = TICKS.iter().map(|&(a, b)| butt(p, a, b, 0.7)).fold(f32::NEG_INFINITY, f32::max);
    coverage(0.4 - d_thin, px).max(coverage(tick, px))
}

/// The pentagram (M50 9 L74 83 L11 37 L89 37 L26 83 Z) and the eight ticks round the circle.
const STAR: [Pos2; 6] = [pos2(50.0, 9.0), pos2(74.0, 83.0), pos2(11.0, 37.0), pos2(89.0, 37.0), pos2(26.0, 83.0), pos2(50.0, 9.0)];
const TICKS: [(Pos2, Pos2); 8] = [
    (pos2(50.0, 3.0), pos2(50.0, 9.0)),
    (pos2(50.0, 91.0), pos2(50.0, 97.0)),
    (pos2(3.0, 50.0), pos2(9.0, 50.0)),
    (pos2(91.0, 50.0), pos2(97.0, 50.0)),
    (pos2(17.0, 17.0), pos2(21.0, 21.0)),
    (pos2(79.0, 79.0), pos2(83.0, 83.0)),
    (pos2(83.0, 17.0), pos2(79.0, 21.0)),
    (pos2(21.0, 79.0), pos2(17.0, 83.0)),
];

/// How far `p` is from the segment `a`–`b`.
fn to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// How far `p` is inside the stroke `a`–`b` `half` either side of it, its ends cut square
/// (negative: outside).
fn butt(p: Pos2, a: Pos2, b: Pos2, half: f32) -> f32 {
    let ab = b - a;
    let length = ab.length().max(1e-6);
    let along = (p - a).dot(ab) / length;
    let across = ((p - a).x * ab.y - (p - a).y * ab.x).abs() / length;
    (half - across).min(along).min(length - along)
}

/// How much of a pixel `px` across is covered by ink reaching `inside` beyond its middle.
fn coverage(inside: f32, px: f32) -> f32 {
    (inside / px + 0.5).clamp(0.0, 1.0)
}

/// The shield's outline (M30 2 L57 10 V34 C57 52 44 63 30 68 C16 63 3 52 3 34 V10 Z), its curves
/// in 16 steps each.
fn shield() -> Vec<Pos2> {
    let cubic = |a: Pos2, b: Pos2, c: Pos2, d: Pos2, t: f32| {
        let u = 1.0 - t;
        (a.to_vec2() * (u * u * u) + b.to_vec2() * (3.0 * u * u * t) + c.to_vec2() * (3.0 * u * t * t) + d.to_vec2() * (t * t * t)).to_pos2()
    };
    let mut points = vec![pos2(30.0, 2.0), pos2(57.0, 10.0), pos2(57.0, 34.0)];
    points.extend((1..=16).map(|i| cubic(pos2(57.0, 34.0), pos2(57.0, 52.0), pos2(44.0, 63.0), pos2(30.0, 68.0), i as f32 / 16.0)));
    points.extend((1..=16).map(|i| cubic(pos2(30.0, 68.0), pos2(16.0, 63.0), pos2(3.0, 52.0), pos2(3.0, 34.0), i as f32 / 16.0)));
    points.extend([pos2(3.0, 10.0), pos2(30.0, 2.0)]);
    points
}

/// The crest's colour at (`x`, `y`) of its 60 × 70 drawing, a pixel `px` across.
pub fn crest_pixel(x: f32, y: f32, px: f32) -> Color32 {
    let p = pos2(x, y);
    // Made once: the picture asks for every one of its pixels.
    static OUTLINE: std::sync::LazyLock<Vec<Pos2>> = std::sync::LazyLock::new(shield);
    let outline: &[Pos2] = &OUTLINE;
    // Inside the shield: a ray to the right crosses its outline an odd number of times.
    let crossings = outline.windows(2).filter(|w| (w[0].y > y) != (w[1].y > y) && x < w[0].x + (y - w[0].y) / (w[1].y - w[0].y) * (w[1].x - w[0].x)).count();
    let edge = outline.windows(2).map(|w| to_segment(p, w[0], w[1])).fold(f32::INFINITY, f32::min);
    let fill = coverage(if crossings % 2 == 1 { edge } else { -edge }, px);
    let stroke = coverage(1.25 - edge, px);
    // The cross: 4 wide, its ends cut square (M30 12 V58 M14 30 H46).
    let bar = |r: Rect| {
        let d = vec2((r.left() - x).max(x - r.right()), (r.top() - y).max(y - r.bottom()));
        let outside = if d.x > 0.0 || d.y > 0.0 { vec2(d.x.max(0.0), d.y.max(0.0)).length() } else { d.x.max(d.y) };
        coverage(-outside, px)
    };
    let cross = bar(Rect::from_min_max(pos2(28.0, 12.0), pos2(32.0, 58.0))).max(bar(Rect::from_min_max(pos2(14.0, 28.0), pos2(46.0, 32.0))));
    let gold = 1.0 - (1.0 - stroke) * (1.0 - cross);
    let alpha = gold + fill * (1.0 - gold);
    if alpha <= 0.0 {
        return Color32::TRANSPARENT;
    }
    let channel = |g: u8, n: u8| ((g as f32 * gold + n as f32 * fill * (1.0 - gold)) / alpha).round() as u8;
    Color32::from_rgba_unmultiplied(channel(CREST_GOLD.r(), CREST_FILL.r()), channel(CREST_GOLD.g(), CREST_FILL.g()), channel(CREST_GOLD.b(), CREST_FILL.b()), (alpha * 255.0).round() as u8)
}

/// The crest's navy and gold.
pub const CREST_FILL: Color32 = Color32::from_rgb(0x24, 0x34, 0x57);
pub const CREST_GOLD: Color32 = Color32::from_rgb(0xe3, 0xb9, 0x3c);

// ---- The player and the lyrics ----

/// --horizon's start (it ends in the accent): the accent mixed 55 % into gold.
pub fn horizon_from(accent: Color32) -> Color32 {
    mix(accent, 0.55, hex(0xd9b45a))
}

/// --backdrop: behind a dialog (brown at 40 %; black at 55 % at night).
pub fn backdrop(dark: bool) -> Color32 {
    if dark { rgba(0, 0, 0, 0.55) } else { rgba(30, 18, 8, 0.4) }
}

/// --menu-shadow, under menus and dialogs (0 10 26 brown at 18 %; 0 10 30 black at 60 % at night).
pub fn menu_shadow(dark: bool) -> egui::epaint::Shadow {
    let (blur, color) = if dark { (30, rgba(0, 0, 0, 0.6)) } else { (26, rgba(40, 24, 10, 0.18)) };
    egui::epaint::Shadow { offset: [0, 10], blur, spread: 0, color }
}

/// The parchment scroll's rollers (.lv-glass: 16-point bands top and bottom) and their colour.
pub fn rollers(pane: Rect) -> [Rect; 2] {
    [Rect::from_min_max(pane.min, pos2(pane.right(), pane.top() + 16.0)), Rect::from_min_max(pos2(pane.left(), pane.bottom() - 16.0), pane.max)]
}

pub fn roller_color(surface: Color32) -> Color32 {
    mix(surface, 0.7, hex(0x8a5a33))
}

// ---- Painting ----

/// A box shadow (CSS `0 y blur color`) under `rect` with corners `radius` round.
fn shade(painter: &egui::Painter, rect: Rect, radius: f32, y: f32, blur: f32, color: Color32) {
    let shadow = egui::epaint::Shadow { offset: [0, y.round() as i8], blur: blur.round() as u8, spread: 0, color };
    painter.add(shadow.as_shape(rect, radius.min(255.0)));
}

/// A texture made once and kept (by `name`, at the window's pixel density): `size` points of
/// `pixel` (a pixel's middle, in points, and its size, to its colour).
fn kept_texture(ctx: &egui::Context, name: &str, size: egui::Vec2, options: egui::TextureOptions, pixel: impl Fn(f32, f32, f32) -> Color32) -> egui::TextureHandle {
    let scale = ctx.pixels_per_point().max(1.0);
    let id = egui::Id::unique(("konosuba-texture", name, scale.to_bits()));
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    let (w, h) = ((size.x * scale).ceil() as usize, (size.y * scale).ceil() as usize);
    // Each pixel's share of the `size` points, so the picture spans exactly them.
    let (sx, sy) = (size.x / w as f32, size.y / h as f32);
    let pixels = (0..w * h).map(|i| pixel(((i % w) as f32 + 0.5) * sx, ((i / w) as f32 + 0.5) * sy, sx.max(sy))).collect();
    let texture = ctx.load_texture(name, egui::ColorImage::new([w, h], pixels), options);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

/// The oak over `rect`: its gradient, then its rings (from the bottom) and grain (from the left)
/// from one small tile made once for day or night and repeated.
pub fn paint_wood(ui: &egui::Ui, painter: &egui::Painter, rect: Rect, w: &Wood) {
    crate::looks::studio::gradient(painter, rect, &[(0.0, w.top), (1.0, w.bottom)], true);
    let night = w.rings > 0.1;
    let options = egui::TextureOptions { wrap_mode: egui::TextureWrapMode::Repeat, ..egui::TextureOptions::LINEAR };
    let wood = *w;
    let texture = kept_texture(ui.ctx(), if night { "konosuba-grain-night" } else { "konosuba-grain-day" }, vec2(GRAIN_EVERY, RING_EVERY), options, move |x, y, _| {
        // The tile's rows run down from a ring's top: `up` from the wood's bottom.
        let up = (RING_EVERY - y).rem_euclid(RING_EVERY);
        Color32::from_black_alpha((grain_alpha(&wood, x, up) * 255.0).round() as u8)
    });
    let uv = Rect::from_min_max(pos2(0.0, (rect.top() - rect.bottom()) / RING_EVERY), pos2(rect.width() / GRAIN_EVERY, 0.0));
    painter.image(texture.id(), rect, uv, Color32::WHITE);
}

/// The guild's 3-point dark border along one side of `rect` (`side`: 0 top, 1 right, 2 bottom).
pub fn paint_edge(painter: &egui::Painter, rect: Rect, side: u8) {
    let band = match side {
        0 => Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + EDGE)),
        1 => Rect::from_min_max(pos2(rect.right() - EDGE, rect.top()), rect.max),
        _ => Rect::from_min_max(pos2(rect.left(), rect.bottom() - EDGE), rect.max),
    };
    painter.rect_filled(band, 0.0, EDGE_COLOR);
}

/// A signboard's name (14 points of the record font; the chosen one at 600).
pub fn sign_galley(painter: &egui::Painter, label: &str, selected: bool) -> std::sync::Arc<egui::Galley> {
    let family = if selected { crate::fonts::record() } else { crate::fonts::record_text() };
    painter.layout_no_wrap(label.to_string(), egui::FontId::new(14.0, family), Color32::PLACEHOLDER)
}

/// A tab as a signboard on the sign board (.tabs [role=tab], wide): 32 tall, 6 below its place,
/// hanging from two dotted chains; the board light and faint with a dark rim, its name in the
/// wood's colour (white hovered); the chosen one in the accent with the on-accent colour and a
/// shadow. The board and its chains answer.
pub fn signboard(ui: &mut egui::Ui, t: &Tokens, w: &Wood, label: &str, selected: bool) -> egui::Response {
    let galley = sign_galley(ui.painter(), label, selected);
    let (slot, _) = ui.allocate_exact_size(vec2(sign_width(galley.size().x), SIGN + SIGN_DROP), egui::Sense::hover());
    let sign = Rect::from_min_max(pos2(slot.left(), slot.bottom() - SIGN), slot.max);
    let reach = chains(sign).iter().fold(sign, |r, c| r.union(*c));
    let id = ui.scope_id().with(("konosuba-sign", label));
    let mut response = ui.interact(reach, id, egui::Sense::click());
    crate::looks::future::trim(&mut response, |p| inside_signboard(sign, p));
    let painter = ui.painter();
    if selected {
        shade(painter, sign, 3.0, 3.0, 6.0, rgba(0, 0, 0, 0.35));
    }
    painter.rect(sign, 3.0, if selected { t.accent } else { rgba(253, 243, 226, 0.12) }, egui::Stroke::new(1.0, EDGE_COLOR), egui::StrokeKind::Inside);
    for chain in chains(sign) {
        for dot in chain_dots(chain) {
            painter.circle_filled(dot, 1.0, rgba(253, 243, 226, 0.7));
        }
    }
    let ink = if selected {
        t.on_accent
    } else if response.hovered() {
        Color32::WHITE
    } else {
        w.on_wood
    };
    painter.galley_with_override_text_color(sign.center() - galley.size() / 2.0, galley, ink);
    response
}

/// The pin at `center` in the accent with its darker rim.
pub fn paint_pin(painter: &egui::Painter, center: Pos2, accent: Color32) {
    let [head, rim] = pin_colors(accent);
    painter.circle_filled(center, 6.75, rim);
    painter.circle_filled(center, 5.25, head);
}

/// The coin at `center`: its ring, then its gold lit from the top left, as one mesh.
pub fn paint_coin(painter: &egui::Painter, center: Pos2) {
    painter.circle_filled(center, COIN / 2.0 + 1.0, COIN_RING);
    let (focus, reach) = coin_focus(center);
    let middle = COIN_STOPS[1].0 * reach;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(focus, coin_color(0.0));
    const RAYS: u32 = 48;
    for i in 0..RAYS {
        let angle = i as f32 / RAYS as f32 * std::f32::consts::TAU;
        let rim = center + vec2(angle.cos(), angle.sin()) * (COIN / 2.0);
        let length = rim.distance(focus);
        let inner = focus + (rim - focus) * (middle.min(length) / length.max(1e-6));
        mesh.colored_vertex(inner, coin_color(middle.min(length)));
        mesh.colored_vertex(rim, coin_color(length));
    }
    for i in 0..RAYS {
        let (a, b) = (1 + 2 * i, 1 + 2 * ((i + 1) % RAYS));
        mesh.add_triangle(0, a, b);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(b, a + 1, b + 1);
    }
    painter.add(mesh);
}

/// What a quest notice shows.
pub struct Quest<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub time: &'a str,
    pub playing: bool,
    pub selected: bool,
    pub hovered: bool,
    pub found: bool,
}

/// The notice the reward `time` makes in `row` (the reward's words laid out to measure it).
pub fn notice_in(painter: &egui::Painter, t: &Tokens, row: Rect, time: &str) -> (Notice, [std::sync::Arc<egui::Galley>; 2]) {
    let word = crate::looks::neon::line(painter, "Reward", egui::FontId::new(12.0, crate::fonts::record_text()), 0.0, true, f32::INFINITY);
    let time = crate::looks::neon::line(painter, time, egui::FontId::new(14.0, crate::fonts::still_numbers(t.look)), 0.0, false, f32::INFINITY);
    (notice(row, reward_width(word.size().x, time.size().x)), [word, time])
}

/// A song as a quest notice pinned to the board (konosuba.css .row) in its row: the paper with
/// its shadows (lighter hovered and selected), the pin (the playing one's still bars on it), the
/// title (600, 15 points of the record font), the artist under it, and the reward: "Reward", the
/// length and a coin; the playing notice outlined in the accent. A song not found has its words
/// muted, its title in italics. Gives where each name cut short with … is and its whole words.
pub fn paint_notice(painter: &egui::Painter, row: Rect, t: &Tokens, q: &Quest) -> Vec<(Rect, String)> {
    let (n, [word, time]) = notice_in(painter, t, row, q.time);
    let card = n.card;
    shade(painter, card, 2.0, 6.0, 12.0, rgba(0, 0, 0, 0.18));
    painter.rect_filled(card.translate(vec2(0.0, 2.0)), 2.0, rgba(0, 0, 0, 0.12));
    painter.rect_filled(card, 2.0, notice_fill(t, q.selected, q.hovered));
    if q.playing {
        painter.rect_stroke(card, 2.0, egui::Stroke::new(2.0, t.accent), egui::StrokeKind::Inside);
    }
    paint_pin(painter, n.pin, t.accent);
    if q.playing {
        // The bars stand on the pin, at the top of its column.
        crate::looks::studio::paint_bars(painter, pos2(n.pin.x, card.top() + 6.0), t.accent);
    }
    let mut cut = Vec::new();
    let ink = if q.found { t.text } else { t.muted };
    let title = crate::looks::neon::line(painter, q.title, egui::FontId::new(15.0, crate::fonts::record()), 0.0, !q.found, n.title.width());
    let at = pos2(n.title.left(), n.title.center().y - title.size().y / 2.0);
    if title.elided {
        cut.push((Rect::from_min_size(at, title.size()), q.title.to_string()));
    }
    painter.galley_with_override_text_color(at, title, ink);
    if !q.artist.is_empty() {
        let artist = crate::looks::neon::line(painter, q.artist, egui::FontId::new(12.5, egui::FontFamily::Proportional), 0.0, false, n.artist.width());
        let at = pos2(n.artist.left(), n.artist.center().y - artist.size().y / 2.0);
        if artist.elided {
            cut.push((Rect::from_min_size(at, artist.size()), q.artist.to_string()));
        }
        painter.galley_with_override_text_color(at, artist, t.muted);
    }
    let middle = card.center().y;
    let x = n.reward.left();
    let after = x + word.size().x + 6.0;
    painter.galley_with_override_text_color(pos2(x, middle - word.size().y / 2.0), word, t.muted);
    painter.galley_with_override_text_color(pos2(after, middle - time.size().y / 2.0), time, t.muted);
    paint_coin(painter, pos2(n.reward.right() - COIN / 2.0, middle));
    cut
}

/// The magic circle's picture (#ff3355 lines, made once).
fn circle_texture(ctx: &egui::Context, stroke: Color32) -> egui::TextureHandle {
    kept_texture(ctx, "konosuba-magic-circle", vec2(340.0, 340.0), egui::TextureOptions::LINEAR, move |x, y, px| {
        let k = 100.0 / 340.0;
        let a = circle_ink(x * k, y * k, px * k);
        Color32::from_rgba_unmultiplied(stroke.r(), stroke.g(), stroke.b(), (a * 255.0).round() as u8)
    })
}

/// The crest's picture (made once).
fn crest_texture(ctx: &egui::Context) -> egui::TextureHandle {
    kept_texture(ctx, "konosuba-crest", vec2(180.0, 210.0), egui::TextureOptions::LINEAR, |x, y, px| crest_pixel(x / 3.0, y / 3.0, px / 3.0))
}

/// The character's motif behind the card (.panel::before, standing still), in the panel's
/// padding box: Megumin's magic circle at 40 %, not turning; Aqua's bubbles at 80 %, not rising;
/// Darkness's shield crest at 35 %.
pub fn paint_motif(ui: &egui::Ui, panel: Rect, t: &Tokens) {
    let area = padding_box(panel);
    let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
    let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
    match motif(t) {
        Motif::MagicCircle { stroke, opacity } => {
            let texture = circle_texture(ui.ctx(), stroke);
            painter.image(texture.id(), magic_circle(panel), whole, Color32::WHITE.gamma_multiply(opacity));
        }
        Motif::Bubbles { layers, opacity } => {
            for layer in &layers {
                let color = layer.color.gamma_multiply(opacity);
                // The circle solid to `radius`, fading out by `fade`: its middle edge, smoothed.
                for at in bubbles(area, layer) {
                    painter.circle_filled(at, (layer.radius + layer.fade) / 2.0, color);
                }
            }
        }
        Motif::Crest { opacity, .. } => {
            let texture = crest_texture(ui.ctx());
            painter.image(texture.id(), crest(panel), whole, Color32::WHITE.gamma_multiply(opacity));
        }
    }
}

/// `rect` with corners `radius` round, filled with a linear gradient from `from` to `to` at
/// `degrees` (CSS: 0deg up, clockwise), as one mesh.
fn angled(painter: &egui::Painter, rect: Rect, radius: f32, degrees: f32, from: Color32, to: Color32) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let dir = vec2(sin, -cos);
    let length = (rect.width() * sin).abs() + (rect.height() * cos).abs();
    let at = |p: Pos2| crate::theme::mix(to, ((p - rect.center()).dot(dir) / length + 0.5).clamp(0.0, 1.0), from);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), at(rect.center()));
    let outline = crate::looks::neon::contour(rect, radius, 6);
    for p in &outline {
        mesh.colored_vertex(*p, at(*p));
    }
    let n = outline.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(mesh);
}

/// What the card shows.
pub struct Playing<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub loaded: bool,
    pub cover: Option<&'a egui::TextureHandle>,
    pub progress: f32,
}

/// A line of the card: `label` in italics (12 points of the record font, muted), then `text`.
fn card_line(painter: &egui::Painter, label: &str, text: &str, size: f32, label_color: Color32, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    if !label.is_empty() {
        job.append(label, 0.0, egui::TextFormat { font_id: egui::FontId::new(12.0, crate::fonts::record_text()), color: label_color, italics: true, ..Default::default() });
    }
    // A hair more than the space: the italics lean into it.
    job.append(text, if label.is_empty() { 0.0 } else { 2.0 }, egui::TextFormat { font_id: egui::FontId::new(size, egui::FontFamily::Proportional), color, ..Default::default() });
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    painter.layout_job(job)
}

/// The adventurer card (.np, wide) in the panel: its shadow, the surface (Darkness: steel, riveted
/// at its corners), the progress bar along its bottom, the accent's double border, the cover
/// ringed in the accent (else the note), the title (19 points of the record font; "No quest
/// accepted" in italics with nothing loaded), "Party" the artist, "Guild" the album and the
/// character's class. The cover opens the lyrics view (true); names cut short show whole on hover.
pub fn paint_card(ui: &mut egui::Ui, t: &Tokens, panel: Rect, song: &Playing) -> bool {
    let c = card(panel);
    let painter = ui.painter().clone();
    shade(&painter, c.rect, 10.0, 10.0, 24.0, rgba(0, 0, 0, 0.35));
    let m = motif(t);
    match m {
        Motif::Crest { card, .. } => angled(&painter, c.rect, 10.0, 160.0, card[0], card[1]),
        _ => {
            painter.rect_filled(c.rect, 10.0, t.surface);
        }
    }
    if let Motif::Crest { rivet: [light, dark], .. } = m {
        for at in c.rivets {
            painter.circle_filled(at, 3.25, dark);
            painter.circle_filled(at, 2.25, light);
        }
    }
    painter.rect_filled(c.track, 0.0, t.line);
    let played = c.track.with_max_x(c.track.left() + c.track.width() * song.progress.clamp(0.0, 1.0));
    painter.rect_filled(played, 0.0, t.accent);
    // A 3-point double border: two lines of 1 with 1 between.
    painter.rect_stroke(c.rect, 10.0, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
    painter.rect_stroke(c.rect.shrink(2.0), 8.0, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
    // The cover, ringed 2 in the accent; it and its ring open the lyrics view.
    let ring = c.cover.expand(2.0);
    painter.rect_filled(ring, 8.0, t.accent);
    match song.cover {
        Some(texture) => {
            let uv = crate::app::cover_uv(texture.size_vec2(), c.cover.size());
            painter.add(egui::epaint::RectShape::filled(c.cover, 6.0, Color32::WHITE).with_texture(texture.id(), uv));
        }
        None => {
            painter.rect_filled(c.cover, 6.0, t.raised);
            crate::ui::icons::paint(&painter, crate::ui::icons::Icon::Note, Rect::from_center_size(c.cover.center(), vec2(56.0, 56.0)), t.muted);
        }
    }
    let mut response = ui.interact(ring, ui.scope_id().with("konosuba-cover"), egui::Sense::click());
    crate::looks::future::trim(&mut response, |p| crate::looks::neon::inside_rounded(ring, 8.0, p));
    let open = response.clicked();
    if response.hovered() {
        response.on_hover_text("Full-window lyrics (L)");
    }
    let words = painter.with_clip_rect(Rect::from_x_y_ranges(c.text, c.rect.y_range()).intersect(painter.clip_rect()));
    let width = c.text.span();
    let place = |line: egui::Rangef, height: f32, galley: &egui::Galley| pos2(c.text.min, line.min + (height - galley.size().y) / 2.0);
    let (title, title_text) = if song.loaded {
        (crate::looks::neon::line(&painter, song.title, egui::FontId::new(19.0, crate::fonts::record()), 0.0, false, width), song.title)
    } else {
        (crate::looks::neon::line(&painter, "No quest accepted", egui::FontId::new(18.0, crate::fonts::record_text()), 0.0, true, width), "")
    };
    let at = place(c.lines[0], CARD_LINES[0], &title);
    crate::looks::dj::whole_on_hover(ui, &title, at, title_text, "konosuba-title");
    words.galley_with_override_text_color(at, title, t.text);
    let label = |text: &'static str| if song.loaded { text } else { "" };
    for (i, (prefix, text, color, id)) in [(label("Party "), song.artist, t.text, "konosuba-artist"), (label("Guild "), song.album, t.muted, "konosuba-album")].into_iter().enumerate() {
        if text.is_empty() && prefix.is_empty() {
            continue;
        }
        let galley = card_line(&painter, prefix, text, 13.0, t.muted, color, width);
        let at = place(c.lines[1 + i], CARD_LINES[1 + i], &galley);
        crate::looks::dj::whole_on_hover(ui, &galley, at, text, id);
        words.galley(at, galley, color);
    }
    let mut job = egui::text::LayoutJob::single_section(format!("Class {}", class_name(t.character)), egui::TextFormat { font_id: egui::FontId::new(12.0, crate::fonts::record_text()), color: t.text, italics: true, ..Default::default() });
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    let galley = painter.layout_job(job);
    words.galley(place(c.lines[3], CARD_LINES[3], &galley), galley, t.text);
    open
}

/// The quest log's sheet (.upnext, wide): the surface at 90 %, 8 round, with a shadow.
pub fn paint_quest_log(painter: &egui::Painter, rect: Rect, t: &Tokens) {
    shade(painter, rect, 8.0, 8.0, 20.0, rgba(0, 0, 0, 0.3));
    painter.rect_filled(rect, 8.0, t.surface.gamma_multiply(0.9));
}

/// A panel tab (styles.css .panel-tab: 28 tall, padded 0 10, 600 13 points, 6 round): the chosen
/// one raised in the text colour, the others muted (the text colour hovered).
pub fn panel_tab(ui: &mut egui::Ui, t: &Tokens, label: &str, selected: bool) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::new(13.0, crate::fonts::bold()), Color32::PLACEHOLDER);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 20.0, 28.0), egui::Sense::click());
    if selected {
        ui.painter().rect_filled(rect, t.radius, t.raised);
    }
    let ink = if selected || response.hovered() { t.text } else { t.muted };
    ui.painter().galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, ink);
    response
}

/// Play (.play-button: round, 42 across; on the counter in the accent with the on-accent colour,
/// else the text colour with the surface's), 4 % bigger hovered. Only the circle answers.
pub fn play_button(ui: &mut egui::Ui, t: &Tokens, playing: bool, counter: bool) -> bool {
    if !counter {
        return crate::looks::future::play_button(ui, t, playing);
    }
    let (rect, mut response) = ui.allocate_exact_size(vec2(42.0, 42.0), egui::Sense::click());
    let center = rect.center();
    crate::looks::future::trim(&mut response, |p| p.distance(center) <= 21.0);
    let radius = if response.hovered() { 21.0 * 1.04 } else { 21.0 };
    ui.painter().circle_filled(center, radius, t.accent);
    let icon = if playing { crate::ui::icons::Icon::Pause } else { crate::ui::icons::Icon::Play };
    crate::ui::icons::paint(ui.painter(), icon, Rect::from_center_size(center, vec2(22.0, 22.0)), t.on_accent);
    let clicked = response.clicked();
    if response.hovered() {
        response.on_hover_text(if playing { "Pause" } else { "Play" });
    }
    clicked
}

/// The playback line (.horizon): 3 points (5 hovered), the played part showing --horizon (gold
/// into the accent across the whole line), the rest the line colour; the white thumb with a ring
/// of the accent at 40 % on hover. `share`: how far (`None`: nothing to play, a plain line).
pub fn paint_horizon(ui: &egui::Ui, response: &egui::Response, t: &Tokens, share: Option<f32>) {
    let rect = response.rect;
    let painter = ui.painter();
    let Some(share) = share else {
        painter.rect_filled(Rect::from_center_size(rect.center(), vec2(rect.width(), 3.0)), 0.0, t.line);
        return;
    };
    let hot = response.hovered() || response.dragged();
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), if hot { 5.0 } else { 3.0 }));
    let x = crate::looks::neon::thumb_x(rect, 6.5, share);
    let from = horizon_from(t.accent);
    let along = |x: f32| mix(t.accent, ((x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0), from);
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
        painter.circle_filled(at, 6.5 + 3.0, t.accent.gamma_multiply(0.4));
        painter.circle_filled(at, 6.5, Color32::WHITE);
    }
}

/// The lyrics view's parchment scroll (.lv-glass, wide): a deep shadow, the rollers top and
/// bottom (the surface mixed with oak), the surface between them, 14 round.
pub fn paint_scroll(painter: &egui::Painter, pane: Rect, t: &Tokens) {
    shade(painter, pane, 14.0, 24.0, 60.0, rgba(0, 0, 0, 0.45));
    painter.rect_filled(pane, 14.0, roller_color(t.surface));
    let [top, bottom] = rollers(pane);
    painter.rect_filled(Rect::from_min_max(pos2(pane.left(), top.bottom()), pos2(pane.right(), bottom.top())), 0.0, t.surface);
}

/// The view's lines on the scroll (.lv-lines .lyric: 600 26 points of the record font, those not
/// sung at 45 %, the sung one in the accent).
pub fn view_lyrics(t: &Tokens) -> crate::ui::lyrics::Size {
    crate::ui::lyrics::Size { text: 26.0, gap: 9.0, rest: 0.45, after: 0.45, sung: Some(t.accent), pencil: false, face: crate::ui::lyrics::Face::Record, upper: false, tube: false, band: false, tints: None, bubbles: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_backend::settings::{Accent, Appearance, Look};

    fn konosuba(character: Character, dark: bool) -> Tokens {
        crate::theme::tokens_of(Appearance { look: Look::Konosuba, character, accent: Accent::Own, ..Default::default() }, dark)
    }

    #[test]
    fn the_guild_is_konosuba_from_981_points() {
        let t = konosuba(Character::Megumin, false);
        assert!(in_guild_at(&t, vec2(981.0, 520.0)));
        assert!(!in_guild_at(&t, vec2(980.0, 900.0)));
        assert!(!in_guild_at(&crate::theme::tokens(Look::Vinyl, false, Accent::Own), vec2(1573.0, 960.0)));
    }

    #[test]
    fn the_guild_has_the_wall_on_the_left() {
        let g = guild(Rect::from_min_size(Pos2::ZERO, vec2(1180.0, 636.0)));
        assert_eq!(g.top, Rect::from_min_max(pos2(0.0, 0.0), pos2(1180.0, 56.0)));
        assert_eq!(g.panel, Rect::from_min_max(pos2(0.0, 56.0), pos2(360.0, 636.0)));
        assert_eq!(g.library, Rect::from_min_max(pos2(360.0, 56.0), pos2(1180.0, 636.0)));
    }

    #[test]
    fn the_oak_matches_the_css() {
        let day = wood(false);
        assert_eq!((day.top, day.bottom, day.rings, day.grain), (hex(0x8a5a33), hex(0x6e4526), 0.08, 0.05));
        assert_eq!((day.on_wood, day.on_wood_muted), (hex(0xfdf3e2), hex(0xf0d9b6)));
        let night = wood(true);
        assert_eq!((night.top, night.bottom, night.rings, night.grain), (hex(0x3e2918), hex(0x2a1b0f), 0.18, 0.1));
        assert_eq!((night.on_wood, night.on_wood_muted), (hex(0xfdf3e2), hex(0xe2cba8)));
        for character in [Character::Megumin, Character::Aqua, Character::Darkness] {
            assert_eq!(wood(konosuba(character, true).dark), night, "the same oak for every character");
        }
    }

    #[test]
    fn the_grain_is_rings_from_the_bottom_and_lines_from_the_left() {
        let w = wood(false);
        let both = 1.0 - (1.0 - 0.08) * (1.0 - 0.05);
        assert!((grain_alpha(&w, 0.5, 1.0) - both).abs() < 1e-6);
        assert!((grain_alpha(&w, 5.0, 1.0) - 0.08).abs() < 1e-6, "a ring");
        assert!((grain_alpha(&w, 0.5, 10.0) - 0.05).abs() < 1e-6, "a grain line");
        assert_eq!(grain_alpha(&w, 5.0, 10.0), 0.0);
        assert!((grain_alpha(&w, 13.5, 47.0) - both).abs() < 1e-6, "they repeat");
        assert_eq!(grain_alpha(&w, 1.0, 2.0), 0.0, "1 and 2 wide");
    }

    #[test]
    fn text_on_the_wood_is_light() {
        let t = konosuba(Character::Aqua, false);
        let w = wood(false);
        let bar = bar_tokens(&t, &w);
        assert_eq!((bar.text, bar.muted, bar.raised), (hex(0xfdf3e2), hex(0xf0d9b6), rgba(255, 245, 225, 0.14)));
        assert_eq!((bar.accent, bar.surface), (t.accent, t.surface));
        let counter = counter_tokens(&t, &w);
        assert_eq!((counter.text, counter.muted, counter.line, counter.raised), (hex(0xfdf3e2), hex(0xf0d9b6), rgba(253, 243, 226, 0.3), rgba(253, 243, 226, 0.14)));
        let board = board_tokens(&t);
        assert_eq!((board.line, board.text), (rgba(0, 0, 0, 0.25), t.text), "the board's text stays the look's (konosuba.css .library)");
    }

    #[test]
    fn signboards_hang_from_two_chains() {
        assert_eq!(sign_width(50.0), 76.0);
        let sign = Rect::from_min_max(pos2(100.0, 15.0), pos2(200.0, 47.0));
        let [left, right] = chains(sign);
        let k = 0.18 * 98.0;
        assert!((left.left() - (101.0 + k)).abs() < 1e-4 && (left.width() - 2.0).abs() < 1e-4, "{left:?}");
        assert!((right.right() - (199.0 - k)).abs() < 1e-4 && (right.width() - 2.0).abs() < 1e-4, "{right:?}");
        assert_eq!((left.top(), left.bottom()), (8.0, 16.0), "8 tall above the padding box");
        let dots = chain_dots(left);
        assert_eq!(dots.map(|d| d.y), [9.0, 12.0, 15.0]);
        assert!(dots.iter().all(|d| (d.x - left.center().x).abs() < 1e-4));
        assert!(inside_signboard(sign, pos2(150.0, 30.0)));
        assert!(!inside_signboard(sign, pos2(100.2, 15.2)), "its corners are round");
        assert!(inside_signboard(sign, pos2(left.center().x, 10.0)), "a chain answers too");
        assert!(!inside_signboard(sign, pos2(150.0, 10.0)), "between the chains, nothing");
    }

    #[test]
    fn a_notice_has_its_pin_words_and_reward() {
        assert_eq!(reward_width(45.0, 30.0), 45.0 + 6.0 + 30.0 + 6.0 + 13.0);
        let n = notice(Rect::from_min_max(pos2(0.0, 0.0), pos2(500.0, 64.0)), 100.0);
        assert_eq!(n.card, Rect::from_min_max(pos2(0.0, 0.0), pos2(500.0, 56.0)));
        assert!((n.pin - pos2(20.0, 16.8)).length() < 1e-4, "the middle of its 40, 30 % down");
        assert_eq!(n.reward, Rect::from_min_max(pos2(384.0, 0.0), pos2(484.0, 56.0)), "16 in from the right");
        assert_eq!((n.title.left(), n.title.right()), (50.0, 374.0), "10 after the pin's column, 10 before the reward");
        assert_eq!((n.title.bottom(), n.artist.top()), (28.0, 28.0), "either side of the middle");
        assert!((n.title.height() - TITLE_LINE).abs() < 1e-4 && (n.artist.height() - ARTIST_LINE).abs() < 1e-4);
        assert!(inside_notice(&n, pos2(250.0, 30.0)));
        assert!(!inside_notice(&n, pos2(250.0, 60.0)), "the gap under it answers nothing");
        assert!(!inside_notice(&n, pos2(0.1, 0.1)), "2 round");
        let short = notice(Rect::from_min_max(pos2(0.0, 0.0), pos2(120.0, 64.0)), 100.0);
        assert!(short.title.width() >= 0.0, "never less than nothing");
    }

    #[test]
    fn notices_lighten_with_the_accent_and_pins_are_the_accent() {
        let t = konosuba(Character::Megumin, false);
        assert_eq!(notice_fill(&t, false, false), t.surface);
        assert_eq!(notice_fill(&t, false, true), mix(t.accent, 0.06, t.surface));
        assert_eq!(notice_fill(&t, true, true), mix(t.accent, 0.14, t.surface));
        assert_eq!(pin_colors(hex(0xa3122a)), [hex(0xa3122a), Color32::from_rgb(98, 11, 25)]);
    }

    #[test]
    fn the_coin_is_lit_from_its_top_left() {
        let (focus, reach) = coin_focus(pos2(100.0, 100.0));
        assert!((focus - pos2(100.0 - 1.95, 100.0 - 1.95)).length() < 1e-4);
        assert!((reach - 8.45 * std::f32::consts::SQRT_2).abs() < 1e-3, "to the far corner: {reach}");
        assert_eq!(coin_color(0.0), hex(0xfff3b0));
        assert_eq!(coin_color(0.55 * reach), hex(0xe0b02c));
        assert_eq!(coin_color(reach + 3.0), hex(0x9a7210));
        assert_eq!(coin_color(0.275 * reach), mix(hex(0xfff3b0), 0.5, hex(0xe0b02c)));
    }

    #[test]
    fn the_cards_rows_share_the_covers_height() {
        let rows = grid_rows(0.0, [10.0, 10.0, 10.0, 10.0], 2.0, 104.0);
        let extra = (104.0 - 46.0) / 4.0;
        assert_eq!(rows[0], egui::Rangef::new(0.0, 10.0 + extra));
        assert_eq!(rows[1].min, rows[0].max + 2.0);
        assert!((rows[3].max - 104.0).abs() < 1e-4);
        let tall = grid_rows(5.0, [40.0, 40.0, 40.0, 40.0], 2.0, 104.0);
        assert_eq!(tall[3], egui::Rangef::new(5.0 + 126.0, 5.0 + 166.0), "taller words need no more room");
    }

    #[test]
    fn the_card_hangs_on_the_wall() {
        let panel = Rect::from_min_max(pos2(0.0, 56.0), pos2(360.0, 636.0));
        let c = card(panel);
        assert_eq!(c.rect, Rect::from_min_max(pos2(16.0, 72.0), pos2(341.0, 222.0)), "16 in, 150 tall");
        assert_eq!(c.cover, Rect::from_min_size(pos2(33.0, 87.0), vec2(104.0, 104.0)));
        assert_eq!(c.text, egui::Rangef::new(151.0, 324.0));
        assert_eq!(c.lines[0].min, 87.0);
        assert!((c.lines[3].max - 191.0).abs() < 1e-3);
        assert_eq!(c.track, Rect::from_min_max(pos2(33.0, 201.0), pos2(324.0, 207.0)));
        assert_eq!(c.rivets, [pos2(29.0, 85.0), pos2(328.0, 85.0), pos2(29.0, 209.0), pos2(328.0, 209.0)]);
        assert_eq!(quest_log(panel, &c), Rect::from_min_max(pos2(16.0, 236.0), pos2(341.0, 620.0)));
    }

    #[test]
    fn each_character_has_a_class() {
        assert_eq!(class_name(Character::Megumin), "Arch Wizard");
        assert_eq!(class_name(Character::Aqua), "Arch Priest");
        assert_eq!(class_name(Character::Darkness), "Crusader");
    }

    #[test]
    fn each_characters_motif_has_her_colours_light_and_dark() {
        for dark in [false, true] {
            assert_eq!(motif(&konosuba(Character::Megumin, dark)), Motif::MagicCircle { stroke: hex(0xff3355), opacity: 0.4 });
            let Motif::Bubbles { layers, opacity } = motif(&konosuba(Character::Aqua, dark)) else { panic!("Aqua has bubbles") };
            assert_eq!(opacity, 0.8);
            assert_eq!(layers[0], Bubbles { color: rgba(255, 255, 255, 0.55), radius: 3.0, fade: 4.0, tile: vec2(70.0, 90.0), x: 0.12, y: 0.0 });
            assert_eq!(layers[1], Bubbles { color: rgba(170, 225, 255, 0.5), radius: 5.0, fade: 6.0, tile: vec2(110.0, 130.0), x: 0.6, y: 20.0 });
            assert_eq!(layers[2], Bubbles { color: rgba(255, 255, 255, 0.4), radius: 2.0, fade: 3.0, tile: vec2(50.0, 70.0), x: 0.35, y: 40.0 });
        }
        // Darkness: the crest the same by day and night; her card's steel from the surface.
        let day = motif(&konosuba(Character::Darkness, false));
        assert_eq!(day, Motif::Crest { fill: hex(0x243457), stroke: hex(0xe3b93c), opacity: 0.35, rivet: [hex(0xc9ced8), hex(0x6c7486)], card: [Color32::from_rgb(249, 249, 251), hex(0xf8f9fb)] });
        let Motif::Crest { card, .. } = motif(&konosuba(Character::Darkness, true)) else { panic!("Darkness has a crest") };
        assert_eq!(card, [Color32::from_rgb(36, 44, 63), hex(0x111a2e)]);
    }

    #[test]
    fn the_motifs_stand_behind_the_card() {
        let panel = Rect::from_min_max(pos2(0.0, 56.0), pos2(360.0, 636.0));
        assert_eq!(padding_box(panel), Rect::from_min_max(pos2(0.0, 56.0), pos2(357.0, 636.0)));
        assert_eq!(magic_circle(panel), Rect::from_min_max(pos2(8.5, 16.0), pos2(348.5, 356.0)));
        assert_eq!(crest(panel), Rect::from_min_max(pos2(88.5, 62.0), pos2(268.5, 272.0)));
    }

    #[test]
    fn bubbles_repeat_across_the_wall() {
        let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(357.0, 580.0));
        let layer = Bubbles { color: Color32::WHITE, radius: 3.0, fade: 4.0, tile: vec2(70.0, 90.0), x: 0.12, y: 0.0 };
        let at = bubbles(area, &layer);
        let x0 = (357.0 - 70.0) * 0.12 + 35.0;
        assert!(at.iter().any(|p| (p.x - x0).abs() < 1e-3 && (p.y - 45.0).abs() < 1e-3), "the first tile's middle");
        assert!(at.iter().any(|p| (p.x - (x0 - 70.0)).abs() < 1e-3), "a bubble cut by the left edge still shows");
        assert!(at.iter().all(|p| p.y > -4.0 && p.y < 584.0 && p.x > -4.0 && p.x < 361.0), "only those that show");
        let columns = at.iter().filter(|p| (p.y - 45.0).abs() < 1e-3).count();
        assert_eq!(columns, 6);
    }

    #[test]
    fn the_magic_circle_is_rings_a_star_and_ticks() {
        assert_eq!(circle_ink(50.0, 3.0, 0.1), 1.0, "the outer ring and its tick");
        assert_eq!(circle_ink(50.0, 28.0, 0.1), 1.0, "the inner ring");
        assert_eq!(circle_ink(50.0, 37.0, 0.1), 1.0, "the star's crossbar");
        assert_eq!(circle_ink(50.0, 45.0, 0.1), 0.0);
        assert_eq!(circle_ink(50.0, 50.0, 0.1), 0.0);
        assert_eq!(circle_ink(1.0, 1.0, 0.1), 0.0);
        let edge = circle_ink(50.0, 3.0 - 0.4, 0.1);
        assert!(edge > 0.0 && edge < 1.0, "smooth at the stroke's edge: {edge}");
    }

    #[test]
    fn the_crest_is_a_navy_shield_with_a_gold_cross() {
        assert_eq!(crest_pixel(30.0, 35.0, 0.1), CREST_GOLD, "the cross");
        assert_eq!(crest_pixel(20.0, 45.0, 0.1), CREST_FILL, "the shield");
        assert_eq!(crest_pixel(3.0, 20.0, 0.1), CREST_GOLD, "its edge");
        assert_eq!(crest_pixel(30.0, 68.0, 0.1), CREST_GOLD, "its point");
        assert_eq!(crest_pixel(1.0, 1.0, 0.1).a(), 0, "outside");
        assert_eq!(crest_pixel(10.0, 64.0, 0.1).a(), 0, "beside its point");
    }

    #[test]
    fn the_horizon_runs_from_gold_into_the_accent() {
        assert_eq!(horizon_from(hex(0xa3122a)), mix(hex(0xa3122a), 0.55, hex(0xd9b45a)));
    }

    #[test]
    fn dialogs_and_menus_have_the_guilds_shadows() {
        assert_eq!(backdrop(false), rgba(30, 18, 8, 0.4));
        assert_eq!(backdrop(true), rgba(0, 0, 0, 0.55));
        assert_eq!(menu_shadow(false), egui::epaint::Shadow { offset: [0, 10], blur: 26, spread: 0, color: rgba(40, 24, 10, 0.18) });
        assert_eq!(menu_shadow(true), egui::epaint::Shadow { offset: [0, 10], blur: 30, spread: 0, color: rgba(0, 0, 0, 0.6) });
    }

    #[test]
    fn the_scroll_has_rollers_top_and_bottom() {
        let pane = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 300.0));
        assert_eq!(rollers(pane), [Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 16.0)), Rect::from_min_max(pos2(0.0, 284.0), pos2(400.0, 300.0))]);
        assert_eq!(roller_color(hex(0xfbf5e6)), mix(hex(0xfbf5e6), 0.7, hex(0x8a5a33)));
    }
}
