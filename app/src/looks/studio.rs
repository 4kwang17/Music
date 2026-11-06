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
    if index.is_multiple_of(2) { -0.8_f32.to_radians() } else { 0.7_f32.to_radians() }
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

/// Whether this window draws the desk: Studio, wide enough.
pub fn on_desk(t: &Tokens, ctx: &egui::Context) -> bool {
    on_desk_at(t, ctx.viewport_rect().width())
}

/// The font of numbers that line up (studio.css, dj.css: times, counts, metas): the numbers font
/// in Studio and DJ, the UI font elsewhere.
pub fn numbers_font(t: &Tokens) -> egui::FontFamily {
    if t.look == music_backend::settings::Look::Studio || crate::looks::dj::numbers_here(t) { crate::fonts::numbers() } else { egui::FontFamily::Proportional }
}

/// The console's tokens: its text and muted colours are the desk's.
pub fn console_tokens(t: &Tokens, g: &Gear) -> Tokens {
    Tokens { text: g.on_desk, muted: g.on_desk_muted, ..*t }
}

/// The teleprompter's tokens (studio.css `.lyrics-view`, every width): its own dark surfaces and
/// an accent light enough for the black screen, whatever accent is chosen.
pub fn prompter_tokens(t: &Tokens) -> Tokens {
    Tokens {
        bg: hex(0x0a0a0a),
        text: hex(0xf4f4f4),
        muted: hex(0xb8b8b8),
        surface: hex(0x141414),
        raised: hex(0x262626),
        line: hex(0x3a3a3a),
        accent: hex(0xffc061),
        on_accent: hex(0x1a1205),
        container: mix(hex(0xffc061), 0.16, hex(0x141414)),
        ..*t
    }
}

/// `a` to `b` by `share` (opaque colours).
fn lerp(a: Color32, b: Color32, share: f32) -> Color32 {
    let c = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * share).round() as u8;
    Color32::from_rgba_premultiplied(c(a.r(), b.r()), c(a.g(), b.g()), c(a.b(), b.b()), c(a.a(), b.a()))
}

/// The colour at `at` (0–1) of a gradient's `stops`.
fn at_stop(stops: &[(f32, Color32)], at: f32) -> Color32 {
    let mut previous = stops[0];
    for &stop in stops {
        if at <= stop.0 {
            let span = stop.0 - previous.0;
            return if span <= 0.0 { stop.1 } else { lerp(previous.1, stop.1, (at - previous.0) / span) };
        }
        previous = stop;
    }
    previous.1
}

/// A linear gradient over `rect`, top to bottom (`vertical`) or left to right.
pub fn gradient(painter: &egui::Painter, rect: Rect, stops: &[(f32, Color32)], vertical: bool) {
    let mut mesh = egui::Mesh::default();
    for (i, &(at, color)) in stops.iter().enumerate() {
        let (a, b) = if vertical {
            (pos2(rect.left(), rect.top() + rect.height() * at), pos2(rect.right(), rect.top() + rect.height() * at))
        } else {
            (pos2(rect.left() + rect.width() * at, rect.top()), pos2(rect.left() + rect.width() * at, rect.bottom()))
        };
        mesh.colored_vertex(a, color);
        mesh.colored_vertex(b, color);
        if i > 0 {
            let n = (i * 2) as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    painter.add(mesh);
}

/// A two-colour gradient, top to bottom, with rounded corners.
pub fn rounded_gradient(painter: &egui::Painter, rect: Rect, radius: f32, top: Color32, bottom: Color32) {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [(rect.right() - r, rect.bottom() - r, 0.0), (rect.left() + r, rect.bottom() - r, 90.0), (rect.left() + r, rect.top() + r, 180.0), (rect.right() - r, rect.top() + r, 270.0)];
    let mut mesh = egui::Mesh::default();
    let color = |y: f32| lerp(top, bottom, ((y - rect.top()) / rect.height()).clamp(0.0, 1.0));
    mesh.colored_vertex(rect.center(), color(rect.center().y));
    for (cx, cy, from) in corners {
        for step in 0..=4 {
            let (sin, cos) = (from + 22.5 * step as f32).to_radians().sin_cos();
            let p = pos2(cx + cos * r, cy + sin * r);
            mesh.colored_vertex(p, color(p.y));
        }
    }
    let n = mesh.vertices.len() as u32;
    for i in 1..n {
        mesh.add_triangle(0, i, if i + 1 < n { i + 1 } else { 1 });
    }
    painter.add(mesh);
}

/// A VU meter's lit face: radial-gradient(120% 120% at 50% 100%, …) over `face`.
fn meter_face(painter: &egui::Painter, face: Rect, colors: [Color32; 3]) {
    let stops = [(0.0, colors[0]), (0.7, colors[1]), (1.0, colors[2])];
    let (nx, ny) = (16, 12);
    let mut mesh = egui::Mesh::default();
    let pivot = face.center_bottom();
    for j in 0..=ny {
        for i in 0..=nx {
            let p = pos2(face.left() + face.width() * i as f32 / nx as f32, face.top() + face.height() * j as f32 / ny as f32);
            let d = (((p.x - pivot.x) / (1.2 * face.width())).powi(2) + ((p.y - pivot.y) / (1.2 * face.height())).powi(2)).sqrt();
            mesh.colored_vertex(p, at_stop(&stops, d.min(1.0)));
        }
    }
    let w = nx + 1;
    for j in 0..ny {
        for i in 0..nx {
            let a = (j * w + i) as u32;
            mesh.add_triangle(a, a + 1, a + w as u32);
            mesh.add_triangle(a + 1, a + w as u32, a + w as u32 + 1);
        }
    }
    painter.add(mesh);
}

fn shadow(painter: &egui::Painter, rect: Rect, radius: f32, offset: [i8; 2], blur: u8, color: Color32) {
    let shadow = egui::epaint::Shadow { offset, blur, spread: 0, color };
    painter.add(shadow.as_shape(rect, radius));
}

/// Text with letters spaced apart, as one galley.
fn spaced(painter: &egui::Painter, text: &str, font: egui::FontId, color: Color32, spacing: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.append(text, 0.0, egui::TextFormat { font_id: font, color, extra_letter_spacing: spacing, ..Default::default() });
    painter.layout_job(job)
}

/// One line of text cut with … at `width`.
pub fn line(painter: &egui::Painter, text: &str, font: egui::FontId, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(text.to_string(), egui::TextFormat::simple(font, color));
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
    painter.layout_job(job)
}

/// The meter bridge: the gear, its edge, the two VU meters and the ON AIR lamp.
pub fn paint_bridge(painter: &egui::Painter, top: Rect, g: &Gear, playing: bool) {
    gradient(painter, top, &[(0.0, g.gear[0]), (1.0, g.gear[1])], true);
    painter.hline(top.x_range(), top.bottom() - 0.5, egui::Stroke::new(1.0, g.gear_edge));
    let faces = meters(top);
    let housing = faces[0].union(faces[1]);
    painter.rect_stroke(housing, 3.0, egui::Stroke::new(2.0, g.gear_edge), egui::StrokeKind::Outside);
    for (face, degrees) in faces.into_iter().zip(needles(playing)) {
        meter_face(painter, face, g.meter_face);
        let clipped = painter.with_clip_rect(face.intersect(painter.clip_rect()));
        clipped.circle_stroke(face.center_bottom(), 34.0, egui::Stroke::new(1.0, g.meter_ink));
        clipped.add(egui::Shape::convex_polygon(needle(face, degrees).to_vec(), g.needle, egui::Stroke::NONE));
    }
    let lamp = lamp(top);
    let (fill, text, glow) = lamp_colors(playing);
    if let Some(glow) = glow {
        shadow(painter, lamp, 3.0, [0, 0], 14, glow);
    }
    painter.rect(lamp, 3.0, fill, egui::Stroke::new(1.0, Color32::BLACK), egui::StrokeKind::Inside);
    let galley = spaced(painter, "ON AIR", egui::FontId::new(10.0, crate::fonts::bold()), text, 0.8);
    painter.galley(lamp.center() - galley.size() / 2.0, galley, text);
}

/// A monitor: a cabinet with a tweeter and a woofer, standing still (the cone at rest).
pub fn paint_monitor(painter: &egui::Painter, rect: Rect, g: &Gear) {
    gradient(painter, rect, &[(0.0, g.cabinet[0]), (0.5, g.cabinet[1]), (1.0, g.cabinet[0])], false);
    let at = |y: f32| pos2(rect.center().x, rect.top() + rect.height() * y);
    for (radius, color) in [(11.5, hex(0x4a4a4a)), (9.5, hex(0x1c1c1c)), (4.5, hex(0x6b6b6b))] {
        painter.circle_filled(at(0.22), radius, color);
    }
    for (radius, color) in [(20.5, hex(0x474747)), (17.5, hex(0x161616)), (5.5, hex(0x5c5c5c))] {
        painter.circle_filled(at(0.58), radius, color);
    }
    painter.rect_stroke(rect, 0.0, egui::Stroke::new(1.0, Color32::from_white_alpha(15)), egui::StrokeKind::Inside);
}

/// The rack: the gear with rails marked along both edges.
pub fn paint_rack(painter: &egui::Painter, panel: Rect, g: &Gear) {
    gradient(painter, panel, &[(0.0, g.gear[0]), (1.0, g.gear[1])], true);
    let mark = egui::Stroke::new(1.0, Color32::from_black_alpha(46));
    for y in rails(panel) {
        painter.hline(panel.left()..=panel.left() + 10.0, y + 0.5, mark);
        painter.hline(panel.right() - 10.0..=panel.right(), y + 0.5, mark);
    }
}

/// A rack unit's chassis: its face, edge, shadow and a screw in each corner.
pub fn paint_unit(painter: &egui::Painter, unit: Rect, g: &Gear) {
    shadow(painter, unit, 3.0, [0, 2], 4, Color32::from_black_alpha(46));
    rounded_gradient(painter, unit, 3.0, g.unit[0], g.unit[1]);
    painter.rect_stroke(unit, 3.0, egui::Stroke::new(1.0, g.gear_edge), egui::StrokeKind::Inside);
    for screw in screws(unit) {
        painter.circle_filled(screw, 3.6, g.screw[1]);
        painter.circle_filled(screw, 2.2, g.screw[0]);
    }
}

/// The top unit: the cover beside an LCD with the title, artist and album. True when the cover
/// was clicked (the full-window lyrics).
pub fn np_unit(ui: &mut egui::Ui, t: &Tokens, g: &Gear, unit: Rect, cover: Option<&egui::TextureHandle>, names: &crate::ui::panel::Names) -> bool {
    paint_unit(ui.painter(), unit, g);
    let cover_rect = Rect::from_min_size(unit.min + vec2(18.0, 18.0), vec2(112.0, 112.0));
    match cover {
        Some(texture) => egui::Image::new(texture).corner_radius(2.0).paint_at(ui, cover_rect),
        None => {
            ui.painter().rect_filled(cover_rect, 2.0, t.raised);
            let note = Rect::from_center_size(cover_rect.center(), vec2(34.0, 34.0));
            crate::ui::icons::paint(ui.painter(), crate::ui::icons::Icon::Note, note, t.muted);
        }
    }
    ui.painter().rect_stroke(cover_rect, 2.0, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Outside);
    let response = ui.interact(cover_rect, ui.scope_id().with("studio-np-cover"), egui::Sense::click()).on_hover_text("Full-window lyrics (L)");
    let lcd = Rect::from_min_max(pos2(cover_rect.right() + 12.0, cover_rect.top()), pos2(unit.right() - 18.0, cover_rect.bottom()));
    let painter = ui.painter();
    painter.rect_filled(lcd, 2.0, g.lcd);
    for (i, alpha) in [36u8, 24, 14, 6].into_iter().enumerate() {
        painter.rect_stroke(lcd.shrink(1.0 + 2.0 * i as f32), 2.0, egui::Stroke::new(2.0, Color32::from_black_alpha(alpha)), egui::StrokeKind::Inside);
    }
    painter.rect_stroke(lcd, 2.0, egui::Stroke::new(1.0, Color32::from_black_alpha(153)), egui::StrokeKind::Inside);
    let width = lcd.width() - 20.0;
    let title = if names.title.is_empty() { "Nothing playing" } else { names.title };
    let mut y = lcd.top() + 10.0;
    for (text, size, color) in [(title, 16.0, g.lcd_text), (names.artist, 13.0, g.lcd_text), (names.album, 12.0, g.lcd_muted)] {
        let galley = line(painter, text, egui::FontId::new(size, crate::fonts::numbers()), color, width);
        let height = galley.size().y;
        painter.galley(pos2(lcd.left() + 10.0, y), galley, color);
        y += height + 4.0;
    }
    response.clicked()
}

/// The console: the desk and its edge along the top.
pub fn paint_console(painter: &egui::Painter, player: Rect, g: &Gear) {
    gradient(painter, player, &[(0.0, g.desk[0]), (0.6, g.desk[1]), (1.0, g.desk[2])], true);
    painter.hline(player.x_range(), player.top() + 0.5, egui::Stroke::new(1.0, g.gear_edge));
}

/// A scribble strip of console tape for a tab, tilted; the chosen one has a strip of coloured
/// tape along its bottom.
pub fn tape_tab(ui: &mut egui::Ui, t: &Tokens, g: &Gear, label: &str, selected: bool, index: usize) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::new(15.0, crate::fonts::tape()), g.on_tape);
    let size = vec2(galley.size().x + 20.0, 28.0);
    let (slot, response) = ui.allocate_exact_size(size + vec2(0.0, 2.0), egui::Sense::click());
    let rect = Rect::from_min_size(slot.min + vec2(0.0, 2.0), size);
    let angle = tilt(index);
    let rot = egui::emath::Rot2::from_angle(angle);
    let center = rect.center();
    let quad = |r: Rect| -> Vec<Pos2> { [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].iter().map(|&p| center + rot * (p - center)).collect() };
    let painter = ui.painter();
    painter.add(egui::Shape::convex_polygon(quad(rect.translate(vec2(0.0, 1.0)).expand(0.5)), Color32::from_black_alpha(64), egui::Stroke::NONE));
    let fill = if response.hovered() { lerp(g.tape, Color32::BLACK, 0.04) } else { g.tape };
    painter.add(egui::Shape::convex_polygon(quad(rect), fill, egui::Stroke::NONE));
    if selected {
        let strip = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 5.0), rect.max);
        painter.add(egui::Shape::convex_polygon(quad(strip), t.accent, egui::Stroke::NONE));
    }
    let text_at = center - galley.size() / 2.0 - vec2(0.0, if selected { 1.0 } else { 0.0 });
    painter.add(egui::epaint::TextShape::new(text_at, galley, g.on_tape).with_angle_and_anchor(angle, egui::Align2::CENTER_CENTER));
    response
}

/// A square hardware key with `icon`; `lit`: the Play key while playing (green, glowing).
pub fn key(ui: &mut egui::Ui, g: &Gear, icon: crate::ui::icons::Icon, size: egui::Vec2, color: Color32, tooltip: &str, lit: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let painter = ui.painter();
    let edge = if lit { hex(0x0f4a1f) } else { g.key_edge };
    if lit {
        shadow(painter, rect, 3.0, [0, 0], 12, Color32::from_rgba_unmultiplied(46, 204, 92, 115));
    }
    painter.rect_filled(rect.translate(vec2(0.0, 2.0)), 3.0, edge);
    painter.rect_filled(rect.expand(1.0), 4.0, edge);
    if lit {
        painter.rect_filled(rect, 3.0, hex(0x1e7f37));
    } else {
        rounded_gradient(painter, rect, 3.0, g.key[0], g.key[1]);
    }
    let side = size.y.min(size.x) * 0.55;
    let inner = Rect::from_center_size(rect.center(), vec2(side, side));
    crate::ui::icons::paint(painter, icon, inner, if lit { Color32::WHITE } else { color });
    response.on_hover_text(tooltip)
}

/// A slider of `size`: a press or a drag sets `value` in `range`, the handle `margin` in from
/// each end (as a range input's thumb). It senses drags only, as egui's Slider: a press is a drag
/// at once, so a held press doesn't count as one change after another.
pub fn slide(ui: &mut egui::Ui, value: &mut f64, range: std::ops::RangeInclusive<f64>, size: egui::Vec2, margin: f32, enabled: bool) -> egui::Response {
    let sense = if enabled { egui::Sense::drag() } else { egui::Sense::hover() };
    let (rect, mut response) = ui.allocate_exact_size(size, sense);
    if enabled && let Some(pointer) = response.interact_pointer_pos() {
        let span = (rect.width() - 2.0 * margin).max(1.0);
        let share = ((pointer.x - rect.left() - margin) / span).clamp(0.0, 1.0) as f64;
        let new = range.start() + (range.end() - range.start()) * share;
        if new != *value {
            *value = new;
            response.mark_changed();
        }
    }
    response
}

/// The playback line: a timeline ruler with tick marks, `share` of it played (`None`: nothing to
/// play, a plain line).
pub fn paint_ruler(ui: &egui::Ui, response: &egui::Response, t: &Tokens, g: &Gear, share: Option<f32>) {
    let rect = response.rect;
    let hot = response.hovered() || response.dragged();
    let rail = Rect::from_center_size(rect.center(), vec2(rect.width(), if hot { 5.0 } else { 3.0 }));
    let painter = ui.painter();
    let Some(share) = share else {
        painter.rect_filled(Rect::from_center_size(rect.center(), vec2(rect.width(), 3.0)), 0.0, t.line);
        return;
    };
    painter.rect_filled(rail, 0.0, t.accent);
    let x = rail.left() + rail.width() * share.clamp(0.0, 1.0);
    painter.rect_filled(Rect::from_min_max(pos2(x, rail.top()), rail.max), 0.0, g.on_desk.gamma_multiply(0.25));
    for tick in ticks(rail, 0.025) {
        painter.vline(tick + 0.5, rail.y_range(), egui::Stroke::new(1.0, g.on_desk.gamma_multiply(0.45)));
    }
    if hot {
        painter.circle_filled(pos2(x, rail.center().y), 6.5, g.on_desk);
    }
}

/// The volume: a long channel fader with a cap and tick marks.
pub fn paint_fader(ui: &egui::Ui, rect: Rect, t: &Tokens, g: &Gear, value: f32, enabled: bool) {
    let painter = ui.painter();
    let dim = |c: Color32| if enabled { c } else { c.gamma_multiply(0.5) };
    let rail = Rect::from_center_size(rect.center(), vec2(rect.width(), 6.0));
    let x = rail.left() + rail.width() * value.clamp(0.0, 1.0);
    painter.rect_filled(rail, 1.0, dim(g.on_desk.gamma_multiply(0.3)));
    painter.rect_filled(Rect::from_min_max(rail.min, pos2(x, rail.bottom())), 1.0, dim(t.accent));
    for tick in ticks(rail, 0.1) {
        painter.vline(tick + 0.5, rail.y_range(), egui::Stroke::new(1.0, dim(g.on_desk.gamma_multiply(0.55))));
    }
    let cap_x = rect.left() + 7.0 + (rect.width() - 14.0) * value.clamp(0.0, 1.0);
    let cap = Rect::from_center_size(pos2(cap_x, rect.center().y), vec2(14.0, 26.0));
    shadow(painter, cap, 2.0, [0, 1], 3, dim(Color32::from_black_alpha(128)));
    painter.rect_filled(cap.expand(1.0), 3.0, dim(hex(0x6b6b6b)));
    rounded_gradient(painter, cap, 2.0, dim(hex(0xfafafa)), dim(hex(0xbdbdbd)));
    let groove = Rect::from_min_max(pos2(cap.left(), cap.top() + 26.0 * 0.46), pos2(cap.right(), cap.top() + 26.0 * 0.54));
    painter.rect_filled(groove, 0.0, dim(hex(0x1a1a1a)));
}

/// A lane's drawing behind its cells: its background (selected or hovered), its line, its clip
/// and, in the playing song's, the playhead.
pub struct Lane {
    pub row: Rect,
    /// Where the lane number ends and where the time begins.
    pub start: f32,
    pub end: f32,
    pub length: f32,
    pub cue: Option<u8>,
    pub background: Option<Color32>,
    pub progress: Option<f32>,
}

pub fn lane_shapes(t: &Tokens, lane: &Lane) -> Vec<egui::Shape> {
    let g = gear(t.dark);
    let mut shapes = Vec::new();
    if let Some(fill) = lane.background {
        shapes.push(egui::Shape::rect_filled(lane.row, 0.0, fill));
    }
    let line = t.line.gamma_multiply(0.55);
    shapes.push(egui::Shape::hline(lane.row.x_range(), lane.row.bottom() - 0.5, egui::Stroke::new(1.0, line)));
    let ch = channel(&g, lane.cue);
    let clip = clip(lane.row, lane.start, lane.end, lane.length);
    shapes.push(egui::Shape::rect_filled(clip, 3.0, clip_fill(&g, ch)));
    let edge = Rect::from_min_max(clip.min, pos2(clip.left() + 3.0, clip.bottom()));
    shapes.push(egui::Shape::rect_filled(edge, egui::CornerRadius { nw: 3, sw: 3, ne: 0, se: 0 }, ch));
    if let Some(progress) = lane.progress {
        shapes.push(egui::Shape::rect_filled(playhead(lane.row, lane.start, lane.end, lane.length, progress), 0.0, t.accent));
    }
    shapes
}

/// The playing song's mark: three bars standing still (styles.css's reduced-motion frame, 70 %).
pub fn paint_bars(painter: &egui::Painter, center: Pos2, color: Color32) {
    for i in 0..3 {
        let x = center.x - 6.5 + 5.0 * i as f32;
        let bar = Rect::from_min_max(pos2(x, center.y + 6.0 - 12.0 * 0.7), pos2(x + 3.0, center.y + 6.0));
        painter.rect_filled(bar, 1.0, color);
    }
}

/// The teleprompter's screen: black glass in a thin frame.
pub fn paint_prompter_glass(painter: &egui::Painter, pane: Rect) {
    shadow(painter, pane.translate(vec2(0.0, 20.0)).shrink(20.0), 4.0, [0, 0], 60, Color32::from_black_alpha(204));
    painter.rect_filled(pane.expand(1.0), 5.0, hex(0x3a3a3a));
    painter.rect_filled(pane, 4.0, hex(0x1f1f1f));
    painter.rect_filled(pane.shrink(6.0), 0.0, Color32::BLACK);
}

/// A patch-bay label for Up next's `n`th item, at the left of `item`.
pub fn paint_patch(painter: &egui::Painter, g: &Gear, at: Pos2, n: usize) {
    let label = Rect::from_min_size(at - vec2(0.0, 9.0), vec2(26.0, 18.0));
    painter.rect_filled(label, 2.0, g.tape);
    painter.text(label.center(), egui::Align2::CENTER_CENTER, patch(n), egui::FontId::new(11.0, crate::fonts::bold()), g.on_tape);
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

    #[test]
    fn holding_still_on_the_ruler_seeks_once() {
        use eframe::egui;
        let ctx = egui::Context::default();
        let at = egui::pos2(100.0, 10.0);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let mut frames = vec![vec![egui::Event::PointerMoved(at)], vec![button(true)]];
        frames.extend((0..6).map(|_| vec![]));
        frames.push(vec![button(false)]);
        frames.push(vec![]);
        let mut seeks = 0;
        for (i, events) in frames.into_iter().enumerate() {
            let input = egui::RawInput { events, time: Some(i as f64 * 0.15), ..Default::default() };
            ctx.run_ui(input, |ui| {
                // As the player does: each frame starts again from where the song is.
                let mut value = 0.0;
                let response = slide(ui, &mut value, 0.0..=1000.0, egui::vec2(400.0, 18.0), 0.0, true);
                if response.drag_stopped() || (response.changed() && !response.dragged()) {
                    seeks += 1;
                }
            })
            .textures_delta
            .clear();
        }
        assert_eq!(seeks, 1);
    }
}