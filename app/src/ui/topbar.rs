//! The top bar: the music folder, the tabs, search, the status line and Settings.

use eframe::egui::{self, RichText};

use crate::model::{Tab, placeholder};
use crate::ui::icons::{self, Icon};
use crate::theme::Tokens;

/// What the person did in the top bar this frame.
#[derive(Default)]
pub struct Output {
    pub choose_folder: bool,
    pub tab: Option<Tab>,
    /// The search field's text changed to this.
    pub query: Option<String>,
    pub settings: bool,
}

/// Draw the bar. `focus_search` puts the cursor in the search field (Ctrl/⌘+F).
/// What the bar shows.
pub struct Bar<'a> {
    pub folder: Option<&'a str>,
    pub tab: Tab,
    /// A page is open (the search is its songs').
    pub page: bool,
    pub query: &'a str,
    pub status: &'a str,
    /// Put the cursor in the search field (Ctrl/⌘+F).
    pub focus_search: bool,
    /// False when the look draws the tabs elsewhere (Glass's pill).
    pub show_tabs: bool,
    /// Music files are being written: the folder can't change meanwhile (main.js setWriting).
    pub writing: bool,
}

pub fn show(ui: &mut egui::Ui, t: &Tokens, bar: &Bar) -> Output {
    let Bar { folder, tab, page, query, status, focus_search, show_tabs, writing } = *bar;
    let mut out = Output::default();
    // Neon's club: the signs centred as one row, 14 apart (neon.css .topbar, wide), as wide as
    // it was the frame before (a frame that finds it changed is drawn again at once).
    let club = crate::looks::neon::in_club(t, ui.ctx());
    let neon = t.look == music_backend::settings::Look::Neon;
    let measured_id = ui.scope_id().with("neon-signs-width");
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        // The row's width and the search field's, last frame: the field gives way when the row
        // doesn't fit (.search flex: 0 1 360px).
        let (measured, search_was): (f32, f32) = ui.data(|d| d.get_temp(measured_id)).unwrap_or((0.0, 0.0));
        let search_width = (ui.available_width() - (measured - search_was)).clamp(0.0, 360.0);
        if club {
            ui.add_space(crate::looks::neon::centred(ui.available_width(), measured - search_was + search_width));
        }
        let row_start = ui.cursor().left();
        ui.add_space(26.0); // the folder icon's place
        let folder_label = folder.unwrap_or("Choose folder");
        // The shop sign's name: bigger, in italics (vinyl.css .folder-name, wide).
        let sign = crate::looks::vinyl::in_room(t, ui.ctx());
        let name = RichText::new(folder_label).size(if sign { 22.0 } else { 19.0 }).family(crate::fonts::record()).color(t.text);
        let folder_button = egui::Button::new(if sign { name.italics() } else { name })
            .fill(egui::Color32::TRANSPARENT)
            .corner_radius(t.radius)
            .min_size(egui::vec2(0.0, 36.0));
        // A long folder name is cut short with … (.folder-name), so the bar never runs off the edge.
        let response = ui.scope(|ui| {
            ui.set_max_width(240.0);
            ui.add_enabled(!writing, folder_button.right_text("").truncate())
        }).inner.on_hover_text("Choose music folder");
        // The folder icon in front of the name.
        let icon = egui::Rect::from_center_size(egui::pos2(response.rect.left() - 2.0, response.rect.center().y), egui::vec2(20.0, 20.0));
        icons::paint(ui.painter(), Icon::Folder, icon, t.text);
        if response.clicked() {
            out.choose_folder = true;
        }
        ui.add_space(if club { 14.0 } else { 8.0 });
        // Studio's desk: the tabs are scribble strips of console tape.
        let tape = crate::looks::studio::on_desk(t, ui.ctx()).then(|| crate::looks::studio::gear(t.dark));
        for (index, each) in Tab::ALL.into_iter().filter(|_| show_tabs).enumerate() {
            let selected = each == tab;
            if let Some(g) = &tape {
                ui.spacing_mut().item_spacing.x = 2.0;
                if crate::looks::studio::tape_tab(ui, t, g, each.label(), selected, index).clicked() && !selected {
                    out.tab = Some(each);
                }
                ui.spacing_mut().item_spacing.x = 6.0;
                continue;
            }
            if neon {
                // Neon: the tabs are signs, the chosen one lit.
                if crate::looks::neon::sign_tab(ui, t, each.label(), selected, club).clicked() && !selected {
                    out.tab = Some(each);
                }
                continue;
            }
            let fill = if selected { t.container } else { egui::Color32::TRANSPARENT };
            let button = egui::Button::new(RichText::new(each.label()).color(t.text)).fill(fill).corner_radius(t.pill()).min_size(egui::vec2(0.0, 32.0));
            if ui.add(button).clicked() && !selected {
                out.tab = Some(each);
            }
        }
        ui.add_space(if club { 14.0 } else { 12.0 });
        let mut text = query.to_string();
        // The club's search is 360 wide (.search flex-basis), 12 in on each side.
        let field = egui::TextEdit::singleline(&mut text).hint_text(placeholder(tab, page)).desired_width(if club { search_width } else { 260.0 }).margin(egui::vec2(12.0, 6.0));
        let response = ui.add(field);
        let search_used = response.rect.width();
        if focus_search {
            response.request_focus();
        }
        if response.changed() {
            out.query = Some(text);
        }
        if club {
            ui.add_space(8.0);
            ui.label(RichText::new(status).color(t.muted).size(12.5));
            out.settings = icons::button(ui, Icon::Settings, 36.0, t.muted, egui::Color32::TRANSPARENT, "Settings").clicked();
            // Centred from the next frame on, at once (no frame shows it off centre).
            let width = ui.min_rect().right() - row_start;
            if (width - measured).abs() > 0.5 || (search_used - search_was).abs() > 0.5 {
                ui.data_mut(|d| d.insert_temp(measured_id, (width, search_used)));
                ui.ctx().request_discard("centre Neon's signs");
            }
            return;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            out.settings = icons::button(ui, Icon::Settings, 36.0, t.muted, egui::Color32::TRANSPARENT, "Settings").clicked();
            ui.label(RichText::new(status).color(t.muted).size(12.5).family(crate::looks::studio::numbers_font(t)));
        });
    });
    out
}
