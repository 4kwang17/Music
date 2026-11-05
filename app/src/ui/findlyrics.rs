//! The Find lyrics dialog (index.html #find-lyrics-dialog, findlyrics.js).

use eframe::egui::{self, RichText};

use crate::findlyrics::FindLyrics;
use crate::theme::Tokens;
use crate::ui::kit;
use music_backend::view::sync::format_stamp;

/// What was done in the dialog.
#[derive(Debug, PartialEq)]
pub enum Act {
    Search,
    Also(usize),
    Select(usize),
    Step(isize),
    /// Use these (a result, the own lyrics, or Save in the sync step).
    Use,
    NoLyrics,
    ShowOwn(bool),
    OpenFile,
    OpenSync,
    LeaveSync,
    Close,
    Tap,
    Undo,
    PlayPause,
    BackToSong,
    Retap(usize),
}

/// The player as the sync step needs it.
pub struct Player {
    pub position_ms: u64,
    pub playing: bool,
    /// The dialog's song is the one playing.
    pub on_the_song: bool,
}

const BODY: f32 = 300.0;

pub fn show(ctx: &egui::Context, t: &Tokens, find: &mut FindLyrics, player: &Player) -> Vec<Act> {
    let mut acts = Vec::new();
    let any_field_focused = ctx.memory(|m| m.focused().is_some());
    // Read before the dialog takes Esc for closing: in the sync step it only leaves the step.
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let (_, close) = kit::modal(ctx, "find-lyrics-dialog", t, 720.0, |ui| {
        kit::title(ui, t, "Find lyrics");
        if !find.own && !find.syncing {
            fields(ui, t, find, &mut acts);
        }
        if find.also_shown() {
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                kit::muted(ui, t, "Also try", 12.0);
                for (i, q) in find.also.iter().enumerate() {
                    if kit::small(ui, t, &FindLyrics::also_label(q), true).clicked() {
                        acts.push(Act::Also(i));
                    }
                }
            });
        }
        // The status line (.field-problem): always its height, so nothing jumps.
        ui.add_space(6.0);
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_height(18.0);
            ui.label(RichText::new(&find.status).size(12.5).color(t.accent));
        });
        ui.add_space(4.0);
        if find.syncing {
            sync_step(ui, t, find, player, &mut acts);
        } else if find.own {
            own(ui, t, find, &mut acts);
        } else {
            results(ui, t, find, &mut acts);
        }
        ui.add_space(16.0);
        actions(ui, t, find, &mut acts);
    });
    // Keys: the results' ↑/↓ and Enter; the sync step's Space, Backspace and Esc.
    if !any_field_focused {
        ctx.input_mut(|i| {
            if find.syncing {
                // A held key doesn't repeat (findlyrics.js e.repeat); its repeats are taken too.
                i.events.retain(|e| match e {
                    egui::Event::Key { key: key @ (egui::Key::Space | egui::Key::Backspace), pressed: true, repeat, modifiers, .. } if modifiers.is_none() => {
                        if !repeat {
                            acts.push(if *key == egui::Key::Space { Act::Tap } else { Act::Undo });
                        }
                        false
                    }
                    _ => true,
                });
            } else if !find.own {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    acts.push(Act::Step(1));
                }
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    acts.push(Act::Step(-1));
                }
                if find.selected.is_some() && i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                    acts.push(Act::Use);
                }
            }
        });
    }
    if close {
        // Esc leaves the sync step; a click outside closes the dialog.
        acts.push(if find.syncing && esc { Act::LeaveSync } else { Act::Close });
    }
    acts
}

/// Title, Artist and Search.
fn fields(ui: &mut egui::Ui, t: &Tokens, find: &mut FindLyrics, acts: &mut Vec<Act>) {
    let gap = 12.0;
    let button_w = 80.0;
    let w = ((ui.available_width() - button_w - 2.0 * gap) / 2.0).max(80.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let mut enter = false;
        let focus = std::mem::take(&mut find.focus_field);
        for (label, text, first) in [("Title", &mut find.title, true), ("Artist", &mut find.artist, false)] {
            ui.vertical(|ui| {
                ui.set_width(w);
                kit::muted(ui, t, label, 12.5);
                ui.add_space(2.0);
                let out = kit::text_field(ui, t, text, "", true, w);
                if focus && first {
                    out.response.request_focus();
                }
                // Enter searches and the field keeps the keyboard, so Enter again searches again.
                if out.response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    enter = true;
                    out.response.request_focus();
                }
            });
        }
        ui.vertical(|ui| {
            ui.add_space(22.0);
            if kit::secondary(ui, t, "Search", true).clicked() || enter {
                acts.push(Act::Search);
            }
        });
    });
}

/// The results and the selected one's first lines.
fn results(ui: &mut egui::Ui, t: &Tokens, find: &mut FindLyrics, acts: &mut Vec<Act>) {
    let gap = 12.0;
    let list_w = (ui.available_width() - gap) * 1.2 / 2.2;
    let preview_w = ui.available_width() - gap - list_w;
    let reveal = std::mem::take(&mut find.reveal);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let frame = egui::Frame::new().stroke(egui::Stroke::new(1.0, t.line)).corner_radius(t.radius).inner_margin(4);
        frame.show(ui, |ui| {
            ui.set_width(list_w - 10.0);
            ui.set_height(BODY - 10.0);
            egui::ScrollArea::vertical().id_salt("find-results").auto_shrink([false, false]).show(ui, |ui| {
                for (i, hit) in find.results.iter().enumerate() {
                    let selected = find.selected == Some(i);
                    let fill = if selected { t.select } else { egui::Color32::TRANSPARENT };
                    let row = egui::Frame::new().fill(fill).corner_radius(t.radius_small).inner_margin(egui::Margin::symmetric(9, 7)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let synced_w = if hit.synced { 50.0 } else { 0.0 };
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width() - synced_w);
                                ui.add(egui::Label::new(RichText::new(FindLyrics::name(hit)).color(t.text)).truncate());
                                ui.add(egui::Label::new(RichText::new(FindLyrics::meta(hit)).size(12.0).color(t.muted)).truncate());
                            });
                            if hit.synced {
                                ui.label(RichText::new("Synced").size(11.5).strong().color(t.accent));
                            }
                        });
                    });
                    let response = ui.interact(row.response.rect, ui.scope_id().with(("find-result", i)), egui::Sense::click());
                    if response.clicked() {
                        acts.push(Act::Select(i));
                    }
                    if response.double_clicked() {
                        acts.push(Act::Use);
                    }
                    if selected && reveal {
                        response.scroll_to_me(None);
                    }
                }
            });
        });
        let preview = egui::Frame::new().fill(t.raised).corner_radius(t.radius).inner_margin(egui::Margin::symmetric(12, 8));
        preview.show(ui, |ui| {
            ui.set_width(preview_w - 24.0);
            ui.set_height(BODY - 16.0);
            egui::ScrollArea::vertical().id_salt("find-preview").auto_shrink([false, false]).show(ui, |ui| {
                if let Some(hit) = find.selected.and_then(|i| find.results.get(i)) {
                    for line in &hit.preview {
                        ui.add(egui::Label::new(RichText::new(line).size(13.0).color(t.text)).wrap());
                    }
                }
            });
        });
    });
}

/// The person's own lyrics: a text box, Open .lrc file…, Sync… and Back to results.
fn own(ui: &mut egui::Ui, t: &Tokens, find: &mut FindLyrics, acts: &mut Vec<Act>) {
    let focus = std::mem::take(&mut find.focus_field);
    egui::ScrollArea::vertical().id_salt("find-own").max_height(BODY - 44.0).auto_shrink([false, false]).show(ui, |ui| {
        let hint = RichText::new("Paste lyrics, or open a .lrc file").italics().color(t.muted);
        let edit = egui::TextEdit::multiline(&mut find.own_text).hint_text(hint).desired_width(f32::INFINITY).desired_rows(11).margin(egui::vec2(10.0, 8.0)).font(egui::FontId::proportional(13.0));
        let response = ui.add(edit);
        if focus {
            response.request_focus();
        }
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if kit::secondary(ui, t, "Open .lrc file…", true).clicked() {
            acts.push(Act::OpenFile);
        }
        if kit::secondary(ui, t, "Sync…", find.sync_enabled()).clicked() {
            acts.push(Act::OpenSync);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::secondary(ui, t, "Back to results", true).clicked() {
                acts.push(Act::ShowOwn(false));
            }
        });
    });
}

/// Tap as each line starts.
fn sync_step(ui: &mut egui::Ui, t: &Tokens, find: &mut FindLyrics, player: &Player, acts: &mut Vec<Act>) {
    let reveal = std::mem::take(&mut find.reveal);
    let Some(sync) = find.sync() else { return };
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_height(30.0);
        if player.on_the_song {
            ui.label(RichText::new("Press Space as each line starts").size(13.0).color(t.muted));
        } else {
            ui.label(RichText::new("The song changed").size(13.0).color(t.text));
            ui.add_space(10.0);
            if kit::small(ui, t, "Back to this song", true).clicked() {
                acts.push(Act::BackToSong);
            }
        }
    });
    ui.add_space(8.0);
    let next = sync.next();
    let lines = sync.lines();
    let last = lines.len().saturating_sub(1);
    egui::Frame::new().stroke(egui::Stroke::new(1.0, t.line)).corner_radius(t.radius).inner_margin(4).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::vertical().id_salt("find-sync-lines").max_height(BODY - 30.0 - 8.0 - 44.0 - 10.0).auto_shrink([false, false]).show(ui, |ui| {
            for (i, line) in lines.iter().enumerate() {
                let current = i == next;
                let fill = if current { t.select } else { egui::Color32::TRANSPARENT };
                let row = egui::Frame::new().fill(fill).corner_radius(t.radius_small).inner_margin(egui::Margin::symmetric(9, 5)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let time = line.at_ms.map_or("—".to_string(), format_stamp);
                        kit::boxed_label(ui, egui::vec2(64.0, 18.0), RichText::new(time).monospace().color(t.muted));
                        ui.add(egui::Label::new(RichText::new(&line.text).color(t.text)).wrap());
                    });
                });
                let response = ui.interact(row.response.rect, ui.scope_id().with(("sync-line", i)), egui::Sense::click());
                if response.clicked() {
                    acts.push(Act::Retap(i));
                }
                // Centered, so the lines after it can be read ahead.
                if i == next.min(last) && reveal {
                    response.scroll_to_me(Some(egui::Align::Center));
                }
            }
        });
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let mut clicked = false;
        for (label, act) in [("Tap", Act::Tap), ("Undo", Act::Undo)] {
            if kit::secondary(ui, t, label, true).clicked() {
                acts.push(act);
                clicked = true;
            }
        }
        let play = if player.playing && player.on_the_song { "Pause" } else { "Play" };
        if kit::secondary(ui, t, play, true).clicked() {
            acts.push(Act::PlayPause);
            clicked = true;
        }
        // The buttons don't keep the keyboard: Space taps again at once (findlyrics.js focuses the lines).
        if clicked {
            ui.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(find.position_text(player.position_ms, player.on_the_song)).monospace().color(t.muted));
        });
    });
}

/// No lyrics for this song, Your own lyrics…, Sync…, Cancel and Use these.
fn actions(ui: &mut egui::Ui, t: &Tokens, find: &FindLyrics, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        if !find.syncing && kit::secondary(ui, t, "No lyrics for this song", true).clicked() {
            acts.push(Act::NoLyrics);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::primary(ui, t, find.use_label(), find.can_use()).clicked() {
                acts.push(Act::Use);
            }
            if kit::secondary(ui, t, "Cancel", true).clicked() {
                // Cancel leaves the sync step like Esc: the taps stay until the dialog closes.
                acts.push(if find.syncing { Act::LeaveSync } else { Act::Close });
            }
            if !find.syncing && !find.own {
                let sync = kit::secondary(ui, t, "Sync…", find.sync_enabled());
                if let Some(hint) = find.sync_hint() {
                    sync.on_disabled_hover_text(hint);
                } else if sync.clicked() {
                    acts.push(Act::OpenSync);
                }
                if kit::secondary(ui, t, "Your own lyrics…", true).clicked() {
                    acts.push(Act::ShowOwn(true));
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_backend::backend::TrackDto;
    use music_backend::settings::{Accent, Look};
    use music_backend::view::sync::SyncLine;

    fn key(key: egui::Key, repeat: bool) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed: true, repeat, modifiers: egui::Modifiers::NONE }
    }

    fn dialog() -> FindLyrics {
        let song = TrackDto { id: 1, title: "Rain".into(), artist: None, album: None, album_artist: None, track_no: None, disc_no: None, duration_ms: None, genre: None, file: "rain.flac".into(), folder: String::new() };
        let mut find = FindLyrics::open(&song);
        find.song_lines_loaded(find.opened, vec![SyncLine { text: "one".into(), at_ms: None }, SyncLine { text: "two".into(), at_ms: None }]);
        find
    }

    /// Draw `find` once per frame of `frames`; the acts of each frame.
    fn run(find: &mut FindLyrics, frames: Vec<Vec<egui::Event>>) -> Vec<Vec<Act>> {
        let ctx = egui::Context::default();
        let t = crate::theme::tokens(Look::Material, false, Accent::Own);
        let player = Player { position_ms: 1000, playing: true, on_the_song: true };
        let screen = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0)));
        frames
            .into_iter()
            .map(|events| {
                let mut acts = Vec::new();
                ctx.run_ui(egui::RawInput { events, screen_rect: screen, ..Default::default() }, |ui| acts = show(ui.ctx(), &t, find, &player)).textures_delta.clear();
                acts
            })
            .collect()
    }

    #[test]
    fn esc_in_the_sync_step_leaves_it_and_keeps_the_dialog() {
        let mut find = dialog();
        find.open_sync();
        let acts = run(&mut find, vec![vec![], vec![key(egui::Key::Escape, false)]]);
        assert_eq!(acts[1], [Act::LeaveSync]);
    }

    #[test]
    fn a_held_space_taps_once() {
        let mut find = dialog();
        find.open_sync();
        let frames = vec![vec![], vec![key(egui::Key::Space, false)], vec![key(egui::Key::Space, true)], vec![key(egui::Key::Backspace, false)], vec![key(egui::Key::Backspace, true)]];
        let acts = run(&mut find, frames);
        assert_eq!(acts[1], [Act::Tap]);
        assert!(acts[2].is_empty(), "{:?}", acts[2]);
        assert_eq!(acts[3], [Act::Undo]);
        assert!(acts[4].is_empty(), "{:?}", acts[4]);
    }

    #[test]
    fn enter_in_the_title_searches_again() {
        let mut find = dialog();
        let hit = music_backend::api::lyrics::FoundDto { id: 1, title: "Rain".into(), artist: "Ada".into(), album: None, duration_ms: None, synced: false, preview: vec![], source: "lrclib" };
        let ticket = find.search().ticket;
        find.searched(ticket, Ok(vec![hit]));
        let enter = || vec![key(egui::Key::Enter, false)];
        let acts = run(&mut find, vec![vec![], enter(), vec![], enter()]);
        assert_eq!(acts[1], [Act::Search]);
        assert_eq!(acts[3], [Act::Search], "the field keeps the keyboard; Enter doesn't use a result");
    }
}
