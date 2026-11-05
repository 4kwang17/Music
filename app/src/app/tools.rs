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
        self.name_dialog.is_some() || self.confirm.is_some() || self.settings.is_some() || self.edit.is_some() || self.report.is_some() || self.find_lyrics.is_some() || self.find_genres.is_some() || self.alias_editor.is_some()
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
        self.find_lyrics_dialog(ctx, t);
        self.find_genres_dialog(ctx, t);
        self.alias_dialog(ctx, t);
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
            Reply::Lyrics { opened, answer } => self.lyrics_answer(ctx, opened, answer),
            Reply::AliasesSaved(Ok(rows)) => {
                self.alias_editor = None;
                self.model.set_aliases(rows);
            }
            Reply::AliasesSaved(Err(error)) => {
                if let Some(editor) = &mut self.alias_editor {
                    editor.save_failed(&error);
                }
            }
            Reply::Genre { run, index, answer } => {
                if let Some(find) = &mut self.find_genres {
                    find.answer(run, index, answer);
                }
            }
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

    // Find lyrics

    /// Find lyrics… for the playing song, by its file's tags (main.js openFindLyrics).
    pub(super) fn open_find_lyrics(&mut self, ctx: &egui::Context) {
        let Some(id) = self.player.as_ref().and_then(|p| p.current) else { return };
        let Some(song) = self.model.track(id) else { return };
        let mut find = crate::findlyrics::FindLyrics::open(&song.track);
        let search = find.search();
        let opened = find.opened;
        self.find_lyrics = Some(find);
        self.lyrics_search(ctx, search);
        self.lyrics_job(ctx, opened, move |b| crate::findlyrics::Answer::Also(b.lyrics_queries(id).unwrap_or_default()));
        self.lyrics_job(ctx, opened, move |b| {
            let lines = b.get_lyrics(id).map(|dto| music_backend::view::sync::from_lyrics(&dto)).unwrap_or_default();
            crate::findlyrics::Answer::SongLines(lines)
        });
    }

    /// Ask the backend something for Find lyrics opening `opened`, off the UI thread.
    fn lyrics_job(&mut self, ctx: &egui::Context, opened: u64, job: impl FnOnce(&music_backend::backend::Backend) -> crate::findlyrics::Answer + Send + 'static) {
        self.jobs.run_free(ctx, move |b| Done::reply(Reply::Lyrics { opened, answer: job(b) }));
    }

    fn lyrics_search(&mut self, ctx: &egui::Context, search: crate::findlyrics::Search) {
        let Some(opened) = self.find_lyrics.as_ref().map(|f| f.opened) else { return };
        self.lyrics_job(ctx, opened, move |b| crate::findlyrics::Answer::Searched { ticket: search.ticket, answer: b.search_lyrics(search.title, search.artist, search.duration_ms) });
    }

    /// Fetch a NetEase result's first lines.
    fn lyrics_preview(&mut self, ctx: &egui::Context, key: Option<(&'static str, u64)>) {
        let (Some(key), Some(opened)) = (key, self.find_lyrics.as_ref().map(|f| f.opened)) else { return };
        self.lyrics_job(ctx, opened, move |b| crate::findlyrics::Answer::Previewed { key, lines: b.lyrics_preview(key.0.to_string(), key.1).ok() });
    }

    /// Play the dialog's song from `ms`: seek when it's the one playing, else play it next and
    /// skip to it (the queue and the context stay; main.js songControl.playSong).
    fn sync_play_from(&mut self, ctx: &egui::Context, ms: u64) {
        let Some(find) = &self.find_lyrics else { return };
        let (id, opened) = (find.track_id, find.opened);
        let current = self.player.as_ref().and_then(|p| p.current);
        let playing = self.player.as_ref().is_some_and(|p| p.playing);
        self.lyrics_job(ctx, opened, move |b| {
            let played = if current == Some(id) {
                b.seek(ms).and_then(|()| if playing { Ok(()) } else { b.toggle_play() })
            } else {
                b.play_next(vec![id]).and_then(|()| b.next_track()).and_then(|()| b.seek(ms))
            };
            match played {
                Ok(()) => crate::findlyrics::Answer::Failed(String::new()),
                Err(_) => crate::findlyrics::Answer::Failed(crate::findlyrics::CANT_PLAY.into()),
            }
        });
    }

    fn find_lyrics_dialog(&mut self, ctx: &egui::Context, t: &crate::theme::Tokens) {
        use crate::findlyrics::Answer;
        use crate::ui::findlyrics::Act;
        let current = self.player.as_ref().and_then(|p| p.current);
        let playing = self.player.as_ref().is_some_and(|p| p.playing);
        let position_ms = self.position_now();
        let Some(find) = &mut self.find_lyrics else { return };
        let on_the_song = current == Some(find.track_id);
        let player = crate::ui::findlyrics::Player { position_ms, playing, on_the_song };
        let acts = crate::ui::findlyrics::show(ctx, t, find, &player);
        // The position line moves while the song plays (findlyrics.js SYNC_TICK_MS).
        if find.syncing && on_the_song && playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let (id, opened) = (find.track_id, find.opened);
        for act in acts {
            let Some(find) = &mut self.find_lyrics else { return };
            match act {
                Act::Search => {
                    let search = find.search();
                    self.lyrics_search(ctx, search);
                }
                Act::Also(i) => {
                    if let Some(search) = find.try_also(i) {
                        self.lyrics_search(ctx, search);
                    }
                }
                Act::Select(i) => {
                    let key = find.select(Some(i));
                    self.lyrics_preview(ctx, key);
                }
                Act::Step(by) => {
                    let key = find.step(by);
                    self.lyrics_preview(ctx, key);
                }
                Act::Use if !find.can_use() => {}
                Act::Use if find.syncing || find.own => {
                    let text = if find.syncing { find.sync().map(|s| s.lrc()).unwrap_or_default() } else { find.own_text.clone() };
                    self.lyrics_job(ctx, opened, move |b| Answer::Kept { answer: b.own_lyrics(id, text), chose: false });
                }
                Act::Use => {
                    let Some(hit) = find.selected.and_then(|i| find.results.get(i)) else { continue };
                    let choice = music_backend::api::lyrics::Choice { source: hit.source.to_string(), id: hit.id };
                    self.lyrics_job(ctx, opened, move |b| Answer::Kept { answer: b.choose_lyrics(id, Some(choice)), chose: true });
                }
                Act::NoLyrics => self.lyrics_job(ctx, opened, move |b| Answer::Kept { answer: b.choose_lyrics(id, None), chose: true }),
                Act::ShowOwn(on) => find.show_own(on),
                Act::OpenFile => self.lyrics_job(ctx, opened, |_| Answer::File(pick_lyrics_file())),
                Act::OpenSync => {
                    if let Some(ms) = find.open_sync() {
                        self.sync_play_from(ctx, ms);
                    }
                }
                Act::LeaveSync => find.leave_sync(),
                Act::Close => self.find_lyrics = None,
                Act::Tap => {
                    // Taps only count while the dialog's song plays.
                    if on_the_song && let Some(sync) = find.sync_mut() {
                        sync.tap(position_ms);
                    }
                }
                Act::Undo => {
                    if let Some(sync) = find.sync_mut() {
                        sync.undo();
                    }
                }
                Act::PlayPause if on_the_song => {
                    self.lyrics_job(ctx, opened, |b| match b.toggle_play() {
                        Ok(()) => Answer::Failed(String::new()),
                        Err(_) => Answer::Failed(crate::findlyrics::CANT_PLAY.into()),
                    });
                }
                Act::PlayPause | Act::BackToSong => {
                    let start = find.sync().map_or(0, |s| s.start_ms());
                    self.sync_play_from(ctx, start);
                }
                Act::Retap(i) => {
                    let Some(sync) = find.sync_mut() else { continue };
                    sync.retap_from(i);
                    let start = sync.start_ms();
                    self.sync_play_from(ctx, start);
                }
            }
        }
    }

    /// An answer for Find lyrics; one for an earlier opening is dropped.
    fn lyrics_answer(&mut self, ctx: &egui::Context, opened: u64, answer: crate::findlyrics::Answer) {
        use crate::findlyrics::Answer;
        let Some(find) = self.find_lyrics.as_mut().filter(|f| f.opened == opened) else { return };
        match answer {
            Answer::Searched { ticket, answer } => {
                let key = find.searched(ticket, answer);
                self.lyrics_preview(ctx, key);
            }
            Answer::Previewed { key, lines } => find.previewed(key, lines),
            Answer::Also(queries) => find.also_loaded(opened, queries),
            Answer::SongLines(lines) => find.song_lines_loaded(opened, lines),
            Answer::Kept { answer: Ok(chosen), .. } => {
                self.find_lyrics = None;
                if self.player.as_ref().and_then(|p| p.current) == Some(chosen.track_id) {
                    self.lyrics.shown = crate::nowplaying::LyricsShown::Ready(chosen);
                }
            }
            Answer::Kept { answer: Err(error), chose: true } => find.choose_failed(&error),
            Answer::Kept { answer: Err(error), chose: false } => find.failed(&error),
            Answer::File(Ok(Some(text))) => find.file_read(text),
            Answer::File(Ok(None)) => {}
            Answer::File(Err(error)) => find.failed(&error),
            Answer::Failed(error) if error.is_empty() => {}
            Answer::Failed(error) => find.failed(&error),
        }
    }
}

impl MusicApp {
    // Find genres

    /// Find genres… (Settings): the songs without a genre, an album at a time (main.js openFindGenres).
    pub(super) fn open_find_genres(&mut self, ctx: &egui::Context) {
        use std::sync::atomic::Ordering;
        // Settings may have been opened before a scan or a save started.
        if let Some(busy) = crate::findgenres::busy(self.model.scanning(), self.writes > 0) {
            self.show_toast(ctx, busy);
            return;
        }
        let lookups = music_backend::view::genres::genre_lookups(self.model.tracks());
        let queries: Vec<_> = lookups.iter().map(|l| l.query.clone()).collect();
        let find = crate::findgenres::FindGenres::open(lookups, self.model.generation());
        let run = find.run;
        self.find_genres = Some(find);
        self.genre_run.store(run, Ordering::Relaxed);
        let (current, notify) = (std::sync::Arc::clone(&self.genre_run), self.jobs.notifier(ctx));
        // The rows looked up one by one, while this run lasts.
        self.jobs.run_free(ctx, move |b| {
            let backend_run = b.new_genre_run();
            for (index, query) in queries.into_iter().enumerate() {
                if current.load(Ordering::Relaxed) != run {
                    break;
                }
                let answer = b.find_genre(query, backend_run);
                notify.send(Done::reply(Reply::Genre { run, index, answer }));
            }
            Done::default()
        });
    }

    fn close_find_genres(&mut self, ctx: &egui::Context) {
        self.find_genres = None;
        self.genre_run.store(0, std::sync::atomic::Ordering::Relaxed);
        // The lookup on its way stops asking stores.
        self.jobs.run_free(ctx, |b| {
            b.new_genre_run();
            Done::default()
        });
    }

    fn find_genres_dialog(&mut self, ctx: &egui::Context, t: &crate::theme::Tokens) {
        use crate::ui::findgenres::GenresAnswer;
        let Some(find) = &mut self.find_genres else { return };
        match crate::ui::findgenres::show(ctx, t, find) {
            GenresAnswer::Waiting => {}
            GenresAnswer::Cancel => self.close_find_genres(ctx),
            GenresAnswer::Save => {
                let (edits, generation) = (find.edits(), find.generation);
                self.close_find_genres(ctx);
                if edits.is_empty() {
                    return;
                }
                self.writes += 1;
                self.jobs.run_free(ctx, move |b| {
                    let (mut updated, mut failed) = (0, Vec::new());
                    for edit in edits {
                        let genre = music_core::tags::TagEdit { genre: Some(edit.genre), ..Default::default() };
                        match b.edit_tracks(edit.track_ids, genre, generation) {
                            Ok(report) => {
                                updated += report.updated;
                                failed.extend(report.failed);
                            }
                            Err(error) => {
                                let text = music_backend::view::genres::save_failure(updated, &error);
                                return Done { writing: Some(false), ..Done::toast(text) };
                            }
                        }
                    }
                    let done = match crate::findgenres::saved(updated, failed) {
                        Ok(text) => Done::toast(text),
                        Err((title, lines)) => Done::reply(Reply::Report { title, lines }),
                    };
                    Done { writing: Some(false), ..done }
                });
            }
        }
    }
}

impl MusicApp {
    // Edit aliases

    /// The Edit aliases dialog, at `name`'s row when given (main.js openAliases).
    pub(super) fn open_aliases(&mut self, name: Option<&str>) {
        let names = crate::aliasedit::library_names(self.model.tracks());
        self.alias_editor = Some(crate::aliasedit::AliasEditor::open(&self.backend.get_aliases(), name, names));
    }

    fn alias_dialog(&mut self, ctx: &egui::Context, t: &crate::theme::Tokens) {
        use crate::ui::aliases::AliasAnswer;
        let Some(editor) = &mut self.alias_editor else { return };
        match crate::ui::aliases::show(ctx, t, editor) {
            AliasAnswer::Waiting => {}
            AliasAnswer::Cancel => self.alias_editor = None,
            AliasAnswer::Save if editor.can_save() => {
                let rows = editor.values();
                editor.start_saving();
                self.jobs.run_free(ctx, move |b| Done::reply(Reply::AliasesSaved(b.save_aliases(rows))));
            }
            AliasAnswer::Save => {}
        }
    }
}

/// Open .lrc file…: pick a lyrics file and read it as text (desktop's pick_lyrics_file).
fn pick_lyrics_file() -> Result<Option<String>, String> {
    let Some(path) = rfd::FileDialog::new().add_filter("Lyrics", &["lrc", "txt"]).pick_file() else { return Ok(None) };
    let unreadable = || "Couldn't read that file as text".to_string();
    let bytes = std::fs::read(&path).map_err(|_| unreadable())?;
    music_backend::lyrics::decode_text(&bytes).map(Some).ok_or_else(unreadable)
}
