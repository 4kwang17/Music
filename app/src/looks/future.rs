//! Future (looks/future.css): a starship heads-up display. On wide windows the library is a "data
//! feed" of telemetry lines on the left, the playing song sits in a radial viewport in the middle
//! (a ring that fills as the song plays, a scan ring with tick marks around it), Up next is the
//! "trajectory" on the right, with a status bar across the top and a control strip across the
//! bottom. At every width: cyan on deep blue-black (a pale instrument panel by day), square panels
//! with cut corners, monospaced numbers, telemetry rows and a faint grid behind everything.
//! Nothing turns or sweeps (spec §6.2): the scan ring stands at its starting angle (its ticks from
//! the top, as with reduced motion), the playing line's scanline is left out (it has no still
//! frame: at rest it stands outside the line), and the progress ring is drawn from the position
//! last heard from the player.

use eframe::egui::{self, Color32, Pos2, Rect, pos2, vec2};

use crate::looks::neon::Glow;
use crate::theme::Tokens;

/// `color` at `alpha` (CSS `color-mix(in srgb, color a%, transparent)`).
fn faded(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (alpha * 255.0).round() as u8)
}

/// --cut: the corners cut off panels, buttons, fields and pictures (top left, bottom right).
pub const CUT: f32 = 8.0;
/// The grid behind everything: a 1-point line every 24.
pub const GRID: f32 = 24.0;

/// Future's own colours (future.css), from the look's tokens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    /// --grid: the faint grid's lines (its own cyan, whatever the accent).
    pub grid: Color32,
    /// The playing line's background (the accent at 10 %).
    pub current: Color32,
    /// The status bar (the surface at 80 %), the trajectory (70 %), the control strip (85 %),
    /// the lyrics glass (90 %).
    pub status_bar: Color32,
    pub queue: Color32,
    pub strip: Color32,
    pub glass: Color32,
    /// The viewport's light in its middle (the accent at 10 %).
    pub viewport: Color32,
    /// --horizon's start (the accent at 40 %; it ends in the accent) and --thumb-ring.
    pub horizon_from: Color32,
    pub thumb_ring: Color32,
    /// The sung lyric's band (the accent at 22 %, fading out).
    pub band: Color32,
    /// --backdrop: behind a dialog.
    pub backdrop: Color32,
}

pub fn colors(t: &Tokens) -> Colors {
    let accent = t.accent;
    Colors {
        grid: if t.dark { Color32::from_rgba_unmultiplied(0, 229, 255, 13) } else { Color32::from_rgba_unmultiplied(0, 113, 159, 15) },
        current: faded(accent, 0.10),
        status_bar: faded(t.surface, 0.8),
        queue: faded(t.surface, 0.7),
        strip: faded(t.surface, 0.85),
        glass: faded(t.surface, 0.9),
        viewport: faded(accent, 0.10),
        horizon_from: faded(accent, 0.40),
        thumb_ring: faded(accent, 0.30),
        band: faded(accent, 0.22),
        backdrop: if t.dark { Color32::from_rgba_unmultiplied(0, 4, 10, 153) } else { Color32::from_rgba_unmultiplied(5, 11, 20, 115) },
    }
}

/// --glow: lit things glow at night (0 0 10px, the accent at 55 %); by day nothing does.
pub fn glow(dark: bool, accent: Color32) -> Option<Glow> {
    dark.then(|| Glow { blur: 10.0, color: faded(accent, 0.55) })
}

/// future.css's breakpoint: the bridge from 981 points (the tabs' brackets from there on).
pub const WIDE: f32 = 981.0;
/// The bridge also needs room for the data feed beside its fixed columns: a page's header (back,
/// the picture, Play, Shuffle and ⋯, with the list's margins) takes 440 points; and height for
/// the status bar, the control strip and the viewport (its cover, its rings 34 out round it and
/// its names). The CSS has no such floors; below them the shared layout stays usable.
pub const FEED: f32 = 440.0;
pub const TALL: f32 = 570.0;
/// The status bar's row, the control strip's, the viewport's column and the trajectory's.
pub const TOP: f32 = 52.0;
pub const STRIP: f32 = 76.0;
pub const NP: f32 = 420.0;
pub const QUEUE: f32 = 300.0;

/// Whether the window is the bridge: Future, wide and tall enough.
pub fn in_bridge_at(t: &Tokens, size: egui::Vec2) -> bool {
    t.look == music_backend::settings::Look::Future && size.x >= WIDE.max(FEED + NP + QUEUE) && size.y >= TALL
}

pub fn on_bridge(t: &Tokens, ctx: &egui::Context) -> bool {
    in_bridge_at(t, ctx.viewport_rect().size())
}

/// Where the bridge's parts go in `area` (the window above the control strip).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bridge {
    pub top: Rect,
    pub library: Rect,
    pub np: Rect,
    pub queue: Rect,
}

pub fn bridge(area: Rect) -> Bridge {
    let top = Rect::from_min_max(area.min, pos2(area.right(), area.top() + TOP));
    let rows = egui::Rangef::new(top.bottom(), area.bottom());
    let queue = Rect::from_x_y_ranges(egui::Rangef::new(area.right() - QUEUE, area.right()), rows);
    let np = Rect::from_x_y_ranges(egui::Rangef::new(queue.left() - NP, queue.left()), rows);
    let library = Rect::from_x_y_ranges(egui::Rangef::new(area.left(), np.left().max(area.left())), rows);
    Bridge { top, library, np, queue }
}

/// `rect`'s outline with its top left corner cut `tl` and its bottom right `br`, clockwise from
/// the top edge's start.
pub fn cut_rect(rect: Rect, tl: f32, br: f32) -> Vec<Pos2> {
    let (l, t, r, b) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    let mut points = Vec::with_capacity(6);
    points.push(pos2(l + tl, t));
    points.push(pos2(r, t));
    if br > 0.0 {
        points.push(pos2(r, b - br));
        points.push(pos2(r - br, b));
    } else {
        points.push(pos2(r, b));
    }
    points.push(pos2(l, b));
    if tl > 0.0 {
        points.push(pos2(l, t + tl));
    }
    points
}

/// Whether `p` is inside `rect` with its corners cut `cut` (what a click on a cut thing answers to).
pub fn inside_cut(rect: Rect, cut: f32, p: Pos2) -> bool {
    rect.contains(p) && (p.x - rect.left()) + (p.y - rect.top()) >= cut && (rect.right() - p.x) + (rect.bottom() - p.y) >= cut
}

/// The straight edges of a cut box (its border: the cut corners clip it away, so the diagonals
/// have none): top, right, bottom, left.
pub fn cut_edges(rect: Rect, cut: f32) -> [[Pos2; 2]; 4] {
    let (l, t, r, b) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    [[pos2(l + cut, t), pos2(r, t)], [pos2(r, t), pos2(r, b - cut)], [pos2(r - cut, b), pos2(l, b)], [pos2(l, b), pos2(l, t + cut)]]
}

/// The point `turns` round a circle from its top, clockwise (as a conic gradient runs).
pub fn at_turn(center: Pos2, radius: f32, turns: f32) -> Pos2 {
    let (sin, cos) = (turns * std::f32::consts::TAU).sin_cos();
    pos2(center.x + radius * sin, center.y - radius * cos)
}

/// The progress ring's two parts, in turns from the top: the accent up to `progress`, the line
/// colour after it.
pub fn progress_arcs(progress: f32) -> [(f32, f32); 2] {
    let p = progress.clamp(0.0, 1.0);
    [(0.0, p), (p, 1.0)]
}

/// The scan ring's ticks, in turns from the top (repeating-conic-gradient(accent 0 1.5deg,
/// transparent 1.5deg 9deg)): 40 ticks 1.5° wide, 9° apart, standing at their starting angle.
pub fn ticks() -> Vec<(f32, f32)> {
    (0..40).map(|k| (9.0 * k as f32 / 360.0, (9.0 * k as f32 + 1.5) / 360.0)).collect()
}

/// A telemetry line's columns (future.css .row: `58px 16px 2fr 1.2fr 1fr minmax(24px, 0.6fr)
/// 60px`, 12 apart, padded 8 on the left and 16 on the right).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Columns {
    pub no: egui::Rangef,
    pub mark: egui::Rangef,
    pub title: egui::Rangef,
    pub artist: egui::Rangef,
    pub album: egui::Rangef,
    pub run: egui::Rangef,
    pub time: egui::Rangef,
}

pub fn telemetry(left: f32, right: f32) -> Columns {
    const GAP: f32 = 12.0;
    let (start, end) = (left + 8.0, right - 16.0);
    // What the fr columns share: the width less the fixed columns and the six gaps.
    let free = end - start - 58.0 - 16.0 - 60.0 - 6.0 * GAP;
    let mut fr = (free / 4.8).max(0.0);
    let mut run = 0.6 * fr;
    if run < 24.0 {
        // The run keeps its 24; the others share what's left.
        run = 24.0;
        fr = ((free - 24.0) / 4.2).max(0.0);
    }
    let widths = [58.0, 16.0, 2.0 * fr, 1.2 * fr, fr, run];
    let mut x = start;
    let mut next = |width: f32| {
        let range = egui::Rangef::new(x, x + width);
        x += width + GAP;
        range
    };
    let [no, mark, title, artist, album, run] = widths.map(&mut next);
    let time = egui::Rangef::new(x, x + 60.0);
    Columns { no, mark, title, artist, album, run, time }
}

/// The dotted run's dots from `from` to `to` (a dot every 5 points, centred in its 5): their
/// centres, the whole dots only.
pub fn run_dots(from: f32, to: f32) -> Vec<f32> {
    (0..).map(|k| from + 2.5 + 5.0 * k as f32).take_while(|x| x + 1.0 <= to).collect()
}

/// Where the grid's lines start between `from` and `to`: every `step` from 0 (the window's
/// corner), each 1 point wide.
pub fn grid_lines(from: f32, to: f32, step: f32) -> Vec<f32> {
    let first = ((from - 1.0) / step).floor() as i64 + 1;
    (first.max(0)..).map(|k| k as f32 * step).filter(|x| x + 1.0 > from).take_while(|x| *x < to).collect()
}

/// An Up next song's readout number (decimal-leading-zero), or ›NEXT for the one next.
pub fn trajectory_label(n: usize, next: bool) -> String {
    if next { "›NEXT".to_string() } else { format!("{n:02}") }
}

/// Where the viewport's parts stand in `np` (its column): the cover's centre, and the tops of the
/// title, the artist and the album, all centred down the column as one stack (heights: the
/// title's, the artist's and the album's).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub center: Pos2,
    pub title: f32,
    pub artist: f32,
    pub album: f32,
}

/// The cover's diameter, the progress ring's (inner and outer radius) and the scan ring's.
pub const COVER: f32 = 230.0;
pub const PROGRESS_RING: (f32, f32) = (126.5, 131.0);
pub const SCAN_RING: (f32, f32) = (143.5, 149.0);

pub fn viewport(np: Rect, heights: [f32; 3]) -> Viewport {
    let [title, artist, album] = heights;
    // padding 24 inside the 1-point borders; the title 44 under the cover and 4 over the
    // artist, the album 2 under it.
    let content = np.shrink2(vec2(25.0, 24.0));
    let height = COVER + 44.0 + title + 4.0 + artist + 2.0 + album;
    let top = content.center().y - height / 2.0;
    let title_top = top + COVER + 44.0;
    let artist_top = title_top + title + 4.0;
    Viewport { center: pos2(np.center().x, top + COVER / 2.0), title: title_top, artist: artist_top, album: artist_top + artist + 2.0 }
}

/// The viewport's light (radial-gradient(circle at 50% 42%, the accent at 10 %, transparent
/// 62 %)): its centre and where it has faded out.
pub fn viewport_light(np: Rect) -> (Pos2, f32) {
    let center = pos2(np.left() + 0.5 * np.width(), np.top() + 0.42 * np.height());
    // The circle reaches the farthest corner (a bottom one).
    let farthest = (0.5 * np.width()).hypot(0.58 * np.height());
    (center, 0.62 * farthest)
}

/// The folder's and the search's widths in the status bar: `room` for the row, `fixed` for what
/// doesn't give way, `folder` the name's own width. The search gives way first (flex 0 1 360px),
/// then the name is cut short, down to 48.
pub fn fit_bar(room: f32, fixed: f32, folder: f32, search: f32) -> (f32, f32) {
    let left = room - fixed;
    if left >= folder {
        (folder, (left - folder).min(search))
    } else {
        (left.max(48.0f32.min(folder)), 0.0)
    }
}

// ---- Painting ----

fn is_future(t: &Tokens) -> bool {
    t.look == music_backend::settings::Look::Future
}

/// A rectangle as two triangles in `mesh`.
fn quad(mesh: &mut egui::Mesh, rect: Rect, color: Color32) {
    let i = mesh.vertices.len() as u32;
    for p in [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()] {
        mesh.colored_vertex(p, color);
    }
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
}

/// The faint grid behind everything (body's background): a 1-point line every 24 from the
/// window's corner, across `rect`, as one mesh.
pub fn paint_grid(painter: &egui::Painter, rect: Rect, color: Color32) {
    let mut mesh = egui::Mesh::default();
    for x in grid_lines(rect.left(), rect.right(), GRID) {
        quad(&mut mesh, Rect::from_x_y_ranges(egui::Rangef::new(x, x + 1.0), rect.y_range()), color);
    }
    for y in grid_lines(rect.top(), rect.bottom(), GRID) {
        quad(&mut mesh, Rect::from_x_y_ranges(rect.x_range(), egui::Rangef::new(y, y + 1.0)), color);
    }
    painter.add(mesh);
}

/// A cut box: `fill`, and `edge` along its straight sides (the cut corners clip its border away).
pub fn cut_shapes(rect: Rect, fill: Color32, edge: egui::Stroke) -> Vec<egui::Shape> {
    let mut shapes = vec![egui::Shape::convex_polygon(cut_rect(rect, CUT, CUT), fill, egui::Stroke::NONE)];
    if edge.width > 0.0 {
        shapes.extend(cut_edges(rect.shrink(edge.width / 2.0), CUT - edge.width).map(|line| egui::Shape::line_segment(line, edge)));
    }
    shapes
}

/// Take the pointer away from what `inside` leaves out of `response` (a cut corner, the square
/// around a circle): nothing there hovers or clicks it.
pub fn trim(response: &mut egui::Response, inside: impl Fn(Pos2) -> bool) {
    use egui::response::Flags;
    let pointer = response.interact_pointer_pos().or(response.hover_pos());
    if pointer.is_some_and(|p| !inside(p)) {
        response.flags.remove(Flags::CLICKED | Flags::HOVERED | Flags::CONTAINS_POINTER | Flags::IS_POINTER_BUTTON_DOWN_ON);
    }
    // A drag starts only from inside the shape: where the press began, not where it is now.
    if response.drag_started() && response.ctx.input(|i| i.pointer.press_origin()).is_some_and(|p| !inside(p)) {
        response.flags.remove(Flags::DRAG_STARTED | Flags::DRAGGED);
    }
}

/// A button with its corners cut (.button-primary, .button-secondary) in Future, filled with
/// `fill` (a touch brighter hovered); elsewhere `button` filled as it is. The cut corners don't
/// answer the pointer.
pub fn cut_button(ui: &mut egui::Ui, t: &Tokens, button: egui::Button, fill: Color32, enabled: bool) -> egui::Response {
    // Blue Archive's buttons are slanted instead.
    if crate::looks::bluearchive::is_bluearchive(t) {
        return crate::looks::bluearchive::slant_button(ui, t, button, fill, enabled);
    }
    if !is_future(t) {
        return ui.add_enabled(enabled, button.fill(fill));
    }
    let slot = ui.painter().add(egui::Shape::Noop);
    let mut response = ui.add_enabled(enabled, button.fill(Color32::TRANSPARENT));
    let rect = response.rect;
    trim(&mut response, |p| inside_cut(rect, CUT, p));
    let color = if !enabled {
        fill.gamma_multiply(ui.visuals().disabled_alpha())
    } else if response.hovered() {
        // filter: brightness(1.06)
        let up = |c: u8| (c as f32 * 1.06).round().min(255.0) as u8;
        Color32::from_rgba_premultiplied(up(fill.r()), up(fill.g()), up(fill.b()), fill.a())
    } else {
        fill
    };
    ui.painter().set(slot, egui::Shape::convex_polygon(cut_rect(rect, CUT, CUT), color, egui::Stroke::NONE));
    response
}

/// A plain button that's a .button-secondary in the web UI (New playlist, Find lyrics…): cut on
/// the raised colour in Future, egui's own elsewhere.
pub fn secondary(ui: &mut egui::Ui, t: &Tokens, label: &str) -> egui::Response {
    if is_future(t) || crate::looks::bluearchive::is_bluearchive(t) {
        let button = egui::Button::new(egui::RichText::new(label).color(t.text)).min_size(vec2(0.0, 36.0));
        cut_button(ui, t, button, t.raised, true)
    } else {
        ui.button(label)
    }
}

/// A dialog with `frame`; in Future only its margins (the cut panel is drawn by [`cut_panel`])
/// over Future's --backdrop.
pub fn modal(modal: egui::Modal, t: &Tokens, frame: egui::Frame) -> egui::Modal {
    if is_future(t) {
        modal.frame(egui::Frame::new().inner_margin(frame.inner_margin)).backdrop_color(colors(t).backdrop)
    } else if crate::looks::bluearchive::is_bluearchive(t) {
        modal.frame(frame).backdrop_color(crate::looks::bluearchive::colors(t).backdrop)
    } else if crate::looks::konosuba::is_konosuba(t) {
        // Over --backdrop, with --menu-shadow under it (styles.css .dialog).
        modal.frame(frame.shadow(crate::looks::konosuba::menu_shadow(t.dark))).backdrop_color(crate::looks::konosuba::backdrop(t.dark))
    } else {
        modal.frame(frame)
    }
}

/// What's drawn in a dialog or a menu by `content`, on a cut panel in Future (.dialog, .menu: the
/// surface, its border along the straight sides), `margin` round it.
pub fn cut_panel<R>(ui: &mut egui::Ui, t: &Tokens, margin: egui::Margin, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    if !is_future(t) {
        return content(ui);
    }
    let slot = ui.painter().add(egui::Shape::Noop);
    let inner = content(ui);
    let rect = ui.min_rect() + margin;
    ui.painter().set(slot, egui::Shape::Vec(cut_shapes(rect, t.surface, egui::Stroke::new(1.0, t.line))));
    inner
}

/// A menu's style in Future: its own frame left out (the content draws a cut panel); submenus
/// inherit the style through egui's MenuConfig and draw their own cut panel too.
pub fn menu_style(style: &mut egui::Style) {
    egui::containers::menu::menu_style(style);
    style.visuals.window_fill = Color32::TRANSPARENT;
    style.visuals.window_stroke = egui::Stroke::NONE;
    style.visuals.popup_shadow = egui::epaint::Shadow::NONE;
}

/// Draw `texture` (its `uv` part) in `rect` with the corners cut `tl` and `br`, as one mesh.
pub fn paint_cut_image(painter: &egui::Painter, texture: egui::TextureId, rect: Rect, uv: Rect, tl: f32, br: f32) {
    let points = cut_rect(rect, tl, br);
    let mut mesh = egui::Mesh::with_texture(texture);
    for p in &points {
        let at = (*p - rect.min) / rect.size();
        mesh.vertices.push(egui::epaint::Vertex { pos: *p, uv: pos2(uv.left() + at.x * uv.width(), uv.top() + at.y * uv.height()), color: Color32::WHITE });
    }
    for i in 1..points.len() as u32 - 1 {
        mesh.add_triangle(0, i, i + 1);
    }
    painter.add(mesh);
}

/// Words in the numbers font, letters `spacing` apart, cut with … at `width`.
pub fn readout(painter: &egui::Painter, text: &str, size: f32, spacing: f32, width: f32) -> std::sync::Arc<egui::Galley> {
    crate::looks::neon::line(painter, text, egui::FontId::new(size, crate::fonts::numbers()), spacing, false, width)
}

/// The font of counts and details (.card-meta, .group-meta, .page-meta): the numbers font at 12
/// in Future; else `size` in the look's numbers font for them (Studio's) or the UI font.
pub fn meta_font(t: &Tokens, size: f32) -> egui::FontId {
    if is_future(t) { egui::FontId::new(12.0, crate::fonts::numbers()) } else { egui::FontId::new(size, crate::looks::studio::numbers_font(t)) }
}

/// What a telemetry line shows.
pub struct Line<'a> {
    /// Its place in the list, from 1.
    pub n: usize,
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub time: &'a str,
    pub playing: bool,
    pub selected: bool,
    pub hovered: bool,
    pub found: bool,
}

/// A song as a telemetry line (future.css .row): › and its number, the playing one's still bars,
/// the title, the artist, the album, a dotted run and the length in the numbers font. The playing
/// line lit faintly with a bar of the accent at its left (its scanline left out: it has no still
/// frame); a selected one in --select, a hovered one raised; a song not found muted, its title in
/// italics.
pub fn paint_line(painter: &egui::Painter, rect: Rect, t: &Tokens, c: &Colors, line: &Line) {
    let background = if line.playing {
        Some(c.current)
    } else if line.selected {
        Some(t.select)
    } else if line.hovered {
        Some(t.raised)
    } else {
        None
    };
    if let Some(color) = background {
        painter.rect_filled(rect, 0.0, color);
    }
    if line.playing {
        painter.rect_filled(Rect::from_min_size(rect.min, vec2(2.0, rect.height())), 0.0, t.accent);
    }
    let cols = telemetry(rect.left(), rect.right());
    let middle = rect.center().y;
    let at = |range: egui::Rangef, galley: &egui::Galley| pos2(range.min, middle - galley.size().y / 2.0);
    let no = readout(painter, &format!("› {}", line.n), 12.0, 0.0, cols.no.span());
    painter.galley_with_override_text_color(at(cols.no, &no), no, t.muted);
    if line.playing {
        crate::looks::studio::paint_bars(painter, pos2(cols.mark.center(), middle), t.accent);
    }
    let (title_color, family) = match (line.found, line.playing) {
        (false, _) => (t.muted, egui::FontFamily::Proportional),
        // .row.current .title: the accent, 600.
        (true, true) => (t.accent, crate::fonts::bold()),
        (true, false) => (t.text, egui::FontFamily::Proportional),
    };
    let title = crate::looks::neon::line(painter, line.title, egui::FontId::new(14.0, family), 0.0, !line.found, cols.title.span());
    painter.galley_with_override_text_color(at(cols.title, &title), title, title_color);
    for (range, text) in [(cols.artist, line.artist), (cols.album, if line.found { line.album } else { "Not found" })] {
        if !text.is_empty() {
            let galley = crate::looks::neon::line(painter, text, egui::FontId::proportional(14.0), 0.0, false, range.span());
            painter.galley_with_override_text_color(at(range, &galley), galley, t.muted);
        }
    }
    let mut dots = egui::Mesh::default();
    for x in run_dots(cols.run.min, cols.run.max) {
        quad(&mut dots, Rect::from_center_size(pos2(x, middle), vec2(2.0, 2.0)), t.line);
    }
    painter.add(dots);
    let time = readout(painter, line.time, 12.0, 0.0, cols.time.span());
    painter.galley_with_override_text_color(pos2(cols.time.max - time.size().x, middle - time.size().y / 2.0), time, t.muted);
}

/// A tab's words: "[ LABEL ]" (or just the label without `brackets`), in the numbers font,
/// 12.5 points, spaced 0.08em; the brackets in `marks`, the label in `color`.
fn tab_job(label: &str, brackets: bool, marks: Color32, color: Color32) -> egui::text::LayoutJob {
    let format = |color: Color32| egui::TextFormat { font_id: egui::FontId::new(12.5, crate::fonts::numbers()), color, extra_letter_spacing: 1.0, ..Default::default() };
    let mut job = egui::text::LayoutJob::default();
    if brackets {
        job.append("[ ", 0.0, format(marks));
    }
    job.append(&label.to_uppercase(), 0.0, format(color));
    if brackets {
        job.append(" ]", 0.0, format(marks));
    }
    job
}

/// A tab's width: its words and 8 either side.
pub fn tab_width(painter: &egui::Painter, label: &str, brackets: bool) -> f32 {
    painter.layout_job(tab_job(label, brackets, Color32::PLACEHOLDER, Color32::PLACEHOLDER)).size().x + 16.0
}

/// A tab as a targeting bracket (future.css .tabs): capitals of the numbers font, "[ " and " ]"
/// round it in the muted colour on wide windows (`brackets`); the chosen one in the accent with
/// its brackets, glowing at night; the others muted, the text colour hovered. 32 tall.
pub fn bracket_tab(ui: &mut egui::Ui, t: &Tokens, label: &str, selected: bool, brackets: bool) -> egui::Response {
    let width = tab_width(ui.painter(), label, brackets);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 32.0), egui::Sense::click());
    let color = if selected {
        t.accent
    } else if response.hovered() {
        t.text
    } else {
        t.muted
    };
    let galley = ui.painter().layout_job(tab_job(label, brackets, if selected { t.accent } else { t.muted }, color));
    let at = rect.center() - galley.size() / 2.0;
    if let Some(g) = glow(t.dark, t.accent).filter(|_| selected) {
        crate::looks::neon::paint_text_glow(ui.painter(), at, &galley, g);
    }
    ui.painter().galley(at, galley, color);
    response
}

/// The search field (.search): cut on the raised colour, 12 in, an outline of the accent 3 in
/// while typing in it. `width`: its whole width.
pub fn search(ui: &mut egui::Ui, t: &Tokens, text: &mut String, hint: &str, width: f32) -> egui::Response {
    let slot = ui.painter().add(egui::Shape::Noop);
    let margin = egui::Margin::symmetric(12, 6);
    let field = egui::TextEdit::singleline(text).hint_text(hint).desired_width(width.max(24.0)).frame(egui::Frame::new().inner_margin(margin));
    let response = ui.add(field);
    let rect = response.rect;
    let mut shapes = vec![egui::Shape::convex_polygon(cut_rect(rect, CUT, CUT), t.raised, egui::Stroke::NONE)];
    if response.has_focus() {
        // outline: 2px, offset -3px: its middle 2 in, clipped by the cut corners.
        let stroke = egui::Stroke::new(2.0, t.accent);
        shapes.extend(cut_edges(rect.shrink(2.0), CUT - 4.0).map(|line| egui::Shape::line_segment(line, stroke)));
    }
    ui.painter().set(slot, egui::Shape::Vec(shapes));
    response
}

/// A label in the accent (▸ SYS, DATA FEED, TRAJECTORY): the numbers font, spaced, at `at` (its
/// left middle); gives its width.
pub fn paint_label(painter: &egui::Painter, at: Pos2, text: &str, size: f32, spacing: f32, color: Color32) -> f32 {
    let galley = readout(painter, text, size, spacing, f32::INFINITY);
    let width = galley.size().x;
    painter.galley_with_override_text_color(pos2(at.x, at.y - galley.size().y / 2.0), galley, color);
    width
}

/// A thick arc of a circle from `from` to `to` turns (clockwise from the top), between radii
/// `inner` and `outer`, as one mesh.
fn ring(mesh: &mut egui::Mesh, center: Pos2, inner: f32, outer: f32, from: f32, to: f32, color: Color32) {
    if to <= from {
        return;
    }
    // A step every 2° or so.
    let steps = (((to - from) * 180.0).ceil() as usize).max(1);
    let start = mesh.vertices.len() as u32;
    for i in 0..=steps {
        let turn = from + (to - from) * i as f32 / steps as f32;
        mesh.colored_vertex(at_turn(center, inner, turn), color);
        mesh.colored_vertex(at_turn(center, outer, turn), color);
    }
    for i in 0..steps as u32 {
        let a = start + 2 * i;
        mesh.add_triangle(a, a + 1, a + 2);
        mesh.add_triangle(a + 1, a + 3, a + 2);
    }
}

/// The viewport's rings round the cover at `center`: the progress ring (the accent as far as the
/// song was last heard to be, the line colour after) and the scan ring's ticks at 55 %, still.
pub fn paint_rings(painter: &egui::Painter, center: Pos2, t: &Tokens, progress: f32) {
    let mut mesh = egui::Mesh::default();
    let [played, rest] = progress_arcs(progress);
    let (inner, outer) = PROGRESS_RING;
    ring(&mut mesh, center, inner, outer, played.0, played.1, t.accent);
    ring(&mut mesh, center, inner, outer, rest.0, rest.1, t.line);
    let tick = t.accent.gamma_multiply(0.55);
    let (inner, outer) = SCAN_RING;
    for (from, to) in ticks() {
        ring(&mut mesh, center, inner, outer, from, to, tick);
    }
    painter.add(mesh);
}

/// The viewport's light: the accent at 10 % in a circle at 50 % 42 %, fading out at 62 % of the
/// way to the farthest corner, as one mesh (no gradient per frame).
pub fn paint_light(painter: &egui::Painter, np: Rect, color: Color32) {
    let (center, radius) = viewport_light(np);
    let mut mesh = egui::Mesh::default();
    const SEGMENTS: u32 = 64;
    mesh.colored_vertex(center, color);
    for i in 0..SEGMENTS {
        mesh.colored_vertex(at_turn(center, radius, i as f32 / SEGMENTS as f32), Color32::TRANSPARENT);
    }
    for i in 0..SEGMENTS {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % SEGMENTS);
    }
    painter.with_clip_rect(np.intersect(painter.clip_rect())).add(mesh);
}

/// What the viewport shows: the playing song (none when nothing is loaded).
pub struct Playing<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub loaded: bool,
    pub cover: Option<&'a egui::TextureHandle>,
    pub progress: f32,
}

/// The radial viewport in `np` (future.css .np, wide): its borders and light, the round cover
/// with its glow at night, the rings, the title in capitals (STANDBY in the accent when nothing
/// is loaded), the artist and the album. True when the cover (only its circle) was clicked.
pub fn paint_viewport(ui: &mut egui::Ui, t: &Tokens, c: &Colors, np: Rect, song: &Playing) -> bool {
    let painter = ui.painter().with_clip_rect(np.intersect(ui.clip_rect()));
    paint_light(&painter, np, c.viewport);
    let edge = egui::Stroke::new(1.0, t.line);
    painter.vline(np.left() + 0.5, np.y_range(), edge);
    painter.vline(np.right() - 0.5, np.y_range(), edge);
    let width = np.width() - 50.0;
    // The title: 600 22px record capitals spaced 0.08em, two lines at most; STANDBY when nothing
    // is loaded (700 22px numbers, spaced 0.3em, the accent).
    let title = if song.loaded {
        let format = egui::TextFormat { font_id: egui::FontId::new(22.0, crate::fonts::record()), color: t.text, extra_letter_spacing: 1.76, line_height: Some(27.5), ..Default::default() };
        let mut job = egui::text::LayoutJob::single_section(song.title.to_uppercase(), format);
        job.wrap = egui::text::TextWrapping { max_width: width, max_rows: 2, break_anywhere: false, overflow_character: Some('…') };
        job.halign = egui::Align::Center;
        painter.layout_job(job)
    } else {
        readout(&painter, "STANDBY", 22.0, 6.6, width)
    };
    let names = |text: &str| (!text.is_empty()).then(|| readout(&painter, text, 12.5, 0.0, width));
    let (artist, album) = (names(song.artist), names(song.album));
    let height = |g: &Option<std::sync::Arc<egui::Galley>>| g.as_ref().map_or(0.0, |g| g.size().y);
    let v = viewport(np, [title.size().y, height(&artist), height(&album)]);
    let disc = Rect::from_center_size(v.center, vec2(COVER, COVER));
    if let Some(g) = glow(t.dark, t.accent) {
        crate::looks::neon::paint_glow(&painter, disc, COVER / 2.0, g, true);
    }
    // .np-spin: the raised colour behind, a 1-point ring of the line colour.
    painter.circle_filled(v.center, COVER / 2.0 + 1.0, t.line);
    painter.circle_filled(v.center, COVER / 2.0, t.raised);
    match song.cover {
        Some(texture) => egui::Image::new(texture).corner_radius(COVER / 2.0).paint_at(ui, disc),
        None => crate::ui::icons::paint(&painter, crate::ui::icons::Icon::Note, Rect::from_center_size(v.center, vec2(56.0, 56.0)), t.muted),
    }
    paint_rings(&painter, v.center, t, song.progress);
    if song.loaded {
        painter.galley(pos2(np.center().x - title.rect.center().x, v.title), title, t.text);
    } else {
        painter.galley_with_override_text_color(pos2(np.center().x - title.size().x / 2.0, v.title), title, t.accent);
    }
    if let Some(g) = artist {
        painter.galley_with_override_text_color(pos2(np.center().x - g.size().x / 2.0, v.artist), g, t.text);
    }
    if let Some(g) = album {
        painter.galley_with_override_text_color(pos2(np.center().x - g.size().x / 2.0, v.album), g, t.muted);
    }
    // The cover opens the full-window lyrics; only its circle answers.
    let mut response = ui.interact(disc.intersect(np), ui.scope_id().with("future-cover"), egui::Sense::click());
    trim(&mut response, |p| p.distance(v.center) <= COVER / 2.0);
    let clicked = response.clicked();
    if response.hovered() {
        response.on_hover_text("Full-window lyrics (L)");
    }
    clicked
}

/// Play: round, 42 across, in the text colour with the surface's mark (.play-button); 4 % bigger
/// hovered. Only the circle answers.
pub fn play_button(ui: &mut egui::Ui, t: &Tokens, playing: bool) -> bool {
    let (rect, mut response) = ui.allocate_exact_size(vec2(42.0, 42.0), egui::Sense::click());
    let center = rect.center();
    trim(&mut response, |p| p.distance(center) <= 21.0);
    let radius = if response.hovered() { 21.0 * 1.04 } else { 21.0 };
    ui.painter().circle_filled(center, radius, t.text);
    let icon = if playing { crate::ui::icons::Icon::Pause } else { crate::ui::icons::Icon::Play };
    crate::ui::icons::paint(ui.painter(), icon, Rect::from_center_size(center, vec2(22.0, 22.0)), t.surface);
    let clicked = response.clicked();
    if response.hovered() {
        response.on_hover_text(crate::ui::player::PLAY_TIP);
    }
    clicked
}

/// The playback line (.horizon): 3 points (5 hovered); played, --horizon (the accent at 40 % to
/// the accent across the whole line) shows; after it the line colour; on the bridge a tick of the
/// line colour every 24. The accent thumb with its ring on hover. `share`: how far (`None`:
/// nothing to play, a plain line).
pub fn paint_horizon(ui: &egui::Ui, response: &egui::Response, t: &Tokens, c: &Colors, share: Option<f32>, ticks: bool) {
    let rect = response.rect;
    let painter = ui.painter();
    let Some(share) = share else {
        painter.rect_filled(Rect::from_center_size(rect.center(), vec2(rect.width(), 3.0)), 0.0, t.line);
        return;
    };
    let hot = response.hovered() || response.dragged();
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), if hot { 5.0 } else { 3.0 }));
    let x = crate::looks::neon::thumb_x(rect, 6.5, share);
    let mut mesh = egui::Mesh::default();
    // The gradient across the whole track, shown up to the thumb.
    let at = |x: f32| crate::theme::mix(t.accent, ((x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0), c.horizon_from);
    let mix_alpha = |x: f32| {
        let k = ((x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0);
        let base = at(x);
        let alpha = c.horizon_from.a() as f32 + (255.0 - c.horizon_from.a() as f32) * k;
        Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), alpha.round() as u8)
    };
    let i = mesh.vertices.len() as u32;
    mesh.colored_vertex(track.left_top(), mix_alpha(track.left()));
    mesh.colored_vertex(pos2(x, track.top()), mix_alpha(x));
    mesh.colored_vertex(pos2(x, track.bottom()), mix_alpha(x));
    mesh.colored_vertex(track.left_bottom(), mix_alpha(track.left()));
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
    quad(&mut mesh, track.with_min_x(x), t.line);
    if ticks {
        for k in 0.. {
            let at = track.left() + GRID * k as f32;
            if at >= track.right() {
                break;
            }
            quad(&mut mesh, Rect::from_x_y_ranges(egui::Rangef::new(at, at + 1.0), track.y_range()), t.line);
        }
    }
    painter.add(mesh);
    if hot {
        let at = pos2(x, track.center().y);
        painter.circle_filled(at, 9.5, c.thumb_ring);
        painter.circle_filled(at, 6.5, t.accent);
    }
}

/// The sung lyric in the view (future.css .lv-lines .lyric.sung): `band` (the line's box) lit with
/// the accent at 22 % fading out at 80 % of its width, a 3-point bar of the accent at its left,
/// the words in `color`, glowing at night.
pub fn paint_sung(painter: &egui::Painter, band: Rect, at: Pos2, galley: std::sync::Arc<egui::Galley>, t: &Tokens, color: Color32) {
    let c = colors(t);
    let mut mesh = egui::Mesh::default();
    let fade = band.left() + 0.8 * band.width();
    let i = mesh.vertices.len() as u32;
    mesh.colored_vertex(band.left_top(), c.band);
    mesh.colored_vertex(pos2(fade, band.top()), Color32::TRANSPARENT);
    mesh.colored_vertex(pos2(fade, band.bottom()), Color32::TRANSPARENT);
    mesh.colored_vertex(band.left_bottom(), c.band);
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
    quad(&mut mesh, Rect::from_min_size(band.min, vec2(3.0, band.height())), t.accent);
    painter.add(mesh);
    if let Some(g) = glow(t.dark, t.accent) {
        crate::looks::neon::paint_text_glow(painter, at, &galley, g);
    }
    painter.galley_with_override_text_color(at, galley, color);
}

/// The lyrics view's lines on the bridge (.lv-lines .lyric: 600 24px numbers capitals at 45 %, 9
/// above and below each; the sung one on its band).
pub const BRIDGE_LYRICS: crate::ui::lyrics::Size = crate::ui::lyrics::Size { text: 24.0, gap: 18.0, rest: 0.45, after: 0.45, sung: None, pencil: false, face: crate::ui::lyrics::Face::Numbers, upper: true, tube: false, band: true, tints: None, bubbles: None };

#[cfg(test)]
mod tests {
    use super::*;
    use music_backend::settings::{Accent, Look};

    const CYAN: Color32 = Color32::from_rgb(0x00, 0xe5, 0xff);
    const DEEP: Color32 = Color32::from_rgb(0x00, 0x71, 0x9f);

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn the_colours_match_the_css() {
        let day = colors(&crate::theme::tokens(Look::Future, false, Accent::Own));
        assert_eq!(day.grid, Color32::from_rgba_unmultiplied(0, 113, 159, 15), "rgba(0, 113, 159, 0.06)");
        assert_eq!(day.current, faded(DEEP, 0.10));
        assert_eq!((day.status_bar, day.queue, day.strip, day.glass), (faded(Color32::WHITE, 0.8), faded(Color32::WHITE, 0.7), faded(Color32::WHITE, 0.85), faded(Color32::WHITE, 0.9)));
        assert_eq!((day.viewport, day.horizon_from, day.thumb_ring, day.band), (faded(DEEP, 0.10), faded(DEEP, 0.40), faded(DEEP, 0.30), faded(DEEP, 0.22)));
        assert_eq!(day.backdrop, Color32::from_rgba_unmultiplied(5, 11, 20, 115));
        let night = colors(&crate::theme::tokens(Look::Future, true, Accent::Own));
        assert_eq!(night.grid, Color32::from_rgba_unmultiplied(0, 229, 255, 13), "rgba(0, 229, 255, 0.05)");
        assert_eq!(night.current, faded(CYAN, 0.10));
        assert_eq!(night.status_bar, faded(crate::theme::hex(0x0a1422), 0.8));
        assert_eq!(night.backdrop, Color32::from_rgba_unmultiplied(0, 4, 10, 153));
        // The grid keeps its own cyan whatever the accent.
        assert_eq!(colors(&crate::theme::tokens(Look::Future, true, Accent::Violet)).grid, night.grid);
    }

    #[test]
    fn things_glow_only_at_night() {
        assert_eq!(glow(false, DEEP), None);
        assert_eq!(glow(true, CYAN), Some(Glow { blur: 10.0, color: faded(CYAN, 0.55) }));
    }

    #[test]
    fn the_bridge_is_only_future_on_wide_tall_windows() {
        let future = crate::theme::tokens(Look::Future, true, Accent::Own);
        assert!(in_bridge_at(&future, vec2(1573.0, 960.0)));
        assert!(!in_bridge_at(&future, vec2(980.0, 960.0)), "max-width: 980px keeps the shared layout");
        assert!(!in_bridge_at(&crate::theme::tokens(Look::Neon, true, Accent::Own), vec2(1573.0, 960.0)));
        // The data feed keeps room for a page's header beside the 420 and 300 columns.
        assert!(in_bridge_at(&future, vec2(1160.0, 960.0)));
        assert!(!in_bridge_at(&future, vec2(1159.0, 960.0)));
        assert!(!in_bridge_at(&future, vec2(1000.0, 600.0)));
        assert!(in_bridge_at(&future, vec2(1200.0, TALL)));
        assert!(!in_bridge_at(&future, vec2(1200.0, TALL - 1.0)), "too short for the viewport and its rings");
    }

    #[test]
    fn the_bridge_has_three_columns_under_the_status_bar() {
        let b = bridge(Rect::from_min_size(Pos2::ZERO, vec2(1573.0, 884.0)));
        assert_eq!(b.top, Rect::from_min_max(pos2(0.0, 0.0), pos2(1573.0, 52.0)));
        assert_eq!(b.library, Rect::from_min_max(pos2(0.0, 52.0), pos2(853.0, 884.0)), "1fr");
        assert_eq!(b.np, Rect::from_min_max(pos2(853.0, 52.0), pos2(1273.0, 884.0)), "420");
        assert_eq!(b.queue, Rect::from_min_max(pos2(1273.0, 52.0), pos2(1573.0, 884.0)), "300");
    }

    #[test]
    fn corners_are_cut_top_left_and_bottom_right() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 40.0));
        assert_eq!(cut_rect(rect, 8.0, 8.0), vec![pos2(8.0, 0.0), pos2(100.0, 0.0), pos2(100.0, 32.0), pos2(92.0, 40.0), pos2(0.0, 40.0), pos2(0.0, 8.0)]);
        assert_eq!(cut_rect(rect, 8.0, 0.0), vec![pos2(8.0, 0.0), pos2(100.0, 0.0), pos2(100.0, 40.0), pos2(0.0, 40.0), pos2(0.0, 8.0)], "a mosaic's top left tile");
        assert_eq!(cut_rect(rect, 0.0, 0.0).len(), 4);
        assert!(inside_cut(rect, 8.0, pos2(50.0, 20.0)));
        assert!(!inside_cut(rect, 8.0, pos2(1.0, 1.0)), "the cut top left corner");
        assert!(inside_cut(rect, 8.0, pos2(5.0, 5.0)));
        assert!(!inside_cut(rect, 8.0, pos2(99.0, 39.0)), "the cut bottom right corner");
        assert!(inside_cut(rect, 8.0, pos2(99.0, 1.0)), "the other corners stay square");
        assert!(!inside_cut(rect, 8.0, pos2(101.0, 20.0)));
        let edges = cut_edges(rect, 8.0);
        assert_eq!(edges[0], [pos2(8.0, 0.0), pos2(100.0, 0.0)]);
        assert_eq!(edges[1], [pos2(100.0, 0.0), pos2(100.0, 32.0)]);
        assert_eq!(edges[2], [pos2(92.0, 40.0), pos2(0.0, 40.0)]);
        assert_eq!(edges[3], [pos2(0.0, 40.0), pos2(0.0, 8.0)]);
    }

    #[test]
    fn rings_run_clockwise_from_the_top() {
        let c = pos2(100.0, 100.0);
        let top = at_turn(c, 10.0, 0.0);
        assert!(close(top.x, 100.0) && close(top.y, 90.0));
        let right = at_turn(c, 10.0, 0.25);
        assert!(close(right.x, 110.0) && close(right.y, 100.0), "a quarter is at the right: {right:?}");
        let bottom = at_turn(c, 10.0, 0.5);
        assert!(close(bottom.x, 100.0) && close(bottom.y, 110.0));
    }

    #[test]
    fn the_progress_ring_fills_as_far_as_the_song_was_heard() {
        assert_eq!(progress_arcs(0.3), [(0.0, 0.3), (0.3, 1.0)]);
        assert_eq!(progress_arcs(0.0), [(0.0, 0.0), (0.0, 1.0)], "nothing played: all line");
        assert_eq!(progress_arcs(1.0), [(0.0, 1.0), (1.0, 1.0)]);
        assert_eq!(progress_arcs(1.5), [(0.0, 1.0), (1.0, 1.0)], "never past full");
        assert_eq!(progress_arcs(-1.0), [(0.0, 0.0), (0.0, 1.0)]);
    }

    #[test]
    fn the_scan_ring_has_forty_ticks_from_the_top() {
        let t = ticks();
        assert_eq!(t.len(), 40);
        assert!(close(t[0].0, 0.0) && close(t[0].1, 1.5 / 360.0));
        assert!(close(t[1].0, 9.0 / 360.0) && close(t[1].1, 10.5 / 360.0));
        assert!(close(t[39].0, 351.0 / 360.0) && close(t[39].1, 352.5 / 360.0));
    }

    #[test]
    fn telemetry_columns_share_the_width() {
        let c = telemetry(0.0, 800.0);
        let r = |a: f32, b: f32| egui::Rangef::new(a, b);
        assert_eq!((c.no, c.mark), (r(8.0, 66.0), r(78.0, 94.0)), "8 in, 58, then 16, 12 apart");
        // 570 left for 4.8 fr: 118.75 a fr.
        assert_eq!(c.title, r(106.0, 343.5));
        assert_eq!(c.artist, r(355.5, 498.0));
        assert_eq!(c.album, r(510.0, 628.75));
        assert_eq!(c.run, r(640.75, 712.0));
        assert_eq!(c.time, r(724.0, 784.0), "60 wide, 16 in from the right");
        // Narrow: the run keeps 24, the rest share what's left.
        let n = telemetry(0.0, 300.0);
        assert!(close(n.run.span(), 24.0));
        assert!(close(n.title.span(), 2.0 * 46.0 / 4.2), "{:?}", n.title);
        assert_eq!(n.time.max, 284.0);
        // Too narrow even for that: the text columns are empty, nothing goes backwards.
        let tiny = telemetry(0.0, 200.0);
        assert_eq!(tiny.title.span(), 0.0);
        assert!(tiny.run.span() >= 24.0 - 1e-3);
    }

    #[test]
    fn the_run_is_a_dot_every_five() {
        assert_eq!(run_dots(0.0, 24.0), vec![2.5, 7.5, 12.5, 17.5, 22.5]);
        assert_eq!(run_dots(10.0, 23.0), vec![12.5, 17.5], "only whole dots");
        assert!(run_dots(5.0, 6.0).is_empty());
    }

    #[test]
    fn the_grid_is_a_line_every_24_from_the_corner() {
        assert_eq!(grid_lines(0.0, 100.0, GRID), vec![0.0, 24.0, 48.0, 72.0, 96.0]);
        assert_eq!(grid_lines(30.0, 60.0, GRID), vec![48.0]);
        assert_eq!(grid_lines(24.5, 30.0, GRID), vec![24.0], "a line 1 wide still shows past its start");
    }

    #[test]
    fn the_trajectory_counts_with_leading_zeros() {
        assert_eq!(trajectory_label(1, true), "›NEXT");
        assert_eq!(trajectory_label(1, false), "01");
        assert_eq!(trajectory_label(9, false), "09");
        assert_eq!(trajectory_label(12, false), "12");
        assert_eq!(trajectory_label(100, false), "100");
    }

    #[test]
    fn the_viewport_stacks_the_cover_and_names_in_the_middle() {
        let np = Rect::from_min_max(pos2(853.0, 52.0), pos2(1273.0, 884.0));
        let v = viewport(np, [27.5, 15.0, 15.0]);
        // 230 + 44 + 27.5 + 4 + 15 + 2 + 15 = 337.5 tall, centred on 468.
        assert_eq!(v.center, pos2(1063.0, 299.25 + 115.0));
        assert_eq!((v.title, v.artist, v.album), (573.25, 604.75, 621.75));
        let (center, radius) = viewport_light(np);
        assert_eq!(center, pos2(1063.0, 52.0 + 0.42 * 832.0));
        assert!(close(radius, 0.62 * (210.0f32.powi(2) + (0.58 * 832.0f32).powi(2)).sqrt()), "{radius}");
    }

    #[test]
    fn the_status_bar_gives_way_search_first() {
        assert_eq!(fit_bar(1000.0, 500.0, 200.0, 360.0), (200.0, 300.0));
        assert_eq!(fit_bar(2000.0, 500.0, 200.0, 360.0), (200.0, 360.0), "at most 360");
        assert_eq!(fit_bar(700.0, 500.0, 200.0, 360.0), (200.0, 0.0));
        assert_eq!(fit_bar(600.0, 500.0, 200.0, 360.0), (100.0, 0.0), "then the name is cut short");
        assert_eq!(fit_bar(400.0, 500.0, 200.0, 360.0), (48.0, 0.0));
        assert_eq!(fit_bar(600.0, 500.0, 30.0, 360.0), (30.0, 70.0), "a short name keeps its width");
    }

    #[test]
    fn the_viewport_and_its_rings_fit_the_shortest_bridge() {
        // The tallest stack: the title on two lines, the artist and the album.
        let np = Rect::from_min_max(pos2(0.0, TOP), pos2(NP, TALL - STRIP));
        let v = viewport(np, [55.0, 16.0, 16.0]);
        assert!(v.center.y - SCAN_RING.1 >= np.top(), "the scan ring stays in its column");
        assert!(v.album + 16.0 <= np.bottom());
    }

    /// Run `frames` of input through `ctx`, drawing with `draw` each frame; gives the last output.
    fn run(ctx: &egui::Context, frames: Vec<Vec<egui::Event>>, mut draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
        let mut last = None;
        for events in frames {
            let input = egui::RawInput { events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))), ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| draw(ui));
            output.textures_delta.clear();
            last = Some(output);
        }
        last.expect("a frame")
    }

    fn click_at(at: Pos2) -> Vec<Vec<egui::Event>> {
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        vec![vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]]
    }

    #[test]
    fn a_cut_buttons_corners_dont_answer() {
        let t = crate::theme::tokens(Look::Future, false, Accent::Own);
        let press = |at: Option<Pos2>| {
            let ctx = egui::Context::default();
            let (mut rect, mut clicked) = (Rect::NOTHING, false);
            let frames = at.map_or(vec![vec![]], click_at);
            run(&ctx, frames, |ui| {
                let response = cut_button(ui, &t, egui::Button::new("Play").min_size(vec2(100.0, 36.0)), t.accent, true);
                rect = response.rect;
                clicked |= response.clicked();
            });
            (rect, clicked)
        };
        let (rect, _) = press(None);
        assert!(press(Some(rect.center())).1, "the middle clicks");
        assert!(!press(Some(rect.min + vec2(2.0, 2.0))).1, "the cut top left corner doesn't");
        assert!(!press(Some(rect.max - vec2(2.0, 2.0))).1, "nor the bottom right one");
        assert!(press(Some(pos2(rect.right() - 2.0, rect.top() + 2.0))).1, "the square corners do");
    }

    #[test]
    fn play_answers_only_inside_its_circle() {
        let t = crate::theme::tokens(Look::Future, true, Accent::Own);
        let press = |at: Option<Pos2>| {
            let ctx = egui::Context::default();
            let (mut rect, mut clicked) = (Rect::NOTHING, false);
            run(&ctx, at.map_or(vec![vec![]], click_at), |ui| {
                let before = ui.cursor().min;
                clicked |= play_button(ui, &t, false);
                rect = Rect::from_min_size(before, vec2(42.0, 42.0));
            });
            (rect, clicked)
        };
        let (rect, _) = press(None);
        assert!(press(Some(rect.center())).1);
        assert!(!press(Some(rect.min + vec2(3.0, 3.0))).1, "the square's corner is outside the circle");
    }

    #[test]
    fn a_menu_stands_on_a_cut_panel() {
        let t = crate::theme::tokens(Look::Future, true, Accent::Own);
        let ctx = egui::Context::default();
        crate::app::still_style(&ctx);
        let at = pos2(50.0, 50.0);
        let pointer = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
        let frames = vec![vec![egui::Event::PointerMoved(at)], vec![pointer(true)], vec![pointer(false)], vec![], vec![]];
        let output = run(&ctx, frames, |ui| {
            let row = ui.allocate_rect(Rect::from_min_size(Pos2::ZERO, vec2(200.0, 100.0)), egui::Sense::click());
            crate::ui::menu::context(&row, &t, |ui| {
                ui.label("Play next");
            });
        });
        let mut panels = 0;
        let mut frames_filled = 0;
        fn walk(shape: &egui::Shape, t: &Tokens, panels: &mut usize, frames_filled: &mut usize) {
            match shape {
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, t, panels, frames_filled)),
                egui::Shape::Path(path) if path.points.len() == 6 && path.fill == t.surface => *panels += 1,
                egui::Shape::Rect(rect) if rect.fill.a() > 0 => *frames_filled += 1,
                _ => {}
            }
        }
        for clipped in &output.shapes {
            walk(&clipped.shape, &t, &mut panels, &mut frames_filled);
        }
        assert_eq!(panels, 1, "the menu's cut panel");
        assert_eq!(frames_filled, 0, "egui's own square frame is left out");
    }

    #[test]
    fn future_rows_are_the_shared_32() {
        assert_eq!(crate::theme::tokens(Look::Future, false, Accent::Own).row_height, 32.0);
    }
}
