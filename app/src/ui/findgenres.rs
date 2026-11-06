//! The Find genres dialog (index.html #find-genres-dialog, findgenres.js).

use eframe::egui::{self, RichText};

use crate::findgenres::FindGenres;
use crate::theme::Tokens;
use crate::ui::kit;

#[derive(Debug, PartialEq)]
pub enum GenresAnswer {
    Waiting,
    Cancel,
    Save,
}

pub fn show(ctx: &egui::Context, t: &Tokens, find: &mut FindGenres) -> GenresAnswer {
    let mut answer = GenresAnswer::Waiting;
    let (_, close) = kit::modal(ctx, "find-genres-dialog", t, 720.0, |ui| {
        kit::title(ui, t, "Find genres");
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_height(18.0);
            kit::muted(ui, t, &find.status, 12.5);
        });
        ui.add_space(6.0);
        let height = (ctx.content_rect().height() * 0.6).min(520.0).min(kit::room(ctx, t, 120.0));
        egui::Frame::new().stroke(egui::Stroke::new(1.0, t.line)).corner_radius(t.radius).inner_margin(4).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical().id_salt("genre-rows").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                for i in 0..find.rows.len() {
                    if i > 0 {
                        let y = ui.cursor().top();
                        ui.painter().hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, t.line));
                    }
                    row(ui, t, find, i);
                }
            });
        });
        ui.add_space(16.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::primary(ui, t, &find.save_label(), find.can_save()).clicked() {
                answer = GenresAnswer::Save;
            }
            if kit::secondary(ui, t, "Cancel", true).clicked() {
                answer = GenresAnswer::Cancel;
            }
        });
    });
    if close && answer == GenresAnswer::Waiting {
        answer = GenresAnswer::Cancel;
    }
    answer
}

/// Tick box | the album over its artist · songs | the genre over where it came from.
fn row(ui: &mut egui::Ui, t: &Tokens, find: &mut FindGenres, i: usize) {
    let meta = FindGenres::meta(&find.rows[i]);
    let row = &mut find.rows[i];
    let mut typed = false;
    egui::Frame::new().inner_margin(egui::Margin::symmetric(9, 7)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.checkbox(&mut row.ticked, "");
            let genre_w = (ui.available_width() * 0.4).min(220.0);
            let label_w = ui.available_width() - genre_w - 12.0;
            // The album and its artist name the tick box, and clicking them toggles it.
            let label = ui.allocate_ui_with_layout(egui::vec2(label_w, 40.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(label_w);
                ui.add(egui::Label::new(RichText::new(&row.lookup.label).color(t.text)).truncate().selectable(false));
                ui.add(egui::Label::new(RichText::new(&meta).size(12.0).color(t.muted)).truncate().selectable(false));
            });
            if ui.interact(label.response.rect, ui.scope_id().with(("genre-label", i)), egui::Sense::click()).clicked() {
                row.ticked = !row.ticked;
            }
            ui.vertical(|ui| {
                ui.set_width(genre_w);
                let what = match &row.lookup.artist {
                    Some(artist) => format!("Genre for {} by {artist}", row.lookup.label),
                    None => format!("Genre for {}", row.lookup.label),
                };
                let edit = egui::TextEdit::singleline(&mut row.genre).desired_width(genre_w).margin(egui::vec2(8.0, 5.0));
                let field = ui.add(edit).on_hover_text(what);
                typed = field.changed();
                ui.add(egui::Label::new(RichText::new(&row.source).size(11.5).color(t.muted)).truncate()).on_hover_text(&row.source);
            });
        });
    });
    if typed {
        find.typed(i);
    }
}
