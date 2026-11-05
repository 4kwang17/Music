//! A group's page header (index.html #detail): back, the picture, the title,
//! the line under it, the counts, Play, Shuffle and ⋯. The songs under it are
//! drawn by `ui::songs`.

use eframe::egui::{self, RichText};
use music_backend::view::pictures::Picture;

use crate::theme::Tokens;
use crate::ui::browse::{Pictures, paint_picture};
use crate::ui::icons::{self, Icon};

#[derive(Default)]
pub struct Output {
    pub back: bool,
    pub play: bool,
    pub shuffle: bool,
    /// Where the picture is (an image dropped there becomes the photo).
    pub picture: Option<egui::Rect>,
}

pub struct Header<'a> {
    pub title: &'a str,
    pub subtitle: Option<&'a str>,
    pub meta: &'a str,
    pub picture: &'a Picture,
    /// An image is being dragged over the picture.
    pub drop_target: bool,
}

/// `menu` draws the group's menu under ⋯.
pub fn show(ui: &mut egui::Ui, t: &Tokens, header: &Header, source: &mut dyn Pictures, menu: &mut dyn FnMut(&mut egui::Ui)) -> Output {
    let mut out = Output::default();
    let height = 132.0 + 36.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), egui::Sense::hover());
    let back = egui::Rect::from_min_size(rect.min + egui::vec2(0.0, 18.0), egui::vec2(36.0, 36.0));
    let response = ui.interact(back, ui.scope_id().with("back"), egui::Sense::click()).on_hover_text("Back (Esc)");
    if response.hovered() {
        ui.painter().rect_filled(back, back.width() / 2.0, t.raised);
    }
    icons::paint(ui.painter(), Icon::Back, back.shrink(8.0), t.text);
    out.back = response.clicked();

    // Vinyl: wider gaps, for the record that peeks out of the page's sleeve (vinyl.css .page-head).
    let vinyl = (t.look == music_backend::settings::Look::Vinyl).then(|| crate::looks::vinyl::room(t.dark));
    let gap = if vinyl.is_some() { 52.0 } else { 20.0 };
    let picture = egui::Rect::from_min_size(egui::pos2(back.right() + gap, rect.top() + 18.0), egui::vec2(132.0, 132.0));
    if let Some(room) = &vinyl {
        if !header.picture.round {
            let (center, radius) = crate::looks::vinyl::sleeve_disc(picture, 0.24, false);
            crate::looks::vinyl::paint_sleeve_disc(ui.painter(), center, radius, picture.right() - center.x, t.accent, room);
        }
        crate::looks::vinyl::paint_picture_shadow(ui.painter(), picture, if header.picture.round { 66.0 } else { t.radius_large });
    }
    // The page's picture uses the large radius (styles.css .page-cover); artists stay round.
    paint_picture(ui, t, header.picture, picture, t.radius_large, source);
    crate::ui::browse::ring(ui, t, picture, header.picture.round, t.radius_large);
    if header.drop_target {
        let radius = if header.picture.round { 66.0 } else { t.radius_large };
        ui.painter().rect_stroke(picture.expand(4.0), radius + 4.0, egui::Stroke::new(3.0, t.accent), egui::StrokeKind::Middle);
    }
    out.picture = Some(picture);

    let info = egui::Rect::from_min_max(egui::pos2(picture.right() + gap, picture.top()), egui::pos2(rect.right() - 24.0, picture.bottom()));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(info).layout(egui::Layout::bottom_up(egui::Align::Min)));
    child.horizontal(|ui| {
        let play = egui::Button::new(RichText::new("Play").color(t.on_accent)).fill(t.accent).corner_radius(t.radius).min_size(egui::vec2(0.0, 36.0));
        out.play = crate::looks::neon::glowing(ui, t, |ui| ui.add(play)).clicked();
        let shuffle = egui::Button::new("Shuffle").fill(t.raised).corner_radius(t.radius).min_size(egui::vec2(0.0, 36.0));
        out.shuffle = ui.add(shuffle).clicked();
        let (more, response) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::click());
        if response.hovered() {
            ui.painter().rect_filled(more, more.width() / 2.0, t.raised);
        }
        icons::paint(ui.painter(), Icon::More, more.shrink(8.0), t.text);
        let response = response.on_hover_text("More");
        egui::Popup::menu(&response).show(|ui| menu(ui));
    });
    child.add_space(10.0);
    child.add(egui::Label::new(RichText::new(header.meta).size(13.0).color(t.muted).family(crate::looks::studio::numbers_font(t))).truncate());
    if let Some(subtitle) = header.subtitle {
        child.add(egui::Label::new(RichText::new(subtitle).size(14.0).color(t.text)).truncate());
    }
    child.add(egui::Label::new(RichText::new(header.title).size(28.0).family(crate::fonts::record()).color(t.text)).truncate());

    let line = rect.bottom() - 0.5;
    ui.painter().hline(rect.x_range(), line, egui::Stroke::new(1.0, t.line));
    out
}
