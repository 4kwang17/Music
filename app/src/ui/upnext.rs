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
    let patches = crate::looks::studio::on_desk(t, ui.ctx()).then(|| {
        let mut n = 0;
        let numbers: Vec<usize> = rows.iter().map(|row| match row {
            UpNextRow::Queue { .. } | UpNextRow::Context { .. } => {
                n += 1;
                n
            }
            _ => 0,
        }).collect();
        (crate::looks::studio::gear(t.dark), numbers)
    });
    egui::ScrollArea::vertical().id_salt("upnext").auto_shrink([false, false]).show_rows(ui, ROW, rows.len(), |ui, range| {
        let start = range.start;
        for (i, row) in rows[range].iter().enumerate() {
            let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(8.0, 2.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
            match row {
                UpNextRow::Section { label, clear } => {
                    child.label(RichText::new(label).color(t.muted).size(12.5).strong());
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
                    if let Some((g, numbers)) = &patches {
                        let at = child.cursor().min;
                        crate::looks::studio::paint_patch(child.painter(), g, egui::pos2(at.x + 4.0, rect.center().y), numbers[start + i]);
                        child.add_space(38.0);
                    }
                    let title = song.map_or(String::new(), |s| s.title.clone());
                    let artist = song.and_then(|s| s.artist.clone()).unwrap_or_else(|| "Unknown artist".into());
                    child.vertical(|ui| {
                        ui.add_space(3.0);
                        ui.add(egui::Label::new(RichText::new(title).color(t.text)).truncate());
                        ui.add(egui::Label::new(RichText::new(artist).color(t.muted).size(12.5)).truncate());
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
