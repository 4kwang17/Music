//! The Edit aliases dialog (index.html #alias-dialog, aliasdialog.js).

use eframe::egui::{self, RichText};

use crate::aliasedit::AliasEditor;
use crate::edit::suggestions;
use crate::theme::Tokens;
use crate::ui::kit;

#[derive(Debug, PartialEq)]
pub enum AliasAnswer {
    Waiting,
    Cancel,
    Save,
}

const COLUMNS: [&str; 3] = ["EN", "KR", "JP"];

pub fn show(ctx: &egui::Context, t: &Tokens, editor: &mut AliasEditor) -> AliasAnswer {
    let mut answer = AliasAnswer::Waiting;
    let mut changed = false;
    let mut remove = None;
    let mut add = false;
    let saving = editor.saving;
    let (_, close) = kit::modal(ctx, "alias-dialog", t, 880.0, |ui| {
        kit::title(ui, t, "Aliases");
        let search = kit::text_field(ui, t, &mut editor.search, "Search aliases", true, f32::INFINITY);
        if std::mem::take(&mut editor.focus_search) {
            search.response.request_focus();
        }
        ui.add_space(10.0);
        let height = (ctx.content_rect().height() * 0.6).min(620.0).min(kit::room(ctx, t, 170.0));
        let focus = editor.focus.take();
        egui::Frame::new().stroke(egui::Stroke::new(1.0, t.line)).corner_radius(t.radius).inner_margin(4).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical().id_salt("alias-rows").max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                let mut first = true;
                for i in 0..editor.rows.len() {
                    if !editor.visible(i) {
                        continue;
                    }
                    if !first {
                        let y = ui.cursor().top();
                        ui.painter().hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, t.line));
                    }
                    first = false;
                    let problem = editor.problems.get(i).cloned().flatten();
                    egui::Frame::new().inner_margin(egui::Margin::symmetric(9, 7)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            // EN | KR | JP, each with its 20px label, then the 28px ×; 10px between.
                            let field_w = ((ui.available_width() - 28.0 - 3.0 * (20.0 + 2.0 * 10.0)) / 3.0).max(40.0);
                            for (c, label) in COLUMNS.into_iter().enumerate() {
                                kit::boxed_label(ui, egui::vec2(20.0, 30.0), RichText::new(label).size(11.5).strong().color(t.muted));
                                let uid = editor.rows[i].uid;
                                let edit = egui::TextEdit::singleline(&mut editor.rows[i].texts[c]).id_salt(("alias-field", uid, c)).desired_width(field_w).margin(egui::vec2(8.0, 6.0)).interactive(!saving);
                                let field = ui.add(edit).on_hover_text(format!("{label} name"));
                                if problem.is_some() {
                                    ui.painter().rect_stroke(field.rect, t.radius, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
                                }
                                if focus == Some((i, c)) {
                                    field.request_focus();
                                    field.scroll_to_me(Some(egui::Align::Center));
                                }
                                changed |= field.changed();
                                let names = suggestions(&editor.names, &editor.rows[i].texts[c]);
                                if let Some(name) = kit::suggest(ui, t, &field, &names) {
                                    editor.rows[i].texts[c] = name;
                                    changed = true;
                                }
                            }
                            let delete = egui::Button::new(RichText::new("×").size(18.0).color(t.muted)).fill(egui::Color32::TRANSPARENT).frame_when_inactive(false).corner_radius(999.0).min_size(egui::vec2(28.0, 28.0));
                            if ui.add_enabled(!saving, delete).on_hover_text("Delete alias").clicked() {
                                remove = Some(i);
                            }
                        });
                        if let Some(problem) = &problem {
                            kit::problem(ui, t, problem);
                        }
                    });
                }
            });
        });
        ui.add_space(6.0);
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_height(18.0);
            kit::muted(ui, t, &editor.status, 12.5);
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if kit::secondary(ui, t, "Add alias", !saving).clicked() {
                add = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::primary(ui, t, "Save", editor.can_save()).clicked() {
                    answer = AliasAnswer::Save;
                }
                if kit::secondary(ui, t, "Cancel", true).clicked() {
                    answer = AliasAnswer::Cancel;
                }
            });
        });
    });
    if changed {
        editor.check();
    }
    if let Some(i) = remove {
        editor.remove(i);
    }
    if add {
        editor.add(&Default::default(), 0);
    }
    if close && answer == AliasAnswer::Waiting {
        answer = AliasAnswer::Cancel;
    }
    answer
}
