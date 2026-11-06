//! The edit dialog (index.html #edit-dialog, editor.js) and the report dialog
//! (#report-dialog, dialogs.js createReportDialog).

use eframe::egui::{self, RichText};

use crate::edit::{EditForm, Field, suggestions};
use crate::theme::Tokens;
use crate::ui::kit;

#[derive(Debug, PartialEq)]
pub enum EditAnswer {
    Waiting,
    Cancel,
    Save,
}

pub struct EditOut {
    pub answer: EditAnswer,
    /// An alias field was typed in: check the lines again.
    pub aliases_edited: bool,
}

const LANGS: [(&str, &str); 3] = [("EN", "English"), ("KR", "Korean"), ("JP", "Japanese")];

pub fn edit(ctx: &egui::Context, t: &Tokens, form: &mut EditForm) -> EditOut {
    let mut out = EditOut { answer: EditAnswer::Waiting, aliases_edited: false };
    let width = if form.aliases.is_empty() { 440.0 } else { 820.0 };
    let saving = form.saving;
    let ((), close) = kit::modal(ctx, "edit-dialog", t, width, |ui| {
        kit::title(ui, t, &form.heading);
        let mut enter = false;
        let scroll = egui::ScrollArea::vertical().max_height(kit::room(ctx, t, 120.0)).auto_shrink([false, true]);
        scroll.show(ui, |ui| {
            let fresh = std::mem::take(&mut form.fresh);
            let mut focused = false;
            for (i, field) in Field::ALL.into_iter().enumerate() {
                let placeholder = form.placeholder(i);
                let state = &mut form.fields[i];
                let enabled = state.enabled && !saving;
                let shown = kit::field(ui, t, field.label(), &mut state.text, placeholder, enabled);
                if fresh && !focused && state.enabled {
                    focused = true;
                    shown.response.request_focus();
                }
                enter |= shown.response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if field != Field::Title {
                    let names = suggestions(&form.names[i], &form.fields[i].text);
                    if let Some(name) = kit::suggest(ui, t, &shown.response, &names) {
                        form.fields[i].text = name;
                    }
                }
            }
            if !form.aliases.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new("Aliases").size(13.0).strong().color(t.text));
                kit::muted(ui, t, "The names in other languages, for search and the Language setting. Saved in the app, not the files.", 12.5);
                ui.add_space(4.0);
                for (line, problem) in form.aliases.iter_mut().zip(&form.alias_problems) {
                    let y = ui.cursor().top();
                    ui.painter().hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, t.line));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let gap = ui.spacing().item_spacing.x;
                        // 48px | the name (1fr) | EN, KR, JP (1.2fr each, with their 20px labels).
                        let unit = ((ui.available_width() - 48.0 - 3.0 * 20.0 - 7.0 * gap) / 4.6).max(30.0);
                        let field_w = unit * 1.2;
                        kit::boxed_label(ui, egui::vec2(48.0, 30.0), RichText::new(line.label).size(12.0).color(t.muted));
                        kit::boxed_label(ui, egui::vec2(unit, 30.0), RichText::new(&line.name).color(t.text)).on_hover_text(&line.name);
                        for (i, (short, language)) in LANGS.into_iter().enumerate() {
                            ui.add_sized([20.0, 30.0], egui::Label::new(RichText::new(short).size(11.5).strong().color(t.muted)));
                            let edit = egui::TextEdit::singleline(&mut line.texts[i]).desired_width(field_w).margin(egui::vec2(8.0, 6.0)).interactive(!saving);
                            let shown = ui.add(edit).on_hover_text(format!("{} in {language}", line.name));
                            if problem.is_some() {
                                ui.painter().rect_stroke(shown.rect, t.radius, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
                            }
                            out.aliases_edited |= shown.changed();
                            enter |= shown.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        }
                    });
                    if let Some(problem) = problem {
                        ui.horizontal(|ui| {
                            ui.add_space(56.0);
                            kit::problem(ui, t, problem);
                        });
                    }
                }
            }
            ui.add_space(4.0);
            kit::muted(ui, t, "Changes are saved into the music files.", 12.5);
            if let Some(lines) = &form.problem {
                kit::problem_box(ui, t, lines);
            }
        });
        ui.add_space(16.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = if saving { "Saving…" } else { "Save" };
            if kit::primary(ui, t, label, form.can_save()).clicked() || (enter && form.can_save()) {
                out.answer = EditAnswer::Save;
            }
            if kit::secondary(ui, t, form.cancel_label(), !saving).clicked() {
                out.answer = EditAnswer::Cancel;
            }
        });
    });
    // Esc and a click outside close it, except while saving.
    if close && !saving && out.answer == EditAnswer::Waiting {
        out.answer = EditAnswer::Cancel;
    }
    out
}

/// What couldn't be done: a title, a summary and one line per problem.
pub struct Report {
    pub title: String,
    pub lines: Vec<String>,
}

/// Draw the report; true when it's closed.
pub fn report(ctx: &egui::Context, t: &Tokens, report: &Report) -> bool {
    let (closed, close) = kit::modal(ctx, "report-dialog", t, 440.0, |ui| {
        kit::title(ui, t, &report.title);
        kit::problem_box(ui, t, &report.lines);
        ui.add_space(16.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let button = kit::primary(ui, t, "Close", true);
            if !button.has_focus() && ui.memory(|m| m.focused().is_none()) {
                button.request_focus();
            }
            button.clicked()
        })
        .inner
    });
    closed || close
}
