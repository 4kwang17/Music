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

/// future.css's breakpoint: the bridge from 981 points.
pub const WIDE: f32 = 981.0;
/// The bridge needs this much height too: the status bar, the control strip and the viewport
/// (its cover, rings and names) take it all (the CSS has no such floor; below it the shared
/// layout stays usable).
pub const TALL: f32 = 520.0;
/// The status bar's row, the control strip's, the viewport's column and the trajectory's.
pub const TOP: f32 = 52.0;
pub const STRIP: f32 = 76.0;
pub const NP: f32 = 420.0;
pub const QUEUE: f32 = 300.0;

/// Whether the window is the bridge: Future, wide and tall enough.
pub fn in_bridge_at(t: &Tokens, size: egui::Vec2) -> bool {
    t.look == music_backend::settings::Look::Future && size.x >= WIDE && size.y >= TALL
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
        assert!(in_bridge_at(&future, vec2(981.0, 960.0)));
        assert!(!in_bridge_at(&future, vec2(980.0, 960.0)), "max-width: 980px keeps the shared layout");
        assert!(!in_bridge_at(&crate::theme::tokens(Look::Neon, true, Accent::Own), vec2(1573.0, 960.0)));
        assert!(in_bridge_at(&future, vec2(1100.0, TALL)));
        assert!(!in_bridge_at(&future, vec2(1100.0, TALL - 1.0)), "too short for the viewport");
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
    fn future_rows_are_the_shared_32() {
        assert_eq!(crate::theme::tokens(Look::Future, false, Accent::Own).row_height, 32.0);
    }
}
