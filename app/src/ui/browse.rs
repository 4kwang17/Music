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
    // Future cuts a square picture's top left and bottom right corners (.card-picture, .page-cover).
    let cut = if t.look == music_backend::settings::Look::Future && !picture.round { crate::looks::future::CUT } else { 0.0 };
    let image = |ui: &mut egui::Ui, texture: &egui::TextureHandle, rect: egui::Rect, radius: f32, corners: (f32, f32)| {
        if cut > 0.0 {
            let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            crate::looks::future::paint_cut_image(ui.painter(), texture.id(), rect, whole, corners.0, corners.1);
        } else {
            egui::Image::new(texture).corner_radius(radius).paint_at(ui, rect);
        }
    };
    let ctx = ui.ctx().clone();
    if let Some(texture) = picture.photo.as_deref().and_then(|key| source.photo(&ctx, key)) {
        image(ui, &texture, rect, radius, (cut, cut));
        return;
    }
    if cut > 0.0 {
        ui.painter().add(egui::Shape::convex_polygon(crate::looks::future::cut_rect(rect, cut, cut), t.raised, egui::Stroke::NONE));
    } else {
        ui.painter().rect_filled(rect, radius, t.raised);
    }
    if picture.photo.is_none() && picture.covers.len() == 4 {
        let half = rect.width() / 2.0;
        for (i, &id) in picture.covers.iter().enumerate() {
            let tile = egui::Rect::from_min_size(rect.min + egui::vec2((i % 2) as f32 * half, (i / 2) as f32 * half), egui::vec2(half, half));
            if let Some(texture) = source.cover(&ctx, id) {
                // The first tile is the picture's top left corner, the last its bottom right.
                image(ui, &texture, tile, 0.0, (if i == 0 { cut } else { 0.0 }, if i == 3 { cut } else { 0.0 }));
            }
        }
        return;
    }
    match picture.covers.first().and_then(|&id| source.cover(&ctx, id)) {
        Some(texture) if picture.photo.is_none() => image(ui, &texture, rect, radius, (cut, cut)),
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

/// A genre's hot-cue colour beside its name, in DJ (dj.css .genre-card[data-cue] .card-title,
/// .group-row[data-cue] .group-name); none for "No genre" and in other looks.
fn cue(t: &Tokens, genres: bool, name: &str) -> Option<egui::Color32> {
    if !genres || t.look != music_backend::settings::Look::Dj || name == music_backend::view::groups::NO_GENRE {
        return None;
    }
    crate::looks::dj::cue_color(&crate::looks::dj::hardware(t.dark), Some(music_backend::view::groups::cue_of(name)))
}

/// `name` at `at` (aligned by `align`) in `font`, after its hot-cue marker (8 square, 6 before
/// the name) when it has one.
fn name_with_cue(painter: &egui::Painter, at: egui::Pos2, align: egui::Align2, name: &str, font: egui::FontId, color: egui::Color32, cue: Option<egui::Color32>) {
    let Some(marker) = cue else {
        painter.text(at, align, name, font, color);
        return;
    };
    let galley = painter.layout_no_wrap(name.to_string(), font, color);
    let size = galley.size() + egui::vec2(14.0, 0.0);
    let rect = align.anchor_size(at, size);
    crate::looks::dj::paint_marker(painter, egui::pos2(rect.left(), rect.center().y), marker);
    painter.galley(egui::pos2(rect.left() + 14.0, rect.top()), galley, color);
}

/// Draw `entries` as cards or a list; `menu` draws an entry's right-click menu. `albums`: they're
/// albums (Vinyl draws them as sleeves); `genres`: they're genres (DJ marks each with its hot cue).
#[allow(clippy::too_many_arguments)]
pub fn show(ui: &mut egui::Ui, t: &Tokens, entries: &[Entry], list: bool, empty: &str, playlists: bool, albums: bool, genres: bool, source: &mut dyn Pictures, menu: &mut dyn FnMut(&mut egui::Ui, usize)) -> Output {
    let mut out = Output::default();
    if playlists {
        ui.add_space(8.0);
        out.new_playlist = crate::looks::future::secondary(ui, t, "New playlist").clicked();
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
        crate::ui::menu::context(&response, t, |ui| menu(ui, i));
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
                name_with_cue(&painter, text_at - egui::vec2(0.0, 9.0), egui::Align2::LEFT_CENTER, &entry.title, egui::FontId::proportional(14.0), t.text, cue(t, genres, &entry.title));
                painter.text(text_at + egui::vec2(0.0, 10.0), egui::Align2::LEFT_CENTER, &entry.list_details, crate::looks::future::meta_font(t, 12.5), t.muted);
                clicked(response, i);
            }
        });
    } else if albums && crate::looks::vinyl::in_room(t, ui.ctx()) {
        sleeves(ui, t, entries, source, &mut clicked);
    } else {
        let (gap_x, gap_y, min_card) = (18.0, 22.0, 168.0);
        let width = ui.available_width() - 8.0;
        let columns = (((width + gap_x) / (min_card + gap_x)).floor() as usize).max(1);
        let card = (width - gap_x * (columns - 1) as f32) / columns as f32;
        // Vinyl: an album's sleeve is 88 % of the card, its record peeking out on the right.
        let vinyl = (t.look == music_backend::settings::Look::Vinyl).then(|| crate::looks::vinyl::room(t.dark));
        let side = if vinyl.is_some() && albums { 0.88 * card } else { card };
        let row_height = side + 8.0 + 44.0 + gap_y;
        let rows = entries.len().div_ceil(columns);
        egui::ScrollArea::vertical().id_salt("browse-cards").auto_shrink([false, false]).show_rows(ui, row_height, rows, |ui, range| {
            for row in range {
                let (line, _) = ui.allocate_exact_size(egui::vec2(width, row_height), egui::Sense::hover());
                for column in 0..columns {
                    let i = row * columns + column;
                    let Some(entry) = entries.get(i) else { break };
                    let cell = egui::Rect::from_min_size(line.min + egui::vec2(column as f32 * (card + gap_x), 0.0), egui::vec2(card, side + 52.0));
                    let response = ui.interact(cell, ui.scope_id().with(("card", i)), egui::Sense::click());
                    let picture = egui::Rect::from_min_size(cell.min, egui::vec2(side, side));
                    if let Some(room) = &vinyl {
                        if albums {
                            // Hovering slides the record a little further out.
                            let (center, radius) = crate::looks::vinyl::sleeve_disc(picture, 0.12, response.hovered());
                            crate::looks::vinyl::paint_sleeve_disc(ui.painter(), center, radius, picture.right() - center.x, t.accent, room);
                        }
                        crate::looks::vinyl::paint_picture_shadow(ui.painter(), picture, if entry.picture.round { side / 2.0 } else { t.radius });
                    }
                    crate::looks::bluearchive::picture_shade(ui.painter(), t, picture, if entry.picture.round { side / 2.0 } else { t.radius });
                    paint_picture(ui, t, &entry.picture, picture, t.radius, source);
                    ring(ui, t, picture, entry.picture.round, t.radius);
                    // Future's cut corners clip a square picture's hover outline away (future.css).
                    let clipped = t.look == music_backend::settings::Look::Future && !entry.picture.round;
                    if response.hovered() && !clipped {
                        let radius = if entry.picture.round { side / 2.0 } else { t.radius };
                        ui.painter().rect_stroke(picture.expand(3.0), radius + 3.0, egui::Stroke::new(2.0, t.line), egui::StrokeKind::Middle);
                    }
                    let align = if entry.picture.round { egui::Align2::CENTER_TOP } else { egui::Align2::LEFT_TOP };
                    let x = if entry.picture.round { cell.center().x } else { cell.left() };
                    let painter = ui.painter().with_clip_rect(cell);
                    name_with_cue(&painter, egui::pos2(x, picture.bottom() + 8.0), align, &entry.title, egui::FontId::new(13.5, crate::fonts::card_title(t.look)), t.text, cue(t, genres, &entry.title));
                    painter.text(egui::pos2(x, picture.bottom() + 28.0), align, &entry.details, crate::looks::future::meta_font(t, 12.5), t.muted);
                    clicked(response, i);
                }
            }
        });
    }
    out
}

/// Vinyl's bin on a wide window (vinyl.css .card-grid:has(.album-card)): albums as sleeves
/// standing in rows 104 apart, each showing its title on a paper tab and the top of its cover,
/// the row in front hiding the rest; a hovered sleeve is lifted out, whole, in front.
fn sleeves(ui: &mut egui::Ui, t: &Tokens, entries: &[Entry], source: &mut dyn Pictures, clicked: &mut dyn FnMut(egui::Response, usize)) {
    use crate::looks::vinyl::{self, BIN_GAP, BIN_ROW};
    let room = vinyl::room(t.dark);
    let width = ui.available_width() - 8.0;
    let bin = vinyl::bin(width);
    let rows = entries.len().div_ceil(bin.columns);
    // The last row stands whole, with 110 under it (padding-bottom): room for a few more rows.
    let whole = vinyl::sleeve(egui::Pos2::ZERO, bin.card, false).bottom;
    let extra = ((whole - BIN_ROW + 110.0) / BIN_ROW).ceil() as usize;
    let lifted_id = ui.scope_id().with("vinyl-lifted");
    let lifted: Option<usize> = ui.data(|d| d.get_temp(lifted_id)).flatten();
    let mut hovered = None;
    // Rows exactly BIN_ROW apart (show_rows adds the spacing to each): no strip between them
    // that answers to nothing.
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical().id_salt("browse-sleeves").auto_shrink([false, false]).show_rows(ui, BIN_ROW, rows + extra, |ui, range| {
        let mut front = None;
        for row in range {
            let (line, _) = ui.allocate_exact_size(egui::vec2(width, BIN_ROW), egui::Sense::hover());
            if row >= rows {
                continue;
            }
            for column in 0..bin.columns {
                let i = row * bin.columns + column;
                let Some(entry) = entries.get(i) else { break };
                let at = line.min + egui::vec2(column as f32 * (bin.card + BIN_GAP), 0.0);
                if lifted == Some(i) {
                    // Drawn last, in front of the rows before it.
                    front = Some((i, entry, at));
                    continue;
                }
                let s = vinyl::sleeve(at, bin.card, false);
                // A sleeve answers where it shows: down to the sleeve in front, or all of it.
                let covered = entries.get(i + bin.columns).is_some();
                let shows = vinyl::sleeve_hit(at, bin.card, BIN_ROW, covered, false);
                let response = ui.interact(shows, ui.scope_id().with(("sleeve", i)), egui::Sense::click());
                paint_sleeve(ui, t, &room, entry, &s, false, source);
                if response.hovered() {
                    hovered = Some(i);
                }
                clicked(response, i);
            }
        }
        if let Some((i, entry, at)) = front {
            let s = vinyl::sleeve(at, bin.card, true);
            let whole = vinyl::sleeve_hit(at, bin.card, BIN_ROW, false, true);
            let response = ui.interact(whole, ui.scope_id().with(("sleeve", i)), egui::Sense::click());
            paint_sleeve(ui, t, &room, entry, &s, true, source);
            if response.hovered() {
                hovered = Some(i);
            }
            clicked(response, i);
        }
    });
    if hovered != lifted {
        ui.ctx().request_repaint();
    }
    ui.data_mut(|d| d.insert_temp(lifted_id, hovered));
}

/// A sleeve in the bin: its title on a paper tab, the cover and the line under it.
fn paint_sleeve(ui: &mut egui::Ui, t: &Tokens, room: &crate::looks::vinyl::Room, entry: &Entry, s: &crate::looks::vinyl::Sleeve, lifted: bool, source: &mut dyn Pictures) {
    let painter = ui.painter();
    painter.add(egui::epaint::Shadow { offset: [0, -1], blur: 3, spread: 0, color: egui::Color32::from_black_alpha(31) }.as_shape(s.tab, 2.0));
    painter.rect_filled(s.tab, egui::CornerRadius { nw: 2, ne: 2, sw: 0, se: 0 }, room.paper);
    let title = crate::looks::studio::line(painter, &entry.title, egui::FontId::new(13.5, crate::fonts::card_title(t.look)), t.text, s.tab.width() - 16.0);
    painter.galley(egui::pos2(s.tab.left() + 8.0, s.tab.center().y - title.size().y / 2.0), title, t.text);
    crate::looks::vinyl::paint_picture_shadow(painter, s.picture, t.radius);
    paint_picture(ui, t, &entry.picture, s.picture, t.radius, source);
    if lifted {
        ui.painter().rect_stroke(s.picture.expand(3.0), t.radius + 3.0, egui::Stroke::new(2.0, t.line), egui::StrokeKind::Middle);
    }
    let meta = crate::looks::studio::line(ui.painter(), &entry.details, egui::FontId::new(12.5, egui::FontFamily::Proportional), t.muted, s.picture.width());
    ui.painter().galley(egui::pos2(s.picture.left(), s.meta), meta, t.muted);
}
