//! Up next: the queue, then what follows from the list playback started in
//! (upnext.js). Only the rows in view are drawn.

use eframe::egui::{self, RichText};

use crate::model::Model;
use crate::nowplaying::UpNextRow;
use crate::theme::Tokens;
use crate::ui::icons::{self, Icon};

/// What the person did in Up next.
#[derive(Default)]
pub struct Output {
    pub jump_queue: Option<usize>,
    pub jump_context: Option<usize>,
    pub remove: Option<usize>,
    pub clear: bool,
}

const ROW: f32 = 44.0;

pub fn show(ui: &mut egui::Ui, t: &Tokens, model: &Model, rows: &[UpNextRow]) -> Output {
    let mut out = Output::default();
    // Studio's desk: queue items as numbered patch-bay labels (one count through both sections).
    let patches = crate::looks::studio::on_desk(t, ui.ctx()).then(|| crate::looks::studio::gear(t.dark));
    // Future's bridge: the trajectory, its songs as numbered readout lines (one count through
    // both sections), the next one marked ›NEXT with a bar of the accent (future.css .upnext).
    let readout = crate::looks::future::on_bridge(t, ui.ctx());
    // A song row's patch number: its place among the song rows (one count through both sections).
    let is_song = |row: &UpNextRow| matches!(row, UpNextRow::Queue { .. } | UpNextRow::Context { .. });
    // Vinyl's booklet is printed in the record font (vinyl.css .upnext).
    let family = if crate::looks::vinyl::in_room(t, ui.ctx()) { crate::fonts::record_text() } else { egui::FontFamily::Proportional };
    egui::ScrollArea::vertical().id_salt("upnext").auto_shrink([false, false]).show_rows(ui, ROW, rows.len(), |ui, range| {
        // The song rows before the first one shown (the section and empty rows are a handful).
        let mut songs_before = if patches.is_some() || readout { range.start - rows[..range.start].iter().filter(|r| !is_song(r)).count() } else { 0 };
        let first = range.start;
        for (i, row) in rows[range].iter().enumerate() {
            let i = first + i;
            let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(8.0, 2.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
            match row {
                UpNextRow::Section { label, clear } => {
                    let text = if readout {
                        RichText::new(label.to_uppercase()).color(t.muted).size(12.0).family(crate::fonts::numbers()).extra_letter_spacing(0.96)
                    } else {
                        RichText::new(label).color(t.muted).size(12.5).strong().family(family.clone())
                    };
                    child.label(text);
                    if *clear {
                        child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new(RichText::new("Clear").color(t.accent)).frame(false)).clicked() {
                                out.clear = true;
                            }
                        });
                    }
                }
                UpNextRow::Empty(text) => {
                    child.add(egui::Label::new(RichText::new(*text).color(t.muted)).wrap());
                }
                UpNextRow::Queue { id, .. } | UpNextRow::Context { id, .. } => {
                    if response.hovered() {
                        ui.painter().rect_filled(rect, t.radius, t.container);
                    }
                    let song = model.track(*id);
                    if let Some(g) = &patches {
                        songs_before += 1;
                        let at = child.cursor().min;
                        crate::looks::studio::paint_patch(child.painter(), g, egui::pos2(at.x + 4.0, rect.center().y), songs_before);
                        child.add_space(38.0);
                    }
                    if readout {
                        songs_before += 1;
                        // The song right after the first section is next.
                        let next = i == 1 && matches!(rows[0], UpNextRow::Section { .. });
                        if next {
                            ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(2.0, rect.height())), 0.0, t.accent);
                        }
                        let label = crate::looks::future::trajectory_label(songs_before, next);
                        child.label(RichText::new(label).size(11.0).family(crate::fonts::numbers()).color(if next { t.accent } else { t.muted }));
                        child.add_space(4.0);
                    }
                    let title = song.map_or(String::new(), |s| s.title.clone());
                    let artist = song.and_then(|s| s.artist.clone()).unwrap_or_else(|| "Unknown artist".into());
                    child.vertical(|ui| {
                        ui.add_space(3.0);
                        ui.add(egui::Label::new(RichText::new(title).color(t.text).family(family.clone())).truncate());
                        ui.add(egui::Label::new(RichText::new(artist).color(t.muted).size(12.5).family(family.clone())).truncate());
                    });
                    if let UpNextRow::Queue { index, .. } = row {
                        child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icons::button(ui, Icon::Close, 28.0, t.muted, egui::Color32::TRANSPARENT, "Remove from the queue").clicked() {
                                out.remove = Some(*index);
                            }
                        });
                    }
                    if response.on_hover_text("Double-click to play").double_clicked() {
                        match row {
                            UpNextRow::Queue { index, .. } => out.jump_queue = Some(*index),
                            UpNextRow::Context { order_index, .. } => out.jump_context = Some(*order_index),
                            _ => {}
                        }
                    }
                }
            }
        }
    });
    out
}
