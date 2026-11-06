//! Vinyl (looks/vinyl.css): a listening room. On wide windows the left half is a turntable on a
//! walnut plinth (the playing cover is the record's centre label, the tonearm across the record
//! as far as the song has gone), with a liner-notes booklet (Up next, lyrics) under it; the right
//! half is the crate: tabs as cardboard dividers, albums as sleeves standing in a bin. At every
//! width songs are printed like an LP's back cover, a record peeks out of each album's sleeve and
//! the line being sung is underlined in red pencil. The record stands still (spec §6.2): it
//! doesn't turn, and the tonearm sits where the song was last heard to be.

use eframe::egui::{self, Color32, Pos2, Rect, pos2, vec2};

use crate::theme::{Tokens, hex, mix};

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0).round() as u8)
}

/// The room's own colours, light (paper and walnut) or dark (espresso) (vinyl.css `:root`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub paper: Color32,
    pub cardboard: Color32,
    pub cardboard_front: Color32,
    pub divider_text: Color32,
    /// The walnut: top and bottom of its gradient.
    pub walnut: [Color32; 2],
    /// The walnut's dark grain (a stripe `width` wide every `period`, at 91°) and its light grain
    /// (at 89°, light only).
    pub grain_dark: Stripes,
    pub grain_light: Option<Stripes>,
    /// The walnut's own colour, where a plain colour stands in for it.
    pub walnut_color: Color32,
    pub on_wood: Color32,
    pub on_wood_muted: Color32,
    /// The paper's grain: a dot every 3 points.
    pub grain: Color32,
    /// A record's edge, picked out on espresso.
    pub disc_rim: Option<Color32>,
    /// The shop sign (the top bar on wide windows): top to bottom.
    pub sign: [Color32; 2],
    /// The playback line's gradient starts here and ends in the accent.
    pub horizon: Color32,
    pub thumb: Color32,
}

/// Stripes across the wood: `color`, `width` wide, one every `period`, at `degrees`
/// (repeating-linear-gradient's angle).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stripes {
    pub color: Color32,
    pub width: f32,
    pub period: f32,
    pub degrees: f32,
}

pub fn room(dark: bool) -> Room {

    let paper = hex(if dark { 0x261d15 } else { 0xfdf9f0 });
    let cardboard = hex(if dark { 0x6e5236 } else { 0xc9a77a });
    let common = Room {
        paper,
        cardboard,
        cardboard_front: hex(0xdcc09a),
        divider_text: hex(0x2a1f17),
        walnut: [hex(0x6a4329), hex(0x4a2c19)],
        grain_dark: Stripes { color: rgba(0, 0, 0, 0.07), width: 2.0, period: 11.0, degrees: 91.0 },
        grain_light: Some(Stripes { color: rgba(255, 220, 170, 0.04), width: 1.0, period: 17.0, degrees: 89.0 }),
        walnut_color: hex(0x5a3822),
        on_wood: hex(0xfbf1e0),
        on_wood_muted: hex(0xe2cba8),
        grain: rgba(80, 50, 20, 0.05),
        disc_rim: None,
        sign: [mix(paper, 0.7, cardboard), paper],
        horizon: hex(0xc9a46a),
        thumb: hex(0xfffaf2),
    };
    if !dark {
        return common;
    }
    Room {
        cardboard_front: hex(0x7f6040),
        divider_text: hex(0xf3e9da),
        walnut: [hex(0x3b2617), hex(0x26180e)],
        grain_dark: Stripes { color: rgba(0, 0, 0, 0.12), ..common.grain_dark },
        grain_light: None,
        walnut_color: hex(0x301f13),
        grain: rgba(255, 230, 190, 0.03),
        disc_rim: Some(rgba(255, 240, 220, 0.14)),
        horizon: hex(0x8a6a3a),
        thumb: hex(0xf3e9da),
        ..common
    }
}

/// The red pencil the playing song and the sung line are underlined with.
pub const PENCIL: Color32 = Color32::from_rgb(0xb8, 0x32, 0x2a);
/// The start/stop button: its face, hovered, and its edge.
pub const PLAY: [Color32; 3] = [Color32::from_rgb(0xb8, 0x32, 0x2a), Color32::from_rgb(0xc9, 0x3a, 0x31), Color32::from_rgb(0x6e, 0x1d, 0x17)];
/// The shop sign's edge.
pub const SIGN_EDGE: Color32 = Color32::from_rgb(0x4a, 0x2c, 0x19);

/// vinyl.css's breakpoint: the listening room from 980 points.
pub const WIDE: f32 = 980.0;
/// The top bar's height and the plinth's (the player) in the room.
pub const TOP: f32 = 52.0;
pub const PLINTH: f32 = 80.0;
/// The cardboard band at the top of the crate, where the dividers stand.
pub const BAND: f32 = 40.0;

/// Whether the window is the listening room: Vinyl, 980 points wide or more.
pub fn in_room_at(t: &Tokens, width: f32) -> bool {

    t.look == music_backend::settings::Look::Vinyl && width >= WIDE
}

pub fn in_room(t: &Tokens, ctx: &egui::Context) -> bool {
    in_room_at(t, ctx.viewport_rect().width())
}

/// Where the room's parts go in `area` (the window above the plinth): the top bar along the top,
/// the turntable in the left 46 %, the crate on the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listening {
    pub top: Rect,
    pub panel: Rect,
    pub library: Rect,
}

pub fn listening(area: Rect) -> Listening {

    let middle = area.top() + TOP;
    let split = area.left() + area.width() * 0.46;
    Listening {
        top: Rect::from_min_max(area.min, pos2(area.right(), middle)),
        panel: Rect::from_min_max(pos2(area.left(), middle), pos2(split, area.bottom())),
        library: Rect::from_min_max(pos2(split, middle), area.max),
    }
}

/// The room the names under the record take: 16 above the title, the title, the artist and the album.
pub const NAMES: f32 = 16.0 + 30.0 + 2.0 + 20.0 + 20.0;

/// The turntable in the panel: the record (its centre and radius), the now-playing part (.np:
/// the record and the names) and the tonearm's box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turntable {
    pub center: Pos2,
    pub radius: f32,
    pub np: Rect,
    pub arm: Rect,
}

/// .np (padding 22 24 12): the record `min(68%, 44vh)` across, the names under it; the tonearm in
/// a box 14 down, 6 % in from the right, 22 % wide and `min(48vh, 70%)` tall.
pub fn turntable(panel: Rect, view_height: f32) -> Turntable {

    let across = (0.68 * (panel.width() - 48.0)).min(0.44 * view_height);
    let radius = across / 2.0;
    let center = pos2(panel.center().x, panel.top() + 22.0 + radius);
    let np = Rect::from_min_size(panel.min, vec2(panel.width(), 22.0 + across + NAMES + 12.0));
    let size = vec2(0.22 * np.width(), (0.48 * view_height).min(0.7 * np.height()));
    let arm = Rect::from_min_size(pos2(np.right() - 0.06 * np.width() - size.x, np.top() + 14.0), size);
    Turntable { center, radius, np, arm }
}

/// The tonearm's angle in degrees, clockwise: off the record at rest (-16°) when no song is
/// loaded, else from the record's edge (8°) to near its label (28°) as the song goes on.
pub fn arm_angle(loaded: bool, progress: f32) -> f32 {

    if loaded { progress.clamp(0.0, 1.0) * 20.0 + 8.0 } else { -16.0 }
}

/// Where point `p` of the tonearm's drawing (its 100×220 viewBox) lands: the drawing fitted into
/// `arm` at its right top, turned `degrees` about the box's 80 %, 10 %.
pub fn arm_point(arm: Rect, degrees: f32, p: Pos2) -> Pos2 {

    let scale = (arm.width() / 100.0).min(arm.height() / 220.0);
    let at = pos2(arm.right() - 100.0 * scale, arm.top()) + p.to_vec2() * scale;
    let pivot = arm.min + vec2(0.8 * arm.width(), 0.1 * arm.height());
    pivot + egui::emath::Rot2::from_angle(degrees.to_radians()) * (at - pivot)
}

/// The tonearm's headshell, in its drawing.
#[cfg(test)]
const HEADSHELL: Pos2 = pos2(35.0, 200.0);

/// The playing record's label: the middle 36 % (.np-spin::before, inset 32 %).
pub fn label_radius(radius: f32) -> f32 {

    0.36 * radius
}

/// The middles of a record's dark grooves between `inner` and `outer` (a dark band `period / 2`
/// wide every `period` from the centre: repeating-radial-gradient).
pub fn grooves(inner: f32, outer: f32, period: f32) -> Vec<f32> {

    (0..).map(|k| k as f32 * period + period / 4.0).skip_while(|&r| r < inner).take_while(|&r| r <= outer).collect()
}

/// The light on the grooves (.np-cover::after's conic-gradient from 20°): how bright (alpha)
/// at `degrees` clockwise from straight up.
pub fn sheen(degrees: f32) -> f32 {

    const STOPS: [(f32, f32); 8] = [(0.0, 0.0), (0.08, 0.0), (0.12, 0.10), (0.18, 0.0), (0.58, 0.0), (0.62, 0.08), (0.68, 0.0), (1.0, 0.0)];
    let at = (degrees - 20.0).rem_euclid(360.0) / 360.0;
    STOPS.windows(2).find(|w| at <= w[1].0).map_or(0.0, |w| {
        let ((a, x), (b, y)) = (w[0], w[1]);
        x + (y - x) * (at - a) / (b - a)
    })
}

/// The record in a sleeve `picture` (.card-picture::after): 94 % of its width, 3 % down and
/// `left` (12 % for a card, 24 % on a page) of its width in; a hovered card's 7 % of its own
/// width further out. Its centre and radius.
pub fn sleeve_disc(picture: Rect, left: f32, hovered: bool) -> (Pos2, f32) {

    let across = 0.94 * picture.width();
    let x = left * picture.width() + if hovered { 0.07 * across } else { 0.0 };
    let radius = across / 2.0;
    (picture.min + vec2(x + radius, 0.03 * picture.height() + radius), radius)
}

/// A sleeve record's hole, label and black ring's outer radii (radial-gradient stops at 3 %,
/// 17 % and 19 % of the farthest corner, r·√2).
pub fn sleeve_rings(radius: f32) -> [f32; 3] {

    let corner = radius * std::f32::consts::SQRT_2;
    [0.0325 * corner, 0.1725 * corner, 0.1925 * corner]
}

/// The bin: albums `repeat(auto-fill, minmax(150px, 1fr))`, 14 apart; a row every 104.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bin {
    pub columns: usize,
    pub card: f32,
}

pub const BIN_ROW: f32 = 104.0;
pub const BIN_GAP: f32 = 14.0;

pub fn bin(width: f32) -> Bin {

    let columns = (((width + BIN_GAP) / (150.0 + BIN_GAP)).floor() as usize).max(1);
    Bin { columns, card: (width - BIN_GAP * (columns - 1) as f32) / columns as f32 }
}

/// A sleeve standing in the bin at `at`, `card` wide: its title on a paper tab above the cover
/// (as wide as the cover, 88 % of the card), the cover, the line under it; `lifted` (hovered)
/// 22 higher.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sleeve {
    pub tab: Rect,
    pub picture: Rect,
    /// Where the line under the cover starts, and where the sleeve ends.
    pub meta: f32,
    pub bottom: f32,
}

/// The title tab's height: 13.5 × 1.3 and 3 above and below.
pub const TAB: f32 = 13.5 * 1.3 + 6.0;

/// Where a sleeve at `at` answers the pointer: down to the next row when a sleeve stands in
/// front of it (`covered`), else all of it; lifted, also where it stood, so the pointer resting
/// on its lower part doesn't drop it again.
pub fn sleeve_hit(at: Pos2, card: f32, row: f32, covered: bool, lifted: bool) -> Rect {
    let flat = sleeve(at, card, false);
    let bottom = if covered { at.y + row } else { flat.bottom };
    let shows = Rect::from_min_max(flat.tab.min, pos2(flat.picture.right(), bottom));
    if !lifted {
        return shows;
    }
    let up = sleeve(at, card, true);
    shows.union(Rect::from_min_max(up.tab.min, pos2(up.picture.right(), up.bottom)))
}

pub fn sleeve(at: Pos2, card: f32, lifted: bool) -> Sleeve {

    let top = at.y - if lifted { 22.0 } else { 0.0 };
    let side = 0.88 * card;
    let tab = Rect::from_min_size(pos2(at.x, top), vec2(side, TAB));
    let picture = Rect::from_min_size(pos2(at.x, tab.bottom() + 4.0), vec2(side, side));
    let meta = picture.bottom() + 8.0;
    Sleeve { tab, picture, meta, bottom: meta + 17.0 }
}

/// The cardboard dividers (the tabs) along the crate's top: 18 in, 4 apart, each its label's
/// `widths` and 16 either side, 34 tall; the chosen one stands up, a hovered one 2 down, the
/// others 6 down.
pub fn dividers(library: Rect, widths: &[f32], selected: usize, hovered: Option<usize>) -> Vec<Rect> {

    let mut x = library.left() + 18.0;
    widths
        .iter()
        .enumerate()
        .map(|(i, width)| {
            let down = if i == selected {
                0.0
            } else if hovered == Some(i) {
                2.0
            } else {
                6.0
            };
            let rect = Rect::from_min_size(pos2(x, library.top() + down), vec2(width + 32.0, 34.0));
            x = rect.right() + 4.0;
            rect
        })
        .collect()
}

/// The title's and the artist's widths in a printed row (`minmax(0, max-content)` each): their
/// own when both fit in `room`, else the room shared out evenly, a short one keeping its own.
pub fn fit_two(title: f32, artist: f32, room: f32) -> (f32, f32) {

    let room = room.max(0.0);
    let half = room / 2.0;
    if title + artist <= room {
        (title, artist)
    } else if title <= half {
        (title, room - title)
    } else if artist <= half {
        (room - artist, artist)
    } else {
        (half, half)
    }
}

/// The dotted leader from `from` to `to`: a dot in the middle of every 6 points, whole dots only.
pub fn leader(from: f32, to: f32) -> Vec<f32> {

    (0..).map(|k| from + 3.0 + 6.0 * k as f32).take_while(|x| x + 1.0 <= to).collect()
}

/// A wavy pencil line from `from` to `to` around `y`: a wave every `period`, up and down by
/// `amplitude` (vinyl.css --pencil: quadratic halves, 40 long, 1.25 up and down).
pub fn wave(from: f32, to: f32, y: f32, period: f32, amplitude: f32) -> Vec<Pos2> {

    let step = period / 8.0;
    let count = ((to - from) / step).ceil().max(0.0) as usize;
    (0..=count)
        .map(|i| {
            let x = (from + step * i as f32).min(to);
            let u = ((x - from) / period).fract();
            let (t, sign) = if u < 0.5 { (u * 2.0, -1.0) } else { (u * 2.0 - 1.0, 1.0) };
            pos2(x, y + sign * 4.0 * t * (1.0 - t) * amplitude)
        })
        .collect()
}

/// The stripes of `s` across `rect`, each a quad (left top, right top, right bottom, left bottom).
pub fn stripes(rect: Rect, s: &Stripes) -> Vec<[Pos2; 4]> {

    let (sin, cos) = s.degrees.to_radians().sin_cos();
    let (dx, dy) = (sin, -cos);
    let along = |p: Pos2| p.x * dx + p.y * dy;
    let corners = [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()].map(along);
    let (low, high) = corners.iter().fold((f32::MAX, f32::MIN), |(a, b), &c| (a.min(c), b.max(c)));
    let x_at = |s: f32, y: f32| (s - y * dy) / dx;
    let first = (low / s.period).floor() as i64;
    let last = (high / s.period).ceil() as i64;
    (first..=last)
        .map(|k| k as f32 * s.period)
        .map(|at| {
            let (top, bottom) = (rect.top(), rect.bottom());
            [pos2(x_at(at, top), top), pos2(x_at(at + s.width, top), top), pos2(x_at(at + s.width, bottom), bottom), pos2(x_at(at, bottom), bottom)]
        })
        .filter(|q| q.iter().any(|p| p.x >= rect.left()) && q.iter().any(|p| p.x <= rect.right()))
        .collect()
}

/// Text in small capitals (font-variant: small-caps): capitals at `size`, small letters as
/// capitals at 80 % of it, letters `spacing` apart.
pub fn small_caps(text: &str, size: f32, family: egui::FontFamily, color: Color32, spacing: f32) -> egui::text::LayoutJob {

    let mut job = egui::text::LayoutJob::default();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        let small = c.is_lowercase();
        let mut run = String::new();
        while let Some(&c) = chars.peek().filter(|c| c.is_lowercase() == small) {
            run.extend(c.to_uppercase());
            chars.next();
        }
        let font_id = egui::FontId::new(if small { size * 0.8 } else { size }, family.clone());
        job.append(&run, 0.0, egui::TextFormat { font_id, color, extra_letter_spacing: spacing, ..Default::default() });
    }
    job
}

/// The tokens on the wood (vinyl.css .np, .player): light text, faint lines.
pub fn wood_tokens(t: &Tokens, r: &Room) -> Tokens {
    Tokens { text: r.on_wood, muted: r.on_wood_muted, line: rgba(255, 240, 220, 0.25), raised: rgba(255, 240, 220, 0.12), ..*t }
}

fn shadow(painter: &egui::Painter, rect: Rect, radius: f32, offset: [i8; 2], blur: u8, color: Color32) {
    let shadow = egui::epaint::Shadow { offset, blur, spread: 0, color };
    painter.add(shadow.as_shape(rect, radius.min(255.0)));
}

/// Walnut: its gradient and its grain, standing still.
pub fn paint_walnut(painter: &egui::Painter, rect: Rect, r: &Room) {
    crate::looks::studio::gradient(painter, rect, &[(0.0, r.walnut[0]), (1.0, r.walnut[1])], true);
    let mut mesh = egui::Mesh::default();
    for s in [Some(r.grain_dark), r.grain_light].into_iter().flatten() {
        for quad in stripes(rect, &s) {
            let n = mesh.vertices.len() as u32;
            for p in quad {
                mesh.colored_vertex(p, s.color);
            }
            mesh.add_triangle(n, n + 1, n + 2);
            mesh.add_triangle(n, n + 2, n + 3);
        }
    }
    painter.with_clip_rect(rect.intersect(painter.clip_rect())).add(mesh);
}

/// The paper's grain: a faint dot every 3 points, from one small texture made once and repeated.
pub fn paint_grain(ui: &egui::Ui, rect: Rect, r: &Room) {
    let id = egui::Id::unique("vinyl-grain");
    let ctx = ui.ctx();
    let texture = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        // 3 points at 4 pixels a point: a dot of 1 point, fading out by 1.2 (radial-gradient).
        let size = 12;
        let pixels = (0..size * size)
            .map(|i| {
                let (x, y) = ((i % size) as f32 + 0.5, (i / size) as f32 + 0.5);
                let d = ((x - 6.0).powi(2) + (y - 6.0).powi(2)).sqrt() / 4.0;
                Color32::from_white_alpha((((1.2 - d) / 0.2).clamp(0.0, 1.0) * 255.0) as u8)
            })
            .collect();
        let image = egui::ColorImage::new([size, size], pixels);
        let texture = ctx.load_texture("vinyl-grain", image, egui::TextureOptions::LINEAR_REPEAT);
        ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
        texture
    });
    let uv = Rect::from_min_max((rect.min.to_vec2() / 3.0).to_pos2(), (rect.max.to_vec2() / 3.0).to_pos2());
    ui.painter().image(texture.id(), rect, uv, r.grain);
}

/// The shop sign: the top bar's paper-and-cardboard gradient over a 4-point walnut edge.
pub fn paint_sign(painter: &egui::Painter, top: Rect, r: &Room) {
    let face = Rect::from_min_max(top.min, pos2(top.right(), top.bottom() - 4.0));
    crate::looks::studio::gradient(painter, face, &[(0.0, r.sign[0]), (1.0, r.sign[1])], true);
    painter.rect_filled(Rect::from_min_max(pos2(top.left(), face.bottom()), top.max), 0.0, SIGN_EDGE);
}

/// The booklet's page (.upnext on the plinth): paper with its top corners rounded, a shadow above.
pub fn paint_booklet(painter: &egui::Painter, rect: Rect, r: &Room) {
    shadow(painter, rect, 2.0, [0, -2], 12, Color32::from_black_alpha(77));
    painter.rect_filled(rect, egui::CornerRadius { nw: 2, ne: 2, sw: 0, se: 0 }, r.paper);
}

/// How a record lies: the platter's ring around it, and its shadow (down, blur, alpha).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lying {
    pub ring: f32,
    pub ring_color: Color32,
    pub drop: (i8, u8, u8),
}

/// The turntable's record (.np-cover: a 10-point platter ring, 0 18 34 at 0.45).
pub const ON_PLINTH: Lying = Lying { ring: 10.0, ring_color: Color32::from_rgba_premultiplied(11, 7, 3, 140), drop: (18, 34, 115) };
/// The lyrics view's (.lv-cover: a 12-point ring, 0 30 60 at 0.5).
pub const IN_VIEW: Lying = Lying { ring: 12.0, ring_color: Color32::from_rgba_premultiplied(11, 7, 3, 140), drop: (30, 60, 128) };

/// The playing record, still: grooves, a faint ring, the label (the cover, round, or the accent
/// with a note), the spindle and the light caught on the grooves.
pub fn paint_record(ui: &egui::Ui, center: Pos2, radius: f32, r: &Room, accent: Color32, cover: Option<&egui::TextureHandle>, lying: &Lying) {
    let painter = ui.painter();
    let disc = Rect::from_center_size(center, vec2(2.0 * radius, 2.0 * radius));
    let (down, blur, alpha) = lying.drop;
    shadow(painter, disc, radius, [0, down], blur, Color32::from_black_alpha(alpha));
    painter.circle_filled(center, radius + lying.ring, lying.ring_color);
    if let Some(rim) = r.disc_rim {
        painter.circle_stroke(center, radius + 0.5, egui::Stroke::new(1.0, rim));
    }
    painter.circle_filled(center, radius, hex(0x1e1e1e));
    let label = label_radius(radius);
    for groove in grooves(label, radius - 0.7, 2.8) {
        painter.circle_stroke(center, groove, egui::Stroke::new(1.4, hex(0x121212)));
    }
    let faint = 0.3475 * std::f32::consts::SQRT_2 * radius;
    painter.circle_stroke(center, faint, egui::Stroke::new(0.005 * std::f32::consts::SQRT_2 * radius, Color32::from_white_alpha(13)));
    painter.circle_filled(center, label, accent);
    let face = Rect::from_center_size(center, vec2(2.0 * label, 2.0 * label));
    match cover {
        Some(texture) => egui::Image::new(texture).corner_radius(label.min(255.0)).paint_at(ui, face),
        None => crate::ui::icons::paint(painter, crate::ui::icons::Icon::Note, Rect::from_center_size(center, vec2(28.0, 28.0)), hex(0xfff3e3)),
    }
    painter.circle_filled(center, 3.0, hex(0xd9d9d9));
    painter.circle_stroke(center, 3.5, egui::Stroke::new(1.0, Color32::from_black_alpha(102)));
    // The light on the grooves: two wedges, standing still.
    let mut mesh = egui::Mesh::default();
    let rim = |deg: f32| {
        let (sin, cos) = deg.to_radians().sin_cos();
        center + vec2(sin, -cos) * radius
    };
    for (from, to) in [(48.0, 86.0), (228.0, 266.0)] {
        let mut deg = from;
        while deg < to {
            let next = deg + 2.0;
            let (a, b) = (Color32::from_white_alpha((sheen(deg) * 255.0) as u8), Color32::from_white_alpha((sheen(next) * 255.0) as u8));
            let n = mesh.vertices.len() as u32;
            mesh.colored_vertex(center, a.lerp_to_gamma(b, 0.5));
            mesh.colored_vertex(rim(deg), a);
            mesh.colored_vertex(rim(next), b);
            mesh.add_triangle(n, n + 1, n + 2);
            deg = next;
        }
    }
    painter.add(mesh);
}

/// The tonearm (vinyl.css --tonearm) in its box `arm`, turned `degrees`, with its shadow.
pub fn paint_tonearm(painter: &egui::Painter, arm: Rect, degrees: f32) {
    let scale = (arm.width() / 100.0).min(arm.height() / 220.0);
    let at = |x: f32, y: f32| arm_point(arm, degrees, pos2(x, y));
    // The headshell, turned 19° about (35, 200) in the drawing.
    let shell: Vec<Pos2> = [(26.0, 186.0), (44.0, 186.0), (44.0, 214.0), (26.0, 214.0)]
        .iter()
        .map(|&(x, y)| {
            let p = pos2(35.0, 200.0) + egui::emath::Rot2::from_angle(19f32.to_radians()) * vec2(x - 35.0, y - 200.0);
            at(p.x, p.y)
        })
        .collect();
    let base: Vec<Pos2> = [(72.0, 0.0), (88.0, 0.0), (88.0, 11.0), (72.0, 11.0)].iter().map(|&(x, y)| at(x, y)).collect();
    let path = [at(80.0, 22.0), at(80.0, 64.0), at(36.0, 192.0)];
    let pivot = at(80.0, 22.0);
    let tube = 5.0 * scale;
    // drop-shadow(0 6px 6px rgba(0, 0, 0, 0.4)): the same shapes, 6 down, soft.
    for (grow, alpha) in [(3.0, 30u8), (1.0, 50)] {
        let shift = |p: &Pos2| *p + vec2(0.0, 6.0);
        let color = Color32::from_black_alpha(alpha);
        painter.add(egui::Shape::convex_polygon(base.iter().map(shift).collect(), color, egui::Stroke::new(grow, color)));
        painter.circle_filled(shift(&pivot), 15.0 * scale + grow / 2.0, color);
        painter.add(egui::Shape::line(path.iter().map(shift).collect(), egui::Stroke::new(tube + grow, color)));
        painter.add(egui::Shape::convex_polygon(shell.iter().map(shift).collect(), color, egui::Stroke::new(grow, color)));
    }
    painter.add(egui::Shape::convex_polygon(base, hex(0x474747), egui::Stroke::NONE));
    painter.circle(pivot, 14.0 * scale, hex(0x8a8a8a), egui::Stroke::new(2.0 * scale, hex(0x525252)));
    painter.circle_filled(pivot, 5.0 * scale, hex(0xd9d9d9));
    let tube_color = hex(0xdcdcdc);
    painter.add(egui::Shape::line(path.to_vec(), egui::Stroke::new(tube, tube_color)));
    for p in path {
        painter.circle_filled(p, tube / 2.0, tube_color);
    }
    painter.add(egui::Shape::convex_polygon(shell, hex(0x2f2f2f), egui::Stroke::NONE));
}

/// The record behind a sleeve, as much as shows outside the cover (radii beyond `hidden` are
/// under it): grooves, and the label and its black ring if they show.
pub fn paint_sleeve_disc(painter: &egui::Painter, center: Pos2, radius: f32, hidden: f32, accent: Color32, r: &Room) {
    let disc = Rect::from_center_size(center, vec2(2.0 * radius, 2.0 * radius));
    shadow(painter, disc, radius, [0, 4], 12, Color32::from_black_alpha(64));
    if let Some(rim) = r.disc_rim {
        painter.circle_stroke(center, radius + 0.5, egui::Stroke::new(1.0, rim));
    }
    painter.circle_filled(center, radius, hex(0x1f1f1f));
    let [hole, label, ring] = sleeve_rings(radius);
    for groove in grooves(hidden.max(ring), radius - 0.75, 3.0) {
        painter.circle_stroke(center, groove, egui::Stroke::new(1.5, hex(0x131313)));
    }
    if ring > hidden {
        painter.circle_filled(center, ring, hex(0x0c0c0c));
        painter.circle_filled(center, label, accent);
        painter.circle_filled(center, hole, hex(0x1a1410));
    }
}

/// A picture's soft shadow (.card-picture, .page-cover: 0 2px 6px at 0.18).
pub fn paint_picture_shadow(painter: &egui::Painter, rect: Rect, radius: f32) {
    shadow(painter, rect, radius, [0, 2], 6, Color32::from_rgba_unmultiplied(40, 26, 14, 46));
}

/// A cardboard divider with its label (`galley`, laid out with a placeholder colour).
pub fn paint_divider(painter: &egui::Painter, rect: Rect, r: &Room, selected: bool, galley: std::sync::Arc<egui::Galley>) {
    let corners = egui::CornerRadius { nw: 10, ne: 10, sw: 0, se: 0 };
    if selected {
        shadow(painter, rect, 10.0, [0, -2], 6, Color32::from_black_alpha(46));
        painter.rect_filled(rect, corners, r.cardboard_front);
    } else {
        painter.rect_filled(rect, corners, r.cardboard);
        // inset 0 -6px 8px -6px: the divider darkens towards its foot.
        let foot = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 6.0), rect.max);
        crate::looks::studio::gradient(painter, foot, &[(0.0, Color32::TRANSPARENT), (1.0, Color32::from_black_alpha(60))], true);
    }
    painter.galley(rect.center() - galley.size() / 2.0, galley, r.divider_text);
}

/// The start/stop button: square and red, standing on its darker edge; pressed, it sinks.
pub fn play_button(ui: &mut egui::Ui, playing: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(42.0, 42.0), egui::Sense::click());
    let pressed = response.is_pointer_button_down_on();
    let face = rect.translate(vec2(0.0, if pressed { 2.0 } else { 0.0 }));
    let painter = ui.painter();
    if !pressed {
        shadow(painter, face.translate(vec2(0.0, 3.0)), 6.0, [0, 2], 10, Color32::from_black_alpha(89));
    }
    painter.rect_filled(face.translate(vec2(0.0, if pressed { 1.0 } else { 3.0 })), 6.0, PLAY[2]);
    painter.rect_filled(face, 6.0, if response.hovered() { PLAY[1] } else { PLAY[0] });
    let icon = if playing { crate::ui::icons::Icon::Pause } else { crate::ui::icons::Icon::Play };
    crate::ui::icons::paint(painter, icon, Rect::from_center_size(face.center(), vec2(22.0, 22.0)), Color32::WHITE);
    response.on_hover_text(if playing { "Pause" } else { "Play" })
}

/// The playback line as a brushed strip: the played part from gold to the accent, the rest
/// darkened; the thumb on hover. `share`: how far (`None`: nothing to play, a thin line).
pub fn paint_strip(ui: &egui::Ui, response: &egui::Response, t: &Tokens, r: &Room, share: Option<f32>) {
    let rect = response.rect;
    let painter = ui.painter();
    let Some(share) = share else {
        painter.rect_filled(Rect::from_center_size(rect.center(), vec2(rect.width(), 3.0)), 0.0, t.line);
        return;
    };
    let strip = Rect::from_center_size(rect.center(), vec2(rect.width(), 6.0));
    let inner = strip.shrink2(vec2(3.0, 0.0));
    crate::looks::studio::gradient(painter, inner, &[(0.0, r.horizon), (1.0, t.accent)], false);
    painter.circle_filled(pos2(strip.left() + 3.0, strip.center().y), 3.0, r.horizon);
    painter.circle_filled(pos2(strip.right() - 3.0, strip.center().y), 3.0, t.accent);
    let x = strip.left() + strip.width() * share.clamp(0.0, 1.0);
    let rest = Rect::from_min_max(pos2(x, strip.top()), strip.max);
    painter.rect_filled(rest, egui::CornerRadius { nw: 0, sw: 0, ne: 3, se: 3 }, Color32::from_rgba_unmultiplied(30, 20, 12, 89));
    if response.hovered() || response.dragged() {
        let at = pos2(strip.left() + 6.5 + (strip.width() - 13.0) * share.clamp(0.0, 1.0), strip.center().y);
        painter.circle_filled(at, 9.5, t.accent.gamma_multiply(0.35));
        painter.circle_filled(at, 6.5, r.thumb);
    }
}

/// The volume as a pitch fader: tick marks every 10 behind a thin track and a round thumb.
pub fn paint_fader(ui: &egui::Ui, rect: Rect, t: &Tokens, value: f32, enabled: bool) {
    let painter = ui.painter();
    let dim = |c: Color32| if enabled { c } else { c.gamma_multiply(0.5) };
    let tick = egui::Stroke::new(1.0, dim(rgba(255, 240, 220, 0.4)));
    let mut x = rect.left();
    while x < rect.right() {
        painter.vline(x + 0.5, rect.center().y - 3.0..=rect.center().y + 3.0, tick);
        x += 10.0;
    }
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), 4.0));
    let at = track.left() + 6.0 + (track.width() - 12.0) * value.clamp(0.0, 1.0);
    painter.rect_filled(track, 2.0, dim(t.line));
    painter.rect_filled(Rect::from_min_max(track.min, pos2(at, track.bottom())), 2.0, dim(t.muted));
    painter.circle_filled(pos2(at, track.center().y), 6.0, dim(t.text));
}

/// A wavy red pencil line under text from `from` to `to`, its middle at `y`.
pub fn paint_pencil(painter: &egui::Painter, from: f32, to: f32, y: f32, period: f32, amplitude: f32) {
    if to - from < 1.0 {
        return;
    }
    painter.add(egui::Shape::line(wave(from, to, y, period, amplitude), egui::Stroke::new(2.0, PENCIL)));
}

/// The panel's lyrics in the booklet (every width: the sung line in pencil; the record font).
pub const PANEL_LYRICS: crate::ui::lyrics::Size = crate::ui::lyrics::Size { pencil: true, face: crate::ui::lyrics::Face::RecordText, ..crate::ui::lyrics::PANEL };
/// The lyrics view's on a narrow window: the shared lines, the sung one in pencil.
pub const VIEW_LYRICS: crate::ui::lyrics::Size = crate::ui::lyrics::Size { pencil: true, ..crate::ui::lyrics::VIEW };
/// The lyrics view's on the plinth (.lv-lines .lyric: 600 26px record, 45 %).
pub const ROOM_LYRICS: crate::ui::lyrics::Size = crate::ui::lyrics::Size { text: 26.0, gap: 9.0, rest: 0.45, after: 0.45, sung: None, pencil: true, face: crate::ui::lyrics::Face::Record, upper: false, tube: false, band: false, tints: None, bubbles: None };


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_room_matches_the_css() {
        let day = room(false);
        assert_eq!((day.paper, day.cardboard, day.cardboard_front, day.divider_text), (hex(0xfdf9f0), hex(0xc9a77a), hex(0xdcc09a), hex(0x2a1f17)));
        assert_eq!(day.walnut, [hex(0x6a4329), hex(0x4a2c19)]);
        assert_eq!(day.grain_dark, Stripes { color: rgba(0, 0, 0, 0.07), width: 2.0, period: 11.0, degrees: 91.0 });
        assert_eq!(day.grain_light, Some(Stripes { color: rgba(255, 220, 170, 0.04), width: 1.0, period: 17.0, degrees: 89.0 }));
        assert_eq!((day.walnut_color, day.on_wood, day.on_wood_muted), (hex(0x5a3822), hex(0xfbf1e0), hex(0xe2cba8)));
        assert_eq!((day.grain, day.disc_rim), (rgba(80, 50, 20, 0.05), None));
        // color-mix(in srgb, #fdf9f0 70%, #c9a77a), then the paper.
        assert_eq!(day.sign, [Color32::from_rgb(237, 224, 205), hex(0xfdf9f0)]);
        assert_eq!((day.horizon, day.thumb), (hex(0xc9a46a), hex(0xfffaf2)));
        let night = room(true);
        assert_eq!((night.paper, night.cardboard, night.cardboard_front, night.divider_text), (hex(0x261d15), hex(0x6e5236), hex(0x7f6040), hex(0xf3e9da)));
        assert_eq!(night.walnut, [hex(0x3b2617), hex(0x26180e)]);
        assert_eq!(night.grain_dark.color, rgba(0, 0, 0, 0.12));
        assert_eq!(night.grain_light, None, "espresso's walnut has no light grain");
        assert_eq!((night.walnut_color, night.on_wood), (hex(0x301f13), hex(0xfbf1e0)), "the wood's text is the same at night");
        assert_eq!((night.grain, night.disc_rim), (rgba(255, 230, 190, 0.03), Some(rgba(255, 240, 220, 0.14))));
        assert_eq!((night.horizon, night.thumb), (hex(0x8a6a3a), hex(0xf3e9da)));
    }

    #[test]
    fn the_room_is_only_vinyl_on_wide_windows() {
        use music_backend::settings::{Accent, Look};
        let vinyl = crate::theme::tokens(Look::Vinyl, false, Accent::Own);
        assert!(in_room_at(&vinyl, 980.0));
        assert!(!in_room_at(&vinyl, 979.0));
        assert!(!in_room_at(&crate::theme::tokens(Look::Studio, false, Accent::Own), 1573.0));
    }

    #[test]
    fn the_turntable_takes_the_left_46_percent() {
        let l = listening(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 880.0)));
        assert_eq!(l.top, Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 52.0)));
        assert_eq!(l.panel, Rect::from_min_max(pos2(0.0, 52.0), pos2(460.0, 880.0)));
        assert_eq!(l.library, Rect::from_min_max(pos2(460.0, 52.0), pos2(1000.0, 880.0)));
    }

    #[test]
    fn the_record_is_68_percent_across_or_44_percent_of_the_height() {
        let panel = Rect::from_min_size(pos2(0.0, 52.0), vec2(460.0, 828.0));
        // Wide and tall: 68 % of the content (460 - 48).
        let tall = turntable(panel, 2000.0);
        assert!((tall.radius - 0.68 * 412.0 / 2.0).abs() < 1e-3);
        assert_eq!(tall.center, pos2(230.0, 52.0 + 22.0 + tall.radius));
        // A short window: 44 % of its height.
        let short = turntable(panel, 600.0);
        assert!((short.radius - 0.44 * 600.0 / 2.0).abs() < 1e-3);
        assert_eq!(short.np.top(), 52.0);
        assert!((short.np.height() - (22.0 + 264.0 + NAMES + 12.0)).abs() < 1e-3);
        // The tonearm: 14 down, 6 % in from the right, 22 % wide, min(48vh, 70 %) tall.
        assert!((short.arm.top() - 66.0).abs() < 1e-3);
        assert!((short.arm.right() - (460.0 - 0.06 * 460.0)).abs() < 1e-3);
        assert!((short.arm.width() - 0.22 * 460.0).abs() < 1e-3);
        assert!((short.arm.height() - (0.48 * 600.0_f32).min(0.7 * short.np.height())).abs() < 1e-3);
    }

    #[test]
    fn the_tonearm_crosses_the_record_as_the_song_goes_on() {
        assert_eq!(arm_angle(false, 0.5), -16.0, "off the record with nothing loaded");
        assert_eq!(arm_angle(true, 0.0), 8.0);
        assert_eq!(arm_angle(true, 0.5), 18.0);
        assert_eq!(arm_angle(true, 1.0), 28.0);
        assert_eq!(arm_angle(true, 7.0), 28.0, "never past the end");
        let panel = Rect::from_min_size(pos2(0.0, 52.0), vec2(492.0, 521.0));
        let deck = turntable(panel, 653.0);
        let from_center = |degrees| arm_point(deck.arm, degrees, HEADSHELL).distance(deck.center);
        let label = label_radius(deck.radius);
        assert!(from_center(arm_angle(false, 0.0)) > deck.radius, "at rest the headshell is off the record");
        let start = from_center(arm_angle(true, 0.0));
        assert!(start < deck.radius && start > 0.8 * deck.radius, "it starts at the edge: {start} of {}", deck.radius);
        let end = from_center(arm_angle(true, 1.0));
        assert!(end > label && end < 0.55 * deck.radius, "it ends near the label: {end} (label {label})");
        assert!(from_center(arm_angle(true, 0.5)) < start, "it moves in");
    }

    #[test]
    fn the_tonearm_fits_its_box_at_the_right_top() {
        let arm = Rect::from_min_size(pos2(100.0, 10.0), vec2(100.0, 440.0));
        // 100×440 fits the 100×220 drawing at scale 1, at the top.
        assert_eq!(arm_point(arm, 0.0, pos2(0.0, 0.0)), pos2(100.0, 10.0));
        assert_eq!(arm_point(arm, 0.0, pos2(100.0, 220.0)), pos2(200.0, 230.0));
        let narrow = Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 220.0));
        assert_eq!(arm_point(narrow, 0.0, pos2(0.0, 0.0)), pos2(100.0, 0.0), "at the right");
        // Turned about the box's 80 %, 10 %: that point stays.
        let pivot = pos2(160.0, 22.0);
        let p = arm_point(narrow, 90.0, pivot - vec2(100.0, 0.0) + vec2(0.0, 10.0));
        assert!((p - pos2(150.0, 22.0)).length() < 1e-3, "a quarter turn clockwise: {p:?}");
    }

    #[test]
    fn records_have_labels_grooves_and_light() {
        assert!((label_radius(100.0) - 36.0).abs() < 1e-4);
        let g = grooves(10.0, 20.0, 2.8);
        assert_eq!(g.len(), 3);
        assert!((g[0] - 11.9).abs() < 1e-3 && (g[2] - 17.5).abs() < 1e-3, "{g:?}");
        assert_eq!(sheen(0.0), 0.0);
        assert!((sheen(20.0 + 0.12 * 360.0) - 0.10).abs() < 1e-4, "the bright wedge");
        assert!((sheen(20.0 + 0.62 * 360.0) - 0.08).abs() < 1e-4, "the faint one");
        assert_eq!(sheen(20.0 + 0.4 * 360.0), 0.0);
        assert!((sheen(20.0 + 0.10 * 360.0) - 0.05).abs() < 1e-4, "halfway up the first");
    }

    #[test]
    fn a_record_peeks_out_of_each_sleeve() {
        let picture = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0));
        let (center, radius) = sleeve_disc(picture, 0.12, false);
        assert!((radius - 47.0).abs() < 1e-4);
        assert!((center - pos2(12.0 + 47.0, 3.0 + 47.0)).length() < 1e-4);
        assert!(center.x + radius > picture.right(), "it peeks out on the right");
        let (hovered, _) = sleeve_disc(picture, 0.12, true);
        assert!((hovered.x - center.x - 0.07 * 94.0).abs() < 1e-4);
        let (page, _) = sleeve_disc(picture, 0.24, false);
        assert!((page.x - center.x - 12.0).abs() < 1e-4, "further out on a page");
        let [hole, label, ring] = sleeve_rings(50.0);
        let corner = 50.0 * std::f32::consts::SQRT_2;
        assert!((hole - 0.0325 * corner).abs() < 1e-3 && (label - 0.1725 * corner).abs() < 1e-3 && (ring - 0.1925 * corner).abs() < 1e-3);
    }

    #[test]
    fn sleeves_stand_in_the_bin_hiding_each_others_lower_parts() {
        assert_eq!(bin(150.0), Bin { columns: 1, card: 150.0 });
        assert_eq!(bin(313.0), Bin { columns: 1, card: 313.0 });
        assert_eq!(bin(314.0), Bin { columns: 2, card: 150.0 });
        assert_eq!(bin(500.0).columns, 3);
        let s = sleeve(pos2(10.0, 100.0), 200.0, false);
        assert_eq!(s.tab, Rect::from_min_size(pos2(10.0, 100.0), vec2(176.0, TAB)));
        assert_eq!(s.picture, Rect::from_min_size(pos2(10.0, 100.0 + TAB + 4.0), vec2(176.0, 176.0)));
        assert_eq!(s.meta, s.picture.bottom() + 8.0);
        assert!(s.bottom > s.meta);
        let behind = sleeve(pos2(10.0, 100.0 - BIN_ROW), 200.0, false);
        assert!(behind.picture.bottom() > s.tab.top(), "the front row hides the lower part of the one behind");
        assert!(behind.picture.top() < s.tab.top(), "but not its top");
        assert_eq!(sleeve(pos2(10.0, 100.0), 200.0, true).tab.top(), 78.0, "a hovered sleeve is lifted");
    }

    #[test]
    fn dividers_stand_along_the_crate() {
        let library = Rect::from_min_size(pos2(460.0, 52.0), vec2(540.0, 600.0));
        let d = dividers(library, &[40.0, 50.0, 30.0], 1, Some(2));
        assert_eq!(d[0], Rect::from_min_size(pos2(478.0, 58.0), vec2(72.0, 34.0)), "18 in, 6 down");
        assert_eq!(d[1], Rect::from_min_size(pos2(554.0, 52.0), vec2(82.0, 34.0)), "the chosen one stands up");
        assert_eq!(d[2], Rect::from_min_size(pos2(640.0, 54.0), vec2(62.0, 34.0)), "a hovered one 2 down");
        assert_eq!(dividers(library, &[40.0], 0, Some(0))[0].top(), 52.0, "the chosen one stays up when hovered");
    }

    #[test]
    fn titles_and_artists_share_the_row() {
        assert_eq!(fit_two(100.0, 80.0, 300.0), (100.0, 80.0));
        assert_eq!(fit_two(300.0, 300.0, 200.0), (100.0, 100.0));
        assert_eq!(fit_two(50.0, 300.0, 200.0), (50.0, 150.0), "a short title keeps its own");
        assert_eq!(fit_two(300.0, 40.0, 200.0), (160.0, 40.0));
        assert_eq!(fit_two(10.0, 10.0, -5.0), (0.0, 0.0));
    }

    #[test]
    fn the_leader_is_dots_every_six_points() {
        assert_eq!(leader(100.0, 124.0), vec![103.0, 109.0, 115.0, 121.0]);
        assert_eq!(leader(100.0, 120.0), vec![103.0, 109.0, 115.0], "a dot cut off isn't drawn");
        assert!(leader(100.0, 102.0).is_empty());
    }

    #[test]
    fn the_pencil_waves() {
        let w = wave(0.0, 40.0, 4.0, 40.0, 1.25);
        assert_eq!(w.first(), Some(&pos2(0.0, 4.0)));
        assert_eq!(w.last().map(|p| p.x), Some(40.0));
        let at = |x: f32| w.iter().find(|p| (p.x - x).abs() < 1e-3).map(|p| p.y);
        assert_eq!(at(10.0), Some(2.75), "up in the first half");
        assert_eq!(at(30.0), Some(5.25), "down in the second");
        assert_eq!(at(20.0), Some(4.0));
        let longer = wave(0.0, 100.0, 4.0, 40.0, 1.25);
        assert!(longer.iter().any(|p| (p.x - 50.0).abs() < 1e-3 && (p.y - 2.75).abs() < 1e-3), "it repeats");
    }

    #[test]
    fn walnut_grain_leans_a_degree() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(110.0, 100.0));
        let dark = stripes(rect, &room(false).grain_dark);
        assert!(dark.len() >= 10 && dark.len() <= 12, "{}", dark.len());
        let [lt, rt, rb, lb] = dark[3];
        assert!((rt.x - lt.x - 2.0).abs() < 0.01, "2 wide");
        assert!(lb.x < lt.x && (lt.x - lb.x - 100.0 * 1f32.to_radians().tan()).abs() < 0.01, "91° leans left going down");
        assert!((rb.y - 100.0).abs() < 1e-3 && lt.y == 0.0);
        let light = stripes(rect, &room(false).grain_light.unwrap());
        let [lt, _, _, lb] = light[2];
        assert!(lb.x > lt.x, "89° leans right");
    }

    #[test]
    fn small_capitals() {
        let job = small_caps("Title", 12.5, crate::fonts::record(), Color32::RED, 0.5);
        assert_eq!(job.text, "TITLE");
        let sizes: Vec<f32> = job.sections.iter().map(|s| s.format.font_id.size).collect();
        assert_eq!(sizes, vec![12.5, 10.0]);
        assert_eq!(&job.text[job.sections[1].byte_range.start.0..job.sections[1].byte_range.end.0], "ITLE");
        assert!(job.sections.iter().all(|s| s.format.extra_letter_spacing == 0.5 && s.format.color == Color32::RED));
    }

    #[test]
    fn a_sleeve_answers_where_it_shows() {
        let at = egui::pos2(0.0, 0.0);
        let (card, row) = (180.0, 104.0);
        let flat = sleeve(at, card, false);
        let up = sleeve(at, card, true);
        // With a sleeve in front, it answers down to the next row.
        assert_eq!(sleeve_hit(at, card, row, true, false).bottom(), row);
        // With nothing in front (the last row, or a short last row), all of it answers.
        assert_eq!(sleeve_hit(at, card, row, false, false).bottom(), flat.bottom);
        // Lifted, it answers where it is now and where it was, so the pointer doesn't drop it.
        let lifted = sleeve_hit(at, card, row, false, true);
        assert!(lifted.top() <= up.tab.top() && lifted.bottom() >= flat.bottom, "{lifted:?}");
    }
}