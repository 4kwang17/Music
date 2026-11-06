//! The edit dialog (index.html #edit-dialog, editor.js) and the report dialog
//! (#report-dialog, dialogs.js createReportDialog).

use eframe::egui;

use crate::edit::{EditForm, Field, suggestions};
use crate::theme::Tokens;
use crate::ui::kit;

#[derive(Debug, PartialEq)]
pub enum EditAnswer {
    Waiting,
    Cancel,
    Save,
}

pub fn edit(ctx: &egui::Context, t: &Tokens, form: &mut EditForm) -> EditAnswer {
    let mut answer = EditAnswer::Waiting;
    let saving = form.saving;
    let ((), close) = kit::modal(ctx, "edit-dialog", t, 440.0, |ui| {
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
                answer = EditAnswer::Save;
            }
            if kit::secondary(ui, t, form.cancel_label(), !saving).clicked() {
                answer = EditAnswer::Cancel;
            }
        });
    });
    // Esc and a click outside close it, except while saving.
    if close && !saving && answer == EditAnswer::Waiting {
        answer = EditAnswer::Cancel;
    }
    answer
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
