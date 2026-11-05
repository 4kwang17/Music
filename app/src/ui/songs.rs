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
}

/// The text columns' shares of the width left (styles.css --cols).
const SHARES: [f32; 4] = [2.2, 1.4, 1.4, 0.9];
const NUMBER: f32 = 32.0;
const TIME: f32 = 64.0;

/// Draw the list; `scroll_to` keeps that row in view (the keyboard's focus); `offset` scrolls there (measuring).
/// `id` keeps each list's scroll apart (the Songs tab's, a page's); `menu` draws a right-clicked
/// row's menu (the row, and whether it has a song).
#[allow(clippy::too_many_arguments)]
pub fn show<R: ListRow>(
    ui: &mut egui::Ui,
    model: &mut SongList<R>,
    t: &Tokens,
    current: Option<TrackId>,
    scroll_to: Option<usize>,
    offset: Option<f32>,
    id: &str,
    menu: &mut dyn FnMut(&mut egui::Ui, usize, bool),
) -> Output {
    let mut out = Output::default();
    let text_width = (ui.available_width() - NUMBER - TIME - 24.0).max(200.0);
    let total: f32 = SHARES.iter().sum();
    let mut table = TableBuilder::new(ui)
        .id_salt(id)
        .striped(false)
        .sense(egui::Sense::click())
        .animate_scrolling(false)
        .cell_layout(Layout::left_to_right(Align::Center))
        .column(Column::exact(NUMBER));
    for share in SHARES {
        table = table.column(Column::exact(text_width * share / total).clip(true));
    }
    table = table.column(Column::exact(TIME));
    if let Some(row) = scroll_to {
        table = table.scroll_to_row(row, None);
    }
    if let Some(offset) = offset {
        table = table.vertical_scroll_offset(offset);
    }
    let headers = [("#", None), ("Title", Some(SortKey::Title)), ("Artist", Some(SortKey::Artist)), ("Album", Some(SortKey::Album)), ("Genre", Some(SortKey::Genre)), ("Time", Some(SortKey::Duration))];
    let sort = model.sort();
    let mut clicked_header = None;
    let rows = model.visible().len();
    let mut right_click = None;
    let mut clicks: Vec<(usize, egui::Modifiers, bool)> = Vec::new();
    table
        .header(t.row_height, |mut header| {
            for (label, key) in headers {
                header.col(|ui| {
                    let arrow = match (key, sort) {
                        (Some(k), Some((s, up))) if k == s => if up { " ▲" } else { " ▼" },
                        _ => "",
                    };
                    let text = RichText::new(format!("{label}{arrow}")).color(t.muted).size(12.5);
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
        })
        .body(|body| {
            body.rows(t.row_height, rows, |mut row| {
                let r = row.index();
                let Some(song) = model.row(r) else { return };
                let found = song.track_id().is_some();
                let playing = found && current == song.track_id();
                row.set_selected(model.is_selected(r) || playing);
                let color = if playing { t.accent } else { t.text };
                let numbers = row_numbers(r, song.track_no());
                row.col(|ui| {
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
                    ui.add(egui::Label::new(RichText::new(format_time(song.duration_ms())).family(crate::fonts::still_numbers(t.look)).color(t.muted)).truncate());
                });
                let response = row.response();
                if response.secondary_clicked() {
                    right_click = Some(r);
                }
                response.context_menu(|ui| menu(ui, r, found));
                if response.clicked() || response.double_clicked() {
                    let mods = response.ctx.input(|i| i.modifiers);
                    clicks.push((r, mods, response.double_clicked()));
                }
            });
        });
    if let Some(key) = clicked_header {
        model.click_header(key);
    }
    if let Some(row) = right_click {
        model.right_click(row);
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
