//! The full-window lyrics (L): the playing song's cover, blurred and still,
//! behind its cover and names and a glass pane of big lines. Opens and
//! closes at once (spec §6.2).

use eframe::egui::{self, RichText};

use crate::nowplaying::LyricsShown;
use crate::theme::Tokens;
use crate::ui::icons::{self, Icon};
use crate::ui::lyrics::{self, Lines};

/// What the person did in the view.
#[derive(Default)]
pub struct Output {
    pub close: bool,
    pub lyrics: lyrics::Output,
}

pub struct Song<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub cover: Option<&'a egui::TextureHandle>,
}

/// Draw the view in `ui`'s whole area; `backdrop` is the blurred cover, if there's one.
pub fn show(ui: &mut egui::Ui, t: &Tokens, song: &Song, backdrop: Option<&egui::TextureHandle>, shown: &LyricsShown, position_ms: u64, lines: &mut Lines) -> Output {
    let mut out = Output::default();
    let area = ui.max_rect();
    // Studio: a teleprompter in a dark room, at every width (studio.css .lyrics-view).
    let prompter = t.look == music_backend::settings::Look::Studio;
    let prompter_tokens = crate::looks::studio::prompter_tokens(t);
    let t = if prompter { &prompter_tokens } else { t };
    if prompter {
        // The prompter's own accent for its link and buttons (studio.css .lyrics-view --accent).
        let visuals = ui.visuals_mut();
        visuals.hyperlink_color = t.accent;
        visuals.override_text_color = Some(t.text);
        for w in [&mut visuals.widgets.inactive, &mut visuals.widgets.hovered, &mut visuals.widgets.active] {
            w.bg_fill = t.raised;
            w.weak_bg_fill = t.raised;
        }
    }
    match backdrop.filter(|_| !prompter) {
        Some(texture) => {
            let uv = crate::app::cover_uv(texture.size_vec2(), area.size());
            ui.painter().image(texture.id(), area, uv, egui::Color32::WHITE);
            ui.painter().rect_filled(area, 0.0, t.bg.gamma_multiply(0.55));
        }
        None => {
            ui.painter().rect_filled(area, 0.0, t.bg);
        }
    }
    let close = egui::Rect::from_min_size(area.right_top() + egui::vec2(-58.0, 16.0), egui::vec2(40.0, 40.0));
    let mut close_ui = ui.new_child(egui::UiBuilder::new().max_rect(close));
    if icons::button(&mut close_ui, Icon::Close, 40.0, t.text, t.surface.gamma_multiply(0.6), "Close (Esc)").clicked() {
        out.close = true;
    }
    let inner = area.shrink2(egui::vec2(48.0, 40.0));
    let side = (inner.width() * 0.4).min(360.0);
    let left = egui::Rect::from_min_size(inner.min, egui::vec2(side, inner.height()));
    let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left).layout(egui::Layout::top_down(egui::Align::Center)));
    left_ui.add_space(((inner.height() - side - 80.0) / 2.0).max(0.0));
    let (rect, response) = left_ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::click());
    match song.cover {
        Some(texture) => {
            egui::Image::new(texture).corner_radius(t.radius_large).paint_at(&left_ui, rect);
        }
        None => {
            left_ui.painter().rect_filled(rect, t.radius_large, t.raised);
            let note = egui::Rect::from_center_size(rect.center(), egui::vec2(side * 0.3, side * 0.3));
            icons::paint(left_ui.painter(), Icon::Note, note, t.muted);
        }
    }
    if response.on_hover_text("Close (Esc)").clicked() {
        out.close = true;
    }
    left_ui.add_space(16.0);
    left_ui.add(egui::Label::new(RichText::new(song.title).color(t.text).size(24.0).family(crate::fonts::record())).truncate());
    left_ui.add(egui::Label::new(RichText::new(song.artist).color(t.muted).size(15.0)).truncate());
    // Clear of the close button above it.
    let pane = egui::Rect::from_min_max(egui::pos2(left.right() + 40.0, close.bottom() + 12.0), inner.max);
    if prompter {
        crate::looks::studio::paint_prompter_glass(ui.painter(), pane);
    } else {
        ui.painter().rect_filled(pane, t.radius_large, t.surface.gamma_multiply(0.6));
    }
    let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane.shrink(28.0)));
    let size = if prompter { &lyrics::PROMPTER } else { &lyrics::VIEW };
    out.lyrics = lyrics::show(&mut pane_ui, t, shown, position_ms, lines, size, "view-lyrics");
    out
}
