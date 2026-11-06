//! The Songs list: a row per song (only the rows in view are drawn), the
//! column headers that sort, and the selection.

use eframe::egui::{self, Align, Layout, RichText};
use egui_extras::{Column, TableBuilder};
use music_backend::view::songs::{SortKey, row_numbers};
use music_backend::view::text::format_time;
use music_core::TrackId;

use crate::songlist::{ListRow, SongList};
use crate::theme::Tokens;

/// What the person did in the list this frame.
#[derive(Default)]
pub struct Output {
    /// Play these songs from this one (a double-click).
    pub play: Option<(Vec<TrackId>, usize)>,
    /// The selected rows were dragged and dropped into this gap (0 to the row count): a playlist
    /// in its own order (tracklist.js onMove).
    pub drop: Option<usize>,
    /// Bring this row into view next (a drag held near the list's top or bottom edge).
    pub scroll_to: Option<usize>,
}

/// A drag of rows on its way: the gap it would drop into, and whether Esc cancelled it.
#[derive(Clone, Copy)]
struct Dragging {
    gap: usize,
    cancelled: bool,
}

/// The text columns' shares of the width left (styles.css --cols).
const SHARES: [f32; 4] = [2.2, 1.4, 1.4, 0.9];
const NUMBER: f32 = 32.0;
const TIME: f32 = 64.0;

/// Draw the list; `scroll_to` keeps that row in view (the keyboard's focus); `offset` scrolls there (measuring).
/// `id` keeps each list's scroll apart (the Songs tab's, a page's); `menu` draws a right-clicked
/// row's menu (the row, and whether it has a song). `progress`: how far the playing song is (0–1),
/// for looks that draw it on its row (Studio's playhead, Blue Archive's gauge). `covers` gives a
/// song's cover, for looks whose rows show them (Blue Archive's cards; asked only for the rows
/// in view).
#[allow(clippy::too_many_arguments)]
pub fn show<R: ListRow>(
    ui: &mut egui::Ui,
    model: &mut SongList<R>,
    t: &Tokens,
    current: Option<TrackId>,
    progress: f32,
    scroll_to: Option<usize>,
    offset: Option<f32>,
    id: &str,
    menu: &mut dyn FnMut(&mut egui::Ui, usize, bool),
    covers: &mut dyn FnMut(&egui::Context, TrackId) -> Option<egui::TextureHandle>,
) -> Output {
    let mut out = Output::default();
    // Studio: each song a lane of the arrangement, its clip and playhead behind the cells.
    let lanes = t.look == music_backend::settings::Look::Studio;
    let desk = crate::looks::studio::on_desk(t, ui.ctx());
    // Vinyl: each song printed like an LP's back cover (vinyl.css .row): its number on the
    // record, the title and the artist, a dotted leader to the length.
    let printed = t.look == music_backend::settings::Look::Vinyl;
    // Neon: each song a jukebox title strip, 56 tall with 8 under it (neon.css .row).
    let strips = t.look == music_backend::settings::Look::Neon;
    let neon_colors = crate::looks::neon::colors(t.dark, t.accent);
    // Future: each song a telemetry line, 32 tall with no gap (future.css .row), every width.
    let telemetry = t.look == music_backend::settings::Look::Future;
    let future_colors = crate::looks::future::colors(t);
    // DJ: the browser's dense numbered table, each song's edge in its genre's hot-cue colour
    // (dj.css .row), every width.
    let deck = t.look == music_backend::settings::Look::Dj;
    let hardware = crate::looks::dj::hardware(t.dark);
    // Blue Archive: each song a task card, 64 tall with 8 under it, with its cover and a yellow ▶
    // (bluearchive.css .row), every width.
    let tasks = t.look == music_backend::settings::Look::Bluearchive;
    let task_colors = crate::looks::bluearchive::colors(t);
    // Konosuba: each song a quest notice pinned to the board, 56 tall with 8 under it, its length
    // the reward (konosuba.css .row), every width.
    let notices = crate::looks::konosuba::is_konosuba(t);
    let board = crate::looks::konosuba::in_guild(t, ui.ctx());
    let saved_spacing = ui.spacing().item_spacing;
    if printed {
        // The grid's column gap.
        ui.spacing_mut().item_spacing.x = 12.0;
    }
    let spacing = ui.spacing().item_spacing;
    // Where lanes may draw: the list's area under the column heads (a cell clips to itself).
    let list_clip = ui.clip_rect();
    let headers = [("#", None), ("Title", Some(SortKey::Title)), ("Artist", Some(SortKey::Artist)), ("Album", Some(SortKey::Album)), ("Genre", Some(SortKey::Genre)), ("Time", Some(SortKey::Duration))];
    let sort = model.sort();
    let mut clicked_header = None;
    if printed {
        clicked_header = printed_heads(ui, t, &headers, sort);
        // The track listing is printed on paper (.tl-scroll).
        let paper = ui.available_rect_before_wrap();
        ui.painter().rect_filled(paper, 0.0, crate::looks::vinyl::room(t.dark).paper);
    }
    if strips {
        clicked_header = jukebox_heads(ui, t, &headers, sort);
        // .tl-scroll's padding above the first strip; the strips 8 apart, one cell each.
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing = egui::vec2(0.0, crate::looks::neon::STRIP_GAP);
    }
    if telemetry {
        let cols = |left: f32, right: f32| crate::looks::future::telemetry(left, right);
        let column = move |key: SortKey, left: f32, right: f32| {
            let c = cols(left, right);
            match key {
                SortKey::Title => c.title,
                SortKey::Artist => c.artist,
                SortKey::Album => c.album,
                SortKey::Genre => c.run,
                _ => c.time,
            }
        };
        clicked_header = column_heads(ui, t, &headers, sort, &column, 11.0, 1.1);
        // The lines one under the other, a row height apart (as the keys and pages count them).
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    }
    if deck {
        let column = |key: SortKey, left: f32, right: f32| {
            let c = crate::looks::dj::columns(left, right);
            match key {
                SortKey::Title => c.title,
                SortKey::Artist => c.artist,
                SortKey::Album => c.album,
                SortKey::Genre => c.genre,
                _ => c.time,
            }
        };
        // 11.5 points, spaced 0.06em (dj.css .tl-head).
        clicked_header = column_heads(ui, t, &headers, sort, &column, 11.5, 0.69);
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    }
    if tasks {
        clicked_header = chip_heads(ui, t, &headers, sort);
        // .tl-scroll's padding above the first card; the cards one under the other, a row apart.
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    }
    if notices {
        clicked_header = notice_heads(ui, t, &headers, sort, board);
        // .tl-scroll's padding above the first notice; the notices one under the other, a row apart.
        ui.add_space(8.0);
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
    }
    let text_width = (ui.available_width() - NUMBER - TIME - 24.0).max(200.0);
    let total: f32 = SHARES.iter().sum();
    let movable = model.movable();
    // The rows in view, top to bottom (where a drag would drop), and the row a drag started on.
    let mut spans: Vec<(usize, egui::Rangef)> = Vec::new();
    let mut drag_started = None;
    let mut table = TableBuilder::new(ui)
        .id_salt(id)
        .striped(false)
        // A playlist in its own order: rows can be dragged into another (tracklist.js movable).
        .sense(if movable { egui::Sense::click_and_drag() } else { egui::Sense::click() })
        .animate_scrolling(false)
        .cell_layout(Layout::left_to_right(Align::Center));
    if strips || telemetry || deck || tasks || notices {
        table = table.column(Column::remainder());
    } else if printed {
        // mark, no, the title to the leader, time (vinyl.css grid-template-columns).
        table = table.column(Column::exact(22.0)).column(Column::exact(34.0)).column(Column::remainder().clip(true)).column(Column::exact(52.0));
    } else {
        table = table.column(Column::exact(NUMBER));
        for share in SHARES {
            table = table.column(Column::exact(text_width * share / total).clip(true));
        }
        table = table.column(Column::exact(TIME));
    }
    if let Some(row) = scroll_to {
        table = table.scroll_to_row(row, None);
    }
    if let Some(offset) = offset {
        table = table.vertical_scroll_offset(offset);
    }
    let rows = model.visible().len();
    let mut right_click = None;
    let mut clicks: Vec<(usize, egui::Modifiers, bool)> = Vec::new();
    // A card's ▶ was clicked: play from there (tracklist.js, .go).
    let mut go = None;
    let list_clip = std::cell::Cell::new(list_clip);
    let heads = |mut header: egui_extras::TableRow<'_, '_>| {
        for (label, key) in headers {
            header.col(|ui| {
                list_clip.set(list_clip.get().with_min_y(list_clip.get().min.y.max(ui.max_rect().bottom() + spacing.y * 0.5)));
                let arrow = match (key, sort) {
                    (Some(k), Some((s, up))) if k == s => if up { " ▲" } else { " ▼" },
                    _ => "",
                };
                let text = if desk {
                    // The desk's column heads: the numbers font, capitals, spaced.
                    RichText::new(format!("{}{arrow}", label.to_uppercase())).color(t.muted).size(11.5).family(crate::fonts::numbers()).extra_letter_spacing(0.7)
                } else {
                    RichText::new(format!("{label}{arrow}")).color(t.muted).size(12.5)
                };
                match key {
                    Some(key) => {
                        if ui.add(egui::Label::new(text).sense(egui::Sense::click())).clicked() {
                            clicked_header = Some(key);
                        }
                    }
                    None => {
                        ui.label(text);
                    }
                }
            });
        }
    };
    let body = |body: egui_extras::TableBody<'_>| {
        // Neon's strips are 56 tall, 8 apart: 64 a row, as the keys and pages count them.
        let height = if strips { crate::looks::neon::STRIP } else { t.row_height };
        body.rows(height, rows, |mut row| {
            let r = row.index();
            let Some(song) = model.row(r) else { return };
            let found = song.track_id().is_some();
            let playing = found && current == song.track_id();
            let selected = model.is_selected(r) || playing;
            // Lanes and strips paint their own background.
            row.set_selected(selected && !lanes && !strips && !telemetry && !deck && !tasks && !notices);
            if lanes || strips || telemetry || deck || tasks || notices {
                row.set_hovered(false);
            }
            let color = if playing { t.accent } else { t.text };
            let numbers = row_numbers(r, song.track_no());
            let mut slot = None;
            let (mut mark, mut time) = (egui::Rect::NOTHING, egui::Rect::NOTHING);
            // The strip's cell: painted once the row knows whether it's hovered.
            let mut strip_cell = None;
            // A card's ▶, over the card (added in its cell, so it answers before the row).
            let mut go_button = None;
            if tasks {
                row.col(|ui| {
                    let rect = ui.max_rect();
                    if found {
                        let go = crate::looks::bluearchive::card(rect, 0.0).go;
                        let mut response = ui.interact(go, ui.scope_id().with("ba-go"), egui::Sense::click());
                        crate::looks::future::trim(&mut response, |p| crate::looks::bluearchive::inside_slant(go, 7.0, 7.0, p));
                        go_button = Some(response);
                    }
                    strip_cell = Some((rect, ui.painter().clone()));
                });
            } else if strips || telemetry || deck || notices {
                row.col(|ui| strip_cell = Some((ui.max_rect(), ui.painter().clone())));
            } else if printed {
                let text = |key| song.sort_text(key).unwrap_or("");
                let line = Printed { no: &numbers.no, title: text(SortKey::Title), artist: if found { text(SortKey::Artist) } else { "" }, time: format_time(song.duration_ms()), playing, found };
                print_row(&mut row, t, &line);
            } else {
                row.col(|ui| {
                    mark = ui.max_rect();
                    if lanes {
                        let mut painter = ui.painter().clone();
                        painter.set_clip_rect(list_clip.get());
                        slot = Some((painter, ui.painter().add(egui::Shape::Noop)));
                        // The lane number, or the playing song's bars, standing still.
                        let center = ui.max_rect().center();
                        if playing {
                            crate::looks::studio::paint_bars(ui.painter(), center, t.accent);
                        } else {
                            ui.painter().text(center, egui::Align2::CENTER_CENTER, numbers.n.to_string(), egui::FontId::new(12.0, crate::fonts::numbers()), t.muted);
                        }
                        return;
                    }
                    let mark = if playing { "♪".to_string() } else { numbers.n.to_string() };
                    ui.label(RichText::new(mark).color(if playing { t.accent } else { t.muted }).size(12.5));
                });
                let cell = |ui: &mut egui::Ui, text: &str, strong: bool| {
                    let text = RichText::new(text).color(if strong { color } else { t.muted });
                    ui.add(egui::Label::new(text).truncate());
                };
                let text = |key| song.sort_text(key).unwrap_or("");
                if found {
                    row.col(|ui| cell(ui, text(SortKey::Title), true));
                    row.col(|ui| cell(ui, text(SortKey::Artist), false));
                    row.col(|ui| cell(ui, text(SortKey::Album), false));
                    row.col(|ui| cell(ui, text(SortKey::Genre), false));
                } else {
                    // A playlist entry whose file wasn't found: greyed, "Not found" (tracklist.js).
                    let dim = |ui: &mut egui::Ui, text: &str| {
                        ui.add(egui::Label::new(RichText::new(text).color(t.muted.gamma_multiply(0.7))).truncate());
                    };
                    row.col(|ui| dim(ui, text(SortKey::Title)));
                    row.col(|ui| dim(ui, "Not found"));
                    row.col(|ui| dim(ui, ""));
                    row.col(|ui| dim(ui, ""));
                }
                row.col(|ui| {
                    time = ui.max_rect();
                    ui.add(egui::Label::new(RichText::new(format_time(song.duration_ms())).family(crate::fonts::still_numbers(t.look)).color(t.muted)).truncate());
                });
            }
            let mut response = row.response();
            spans.push((r, response.rect.y_range()));
            if let Some((rect, painter)) = strip_cell.as_ref().filter(|_| tasks) {
                // Only the card answers, not the gap under it or its rounded corners.
                let card = crate::looks::bluearchive::card(*rect, 0.0).card;
                crate::looks::future::trim(&mut response, |p| crate::looks::neon::inside_rounded(card, t.radius, p));
                let text = |key| song.sort_text(key).unwrap_or("");
                let time = format_time(song.duration_ms());
                let cover = song.track_id().and_then(|id| covers(painter.ctx(), id));
                let go_hovered = go_button.as_ref().is_some_and(|g| g.hovered());
                let task = crate::looks::bluearchive::Task {
                    title: text(SortKey::Title),
                    artist: if found { text(SortKey::Artist) } else { "" },
                    album: text(SortKey::Album),
                    genre: text(SortKey::Genre),
                    time: &time,
                    cover: cover.as_ref(),
                    playing,
                    selected: model.is_selected(r),
                    hovered: response.hovered() || go_hovered,
                    found,
                    progress,
                    go_hovered,
                };
                // A name cut short shows whole while the pointer is on it.
                for (at, words) in crate::looks::bluearchive::paint_card(painter, *rect, t, &task_colors, &task) {
                    if response.hover_pos().is_some_and(|p| at.contains(p)) {
                        response.clone().on_hover_text(words);
                    }
                }
                if let Some(g) = &go_button {
                    if g.clicked() {
                        go = Some(r);
                    }
                    // A right-click on ▶ is the row's (it bubbles up to .row in the web UI).
                    if g.secondary_clicked() {
                        right_click = Some(r);
                    }
                    crate::ui::menu::context(g, t, |ui| menu(ui, r, found));
                }
            } else if let Some((rect, painter)) = strip_cell.as_ref().filter(|_| notices) {
                use crate::looks::konosuba;
                let time = format_time(song.duration_ms());
                // Only the notice answers, not the gap under it.
                let (notice, _) = konosuba::notice_in(painter, t, *rect, &time);
                crate::looks::future::trim(&mut response, |p| konosuba::inside_notice(&notice, p));
                let text = |key| song.sort_text(key).unwrap_or("");
                let quest = konosuba::Quest { title: text(SortKey::Title), artist: text(SortKey::Artist), time: &time, playing, selected: model.is_selected(r), hovered: response.hovered(), found };
                // A name cut short shows whole while the pointer is on it.
                for (at, words) in konosuba::paint_notice(painter, *rect, t, &quest) {
                    if response.hover_pos().is_some_and(|p| at.contains(p)) {
                        response.clone().on_hover_text(words);
                    }
                }
            } else if let Some((rect, painter)) = strip_cell.as_ref().filter(|_| deck) {
                let text = |key| song.sort_text(key).unwrap_or("");
                let time = format_time(song.duration_ms());
                let genre = if found { text(SortKey::Genre) } else { "" };
                let cue = (!genre.is_empty()).then(|| music_backend::view::groups::cue_of(genre));
                let line = crate::looks::dj::Row { n: numbers.n, title: text(SortKey::Title), artist: text(SortKey::Artist), album: text(SortKey::Album), genre, time: &time, cue, playing, selected: model.is_selected(r), hovered: response.hovered(), found };
                crate::looks::dj::paint_row(painter, *rect, t, &hardware, &line);
            } else if let Some((rect, painter)) = strip_cell.as_ref().filter(|_| telemetry) {
                let text = |key| song.sort_text(key).unwrap_or("");
                let time = format_time(song.duration_ms());
                let line = crate::looks::future::Line { n: numbers.n, title: text(SortKey::Title), artist: text(SortKey::Artist), album: text(SortKey::Album), time: &time, playing, selected: model.is_selected(r), hovered: response.hovered(), found };
                crate::looks::future::paint_line(painter, *rect, t, &future_colors, &line);
            } else if let Some((rect, painter)) = strip_cell {
                let text = |key| song.sort_text(key).unwrap_or("");
                let time = format_time(song.duration_ms());
                let line = crate::looks::neon::StripLine { index: r, title: text(SortKey::Title), artist: text(SortKey::Artist), time: &time, playing, selected: model.is_selected(r), hovered: response.hovered(), found };
                crate::looks::neon::paint_strip(&painter, rect, t, &neon_colors, &line);
            }
            if let Some((painter, index)) = slot {
                let background = if selected {
                    Some(t.select)
                } else if response.hovered() {
                    Some(t.raised)
                } else {
                    None
                };
                let cue = song.sort_text(SortKey::Genre).filter(|g| found && !g.is_empty()).map(music_backend::view::groups::cue_of);
                let lane = crate::looks::studio::Lane {
                    row: mark.union(time).expand2(spacing * 0.5),
                    start: mark.right(),
                    end: time.left() - spacing.x,
                    length: music_backend::view::songs::lane_length(song.duration_ms()),
                    cue,
                    background,
                    progress: playing.then_some(progress),
                };
                painter.set(index, crate::looks::studio::lane_shapes(t, &lane));
            }
            // Read once the row is trimmed to what it draws: a drag from a gap between cards or
            // notices, or from Blue Archive's ▶ (which plays), isn't a drag of the row.
            let from_go = go_button.as_ref().is_some_and(|g| response.ctx.input(|i| i.pointer.press_origin()).is_some_and(|p| g.rect.contains(p)));
            if response.drag_started() && !from_go {
                drag_started = Some(r);
            }
            if response.secondary_clicked() {
                right_click = Some(r);
            }
            crate::ui::menu::context(&response, t, |ui| menu(ui, r, found));
            if response.clicked() || response.double_clicked() {
                let mods = response.ctx.input(|i| i.modifiers);
                clicks.push((r, mods, response.double_clicked()));
            }
        });
    };
    if printed || strips || telemetry || deck || tasks || notices {
        table.body(body);
    } else {
        table.header(t.row_height, heads).body(body);
    }
    ui.spacing_mut().item_spacing = saved_spacing;
    drag_rows(ui, t, model, id, movable, &spans, drag_started, &mut out);
    if let Some(key) = clicked_header {
        model.click_header(key);
    }
    if let Some(row) = right_click {
        model.right_click(row);
    }
    if let Some(row) = go {
        out.play = model.play_request(row);
    }
    for (row, mods, double) in clicks {
        if double {
            out.play = model.play_request(row);
        } else {
            model.click_row(row, mods.command, mods.shift);
        }
    }
    out
}

/// A drag of the selected rows (tracklist.js): a drag from a row not selected selects just it;
/// a line shows the gap it would drop into; held near the list's top or bottom edge it brings the
/// row past it into view; Esc drops nothing; letting go drops the rows into the gap.
#[allow(clippy::too_many_arguments)]
fn drag_rows<R: ListRow>(ui: &mut egui::Ui, t: &Tokens, model: &mut SongList<R>, id: &str, movable: bool, spans: &[(usize, egui::Rangef)], started: Option<usize>, out: &mut Output) {
    let state_id = egui::Id::unique(("song-drag", id));
    // A list that can't be reordered now (searched or sorted meanwhile) ends the drag: nothing
    // drops, then or later.
    if !movable {
        ui.data_mut(|d| d.remove::<Dragging>(state_id));
        return;
    }
    let mut state: Option<Dragging> = ui.data(|d| d.get_temp(state_id));
    // A press with Shift, Ctrl or ⌘ held changes the selection; it never drags (tracklist.js).
    let mods = ui.input(|i| i.modifiers);
    let started = started.filter(|_| !(mods.shift || mods.ctrl || mods.command));
    if let Some(row) = started {
        if !model.is_selected(row) {
            model.click_row(row, false, false);
        }
        state = Some(Dragging { gap: row, cancelled: false });
    }
    let Some(mut drag) = state else { return };
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        drag.cancelled = true;
    }
    let pointer = ui.ctx().pointer_latest_pos();
    if let (false, Some(p)) = (drag.cancelled, pointer) {
        if let Some(gap) = drop_gap(spans, p.y) {
            drag.gap = gap;
        }
        if let Some(y) = gap_line(spans, drag.gap) {
            let x = ui.clip_rect().x_range();
            ui.painter().hline(x, y, egui::Stroke::new(2.0, t.accent));
        }
        // Near an edge: the row past it comes into view, a row at a time while held there.
        if let (Some(&(first, top)), Some(&(last, bottom))) = (spans.first(), spans.last()) {
            if p.y < top.min + top.span() && first > 0 {
                out.scroll_to = Some(first - 1);
            } else if p.y > bottom.max - bottom.span() && last + 1 < model.visible().len() {
                out.scroll_to = Some(last + 1);
            }
            // A row at a time, about 20 a second while held (the web UI's 12 px a frame).
            if out.scroll_to.is_some() {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
            }
        }
    }
    // It drops on the frame the button is let go; a drag found with the button up otherwise
    // (let go where this list didn't see it) is forgotten.
    let (down, released) = ui.input(|i| (i.pointer.primary_down(), i.pointer.primary_released()));
    if down {
        ui.data_mut(|d| d.insert_temp(state_id, drag));
    } else {
        ui.data_mut(|d| d.remove::<Dragging>(state_id));
        if released && !drag.cancelled {
            out.drop = Some(drag.gap);
        }
    }
}

/// The gap a dragged row would drop into, from the rows in view (`rows`: index and span, top to
/// bottom) and the pointer's height: before the first row whose middle is below it, else after
/// the last (tracklist.js: the nearest row edge). None with no rows in view.
pub fn drop_gap(rows: &[(usize, egui::Rangef)], y: f32) -> Option<usize> {
    let &(last, _) = rows.last()?;
    Some(rows.iter().find(|(_, span)| span.center() > y).map_or(last + 1, |&(index, _)| index))
}

/// Where the line showing `gap` goes: the top of the row after it, or the bottom of the last row
/// in view; None when it's out of view.
pub fn gap_line(rows: &[(usize, egui::Rangef)], gap: usize) -> Option<f32> {
    if let Some((_, span)) = rows.iter().find(|(index, _)| *index == gap) {
        return Some(span.min);
    }
    rows.last().filter(|(index, _)| index + 1 == gap).map(|(_, span)| span.max)
}

/// Vinyl's column heads: the sortable ones in a row in small capitals of the record font, the
/// sorted one and a hovered one in the text colour (vinyl.css .tl-head). Gives the one clicked.
fn printed_heads(ui: &mut egui::Ui, t: &Tokens, headers: &[(&str, Option<SortKey>)], sort: Option<(SortKey, bool)>) -> Option<SortKey> {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), t.row_height), egui::Sense::hover());
    let mut x = rect.left() + 8.0;
    let mut clicked = None;
    for &(label, key) in headers {
        let Some(key) = key else { continue };
        let arrow = match sort {
            Some((s, up)) if s == key => if up { " ▲" } else { " ▼" },
            _ => "",
        };
        let mut job = crate::looks::vinyl::small_caps(label, 12.5, crate::fonts::record_text(), egui::Color32::PLACEHOLDER, 0.5);
        job.append(arrow, 0.0, egui::TextFormat::simple(egui::FontId::proportional(8.0), egui::Color32::PLACEHOLDER));
        let galley = ui.painter().layout_job(job);
        let at = egui::Rect::from_min_size(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley.size());
        let response = ui.interact(at.expand2(egui::vec2(2.0, 4.0)), ui.scope_id().with(("printed-head", label)), egui::Sense::click());
        let lit = response.hovered() || !arrow.is_empty();
        ui.painter().galley(at.min, galley, if lit { t.text } else { t.muted });
        if response.clicked() {
            clicked = Some(key);
        }
        x = at.right() + 14.0;
    }
    clicked
}

/// Konosuba's column heads (konosuba.css .tl-head): the sortable ones in a row, 10 apart, 8 in, in
/// small capitals of the record font spaced 0.04em; muted (on the board, the oak's colour), the
/// sorted one and a hovered one in the text colour. Gives the one clicked.
fn notice_heads(ui: &mut egui::Ui, t: &Tokens, headers: &[(&str, Option<SortKey>)], sort: Option<(SortKey, bool)>, board: bool) -> Option<SortKey> {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::hover());
    let rest = if board { crate::looks::konosuba::wood(t.dark).on_wood } else { t.muted };
    // 8 in from the library's edge, the notices 10 (the list is 10 in already).
    let mut x = rect.left() - 2.0;
    let mut clicked = None;
    for &(label, key) in headers {
        let Some(key) = key else { continue };
        let arrow = match sort {
            Some((s, up)) if s == key => if up { "▲" } else { "▼" },
            _ => "",
        };
        let mut job = crate::looks::vinyl::small_caps(label, 12.5, crate::fonts::record_text(), egui::Color32::PLACEHOLDER, 0.5);
        if !arrow.is_empty() {
            job.append(arrow, 4.0, egui::TextFormat::simple(egui::FontId::proportional(8.0), egui::Color32::PLACEHOLDER));
        }
        let galley = ui.painter().layout_job(job);
        // Each is a button 26 tall round its words (.tl-head .sort).
        let button = egui::Rect::from_min_size(egui::pos2(x, rect.center().y - 13.0), egui::vec2(galley.size().x, 26.0));
        let response = ui.interact(button, ui.scope_id().with(("notice-head", label)), egui::Sense::click());
        let lit = response.hovered() || !arrow.is_empty();
        ui.painter().galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, if lit { t.text } else { rest });
        if response.clicked() {
            clicked = Some(key);
        }
        x = button.right() + 10.0;
    }
    clicked
}

/// Blue Archive's column heads: the sortable ones as slanted chips in a row, 6 apart, 20 in from
/// the list's edge (bluearchive.css .tl-head: padded 10 12 4 20; the list is 10 in already).
/// Gives the one clicked.
fn chip_heads(ui: &mut egui::Ui, t: &Tokens, headers: &[(&str, Option<SortKey>)], sort: Option<(SortKey, bool)>) -> Option<SortKey> {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::hover());
    let mut x = rect.left() + 10.0;
    let mut clicked = None;
    for (i, &(label, key)) in headers.iter().enumerate() {
        let Some(key) = key else { continue };
        let arrow = match sort {
            Some((s, up)) if s == key => if up { "▲" } else { "▼" },
            _ => "",
        };
        let (response, width) = crate::looks::bluearchive::head_chip(ui, t, egui::pos2(x, rect.top() + 6.0), label, arrow, i);
        if response.clicked() {
            clicked = Some(key);
        }
        x += width + 6.0;
    }
    clicked
}

/// Neon's column heads: the sortable ones in a row, 8 apart, as capitals of the record font in
/// pills 26 tall; the sorted one and a hovered one in the text colour (neon.css .tl-head). Gives
/// the one clicked.
fn jukebox_heads(ui: &mut egui::Ui, t: &Tokens, headers: &[(&str, Option<SortKey>)], sort: Option<(SortKey, bool)>) -> Option<SortKey> {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::hover());
    let mut x = rect.left() + 8.0;
    let mut clicked = None;
    for &(label, key) in headers {
        let Some(key) = key else { continue };
        let arrow = match sort {
            Some((s, up)) if s == key => if up { " ▲" } else { " ▼" },
            _ => "",
        };
        let mut job = egui::text::LayoutJob::default();
        let spaced = egui::TextFormat { font_id: egui::FontId::new(12.5, crate::fonts::record()), color: egui::Color32::PLACEHOLDER, extra_letter_spacing: 1.0, ..Default::default() };
        job.append(&label.to_uppercase(), 0.0, spaced);
        job.append(arrow, 0.0, egui::TextFormat::simple(egui::FontId::proportional(8.0), egui::Color32::PLACEHOLDER));
        let galley = ui.painter().layout_job(job);
        let pill = egui::Rect::from_min_size(egui::pos2(x, rect.center().y - 13.0), egui::vec2(galley.size().x + 20.0, 26.0));
        let response = ui.interact(pill, ui.scope_id().with(("jukebox-head", label)), egui::Sense::click());
        let lit = response.hovered() || !arrow.is_empty();
        ui.painter().galley(egui::pos2(pill.left() + 10.0, pill.center().y - galley.size().y / 2.0), galley, if lit { t.text } else { t.muted });
        if response.clicked() {
            clicked = Some(key);
        }
        x = pill.right() + 8.0;
    }
    clicked
}

/// Column heads over a look's own columns (future.css, dj.css .tl-head): capitals of the
/// numbers font at `size`, spaced `spacing`, each over the column `column` gives for it (from
/// the row's left and right): Time at its right; the sorted one and a hovered one in the text
/// colour; a line under them. Each answers across its column, 26 tall. Gives the one clicked.
fn column_heads(ui: &mut egui::Ui, t: &Tokens, headers: &[(&str, Option<SortKey>)], sort: Option<(SortKey, bool)>, column: &dyn Fn(SortKey, f32, f32) -> egui::Rangef, size: f32, spacing: f32) -> Option<SortKey> {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::hover());
    let mut clicked = None;
    for &(label, key) in headers {
        let Some(key) = key else { continue };
        let column = column(key, rect.left(), rect.right());
        let arrow = match sort {
            Some((s, up)) if s == key => if up { " ▲" } else { " ▼" },
            _ => "",
        };
        let spaced = egui::TextFormat { font_id: egui::FontId::new(size, crate::fonts::numbers()), color: egui::Color32::PLACEHOLDER, extra_letter_spacing: spacing, ..Default::default() };
        let mut job = egui::text::LayoutJob::default();
        job.append(&label.to_uppercase(), 0.0, spaced);
        job.append(arrow, 0.0, egui::TextFormat::simple(egui::FontId::proportional(8.0), egui::Color32::PLACEHOLDER));
        job.wrap = egui::text::TextWrapping::truncate_at_width(column.span().max(1.0));
        let galley = ui.painter().layout_job(job);
        let cell = egui::Rect::from_x_y_ranges(column, egui::Rangef::new(rect.center().y - 13.0, rect.center().y + 13.0));
        let response = ui.interact(cell, ui.scope_id().with(("column-head", label)), egui::Sense::click());
        let lit = response.hovered() || !arrow.is_empty();
        let x = if key == SortKey::Duration { column.max - galley.size().x } else { column.min };
        ui.painter().galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, if lit { t.text } else { t.muted });
        if response.clicked() {
            clicked = Some(key);
        }
    }
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, egui::Stroke::new(1.0, t.line));
    clicked
}

/// A printed row's words.
struct Printed<'a> {
    /// The track number on its record (empty when not known).
    no: &'a str,
    title: &'a str,
    artist: &'a str,
    time: String,
    playing: bool,
    found: bool,
}

/// One song printed like an LP's back cover (vinyl.css .row): the playing one's bars, the track
/// number, the title, "— the artist" in italics, a dotted leader and the length; the playing
/// title underlined in red pencil.
fn print_row(row: &mut egui_extras::TableRow<'_, '_>, t: &Tokens, line: &Printed) {
    use crate::looks::vinyl;
    row.col(|ui| {
        if line.playing {
            crate::looks::studio::paint_bars(ui.painter(), ui.max_rect().center(), t.accent);
        }
    });
    row.col(|ui| {
        let at = ui.max_rect().right_center();
        ui.painter().text(at, egui::Align2::RIGHT_CENTER, line.no, egui::FontId::new(14.0, crate::fonts::record_text()), t.muted);
    });
    row.col(|ui| {
        let cell = ui.max_rect();
        let painter = ui.painter();
        let ink = if line.found { t.text } else { t.muted };
        let format = |size: f32, family: egui::FontFamily, italics: bool| egui::TextFormat { font_id: egui::FontId::new(size, family), color: egui::Color32::PLACEHOLDER, italics, ..Default::default() };
        let lay = |text: &str, format: egui::TextFormat, width: f32| {
            let mut job = egui::text::LayoutJob::single_section(text.to_string(), format);
            job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(1.0));
            painter.layout_job(job)
        };
        // The playing title is bolder (.row.current .title, 600).
        let title_format = format(15.0, if line.playing { crate::fonts::record() } else { crate::fonts::record_text() }, !line.found);
        let artist_format = format(14.0, egui::FontFamily::Proportional, true);
        let artist = if line.artist.is_empty() { String::new() } else { format!("— {}", line.artist) };
        let natural = |text: &str, format: egui::TextFormat| if text.is_empty() { 0.0 } else { lay(text, format, f32::INFINITY).size().x };
        // Title | artist | a leader at least 24 wide, 12 apart.
        let room = cell.width() - 24.0 - 24.0;
        let (title_w, artist_w) = vinyl::fit_two(natural(line.title, title_format.clone()), natural(&artist, artist_format.clone()), room);
        let title = lay(line.title, title_format, title_w);
        let middle = cell.center().y;
        let title_rect = egui::Rect::from_min_size(egui::pos2(cell.left(), middle - title.size().y / 2.0), title.size());
        painter.galley(title_rect.min, title, ink);
        if line.playing {
            // The pencil's 6-point tile under the title's 3-point padding.
            vinyl::paint_pencil(painter, title_rect.left(), title_rect.right(), title_rect.bottom() + 1.0, 40.0, 1.25);
        }
        let mut lead = cell.left() + title_w + 12.0;
        if !artist.is_empty() {
            let galley = lay(&artist, artist_format, artist_w);
            painter.galley(egui::pos2(lead, middle - galley.size().y / 2.0), galley, t.muted);
        }
        lead += artist_w + 12.0;
        // The album cell is the dotted leader to the length, on the line the words stand on.
        let dots = middle + 5.0;
        for x in vinyl::leader(lead, cell.right()) {
            painter.circle_filled(egui::pos2(x, dots), 0.9, t.muted);
        }
    });
    row.col(|ui| {
        let at = ui.max_rect().right_center();
        ui.painter().text(at, egui::Align2::RIGHT_CENTER, &line.time, egui::FontId::new(14.0, crate::fonts::record_text()), t.muted);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drop_gap_is_the_nearest_row_edge() {
        // Rows 10–12 in view, 32 tall from y 100 (tracklist.js: round(y / rowHeight)).
        let rows = [(10, egui::Rangef::new(100.0, 132.0)), (11, egui::Rangef::new(132.0, 164.0)), (12, egui::Rangef::new(164.0, 196.0))];
        assert_eq!(drop_gap(&rows, 90.0), Some(10), "above them all: before the first in view");
        assert_eq!(drop_gap(&rows, 110.0), Some(10), "the top half of row 10: before it");
        assert_eq!(drop_gap(&rows, 120.0), Some(11), "its bottom half: after it");
        assert_eq!(drop_gap(&rows, 170.0), Some(12));
        assert_eq!(drop_gap(&rows, 300.0), Some(13), "below them all: after the last");
        assert_eq!(drop_gap(&[], 100.0), None);
        // Where the line goes for each gap.
        assert_eq!(gap_line(&rows, 10), Some(100.0));
        assert_eq!(gap_line(&rows, 12), Some(164.0));
        assert_eq!(gap_line(&rows, 13), Some(196.0));
        assert_eq!(gap_line(&rows, 20), None, "out of view");
    }

    /// A playlist of five songs, in its own order.
    fn five() -> SongList<music_backend::view::playlists::PlaylistRow> {
        use music_backend::backend::TrackDto;
        use music_backend::view::naming::{AliasIndex, Lang, shown_track};
        let song = |id: u32| {
            let dto = TrackDto { id, title: format!("Song {id}"), artist: None, album: None, album_artist: None, track_no: None, disc_no: None, duration_ms: Some(1000), genre: None, file: format!("{id}.flac"), folder: String::new() };
            shown_track(&AliasIndex::new(&[]), Lang::En, &dto)
        };
        let rows = (0..5).map(|key| music_backend::view::playlists::PlaylistRow { key, label: String::new(), duration_ms: Some(1000), track: Some(song(key as u32)) }).collect();
        let mut list = SongList::new();
        list.set_rows(rows, true, false);
        list
    }

    /// Draw `list` for each frame of events; the gap each frame dropped into.
    fn drag_frames(list: &mut SongList<music_backend::view::playlists::PlaylistRow>, frames: Vec<Vec<egui::Event>>) -> Vec<Option<usize>> {
        let ctx = egui::Context::default();
        let t = crate::theme::tokens(music_backend::settings::Look::Material, false, music_backend::settings::Accent::Own);
        let screen = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0)));
        frames
            .into_iter()
            .enumerate()
            .map(|(i, events)| {
                let mut got = None;
                let input = egui::RawInput { events, screen_rect: screen, time: Some(i as f64 * 0.1), ..Default::default() };
                ctx.run_ui(input, |ui| {
                    got = show(ui, list, &t, None, 0.0, None, None, "page", &mut |_, _, _| {}, &mut |_, _| None).drop;
                })
                .textures_delta
                .clear();
                got
            })
            .collect()
    }

    fn pointer(at: egui::Pos2, pressed: Option<bool>) -> Vec<egui::Event> {
        let mut events = vec![egui::Event::PointerMoved(at)];
        if let Some(pressed) = pressed {
            events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        }
        events
    }

    #[test]
    fn dragging_rows_drops_them_into_a_gap() {
        // The heads take the top 32; rows are 32 tall under them: row 0 around y 48, row 3 at 144.
        let row = |r: f32| egui::pos2(200.0, 32.0 + 16.0 + r * 32.0);
        let mut list = five();
        let frames = vec![
            pointer(row(0.0), None),
            pointer(row(0.0), Some(true)),
            pointer(row(0.0) + egui::vec2(0.0, 10.0), None),
            pointer(row(3.3), None),
            pointer(row(3.3), Some(false)),
            vec![],
        ];
        let got = drag_frames(&mut list, frames);
        let drops: Vec<usize> = got.iter().filter_map(|g| *g).collect();
        assert_eq!(drops, [3], "dropped once, into the gap above row 3");
        assert!(list.is_selected(0), "the dragged row was selected");

        // Esc drops nothing.
        let mut list = five();
        let frames = vec![
            pointer(row(0.0), None),
            pointer(row(0.0), Some(true)),
            pointer(row(0.0) + egui::vec2(0.0, 10.0), None),
            vec![egui::Event::PointerMoved(row(3.3)), egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }],
            pointer(row(3.3), Some(false)),
            vec![],
        ];
        let got = drag_frames(&mut list, frames);
        assert!(got.iter().all(Option::is_none));
    }

    /// One frame per item: the query to set before it (when Some), then its events; the keys held
    /// are those of its pointer button events (Shift held for the whole press, as a window has it).
    fn frames_with_queries(list: &mut SongList<music_backend::view::playlists::PlaylistRow>, frames: Vec<(Option<&str>, Vec<egui::Event>)>) -> Vec<Option<usize>> {
        let mut held = egui::Modifiers::NONE;
        let ctx = egui::Context::default();
        let t = crate::theme::tokens(music_backend::settings::Look::Material, false, music_backend::settings::Accent::Own);
        let screen = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 600.0)));
        frames
            .into_iter()
            .enumerate()
            .map(|(i, (query, events))| {
                if let Some(query) = query {
                    list.set_query(query);
                }
                let mut events = events;
                let pressed = events.iter().find_map(|e| match e {
                    egui::Event::PointerButton { pressed, modifiers, .. } => Some(if *pressed { *modifiers } else { egui::Modifiers::NONE }),
                    _ => None,
                });
                if let Some(now) = pressed.filter(|now| *now != held) {
                    held = now;
                    events.insert(0, egui::Event::ModifiersChanged(now));
                }
                let mut got = None;
                let input = egui::RawInput { events, screen_rect: screen, time: Some(i as f64 * 0.1), ..Default::default() };
                ctx.run_ui(input, |ui| {
                    got = show(ui, list, &t, None, 0.0, None, None, "page", &mut |_, _, _| {}, &mut |_, _| None).drop;
                })
                .textures_delta
                .clear();
                got
            })
            .collect()
    }

    #[test]
    fn a_drag_cut_short_by_a_search_drops_nothing_later() {
        // Typing during a drag filters the list (it can't be reordered then): the drag is over,
        // and clearing the search later doesn't drop it.
        let row = |r: f32| egui::pos2(200.0, 32.0 + 16.0 + r * 32.0);
        let mut list = five();
        let frames = vec![
            (None, pointer(row(0.0), None)),
            (None, pointer(row(0.0), Some(true))),
            (None, pointer(row(0.0) + egui::vec2(0.0, 10.0), None)),
            (None, pointer(row(3.3), None)),
            (Some("song"), pointer(row(3.3), None)),
            (Some("song"), pointer(row(3.3), Some(false))),
            (Some(""), vec![]),
            (None, vec![]),
        ];
        let got = frames_with_queries(&mut list, frames);
        assert!(got.iter().all(Option::is_none), "{got:?}");
    }

    #[test]
    fn a_drag_with_shift_or_ctrl_held_moves_nothing() {
        // tracklist.js: a press with Shift, Ctrl or ⌘ held changes the selection, never drags.
        let row = |r: f32| egui::pos2(200.0, 32.0 + 16.0 + r * 32.0);
        let shift = |pressed| egui::Event::PointerButton { pos: row(0.0), button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::SHIFT };
        let mut list = five();
        let frames = vec![
            (None, pointer(row(0.0), None)),
            (None, vec![egui::Event::PointerMoved(row(0.0)), shift(true)]),
            (None, pointer(row(0.0) + egui::vec2(0.0, 10.0), None)),
            (None, pointer(row(3.3), None)),
            (None, vec![egui::Event::PointerMoved(row(3.3)), shift(false)]),
            (None, vec![]),
        ];
        let got = frames_with_queries(&mut list, frames);
        assert!(got.iter().all(Option::is_none), "{got:?}");
    }
}