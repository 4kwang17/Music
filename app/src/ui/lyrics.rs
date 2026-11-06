//! A song's lyrics as lines (the panel's Lyrics tab and the full view): the
//! sung line marked, the list keeping it in view unless the person scrolled,
//! a click on a line seeks there; else the message and its button.

use std::time::Instant;

use eframe::egui::{self, RichText};
use music_backend::view::lyrics::sung_index;

use crate::nowplaying::{Follow, LyricsShown};
use crate::theme::Tokens;

/// One list's own state: what it follows, and the line it last showed as sung.
#[derive(Default)]
pub struct Lines {
    pub follow: Follow,
    /// The lyrics (whose, which state) and the line last scrolled to; `None`: scroll again.
    scrolled: Option<(u32, String, Option<usize>)>,
}

impl Lines {
    /// Where to scroll for these lyrics (`key`: whose they are) with line `sung`, if anywhere:
    /// to the sung line when it changes, and to the sung line (or the first) when the lyrics are
    /// new or were just shown again (lyrics.js render and recenter).
    pub fn scroll_target(&mut self, key: (u32, &str), sung: Option<usize>) -> Option<usize> {
        let now = (key.0, key.1.to_string(), sung);
        if self.scrolled.as_ref() == Some(&now) {
            return None;
        }
        self.scrolled = Some(now);
        Some(sung.unwrap_or(0))
    }

    /// The list was just shown again (the view opened, the Lyrics tab chosen): put the sung line in view.
    pub fn recenter(&mut self) {
        self.scrolled = None;
    }
}

/// What the person did in the lyrics.
#[derive(Default)]
pub struct Output {
    pub seek: Option<u64>,
    pub find: bool,
    pub retry: bool,
    pub settings: bool,
}

/// How big the words are: the panel's or the view's.
pub struct Size {
    pub text: f32,
    pub gap: f32,
    /// How much of the text colour lines not sung keep, and the line after the sung one.
    pub rest: f32,
    pub after: f32,
    /// The sung line's own colour (else the text colour).
    pub sung: Option<egui::Color32>,
    /// The sung line is underlined in red pencil (Vinyl).
    pub pencil: bool,
    /// The lines' font.
    pub face: Face,
    /// The lines in capitals (Neon's sign).
    pub upper: bool,
    /// The sung line in lit neon tube letters (Neon's sign).
    pub tube: bool,
    /// The sung line on a band of the accent fading out, with a bar at its left (Future's readout).
    pub band: bool,
    /// Each line's own colour and size (DJ's booth display), else the text colour faded.
    pub tints: Option<Tints>,
    /// Synced lines as chat bubbles (Blue Archive's MomoTalk).
    pub bubbles: Option<Bubbles>,
}

/// Lines as chat bubbles (bluearchive.css .lyrics-lines.synced .lyric): each line a bubble 8 in
/// from the side, at most 85 % of the lines' width, padded `padding`, 8 apart; the sung one blue
/// on the right, the ones after it faded to 55 %. `inset`: how far in the lines' box is from
/// the list's edge; `rest`: how big lines not sung are drawn, toward their bottom left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bubbles {
    pub padding: egui::Vec2,
    pub inset: f32,
    pub rest: f32,
}

/// The colours of lines not sung, the sung one and the one after it, and the sung one's and the
/// next one's sizes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tints {
    pub rest: egui::Color32,
    pub sung: egui::Color32,
    pub after: egui::Color32,
    pub sung_size: f32,
    pub after_size: f32,
}

/// A lyrics list's font.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Face {
    Ui,
    /// The record font at its normal weight, the sung line bolder (Vinyl's booklet).
    RecordText,
    /// The record font, bold (Vinyl's view on the plinth).
    Record,
    /// The numbers font (Future's readout).
    Numbers,
    /// The mono font (DJ's booth display).
    Mono,
}

pub const PANEL: Size = Size { text: 15.0, gap: 6.0, rest: 0.4, after: 0.4, sung: None, pencil: false, face: Face::Ui, upper: false, tube: false, band: false, tints: None, bubbles: None };
pub const VIEW: Size = Size { text: 30.0, gap: 9.0, rest: 0.4, after: 0.4, sung: None, pencil: false, face: Face::Ui, upper: false, tube: false, band: false, tints: None, bubbles: None };
/// Studio's teleprompter (studio.css `.lv-lines`): the lines dimmed less, the next one more lit.
pub const PROMPTER: Size = Size { text: 30.0, gap: 9.0, rest: 0.6, after: 0.78, sung: Some(egui::Color32::WHITE), pencil: false, face: Face::Ui, upper: false, tube: false, band: false, tints: None, bubbles: None };

pub fn show(ui: &mut egui::Ui, t: &Tokens, shown: &LyricsShown, position_ms: u64, state: &mut Lines, size: &Size, id: &str) -> Output {
    let mut out = Output::default();
    if let Some(message) = shown.message() {
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            ui.label(RichText::new(message).color(t.muted).size(size.text * 0.9));
            ui.add_space(10.0);
            if let LyricsShown::Ready(dto) = shown {
                match dto.state {
                    "none" => out.find = crate::looks::future::secondary(ui, t, "Find lyrics…").clicked(),
                    "unreachable" => out.retry = crate::looks::future::secondary(ui, t, "Retry").clicked(),
                    "off" => out.settings = ui.link("Settings").clicked(),
                    _ => {}
                }
            }
        });
        return out;
    }
    let now = Instant::now();
    // Each song's lyrics have their own scroll position, starting at the top.
    let key = match shown {
        LyricsShown::Ready(dto) => (dto.track_id, dto.state),
        _ => (0, ""),
    };
    egui::ScrollArea::vertical().id_salt((id, key.0, key.1)).auto_shrink([false, false]).show(ui, |ui| {
        if ui.rect_contains_pointer(ui.max_rect()) && ui.input(|i| i.smooth_scroll_delta.y != 0.0) {
            state.follow.scrolled(now);
        }
        let lines = shown.lines();
        if lines.is_empty() {
            // Plain lyrics: the words, then that they aren't synced.
            if let LyricsShown::Ready(dto) = shown {
                let words = RichText::new(&dto.text).color(t.text).size(size.text);
                ui.label(if size.face == Face::Ui { words } else { words.family(crate::fonts::record_text()) });
                ui.add_space(size.gap);
                ui.label(RichText::new("Not synced").color(t.muted).size(12.5));
            }
        } else {
            let sung = sung_index(lines, position_ms);
            let target = state.scroll_target(key, sung).filter(|_| state.follow.follows(now));
            for (i, line) in lines.iter().enumerate() {
                let is_sung = Some(i) == sung;
                let after = sung.is_some_and(|s| i == s + 1);
                let (color, text_size) = match (size.tints, is_sung, after) {
                    (Some(tints), true, _) => (tints.sung, tints.sung_size),
                    (Some(tints), false, true) => (tints.after, tints.after_size),
                    (Some(tints), false, false) => (tints.rest, size.text),
                    (None, true, _) => (size.sung.unwrap_or(t.text), size.text),
                    (None, false, true) => (t.text.gamma_multiply(size.after), size.text),
                    (None, false, false) => (t.text.gamma_multiply(size.rest), size.text),
                };
                let words = if line.text.is_empty() { "♪".to_string() } else if size.upper { line.text.to_uppercase() } else { line.text.clone() };
                let text = RichText::new(words.as_str()).color(color).size(text_size);
                let text = match (size.face, is_sung) {
                    (Face::Ui, _) => text,
                    (Face::RecordText, false) => text.family(crate::fonts::record_text()),
                    (Face::RecordText, true) | (Face::Record, _) => text.family(crate::fonts::record()),
                    (Face::Numbers, _) => text.family(crate::fonts::numbers()),
                    (Face::Mono, _) => text.family(crate::fonts::mono()),
                };
                let text = if is_sung { text.strong() } else { text };
                let label = egui::Label::new(text).wrap().sense(egui::Sense::click());
                let response = if let Some(b) = size.bubbles {
                    if i == 0 {
                        ui.add_space(8.0);
                    }
                    let after_sung = sung.is_some_and(|s| i > s);
                    bubble_line(ui, t, &words, size, b, is_sung, after_sung, i)
                } else if is_sung && size.tube {
                    // Lit in neon tube letters (neon.css .lv-lines .lyric.sung), steady.
                    let (at, galley, response) = label.layout_in_ui(ui);
                    crate::looks::neon::paint_tube(ui.painter(), at, galley, t);
                    response
                } else if is_sung && size.band {
                    // On a band of the accent with a bar at its left, glowing at night (future.css
                    // .lv-lines .lyric.sung): the band is the line's box, its padding included.
                    let (at, galley, response) = label.layout_in_ui(ui);
                    let band = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), response.rect.y_range().expand(size.gap / 2.0));
                    crate::looks::future::paint_sung(ui.painter(), band, at, galley, t, color);
                    response
                } else if is_sung && size.pencil {
                    // Underlined in red pencil, a wavy line under each of its rows (vinyl.css .lyric.sung).
                    let (at, galley, response) = label.layout_in_ui(ui);
                    for row in &galley.rows {
                        let rect = row.rect().translate(at.to_vec2());
                        crate::looks::vinyl::paint_pencil(ui.painter(), rect.left(), rect.right(), rect.bottom() + 1.0, 8.0, 1.5);
                    }
                    ui.painter().galley(at, galley, color);
                    response
                } else {
                    ui.add(label)
                };
                if response.clicked() {
                    state.follow.resume();
                    out.seek = Some(line.at_ms);
                }
                if target == Some(i) {
                    response.scroll_to_me(Some(egui::Align::Center));
                }
                ui.add_space(size.gap);
            }
        }
        if let Some(credit) = shown.credit() {
            ui.add_space(size.gap);
            ui.label(RichText::new(credit).color(t.muted).size(12.0));
        }
    });
    out
}

/// A synced line as a chat bubble (see [`Bubbles`]); the bubble (and its tail) answers.
#[allow(clippy::too_many_arguments)]
fn bubble_line(ui: &mut egui::Ui, t: &Tokens, text: &str, size: &Size, b: Bubbles, sung: bool, after_sung: bool, index: usize) -> egui::Response {
    use crate::looks::bluearchive as ba;
    let whole = ui.max_rect().x_range();
    let lane = egui::Rangef::new(whole.min + b.inset, whole.max - b.inset);
    let scale = if sung { 1.0 } else { b.rest };
    let family = match (size.face, sung) {
        (Face::Record, _) => crate::fonts::record(),
        (_, true) => crate::fonts::bold(),
        (_, false) => egui::FontFamily::Proportional,
    };
    let wrap = (0.85 * lane.span() - 2.0 * b.padding.x).max(20.0);
    let format = egui::text::TextFormat { font_id: egui::FontId::new(size.text * scale, family), color: egui::Color32::PLACEHOLDER, ..Default::default() };
    let mut job = egui::text::LayoutJob::single_section(text.to_string(), format);
    job.wrap = egui::text::TextWrapping { max_width: wrap * scale, ..Default::default() };
    let galley = ui.painter().layout_job(job);
    // The line takes its whole size; one not sung is drawn smaller toward its bottom corner.
    let (row, _) = ui.allocate_exact_size(egui::vec2(whole.span(), galley.size().y / scale + 2.0 * b.padding.y), egui::Sense::hover());
    let padding = b.padding * scale;
    let bubble = ba::bubble(lane, row.bottom() - galley.size().y - 2.0 * padding.y, galley.size(), padding, sung);
    let hit = bubble.rect.union(egui::Rect::from_points(&bubble.tail));
    let mut response = ui.interact(hit, ui.scope_id().with(("bubble", index)), egui::Sense::click());
    crate::looks::future::trim(&mut response, |p| ba::inside_bubble(&bubble, p));
    let alpha = if after_sung { 0.55 } else { 1.0 };
    let (fill, ink) = if sung { (t.accent, t.on_accent) } else { (t.raised, t.text) };
    ba::paint_bubble(ui.painter(), &bubble, fill.gamma_multiply(alpha));
    ui.painter().galley_with_override_text_color(bubble.rect.min + padding, galley, ink.gamma_multiply(alpha));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_lyrics_and_a_new_line_scroll_and_nothing_else_does() {
        let mut lines = Lines::default();
        assert_eq!(lines.scroll_target((1, "synced"), None), Some(0), "new lyrics start at the top (no line sung yet)");
        assert_eq!(lines.scroll_target((1, "synced"), None), None);
        assert_eq!(lines.scroll_target((1, "synced"), Some(3)), Some(3), "a new sung line");
        assert_eq!(lines.scroll_target((1, "synced"), Some(3)), None);
        assert_eq!(lines.scroll_target((2, "synced"), Some(3)), Some(3), "another song's lyrics, even on the same line number");
        lines.recenter();
        assert_eq!(lines.scroll_target((2, "synced"), Some(3)), Some(3), "shown again: back to the sung line");
        assert_eq!(lines.scroll_target((2, "plain"), None), Some(0), "plain lyrics start at the top");
    }
}
