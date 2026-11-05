//! The dialogs that edit the library and lyrics: Edit, the report, Find lyrics,
//! Find genres and Edit aliases (main.js editSongs, openFindLyrics,
//! openFindGenres, openAliases), and what their answers do.

use eframe::egui;

use super::MusicApp;
use crate::jobs::{Done, Reply};

/// main.js RESCANNED.
const RESCANNED: &str = "The library was rescanned. Select the songs again";

impl MusicApp {
    /// Whether a dialog is open (the app's keys wait).
    pub(super) fn dialog_open(&self) -> bool {
        self.name_dialog.is_some() || self.confirm.is_some() || self.settings.is_some() || self.edit.is_some() || self.report.is_some()
    }

    /// Open Edit for `ids`, taken from scan `generation` (main.js editSongs).
    pub(super) fn open_edit(&mut self, ctx: &egui::Context, ids: Vec<music_core::TrackId>, generation: u64) {
        // After a rescan the ids may be other songs, which the dialog would show.
        if generation != self.model.generation() {
            self.show_toast(ctx, RESCANNED);
            return;
        }
        // The editor shows and changes the files' tags, not the shown names.
        let tracks: Vec<&music_backend::backend::TrackDto> = ids.iter().filter_map(|&id| self.model.track(id)).map(|s| &s.track).collect();
        let Some(mut form) = crate::edit::EditForm::open(&tracks, &self.backend.get_aliases(), generation) else { return };
        form.names = crate::edit::tag_names(self.model.tracks());
        self.edit = Some(form);
    }

    /// The dialogs of this module, drawn over the window.
    pub(super) fn more_dialogs(&mut self, ctx: &egui::Context, t: &crate::theme::Tokens) {
        self.edit_dialog(ctx, t);
        if let Some(report) = &self.report
            && crate::ui::edit::report(ctx, t, report)
        {
            self.report = None;
        }
    }

    fn edit_dialog(&mut self, ctx: &egui::Context, t: &crate::theme::Tokens) {
        use crate::ui::edit::EditAnswer;
        let Some(form) = &mut self.edit else { return };
        let out = crate::ui::edit::edit(ctx, t, form);
        if out.aliases_edited {
            form.check_aliases(&self.backend.get_aliases());
        }
        match out.answer {
            EditAnswer::Waiting => {}
            EditAnswer::Cancel => self.edit = None,
            EditAnswer::Save => {
                let rows = self.backend.get_aliases();
                match form.save(&rows) {
                    crate::edit::Saving::Wait => {}
                    crate::edit::Saving::Close => self.edit = None,
                    crate::edit::Saving::Save { aliases, edit } => {
                        let (ids, generation) = (form.ids.clone(), form.generation);
                        let writes = edit.is_some();
                        if writes {
                            self.writes += 1;
                        }
                        self.jobs.run_free(ctx, move |b| {
                            // The aliases first: they can be refused, and then nothing is written.
                            let saved = match aliases.map(|rows| b.save_aliases(rows)) {
                                Some(Err(error)) => {
                                    let error = if error.is_empty() { "Couldn't save the aliases".to_string() } else { error };
                                    return Done { writing: writes.then_some(false), ..Done::reply(Reply::Edited { aliases: None, result: Err(error) }) };
                                }
                                Some(Ok(saved)) => Some(saved),
                                None => None,
                            };
                            let result = match edit {
                                Some(edit) => b.edit_tracks(ids, edit, generation).map(Some),
                                None => Ok(None),
                            };
                            Done { writing: writes.then_some(false), ..Done::reply(Reply::Edited { aliases: saved, result }) }
                        });
                    }
                }
            }
        }
    }

    /// A dialog's answer came back.
    pub(super) fn apply_reply(&mut self, ctx: &egui::Context, reply: Reply) {
        match reply {
            Reply::Report { title, lines } => self.report = Some(crate::ui::edit::Report { title, lines }),
            Reply::Edited { aliases, result } => {
                if let Some(rows) = aliases {
                    self.model.set_aliases(rows);
                    if let Some(form) = &mut self.edit {
                        form.aliases_saved();
                    }
                }
                let Some(form) = &mut self.edit else { return };
                form.saving = false;
                // On a problem the dialog stays open, so nothing typed is lost.
                match result {
                    Err(error) => form.problem = Some(vec![error]),
                    Ok(Some(report)) if !report.failed.is_empty() => form.problem = Some(music_backend::view::messages::problem_lines(&report)),
                    Ok(Some(report)) => {
                        self.edit = None;
                        self.show_toast(ctx, &music_backend::view::messages::saved_message(report.updated));
                    }
                    Ok(None) => {
                        self.edit = None;
                        self.show_toast(ctx, "Saved the aliases");
                    }
                }
            }
        }
    }
}
