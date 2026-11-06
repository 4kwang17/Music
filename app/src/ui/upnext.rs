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
    // DJ's Deck B: a dense cue list with the next song cued.
    if crate::looks::dj::in_booth(t, ui.ctx()) {
        return cue_list(ui, t, model, rows);
    }
    let mut out = Output::default();
    // Studio's desk: queue items as numbered patch-bay labels (one count through both sections).
    let patches = crate::looks::studio::on_desk(t, ui.ctx()).then(|| crate::looks::studio::gear(t.dark));
    // Future's bridge: the trajectory, its songs as numbered readout lines (one count through
    // both sections), the next one marked ›NEXT with a bar of the accent (future.css .upnext).
    let readout = crate::looks::future::on_bridge(t, ui.ctx());
    // A song row's patch number: its place among the song rows (one count through both sections).
    let is_song = |row: &UpNextRow| matches!(row, UpNextRow::Queue { .. } | UpNextRow::Context { .. });
    // Vinyl's booklet is printed in the record font (vinyl.css .upnext).
    let family = if crate::looks::vinyl::in_room(t, ui.ctx()) { crate::fonts::record_text() } else { egui::FontFamily::Proportional };
    egui::ScrollArea::vertical().id_salt("upnext").auto_shrink([false, false]).show_rows(ui, ROW, rows.len(), |ui, range| {
        // The song rows before the first one shown (the section and empty rows are a handful).
        let mut songs_before = if patches.is_some() || readout { range.start - rows[..range.start].iter().filter(|r| !is_song(r)).count() } else { 0 };
        let first = range.start;
        for (i, row) in rows[range].iter().enumerate() {
            let i = first + i;
            let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(8.0, 2.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
            match row {
                UpNextRow::Section { label, clear } => {
                    let text = if readout {
                        RichText::new(label.to_uppercase()).color(t.muted).size(12.0).family(crate::fonts::numbers()).extra_letter_spacing(0.96)
                    } else {
                        RichText::new(label).color(t.muted).size(12.5).strong().family(family.clone())
                    };
                    child.label(text);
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
                    if let Some(g) = &patches {
                        songs_before += 1;
                        let at = child.cursor().min;
                        crate::looks::studio::paint_patch(child.painter(), g, egui::pos2(at.x + 4.0, rect.center().y), songs_before);
                        child.add_space(38.0);
                    }
                    if readout {
                        songs_before += 1;
                        // The song right after the first section is next.
                        let next = i == 1 && matches!(rows[0], UpNextRow::Section { .. });
                        if next {
                            ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(2.0, rect.height())), 0.0, t.accent);
                        }
                        let label = crate::looks::future::trajectory_label(songs_before, next);
                        child.label(RichText::new(label).size(11.0).family(crate::fonts::numbers()).color(if next { t.accent } else { t.muted }));
                        child.add_space(4.0);
                    }
                    let title = song.map_or(String::new(), |s| s.title.clone());
                    let artist = song.and_then(|s| s.artist.clone()).unwrap_or_else(|| "Unknown artist".into());
                    child.vertical(|ui| {
                        ui.add_space(3.0);
                        ui.add(egui::Label::new(RichText::new(title).color(t.text).family(family.clone())).truncate());
                        ui.add(egui::Label::new(RichText::new(artist).color(t.muted).size(12.5).family(family.clone())).truncate());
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

/// What kind of row of DJ's cue list each of `rows` is: the song right after the first section
/// is cued (dj.css .upnext-list > .un-section:first-child + .un-item).
fn cue_rows(rows: &[UpNextRow]) -> Vec<crate::looks::dj::CueRow> {
    use crate::looks::dj::CueRow;
    let after_section = matches!(rows.first(), Some(UpNextRow::Section { .. }));
    rows.iter()
        .enumerate()
        .map(|(i, row)| match row {
            UpNextRow::Section { clear, .. } => CueRow::Section { clear: *clear },
            UpNextRow::Queue { .. } => CueRow::Song { cued: i == 1 && after_section, removable: true },
            UpNextRow::Context { .. } => CueRow::Song { cued: i == 1 && after_section, removable: false },
            UpNextRow::Empty(_) => CueRow::Empty,
        })
        .collect()
}

/// DJ's Deck B (dj.css .upnext, wide; `t`: the plate's tokens): the section names in small
/// capitals of the numbers font; each song a dense line, the title and the artist side by side;
/// the next song cued (taller, its title bigger, in a box of the accent, CUED at its corner);
/// "Queue empty" when there's nothing. Only the rows in view are drawn.
fn cue_list(ui: &mut egui::Ui, t: &Tokens, model: &Model, rows: &[UpNextRow]) -> Output {
    use crate::looks::dj::{self, CueRow};
    let mut out = Output::default();
    let hw = dj::hardware(t.dark);
    let kinds = cue_rows(rows);
    let mut tops = Vec::with_capacity(kinds.len() + 1);
    let mut y = 0.0;
    for kind in &kinds {
        tops.push(y);
        y += dj::cue_row_height(*kind);
    }
    // The list's 8 points of bottom padding scroll with its rows (dj.css .upnext-list).
    let total = y + 8.0;
    egui::ScrollArea::vertical().id_salt("upnext").auto_shrink([false, false]).show_viewport(ui, |ui, viewport| {
        ui.set_height(total);
        let origin = ui.max_rect().min;
        let width = ui.available_width();
        let first = tops.partition_point(|&top| top <= viewport.min.y).saturating_sub(1);
        for i in first..rows.len() {
            if tops[i] > viewport.max.y {
                break;
            }
            let kind = kinds[i];
            let rect = egui::Rect::from_min_size(origin + egui::vec2(0.0, tops[i]), egui::vec2(width, dj::cue_row_height(kind)));
            match (&rows[i], kind) {
                (UpNextRow::Section { label, clear }, _) => {
                    // margin 6 6 2.
                    let inner = egui::Rect::from_min_max(rect.min + egui::vec2(6.0, 6.0), rect.max - egui::vec2(6.0, 2.0));
                    let mut name_width = inner.width();
                    if *clear {
                        // The Clear text button (12 points, padded 2 6): muted, the text colour hovered.
                        let galley = ui.painter().layout_no_wrap("Clear".to_string(), egui::FontId::proportional(12.0), egui::Color32::PLACEHOLDER);
                        let button = egui::Rect::from_min_size(egui::pos2(inner.right() - galley.size().x - 12.0, inner.center().y - galley.size().y / 2.0 - 2.0), galley.size() + egui::vec2(12.0, 4.0));
                        let response = ui.interact(button, ui.scope_id().with("dj-clear"), egui::Sense::click());
                        if response.hovered() {
                            ui.painter().rect_filled(button, 4.0, t.raised);
                        }
                        let color = if response.hovered() { t.text } else { t.muted };
                        ui.painter().galley_with_override_text_color(button.min + egui::vec2(6.0, 2.0), galley, color);
                        out.clear |= response.clicked();
                        name_width = button.left() - inner.left() - 8.0;
                    }
                    let galley = dj::words(ui.painter(), &label.to_uppercase(), 10.5, crate::fonts::numbers(), 0.84, name_width);
                    ui.painter().galley_with_override_text_color(egui::pos2(inner.left(), inner.center().y - galley.size().y / 2.0), galley, t.muted);
                }
                (UpNextRow::Empty(_), _) => {
                    // "Queue empty" in the numbers font (margin 8 12).
                    let galley = dj::words(ui.painter(), "Queue empty", 12.0, crate::fonts::numbers(), 0.72, (width - 24.0).max(1.0));
                    ui.painter().galley_with_override_text_color(egui::pos2(rect.left() + 12.0, rect.center().y - galley.size().y / 2.0), galley, t.muted);
                }
                (UpNextRow::Queue { id, .. } | UpNextRow::Context { id, .. }, CueRow::Song { cued, removable }) => {
                    // The cued one has 2 above and 6 under it.
                    let item = if cued { egui::Rect::from_min_max(rect.min + egui::vec2(0.0, 2.0), rect.max - egui::vec2(0.0, 6.0)) } else { rect };
                    let response = ui.interact(item, ui.scope_id().with(("dj-cue", i)), egui::Sense::click());
                    let hovered = response.hovered();
                    // The cued one at 85 %.
                    let dim = |c: egui::Color32| if cued { c.gamma_multiply(0.85) } else { c };
                    if hovered {
                        ui.painter().rect_filled(item, t.radius_small, dim(t.raised));
                    }
                    if cued {
                        let edge = egui::Color32::from_rgba_unmultiplied(t.accent.r(), t.accent.g(), t.accent.b(), 128);
                        ui.painter().rect_stroke(item, t.radius_small, egui::Stroke::new(1.0, dim(edge)), egui::StrokeKind::Inside);
                    }
                    let song = model.track(*id);
                    let title = song.map_or(String::new(), |s| s.title.clone());
                    let artist = song.and_then(|s| s.artist.clone()).unwrap_or_else(|| "Unknown artist".into());
                    // padding 2 4 2 8 (inside the cued one's border); the remove button 28 at the right.
                    let left = item.left() + if cued { 9.0 } else { 8.0 };
                    let remove = egui::Rect::from_min_size(egui::pos2(item.right() - 4.0 - 28.0, item.center().y - 14.0), egui::vec2(28.0, 28.0));
                    let right = if removable { remove.left() - 8.0 } else { item.right() - 4.0 };
                    let room = (right - left).max(1.0);
                    let painter = ui.painter().with_clip_rect(item.intersect(ui.clip_rect()));
                    if cued {
                        let title = dj::words(&painter, &title, 16.0, crate::fonts::bold(), 0.0, room);
                        let artist = dj::words(&painter, &artist, 12.0, egui::FontFamily::Proportional, 0.0, room);
                        let top = item.center().y - (title.size().y + artist.size().y) / 2.0;
                        let below = title.size().y;
                        painter.galley_with_override_text_color(egui::pos2(left, top), title, dim(t.text));
                        painter.galley_with_override_text_color(egui::pos2(left, top + below), artist, dim(t.muted));
                        let label = dj::words(&painter, "CUED", 10.0, crate::fonts::numbers(), 1.2, f32::INFINITY);
                        painter.galley_with_override_text_color(egui::pos2(item.right() - 8.0 - label.size().x, item.top() + 4.0), label, dim(hw.plate_label));
                    } else {
                        // The title and the artist side by side, 8 apart.
                        let natural = |text: &str, size: f32| dj::words(&painter, text, size, egui::FontFamily::Proportional, 0.0, f32::INFINITY).size().x;
                        let (title_w, artist_w) = crate::looks::vinyl::fit_two(natural(&title, 13.5), natural(&artist, 12.0), room - 8.0);
                        let title = dj::words(&painter, &title, 13.5, egui::FontFamily::Proportional, 0.0, title_w);
                        let artist = dj::words(&painter, &artist, 12.0, egui::FontFamily::Proportional, 0.0, artist_w);
                        let middle = item.center().y;
                        painter.galley_with_override_text_color(egui::pos2(left, middle - title.size().y / 2.0), title, t.text);
                        painter.galley_with_override_text_color(egui::pos2(left + title_w + 8.0, middle - artist.size().y / 2.0), artist, t.muted);
                    }
                    if response.on_hover_text("Double-click to play").double_clicked() {
                        match &rows[i] {
                            UpNextRow::Queue { index, .. } => out.jump_queue = Some(*index),
                            UpNextRow::Context { order_index, .. } => out.jump_context = Some(*order_index),
                            _ => {}
                        }
                    }
                    if let UpNextRow::Queue { index, .. } = &rows[i] {
                        // Shown while the song is hovered (and so whenever it can be pressed).
                        let button = ui.interact(remove, ui.scope_id().with(("dj-remove", i)), egui::Sense::click());
                        if hovered || button.hovered() {
                            if button.hovered() {
                                ui.painter().rect_filled(remove, t.radius, t.raised);
                            }
                            let icon = egui::Rect::from_center_size(remove.center(), egui::vec2(16.0, 16.0));
                            icons::paint(ui.painter(), Icon::Close, icon, if button.hovered() { t.text } else { t.muted });
                        }
                        if button.on_hover_text("Remove from the queue").clicked() {
                            out.remove = Some(*index);
                        }
                    }
                }
                _ => {}
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::looks::dj::CueRow;

    #[test]
    fn the_song_after_the_first_section_is_cued() {
        let rows = [
            UpNextRow::Section { label: "Queue".into(), clear: true },
            UpNextRow::Queue { index: 0, id: 7 },
            UpNextRow::Queue { index: 1, id: 8 },
            UpNextRow::Section { label: "Next from Library".into(), clear: false },
            UpNextRow::Context { order_index: 3, id: 9 },
        ];
        assert_eq!(
            cue_rows(&rows),
            [
                CueRow::Section { clear: true },
                CueRow::Song { cued: true, removable: true },
                CueRow::Song { cued: false, removable: true },
                CueRow::Section { clear: false },
                CueRow::Song { cued: false, removable: false },
            ]
        );
        let library = [UpNextRow::Section { label: "Next from Library".into(), clear: false }, UpNextRow::Context { order_index: 1, id: 2 }];
        assert_eq!(cue_rows(&library)[1], CueRow::Song { cued: true, removable: false });
        assert_eq!(cue_rows(&[UpNextRow::Empty("…")]), [CueRow::Empty]);
    }
}
