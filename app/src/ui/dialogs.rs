//! The name dialog (a new playlist, renaming one) and the confirm dialog
//! (dialogs.js): modal, Enter does the action, Esc cancels.

use eframe::egui::{self, RichText};

use crate::theme::Tokens;

/// What a playlist name dialog is for.
#[derive(Clone, Debug, PartialEq)]
pub enum NameFor {
    /// A new playlist of these songs, from this scan.
    New { ids: Vec<music_core::TrackId>, generation: u64 },
    /// Renaming this playlist.
    Rename(String),
}

pub struct NameDialog {
    pub title: &'static str,
    pub action: &'static str,
    pub text: String,
    pub what: NameFor,
    /// Why the name won't do (the backend's check_playlist_name), shown under the field.
    pub problem: Option<String>,
    /// The text `problem` was found for.
    checked: Option<String>,
}

impl NameDialog {
    pub fn new(what: NameFor) -> NameDialog {
        let (title, action, text) = match &what {
            NameFor::New { .. } => ("New playlist", "Create", String::new()),
            NameFor::Rename(name) => ("Rename playlist", "Save", name.clone()),
        };
        NameDialog { title, action, text, what, problem: None, checked: None }
    }

    /// The playlist being renamed.
    pub fn renaming(&self) -> Option<&str> {
        match &self.what {
            NameFor::Rename(name) => Some(name),
            NameFor::New { .. } => None,
        }
    }

    /// Check the name when it changed: `check` gives the name trimmed, or why it won't do.
    pub fn check(&mut self, check: impl FnOnce(&str, Option<&str>) -> Result<String, String>) {
        if self.checked.as_deref() == Some(self.text.as_str()) {
            return;
        }
        self.problem = check(&self.text, self.renaming()).err();
        self.checked = Some(self.text.clone());
    }

    /// The name to use, once it's been checked and is good.
    pub fn ready(&self) -> Option<String> {
        (self.checked.as_deref() == Some(self.text.as_str()) && self.problem.is_none()).then(|| self.text.trim().to_string())
    }
}

/// A delete to confirm (dialogs.js confirms).
pub struct ConfirmDialog {
    pub text: String,
    pub action: &'static str,
    /// The playlist to delete.
    pub playlist: String,
}

/// What the person did in a dialog this frame.
#[derive(Debug, PartialEq)]
pub enum Answer {
    Waiting,
    Cancel,
    Done,
}

fn modal(ctx: &egui::Context, id: &str, t: &Tokens, content: impl FnOnce(&mut egui::Ui) -> Answer) -> Answer {
    let frame = egui::Frame::new().fill(t.surface).corner_radius(t.radius_large).inner_margin(24).stroke(egui::Stroke::new(1.0, t.line));
    let shown = egui::Modal::new(egui::Id::unique(id)).frame(frame).show(ctx, |ui| {
        ui.set_width(360.0);
        content(ui)
    });
    if shown.should_close() && shown.inner == Answer::Waiting { Answer::Cancel } else { shown.inner }
}

fn buttons(ui: &mut egui::Ui, t: &Tokens, action: &str, enabled: bool) -> Answer {
    let mut answer = Answer::Waiting;
    ui.add_space(16.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let primary = egui::Button::new(RichText::new(action).color(t.on_accent)).fill(t.accent).corner_radius(t.radius).min_size(egui::vec2(0.0, 36.0));
        if ui.add_enabled(enabled, primary).clicked() {
            answer = Answer::Done;
        }
        if ui.add(egui::Button::new("Cancel").fill(t.raised).corner_radius(t.radius).min_size(egui::vec2(0.0, 36.0))).clicked() {
            answer = Answer::Cancel;
        }
    });
    answer
}

/// Draw the name dialog; `Done` only with a good name (Enter or the button).
pub fn name(ctx: &egui::Context, t: &Tokens, dialog: &mut NameDialog) -> Answer {
    modal(ctx, "name-dialog", t, |ui| {
        ui.label(RichText::new(dialog.title).size(18.0).strong().color(t.text));
        ui.add_space(12.0);
        ui.label(RichText::new("Name").size(12.5).color(t.muted));
        let field = ui.add(egui::TextEdit::singleline(&mut dialog.text).desired_width(f32::INFINITY).margin(egui::vec2(10.0, 8.0)));
        if !field.has_focus() && !field.lost_focus() {
            field.request_focus();
        }
        // The message waits until something was typed (or a rename's name changed), as dialogs.js.
        let typed = dialog.renaming().map_or(!dialog.text.is_empty(), |old| dialog.text != old);
        if let Some(problem) = dialog.problem.as_deref().filter(|_| typed) {
            ui.add_space(6.0);
            ui.label(RichText::new(problem).size(12.5).color(t.muted));
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let answer = buttons(ui, t, dialog.action, dialog.ready().is_some());
        if enter && dialog.ready().is_some() { Answer::Done } else { answer }
    })
}

/// Draw the confirm dialog.
pub fn confirm(ctx: &egui::Context, t: &Tokens, dialog: &ConfirmDialog) -> Answer {
    modal(ctx, "confirm-dialog", t, |ui| {
        ui.label(RichText::new(&dialog.text).size(14.5).color(t.text));
        let answer = buttons(ui, t, dialog.action, true);
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) { Answer::Done } else { answer }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checker(name: &str, renaming: Option<&str>) -> Result<String, String> {
        match name.trim() {
            "" => Err("Type a name".into()),
            "Rock" if renaming != Some("Rock") => Err("There's already a playlist called Rock".into()),
            n if n.contains('/') => Err("A name can't have / in it".into()),
            n => Ok(n.to_string()),
        }
    }

    #[test]
    fn the_name_dialog_waits_for_a_good_name() {
        let mut dialog = NameDialog::new(NameFor::New { ids: vec![], generation: 1 });
        assert_eq!(dialog.ready(), None, "not checked yet");
        dialog.check(checker);
        assert_eq!(dialog.problem.as_deref(), Some("Type a name"));
        assert_eq!(dialog.ready(), None);
        dialog.text = "Rock".into();
        dialog.check(checker);
        assert_eq!(dialog.problem.as_deref(), Some("There's already a playlist called Rock"));
        dialog.text = "a/b".into();
        dialog.check(checker);
        assert_eq!(dialog.ready(), None);
        dialog.text = "  Road Trip ".into();
        dialog.check(checker);
        assert_eq!((dialog.problem.as_deref(), dialog.ready().as_deref()), (None, Some("Road Trip")));
        let mut rename = NameDialog::new(NameFor::Rename("Rock".into()));
        assert_eq!((rename.title, rename.action, rename.text.as_str()), ("Rename playlist", "Save", "Rock"));
        rename.check(checker);
        assert_eq!(rename.ready().as_deref(), Some("Rock"), "its own name is fine");
    }

    #[test]
    fn a_check_runs_only_when_the_name_changed() {
        let mut dialog = NameDialog::new(NameFor::New { ids: vec![], generation: 1 });
        dialog.text = "Jazz".into();
        dialog.check(checker);
        dialog.check(|_, _| panic!("checked again"));
        assert_eq!(dialog.ready().as_deref(), Some("Jazz"));
    }
}
