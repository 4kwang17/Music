//! The now-playing panel: the cover and the song's names, then Up next or
//! the lyrics.

use eframe::egui::{self, RichText};
use music_backend::settings::PanelTab;

use crate::theme::Tokens;
use crate::ui::icons::{self, Icon};

/// What the person did in the panel's top half.
#[derive(Default)]
pub struct Output {
    pub open_view: bool,
    pub tab: Option<PanelTab>,
    /// The Lyrics tab's ⋯ → Find lyrics… was chosen.
    pub find_lyrics: bool,
}

/// The song's names under the cover; all empty when nothing plays.
pub struct Names<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
}

/// The cover, the names and the tabs; the caller draws the chosen tab below. `playing`: a song
/// is loaded (Find lyrics… is on).
pub fn top(ui: &mut egui::Ui, t: &Tokens, cover: Option<&egui::TextureHandle>, names: &Names, tab: PanelTab, playing: bool) -> Output {
    let mut out = Output::default();
    ui.vertical_centered(|ui| {
        ui.add_space(20.0);
        let side = (ui.available_width() - 64.0).clamp(120.0, 240.0);
        // Blue Archive: at most 40 % of the window's height (.np-cover: min(100%, 40vh)), so a
        // short window keeps room for Up next.
        let side = if crate::looks::bluearchive::is_bluearchive(t) { side.min(0.4 * ui.ctx().viewport_rect().height()) } else { side };
        let (rect, response) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::click());
        crate::looks::bluearchive::picture_shade(ui.painter(), t, rect, t.radius_large);
        match cover {
            Some(texture) => {
                egui::Image::new(texture).corner_radius(t.radius_large).paint_at(ui, rect);
                crate::ui::browse::ring(ui, t, rect, false, t.radius_large);
            }
            None => {
                ui.painter().rect_filled(rect, t.radius_large, t.raised);
                let note = egui::Rect::from_center_size(rect.center(), egui::vec2(side * 0.3, side * 0.3));
                icons::paint(ui.painter(), Icon::Note, note, t.muted);
            }
        }
        if response.on_hover_text("Full-window lyrics (L)").clicked() {
            out.open_view = true;
        }
        ui.add_space(12.0);
        let title = if names.title.is_empty() { "Nothing playing" } else { names.title };
        // Future spaces the title's letters 0.02em (future.css .np-title).
        let spacing = if t.look == music_backend::settings::Look::Future { 0.44 } else { 0.0 };
        if crate::looks::bluearchive::is_bluearchive(t) {
            // Blue Archive: on a slanted yellow plate (bluearchive.css .np-title).
            crate::looks::bluearchive::np_title(ui, title);
            ui.add_space(6.0);
        } else {
            ui.add(egui::Label::new(RichText::new(title).color(t.text).size(22.0).family(crate::fonts::record()).extra_letter_spacing(spacing)).truncate());
        }
        if !names.artist.is_empty() {
            ui.add(egui::Label::new(RichText::new(names.artist).color(t.muted)).truncate());
        }
        if !names.album.is_empty() {
            ui.add(egui::Label::new(RichText::new(names.album).color(t.muted).size(12.5)).truncate());
        }
        ui.add_space(12.0);
    });
    let tabs = tabs(ui, t, tab, playing);
    out.tab = tabs.tab;
    out.open_view |= tabs.open_view;
    out.find_lyrics = tabs.find_lyrics;
    out
}

/// Up next | Lyrics (and, on Lyrics, its tools: ⋯ with Find lyrics…, on while a song is loaded,
/// and the button for the full-window lyrics; index.html .lyrics-tools).
pub fn tabs(ui: &mut egui::Ui, t: &Tokens, tab: PanelTab, playing: bool) -> Output {
    let mut out = Output::default();
    let deck = crate::looks::dj::in_booth(t, ui.ctx());
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        // Vinyl's booklet: the tabs in small capitals of the record font (vinyl.css .panel-tab).
        let booklet = crate::looks::vinyl::in_room(t, ui.ctx());
        if deck {
            // DJ's Deck B: 24 tall, capitals of the numbers font, 11 points spaced 0.08em, padded
            // 0 10, 4 apart; the chosen one raised in the text colour, the others muted (dj.css
            // .panel-tab, wide).
            ui.spacing_mut().item_spacing.x = 4.0;
            for (each, label) in [(PanelTab::UpNext, "Up next"), (PanelTab::Lyrics, "Lyrics")] {
                let galley = crate::looks::dj::words(ui.painter(), &label.to_uppercase(), 11.0, crate::fonts::numbers(), 0.88, f32::INFINITY);
                let (rect, response) = ui.allocate_exact_size(egui::vec2(galley.size().x + 20.0, 24.0), egui::Sense::click());
                if each == tab {
                    ui.painter().rect_filled(rect, t.radius, t.raised);
                }
                let color = if each == tab || response.hovered() { t.text } else { t.muted };
                ui.painter().galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, color);
                if response.clicked() && each != tab {
                    out.tab = Some(each);
                }
            }
        }
        let slanted = crate::looks::bluearchive::is_bluearchive(t);
        if slanted {
            // Blue Archive: slanted, the chosen one blue with a yellow slash, 4 apart (.panel-tab).
            ui.add_space(6.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            for (each, label) in [(PanelTab::UpNext, "Up next"), (PanelTab::Lyrics, "Lyrics")] {
                if crate::looks::bluearchive::panel_tab(ui, t, label, each == tab).clicked() && each != tab {
                    out.tab = Some(each);
                }
            }
        }
        let plain = crate::looks::konosuba::is_konosuba(t);
        if plain {
            // Konosuba: the shared tabs (styles.css .panel-tab), 18 in, 4 apart.
            ui.add_space(6.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            for (each, label) in [(PanelTab::UpNext, "Up next"), (PanelTab::Lyrics, "Lyrics")] {
                if crate::looks::konosuba::panel_tab(ui, t, label, each == tab).clicked() && each != tab {
                    out.tab = Some(each);
                }
            }
        }
        for (each, label) in [(PanelTab::UpNext, "Up next"), (PanelTab::Lyrics, "Lyrics")].into_iter().filter(|_| !deck && !slanted && !plain) {
            let fill = if each == tab { t.container } else { egui::Color32::TRANSPARENT };
            let text: egui::WidgetText = if booklet {
                let color = if each == tab { t.text } else { t.muted };
                crate::looks::vinyl::small_caps(label, 13.0, crate::fonts::record(), color, 0.65).into()
            } else {
                RichText::new(label).color(t.text).into()
            };
            let button = egui::Button::new(text).fill(fill).corner_radius(t.pill()).min_size(egui::vec2(0.0, 30.0));
            if ui.add(button).clicked() && each != tab {
                out.tab = Some(each);
            }
        }
        if tab == PanelTab::Lyrics {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                // Blue Archive's lyrics tools stand on a plate slanted at its left (.lyrics-tools).
                let plate = crate::looks::bluearchive::is_bluearchive(t).then(|| ui.painter().add(egui::Shape::Noop));
                let expand = icons::button(ui, Icon::Expand, 30.0, t.muted, egui::Color32::TRANSPARENT, "Full-window lyrics (L)");
                let more = icons::button(ui, Icon::More, 30.0, t.muted, egui::Color32::TRANSPARENT, "More");
                crate::ui::menu::popup(&more, t, |ui| out.find_lyrics |= crate::ui::menu::lyrics(ui, playing));
                if let Some(slot) = plate {
                    let tools = more.rect.union(expand.rect);
                    let rect = tools.with_min_x(tools.left() - 8.0);
                    let pane = crate::looks::bluearchive::colors(t).pane;
                    ui.painter().set(slot, egui::Shape::convex_polygon(crate::looks::bluearchive::slant(rect, 8.0, 0.0).to_vec(), pane, egui::Stroke::NONE));
                }
                if expand.clicked() {
                    out.open_view = true;
                }
            });
        }
    });
    ui.add_space(if deck { 0.0 } else { 6.0 });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::testing;
    use music_backend::settings::{Accent, Look};

    /// The panel's tabs of `look` (Lyrics chosen), `frames` of input through them; gives what
    /// they did and the last frame's output.
    fn run(look: Look, playing: bool, frames: Vec<Vec<egui::Event>>) -> (Output, egui::FullOutput) {
        let ctx = egui::Context::default();
        crate::app::still_style(&ctx);
        let t = crate::theme::tokens(look, false, Accent::Own);
        let mut out = Output::default();
        let mut last = None;
        for events in [vec![vec![]], frames].concat() {
            last = Some(testing::frame(&ctx, egui::vec2(1180.0, 760.0), events, |ui| {
                let panel = egui::Panel::right("panel").exact_size(320.0).show(ui, |ui| tabs(ui, &t, PanelTab::Lyrics, playing)).inner;
                out.find_lyrics |= panel.find_lyrics;
                out.open_view |= panel.open_view;
            }));
        }
        (out, last.expect("a frame"))
    }

    #[test]
    fn the_lyrics_more_menu_finds_lyrics_while_a_song_plays() {
        // main.js lyrics-more: ⋯ beside the full-window button, its one item Find lyrics…; the
        // shared tabs, Blue Archive's slanted ones, Konosuba's and DJ's deck.
        for look in [Look::Material, Look::Bluearchive, Look::Konosuba, Look::Dj] {
            let (_, drawn) = run(look, true, vec![vec![]]);
            let more = testing::bounds(&drawn, "More").unwrap_or_else(|| panic!("{look:?}: no ⋯")).center();
            let (_, open) = run(look, true, testing::click(more));
            let item = testing::bounds(&open, "Find lyrics…").unwrap_or_else(|| panic!("{look:?}: no Find lyrics…")).center();
            let both = |playing| run(look, playing, [testing::click(more), testing::click(item)].concat()).0;
            let chosen = both(true);
            assert!(chosen.find_lyrics && !chosen.open_view, "{look:?}");
            assert!(!both(false).find_lyrics, "{look:?}: nothing playing, nothing to find lyrics for");
        }
    }
}
