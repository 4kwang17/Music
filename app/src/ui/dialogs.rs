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
    /// The name was changed since the dialog opened.
    edited: bool,
    /// Its first frame: the field takes the focus with the name selected.
    fresh: bool,
}

impl NameDialog {
    pub fn new(what: NameFor) -> NameDialog {
        let (title, action, text) = match &what {
            NameFor::New { .. } => ("New playlist", "Create", String::new()),
            NameFor::Rename(name) => ("Rename playlist", "Save", name.clone()),
        };
        NameDialog { title, action, text, what, problem: None, checked: None, edited: false, fresh: true }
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
        // The first check is the name it opened with; any later one follows typing.
        self.edited |= self.checked.is_some();
        self.problem = check(&self.text, self.renaming()).err();
        self.checked = Some(self.text.clone());
    }

    /// The message under the field: once something was typed (dialogs.js validates on input).
    pub fn shown_problem(&self) -> Option<&str> {
        self.problem.as_deref().filter(|_| self.edited)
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
    /// Cancel has had the focus put on it (it opens there, as dialogs.js: Enter cancels).
    focused: bool,
}

impl ConfirmDialog {
    pub fn delete(name: &str) -> ConfirmDialog {
        ConfirmDialog { text: format!("Delete {name}? Its songs stay in your library."), action: "Delete", playlist: name.to_string(), focused: false }
    }
}

/// What the person did in a dialog this frame.
#[derive(Debug, PartialEq)]
pub enum Answer {
    Waiting,
    Cancel,
    Done,
}

fn modal(ctx: &egui::Context, id: &str, t: &Tokens, content: impl FnOnce(&mut egui::Ui) -> Answer) -> Answer {
    let frame = egui::Frame::new().fill(t.surface).corner_radius(t.radius_dialog).inner_margin(24).stroke(egui::Stroke::new(1.0, t.line));
    let shown = crate::looks::future::modal(egui::Modal::new(egui::Id::unique(id)), t, frame).show(ctx, |ui| {
        crate::looks::future::cut_panel(ui, t, egui::Margin::same(24), |ui| {
            ui.set_width(360.0);
            let answer = content(ui);
            crate::looks::bluearchive::dialog_corner(ui, t, egui::Margin::same(24));
            answer
        })
    });
    if shown.should_close() && shown.inner == Answer::Waiting { Answer::Cancel } else { shown.inner }
}

/// Cancel and the action; `focus_cancel` puts the keyboard on Cancel.
fn buttons(ui: &mut egui::Ui, t: &Tokens, action: &str, enabled: bool, focus_cancel: bool) -> Answer {
    let mut answer = Answer::Waiting;
    ui.add_space(16.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let primary = egui::Button::new(RichText::new(action).color(t.on_accent)).fill(t.accent).corner_radius(t.radius).min_size(egui::vec2(0.0, 36.0));
        if crate::looks::neon::glowing(ui, t, |ui| crate::looks::future::cut_button(ui, t, primary, t.accent, enabled)).clicked() {
            answer = Answer::Done;
        }
        let cancel = crate::looks::future::cut_button(ui, t, egui::Button::new("Cancel").corner_radius(t.radius).min_size(egui::vec2(0.0, 36.0)), t.raised, true);
        if focus_cancel {
            cancel.request_focus();
        }
        if cancel.clicked() {
            answer = Answer::Cancel;
        }
    });
    answer
}

/// Draw the name dialog; `Done` only with a good name (Enter or the button).
pub fn name(ctx: &egui::Context, t: &Tokens, dialog: &mut NameDialog) -> Answer {
    modal(ctx, "name-dialog", t, |ui| {
        if crate::looks::bluearchive::is_bluearchive(t) {
            crate::looks::bluearchive::title_strip(ui, t, dialog.title, egui::Margin::same(24));
        } else {
            ui.label(RichText::new(dialog.title).size(22.0).family(crate::fonts::record()).color(t.text));
            ui.add_space(12.0);
        }
        ui.label(RichText::new("Name").size(12.5).color(t.muted));
        let shown = egui::TextEdit::singleline(&mut dialog.text).desired_width(f32::INFINITY).margin(egui::vec2(10.0, 8.0)).show(ui);
        let field = shown.response;
        if std::mem::take(&mut dialog.fresh) {
            // It opens with the focus in the field and a rename's name selected (dialogs.js input.select()).
            field.request_focus();
            let mut state = shown.state;
            let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(dialog.text.chars().count()));
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), field.id);
        }
        if let Some(problem) = dialog.shown_problem() {
            ui.add_space(6.0);
            ui.label(RichText::new(problem).size(12.5).color(t.muted));
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let answer = buttons(ui, t, dialog.action, dialog.ready().is_some(), false);
        if enter && dialog.ready().is_some() { Answer::Done } else { answer }
    })
}

/// Draw the confirm dialog.
/// Draw the confirm dialog; Enter presses the focused button (Cancel, when it opens).
pub fn confirm(ctx: &egui::Context, t: &Tokens, dialog: &mut ConfirmDialog) -> Answer {
    let focus_cancel = !std::mem::replace(&mut dialog.focused, true);
    modal(ctx, "confirm-dialog", t, |ui| {
        ui.label(RichText::new(&dialog.text).size(14.5).color(t.text));
        buttons(ui, t, dialog.action, true, focus_cancel)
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
    fn enter_in_the_delete_dialog_cancels_unless_delete_has_the_focus() {
        use music_backend::settings::{Accent, Look};
        let t = crate::theme::tokens(Look::Material, false, Accent::Own);
        let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        let run = |dialog: &mut ConfirmDialog, events: Vec<Vec<egui::Event>>| {
            let ctx = egui::Context::default();
            let mut last = Answer::Waiting;
            for events in events {
                let input = egui::RawInput { events, ..Default::default() };
                ctx.run_ui(input, |ui| last = confirm(ui.ctx(), &t, dialog)).textures_delta.clear();
                if last != Answer::Waiting {
                    break;
                }
            }
            last
        };
        let enter = || vec![key(egui::Key::Enter)];
        assert_eq!(run(&mut ConfirmDialog::delete("Road Trip"), vec![vec![], vec![], enter(), vec![]]), Answer::Cancel, "it opens on Cancel");
        assert_eq!(run(&mut ConfirmDialog::delete("Road Trip"), vec![vec![], vec![], vec![key(egui::Key::Tab)], vec![], enter(), vec![]]), Answer::Done, "Tab to Delete, then Enter");
    }

    #[test]
    fn the_message_waits_for_typing_then_stays() {
        let mut dialog = NameDialog::new(NameFor::New { ids: vec![], generation: 1 });
        dialog.check(checker);
        assert_eq!(dialog.shown_problem(), None, "nothing typed yet");
        dialog.text = "a/b".into();
        dialog.check(checker);
        assert_eq!(dialog.shown_problem(), Some("A name can't have / in it"));
        dialog.text = String::new();
        dialog.check(checker);
        assert_eq!(dialog.shown_problem(), Some("Type a name"), "emptied again: says so (dialogs.js)");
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
