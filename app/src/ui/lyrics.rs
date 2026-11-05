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
    shown_sung: Option<Option<usize>>,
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
}

pub const PANEL: Size = Size { text: 15.0, gap: 6.0 };
pub const VIEW: Size = Size { text: 30.0, gap: 9.0 };

pub fn show(ui: &mut egui::Ui, t: &Tokens, shown: &LyricsShown, position_ms: u64, state: &mut Lines, size: &Size, id: &str) -> Output {
    let mut out = Output::default();
    if let Some(message) = shown.message() {
        state.shown_sung = None;
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            ui.label(RichText::new(message).color(t.muted).size(size.text * 0.9));
            ui.add_space(10.0);
            if let LyricsShown::Ready(dto) = shown {
                match dto.state {
                    "none" => out.find = ui.button("Find lyrics…").clicked(),
                    "unreachable" => out.retry = ui.button("Retry").clicked(),
                    "off" => out.settings = ui.link("Settings").clicked(),
                    _ => {}
                }
            }
        });
        return out;
    }
    let now = Instant::now();
    egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
        if ui.rect_contains_pointer(ui.max_rect()) && ui.input(|i| i.smooth_scroll_delta.y != 0.0) {
            state.follow.scrolled(now);
        }
        let lines = shown.lines();
        if lines.is_empty() {
            // Plain lyrics: the words, then that they aren't synced.
            if let LyricsShown::Ready(dto) = shown {
                ui.label(RichText::new(&dto.text).color(t.text).size(size.text));
                ui.add_space(size.gap);
                ui.label(RichText::new("Not synced").color(t.muted).size(12.5));
            }
        } else {
            let sung = sung_index(lines, position_ms);
            let moved = state.shown_sung != Some(sung);
            state.shown_sung = Some(sung);
            for (i, line) in lines.iter().enumerate() {
                let is_sung = Some(i) == sung;
                let color = if is_sung { t.text } else { t.text.gamma_multiply(0.4) };
                let text = RichText::new(if line.text.is_empty() { "♪" } else { &line.text }).color(color).size(size.text);
                let text = if is_sung { text.strong() } else { text };
                let response = ui.add(egui::Label::new(text).wrap().sense(egui::Sense::click()));
                if response.clicked() {
                    state.follow.resume();
                    out.seek = Some(line.at_ms);
                }
                if is_sung && moved && state.follow.follows(now) {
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
