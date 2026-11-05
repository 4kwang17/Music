//! The Albums, Artists, Genres and Playlists tabs: cards or a list of rows
//! (browse.js), only the rows in view drawn.

use eframe::egui::{self, RichText};
use music_backend::view::pictures::Picture;
use music_core::TrackId;

use crate::model::Entry;
use crate::theme::Tokens;
use crate::ui::icons::{self, Icon};

/// What the person did on the tab.
#[derive(Default)]
pub struct Output {
    /// Open this entry's page (its place among those shown).
    pub open: Option<usize>,
    pub new_playlist: bool,
    /// This entry was right-clicked (its menu opens).
    pub right_clicked: Option<usize>,
}

/// Where a picture's textures come from: a song's cover, or a group's photo (by its key).
pub trait Pictures {
    fn cover(&mut self, ctx: &egui::Context, id: TrackId) -> Option<egui::TextureHandle>;
    fn photo(&mut self, ctx: &egui::Context, key: &str) -> Option<egui::TextureHandle>;
}

/// Draw `picture` in `rect`: its photo, a 2×2 mosaic of four covers, one cover, or the note.
/// `corner`: the radius when it isn't round.
pub fn paint_picture(ui: &mut egui::Ui, t: &Tokens, picture: &Picture, rect: egui::Rect, corner: f32, source: &mut dyn Pictures) {
    let radius = if picture.round { rect.width() / 2.0 } else { corner };
    let image = |ui: &mut egui::Ui, texture: &egui::TextureHandle, rect: egui::Rect, radius: f32| {
        egui::Image::new(texture).corner_radius(radius).paint_at(ui, rect);
    };
    let ctx = ui.ctx().clone();
    if let Some(texture) = picture.photo.as_deref().and_then(|key| source.photo(&ctx, key)) {
        image(ui, &texture, rect, radius);
        return;
    }
    ui.painter().rect_filled(rect, radius, t.raised);
    if picture.photo.is_none() && picture.covers.len() == 4 {
        let half = rect.width() / 2.0;
        for (i, &id) in picture.covers.iter().enumerate() {
            let tile = egui::Rect::from_min_size(rect.min + egui::vec2((i % 2) as f32 * half, (i / 2) as f32 * half), egui::vec2(half, half));
            if let Some(texture) = source.cover(&ctx, id) {
                image(ui, &texture, tile, 0.0);
            }
        }
        return;
    }
    match picture.covers.first().and_then(|&id| source.cover(&ctx, id)) {
        Some(texture) if picture.photo.is_none() => image(ui, &texture, rect, radius),
        _ => {
            let note = egui::Rect::from_center_size(rect.center(), rect.size() * 0.3);
            icons::paint(ui.painter(), Icon::Note, note, t.muted);
        }
    }
}

/// Studio's pictures have a hairline ring (studio.css .card-picture, .page-cover).
pub fn ring(ui: &egui::Ui, t: &Tokens, rect: egui::Rect, round: bool, corner: f32) {
    if t.look == music_backend::settings::Look::Studio {
        let radius = if round { rect.width() / 2.0 } else { corner };
        ui.painter().rect_stroke(rect, radius, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Outside);
    }
}

/// Draw `entries` as cards or a list; `menu` draws an entry's right-click menu.
#[allow(clippy::too_many_arguments)]
pub fn show(ui: &mut egui::Ui, t: &Tokens, entries: &[Entry], list: bool, empty: &str, playlists: bool, source: &mut dyn Pictures, menu: &mut dyn FnMut(&mut egui::Ui, usize)) -> Output {
    let mut out = Output::default();
    if playlists {
        ui.add_space(8.0);
        out.new_playlist = ui.button("New playlist").clicked();
        ui.add_space(8.0);
    }
    if entries.is_empty() {
        ui.add_space(24.0);
        ui.label(RichText::new(empty).color(t.muted));
        return out;
    }
    let mut clicked = |response: egui::Response, i: usize| {
        if response.clicked() {
            out.open = Some(i);
        }
        if response.secondary_clicked() {
            out.right_clicked = Some(i);
        }
        response.context_menu(|ui| menu(ui, i));
    };
    if list {
        egui::ScrollArea::vertical().id_salt("browse-list").auto_shrink([false, false]).show_rows(ui, 60.0, entries.len(), |ui, range| {
            for i in range {
                let entry = &entries[i];
                let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(760.0), 60.0), egui::Sense::click());
                if response.hovered() {
                    ui.painter().rect_filled(rect, t.radius, t.container);
                }
                let avatar = egui::Rect::from_min_size(rect.min + egui::vec2(12.0, 8.0), egui::vec2(44.0, 44.0));
                paint_picture(ui, t, &entry.picture, avatar, t.radius, source);
                let text_at = egui::pos2(avatar.right() + 14.0, rect.center().y);
                let width = rect.right() - text_at.x - 12.0;
                let painter = ui.painter().with_clip_rect(egui::Rect::from_min_size(egui::pos2(text_at.x, rect.top()), egui::vec2(width, rect.height())));
                painter.text(text_at - egui::vec2(0.0, 9.0), egui::Align2::LEFT_CENTER, &entry.title, egui::FontId::proportional(14.0), t.text);
                painter.text(text_at + egui::vec2(0.0, 10.0), egui::Align2::LEFT_CENTER, &entry.list_details, egui::FontId::new(12.5, crate::looks::studio::numbers_font(t)), t.muted);
                clicked(response, i);
            }
        });
    } else {
        let (gap_x, gap_y, min_card) = (18.0, 22.0, 168.0);
        let width = ui.available_width() - 8.0;
        let columns = (((width + gap_x) / (min_card + gap_x)).floor() as usize).max(1);
        let card = (width - gap_x * (columns - 1) as f32) / columns as f32;
        let row_height = card + 8.0 + 44.0 + gap_y;
        let rows = entries.len().div_ceil(columns);
        egui::ScrollArea::vertical().id_salt("browse-cards").auto_shrink([false, false]).show_rows(ui, row_height, rows, |ui, range| {
            for row in range {
                let (line, _) = ui.allocate_exact_size(egui::vec2(width, row_height), egui::Sense::hover());
                for column in 0..columns {
                    let i = row * columns + column;
                    let Some(entry) = entries.get(i) else { break };
                    let cell = egui::Rect::from_min_size(line.min + egui::vec2(column as f32 * (card + gap_x), 0.0), egui::vec2(card, card + 52.0));
                    let response = ui.interact(cell, ui.scope_id().with(("card", i)), egui::Sense::click());
                    let picture = egui::Rect::from_min_size(cell.min, egui::vec2(card, card));
                    paint_picture(ui, t, &entry.picture, picture, t.radius, source);
                    ring(ui, t, picture, entry.picture.round, t.radius);
                    if response.hovered() {
                        let radius = if entry.picture.round { card / 2.0 } else { t.radius };
                        ui.painter().rect_stroke(picture.expand(3.0), radius + 3.0, egui::Stroke::new(2.0, t.line), egui::StrokeKind::Middle);
                    }
                    let align = if entry.picture.round { egui::Align2::CENTER_TOP } else { egui::Align2::LEFT_TOP };
                    let x = if entry.picture.round { cell.center().x } else { cell.left() };
                    let painter = ui.painter().with_clip_rect(cell);
                    painter.text(egui::pos2(x, picture.bottom() + 8.0), align, &entry.title, egui::FontId::new(13.5, crate::fonts::card_title(t.look)), t.text);
                    painter.text(egui::pos2(x, picture.bottom() + 28.0), align, &entry.details, egui::FontId::new(12.5, crate::looks::studio::numbers_font(t)), t.muted);
                    clicked(response, i);
                }
            }
        });
    }
    out
}
