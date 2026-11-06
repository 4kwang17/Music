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
    // DJ's booth: a booth display over the whole window, black, the cover a jog wheel (dj.css
    // .lyrics-view, min-width 980px).
    let booth = crate::looks::dj::in_booth(t, ui.ctx());
    let display_tokens = crate::looks::dj::display_tokens(t);
    let t = if prompter {
        &prompter_tokens
    } else if booth {
        &display_tokens
    } else {
        t
    };
    if prompter || booth {
        // The prompter's own accent for its link and buttons (studio.css .lyrics-view --accent).
        let visuals = ui.visuals_mut();
        visuals.hyperlink_color = t.accent;
        visuals.override_text_color = Some(t.text);
        for w in [&mut visuals.widgets.inactive, &mut visuals.widgets.hovered, &mut visuals.widgets.active] {
            w.bg_fill = t.raised;
            w.weak_bg_fill = t.raised;
        }
    }
    // Vinyl on a wide window: the booklet opened wide beside the record, on walnut (vinyl.css
    // .lyrics-view, min-width 980px).
    let room = crate::looks::vinyl::in_room(t, ui.ctx()).then(|| crate::looks::vinyl::room(t.dark));
    let vinyl = t.look == music_backend::settings::Look::Vinyl;
    if let Some(r) = &room {
        crate::looks::vinyl::paint_walnut(ui.painter(), area, r);
    }
    // Neon on a wide window: the view stands on the wall, its lines on a lit glass (neon.css
    // .lyrics-view, min-width 980px).
    let club = crate::looks::neon::in_club(t, ui.ctx()).then(|| crate::looks::neon::colors(t.dark, t.accent));
    if club.is_some() {
        crate::looks::neon::paint_wall(ui, area, t.dark);
    }
    // Future on a wide window: a readout on the grid (future.css .lyrics-view, min-width 981px):
    // no cover behind it, a round cover, the lines on a cut glass.
    let bridge = crate::looks::future::on_bridge(t, ui.ctx()).then(|| crate::looks::future::colors(t));
    if let Some(c) = &bridge {
        ui.painter().rect_filled(area, 0.0, t.bg);
        crate::looks::future::paint_grid(ui.painter(), area, c.grid);
    }
    if booth {
        ui.painter().rect_filled(area, 0.0, t.bg);
    }
    // Konosuba on a wide window: a parchment scroll on the oak, no cover behind it (konosuba.css
    // .lyrics-view, min-width 981px).
    let guild = crate::looks::konosuba::in_guild(t, ui.ctx()).then(|| crate::looks::konosuba::wood(t.dark));
    if let Some(w) = &guild {
        crate::looks::konosuba::paint_wood(ui, ui.painter(), area, w);
    }
    match backdrop.filter(|_| !prompter && !booth && room.is_none() && club.is_none() && bridge.is_none() && guild.is_none()) {
        Some(texture) => {
            let uv = crate::app::cover_uv(texture.size_vec2(), area.size());
            ui.painter().image(texture.id(), area, uv, egui::Color32::WHITE);
            ui.painter().rect_filled(area, 0.0, t.bg.gamma_multiply(0.55));
        }
        None if room.is_some() || club.is_some() || bridge.is_some() || booth || guild.is_some() => {}
        None => {
            ui.painter().rect_filled(area, 0.0, t.bg);
        }
    }
    // On the walnut, the names and the close button are in the wood's colours.
    let wood = room.as_ref().map(|r| crate::looks::vinyl::wood_tokens(t, r)).or_else(|| guild.as_ref().map(|w| crate::looks::konosuba::bar_tokens(t, w)));
    let names_t = wood.as_ref().unwrap_or(t);
    let close = egui::Rect::from_min_size(area.right_top() + egui::vec2(-58.0, 16.0), egui::vec2(40.0, 40.0));
    let mut close_ui = ui.new_child(egui::UiBuilder::new().max_rect(close));
    let close_fill = if room.is_some() || guild.is_some() { names_t.raised } else { t.surface.gamma_multiply(0.6) };
    if icons::button(&mut close_ui, Icon::Close, 40.0, names_t.text, close_fill, "Close (Esc)").clicked() {
        out.close = true;
    }
    let inner = area.shrink2(egui::vec2(48.0, 40.0));
    let side = (inner.width() * 0.4).min(360.0);
    let left = egui::Rect::from_min_size(inner.min, egui::vec2(side, inner.height()));
    let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left).layout(egui::Layout::top_down(egui::Align::Center)));
    left_ui.add_space(((inner.height() - side - 80.0) / 2.0).max(0.0));
    let (rect, mut response) = left_ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::click());
    // The bridge's cover is round (.lv-cover: 50 %), with a faint light ring: only its circle answers.
    let corner = if bridge.is_some() { side / 2.0 } else { t.radius_large };
    if bridge.is_some() {
        crate::looks::future::trim(&mut response, |p| p.distance(rect.center()) <= side / 2.0);
        left_ui.painter().circle_filled(rect.center(), side / 2.0 + 1.0, egui::Color32::from_white_alpha(36));
    }
    if booth {
        // The jog wheel: only its circle answers.
        crate::looks::future::trim(&mut response, |p| p.distance(rect.center()) <= side / 2.0);
        let jog = crate::looks::dj::jog(rect.center(), side);
        crate::looks::dj::paint_jog(&left_ui, left_ui.painter(), &jog, t.accent, song.cover, 72.0, t.muted);
    } else if let Some(r) = &room {
        // The record, standing still, its label the cover (.lv-cover).
        crate::looks::vinyl::paint_record(&left_ui, rect.center(), side / 2.0, r, t.accent, song.cover, &crate::looks::vinyl::IN_VIEW);
    } else {
        match song.cover {
            Some(texture) => {
                egui::Image::new(texture).corner_radius(corner).paint_at(&left_ui, rect);
            }
            None => {
                left_ui.painter().rect_filled(rect, corner, t.raised);
                let note = egui::Rect::from_center_size(rect.center(), egui::vec2(side * 0.3, side * 0.3));
                icons::paint(left_ui.painter(), Icon::Note, note, t.muted);
            }
        }
    }
    if response.on_hover_text("Close (Esc)").clicked() {
        out.close = true;
    }
    left_ui.add_space(16.0);
    left_ui.add(egui::Label::new(RichText::new(song.title).color(names_t.text).size(24.0).family(crate::fonts::record())).truncate());
    left_ui.add(egui::Label::new(RichText::new(song.artist).color(names_t.muted).size(15.0)).truncate());
    // Clear of the close button above it.
    let pane = egui::Rect::from_min_max(egui::pos2(left.right() + 40.0, close.bottom() + 12.0), inner.max);
    if prompter {
        crate::looks::studio::paint_prompter_glass(ui.painter(), pane);
    } else if let Some(r) = &room {
        // The booklet: paper with a deep shadow (.lv-glass).
        let shadow = egui::epaint::Shadow { offset: [0, 24], blur: 60, spread: 0, color: egui::Color32::from_black_alpha(115) };
        ui.painter().add(shadow.as_shape(pane, 3.0));
        ui.painter().rect_filled(pane, 3.0, r.paper);
    } else if let Some(c) = &club {
        crate::looks::neon::paint_glass(ui.painter(), pane, t, c);
    } else if booth {
        // .lv-glass: black glass, 8 round, a 1-point border.
        ui.painter().rect(pane, 8.0, t.surface, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Inside);
    } else if let Some(c) = &bridge {
        // .lv-glass: the surface at 90 %, a 1-point border of the line colour, its corners cut.
        ui.painter().add(egui::Shape::Vec(crate::looks::future::cut_shapes(pane, c.glass, egui::Stroke::new(1.0, t.line))));
    } else if guild.is_some() {
        crate::looks::konosuba::paint_scroll(ui.painter(), pane, t);
    } else {
        ui.painter().rect_filled(pane, t.radius_large, t.surface.gamma_multiply(0.6));
    }
    // The scroll's rollers take 16 more at the top and the bottom.
    let mut lines_rect = if guild.is_some() { pane.shrink2(egui::vec2(28.0, 28.0 + 16.0)) } else { pane.shrink(28.0) };
    let chat = crate::looks::bluearchive::is_bluearchive(t);
    if chat && !song.title.is_empty() {
        // Blue Archive: the MomoTalk strip across the glass's top (.lv-chathead).
        lines_rect.min.y = pane.top() + crate::looks::bluearchive::paint_chathead(ui, pane, t.radius_large, song.title, song.artist) + 12.0;
    }
    let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(lines_rect));
    let scroll_lyrics = crate::looks::konosuba::view_lyrics(t);
    let size = match (prompter, room.is_some(), vinyl) {
        _ if guild.is_some() => &scroll_lyrics,
        _ if club.is_some() => &crate::looks::neon::CLUB_LYRICS,
        _ if bridge.is_some() => &crate::looks::future::BRIDGE_LYRICS,
        _ if booth => &crate::looks::dj::BOOTH_LYRICS,
        _ if chat => &crate::looks::bluearchive::VIEW_LYRICS,
        (true, _, _) => &lyrics::PROMPTER,
        (_, true, _) => &crate::looks::vinyl::ROOM_LYRICS,
        (_, _, true) => &crate::looks::vinyl::VIEW_LYRICS,
        _ => &lyrics::VIEW,
    };
    out.lyrics = lyrics::show(&mut pane_ui, t, shown, position_ms, lines, size, "view-lyrics");
    out
}
