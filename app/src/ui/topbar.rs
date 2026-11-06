//! The top bar: the music folder, the tabs, search, the status line and Settings.

use eframe::egui::{self, RichText};

use crate::model::{Tab, placeholder};
use crate::ui::icons::{self, Icon};
use crate::theme::Tokens;

/// What the person did in the top bar this frame.
#[derive(Default)]
pub struct Output {
    pub choose_folder: bool,
    /// Rescan folder was clicked.
    pub rescan: bool,
    pub tab: Option<Tab>,
    /// The search field's text changed to this.
    pub query: Option<String>,
    pub settings: bool,
}

/// Draw the bar. `focus_search` puts the cursor in the search field (Ctrl/⌘+F).
/// What the bar shows.
pub struct Bar<'a> {
    pub folder: Option<&'a str>,
    /// The folder button's tooltip: the folder's whole path (main.js setLibrary).
    pub folder_tip: &'a str,
    /// A folder is chosen and no music files are being written: Rescan folder is on.
    pub can_rescan: bool,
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

/// Rescan folder, beside the folder button (index.html #rescan-button: an icon button, off with
/// no folder or while music files are written).
fn rescan(ui: &mut egui::Ui, t: &Tokens, bar: &Bar, out: &mut Output) {
    out.rescan = icons::button_enabled(ui, Icon::Refresh, 36.0, t.muted, egui::Color32::TRANSPARENT, "Rescan folder", bar.can_rescan).clicked();
}

/// Ctrl/⌘+F: the keyboard to the search field, its words selected (main.js search.focus();
/// search.select()).
fn focus_and_select(ui: &egui::Ui, field: &egui::Response, text: &str) {
    field.request_focus();
    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), field.id) {
        let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()));
        state.cursor.set_char_range(Some(all));
        state.store(ui.ctx(), field.id);
    }
}

/// The status line's width as the bar draws it.
fn status_width(ui: &egui::Ui, t: &Tokens, status: &str) -> f32 {
    ui.painter().layout_no_wrap(status.to_string(), egui::FontId::new(12.5, crate::looks::studio::numbers_font(t)), egui::Color32::PLACEHOLDER).size().x
}

pub fn show(ui: &mut egui::Ui, t: &Tokens, bar: &Bar) -> Output {
    if t.look == music_backend::settings::Look::Future {
        return future_bar(ui, t, bar);
    }
    if crate::looks::bluearchive::is_bluearchive(t) {
        return lobby_bar(ui, t, bar);
    }
    if crate::looks::konosuba::in_guild(t, ui.ctx()) {
        return sign_board(ui, t, bar);
    }
    let Bar { folder, folder_tip, tab, page, query, status, focus_search, show_tabs, writing, .. } = *bar;
    let mut out = Output::default();
    // Neon's club: the signs centred as one row, 14 apart (neon.css .topbar, wide), as wide as
    // it was the frame before (a frame that finds it changed is drawn again at once).
    let club = crate::looks::neon::in_club(t, ui.ctx());
    let neon = t.look == music_backend::settings::Look::Neon;
    let measured_id = ui.scope_id().with("neon-signs-width");
    // Elsewhere what stands beside the folder's name and the search (the icons, the tabs, the
    // gaps) as wide as it was the frame before, likewise.
    let beside_id = ui.scope_id().with("bar-beside-width");
    let status_w = status_width(ui, t, status);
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
        let room = ui.available_width();
        let beside_was: f32 = ui.data(|d| d.get_temp(beside_id)).unwrap_or(0.0);
        ui.add_space(26.0); // the folder icon's place
        let folder_label = folder.unwrap_or("Choose folder");
        // The shop sign's name: bigger, in italics (vinyl.css .folder-name, wide).
        let sign = crate::looks::vinyl::in_room(t, ui.ctx());
        let name = RichText::new(folder_label).size(if sign { 22.0 } else { 19.0 }).family(crate::fonts::record()).color(t.text);
        let folder_button = egui::Button::new(if sign { name.italics() } else { name })
            .fill(egui::Color32::TRANSPARENT)
            .corner_radius(t.radius)
            .min_size(egui::vec2(0.0, 36.0));
        // A long folder name is cut short with … (.folder-name), so the bar never runs off the
        // edge: at most 240, and outside the club no wider than leaves the search 12 and the
        // status and Settings their room (the search gives way first).
        let fits = room - beside_was - SEARCH_MARGIN - 12.0 - after_search(status_w);
        let most = if club { 240.0 } else { fits.clamp(48.0, 240.0) };
        let response = ui.scope(|ui| {
            ui.set_max_width(most);
            ui.add_enabled(!writing, folder_button.right_text("").truncate())
        }).inner.on_hover_text(folder_tip);
        let folder_used = response.rect.width();
        // The folder icon in front of the name.
        let icon = egui::Rect::from_center_size(egui::pos2(response.rect.left() - 2.0, response.rect.center().y), egui::vec2(20.0, 20.0));
        icons::paint(ui.painter(), Icon::Folder, icon, t.text);
        if response.clicked() {
            out.choose_folder = true;
        }
        if club {
            ui.add_space(14.0 - 6.0);
        }
        rescan(ui, t, bar, &mut out);
        ui.add_space(if club { 14.0 } else { 8.0 });
        // Studio's desk: the tabs are scribble strips of console tape.
        let tape = crate::looks::studio::on_desk(t, ui.ctx()).then(|| crate::looks::studio::gear(t.dark));
        for (index, each) in Tab::ALL.into_iter().filter(|_| show_tabs).enumerate() {
            let selected = each == tab;
            if let Some(g) = &tape {
                ui.spacing_mut().item_spacing.x = 2.0;
                if crate::looks::studio::tape_tab(ui, t, g, each.label(), selected, index).clicked() {
                    out.tab = Some(each);
                }
                ui.spacing_mut().item_spacing.x = 6.0;
                continue;
            }
            if neon {
                // Neon: the tabs are signs, the chosen one lit.
                if crate::looks::neon::sign_tab(ui, t, each.label(), selected, club).clicked() {
                    out.tab = Some(each);
                }
                continue;
            }
            let fill = if selected { t.container } else { egui::Color32::TRANSPARENT };
            let button = egui::Button::new(RichText::new(each.label()).color(t.text)).fill(fill).corner_radius(t.pill()).min_size(egui::vec2(0.0, 32.0));
            if ui.add(button).clicked() {
                out.tab = Some(each);
            }
        }
        ui.add_space(if club { 14.0 } else { 12.0 });
        // Outside the club the search is at most 260 wide and gives way to what's after it.
        let beside = ui.cursor().left() - row_start - folder_used;
        if !club && (beside - beside_was).abs() > 0.5 {
            ui.data_mut(|d| d.insert_temp(beside_id, beside));
            ui.ctx().request_discard("fit the top bar");
        }
        let left_over = (ui.available_width() - SEARCH_MARGIN - after_search(status_w)).clamp(0.0, 260.0);
        let mut text = query.to_string();
        // The club's search is 360 wide (.search flex-basis), 12 in on each side.
        let field = egui::TextEdit::singleline(&mut text).hint_text(placeholder(tab, page)).desired_width(if club { search_width } else { left_over }).margin(egui::vec2(12.0, 6.0));
        let response = ui.add(field);
        let search_used = response.rect.width();
        if focus_search {
            focus_and_select(ui, &response, &text);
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

/// The search field's padding, 12 either side.
const SEARCH_MARGIN: f32 = 24.0;

/// What the shared bar draws after the search, from its right edge: a gap, the status, a gap,
/// Settings, and a point to spare.
fn after_search(status: f32) -> f32 {
    6.0 + status + 6.0 + 36.0 + 2.0
}

/// Future's bar (future.css, styles.css .topbar), every width: the folder, the tabs as targeting
/// brackets (plain capitals on a narrow window), then at the right the cut search field, the
/// status in the numbers font and Settings. It never runs off the edge: the search gives way
/// first (flex: 0 1 360px), then the folder's name is cut short.
fn future_bar(ui: &mut egui::Ui, t: &Tokens, bar: &Bar) -> Output {
    use crate::looks::future;
    let Bar { folder, folder_tip, tab, page, query, status, focus_search, show_tabs, writing, .. } = *bar;
    let mut out = Output::default();
    let brackets = ui.ctx().viewport_rect().width() >= future::WIDE;
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let painter = ui.painter().clone();
        let folder_label = folder.unwrap_or("Choose folder");
        let name_format = egui::TextFormat { font_id: egui::FontId::new(19.0, crate::fonts::record()), extra_letter_spacing: 0.38, ..Default::default() };
        // The name, the button's padding and the gap before its (empty) right text.
        let name_width = painter.layout_job(egui::text::LayoutJob::single_section(folder_label.to_string(), name_format)).size().x + 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x + 2.0;
        let tabs: f32 = if show_tabs { 10.0 + Tab::ALL.iter().map(|each| future::tab_width(&painter, each.label(), brackets) + 2.0).sum::<f32>() } else { 0.0 };
        let status_text = future::readout(&painter, status, 12.0, 0.0, f32::INFINITY);
        // The folder icon's place, Rescan folder, the tabs, the status, Settings and the gaps
        // between them. The search keeps 36 (its padding and a letter) and grows to 360.
        let fixed = 26.0 + 36.0 + 6.0 + tabs + status_text.size().x + 36.0 + 5.0 * 6.0 + 8.0 + 36.0;
        let (folder_width, more) = future::fit_bar(ui.available_width(), fixed, name_width.min(240.0), 360.0 - 36.0);
        let search_width = 36.0 + more;
        ui.add_space(26.0); // the folder icon's place
        let name = RichText::new(folder_label).size(19.0).family(crate::fonts::record()).color(t.text).extra_letter_spacing(0.38);
        let folder_button = egui::Button::new(name).fill(egui::Color32::TRANSPARENT).corner_radius(t.radius).min_size(egui::vec2(0.0, 36.0));
        let response = ui.scope(|ui| {
            ui.set_max_width(folder_width);
            ui.add_enabled(!writing, folder_button.right_text("").truncate())
        }).inner.on_hover_text(folder_tip);
        let icon = egui::Rect::from_center_size(egui::pos2(response.rect.left() - 2.0, response.rect.center().y), egui::vec2(20.0, 20.0));
        icons::paint(ui.painter(), Icon::Folder, icon, t.text);
        if response.clicked() {
            out.choose_folder = true;
        }
        rescan(ui, t, bar, &mut out);
        if show_tabs {
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing.x = 2.0;
            for each in Tab::ALL {
                let selected = each == tab;
                if future::bracket_tab(ui, t, each.label(), selected, brackets).clicked() {
                    out.tab = Some(each);
                }
            }
            ui.spacing_mut().item_spacing.x = 6.0;
        }
        // The search is pushed to the right (margin-left: auto).
        let after = search_width + 6.0 + status_text.size().x + 6.0 + 36.0;
        ui.add_space((ui.available_width() - after - 2.0).max(0.0));
        let mut text = query.to_string();
        let response = future::search(ui, t, &mut text, placeholder(tab, page), search_width);
        if focus_search {
            focus_and_select(ui, &response, &text);
        }
        if response.changed() {
            out.query = Some(text);
        }
        let (rect, _) = ui.allocate_exact_size(status_text.size(), egui::Sense::hover());
        ui.painter().galley_with_override_text_color(rect.min, status_text, t.muted);
        out.settings = icons::button(ui, Icon::Settings, 36.0, t.muted, egui::Color32::TRANSPARENT, "Settings").clicked();
    });
    out
}

/// Blue Archive's lobby bar (bluearchive.css, every width): the folder on a slanted white plate
/// with a blue notch at its left, the tabs (on a narrow window; leaning, the chosen one on white
/// with the halo under it), then at the right the search, the status as a stat chip and
/// Settings. It never runs off the edge: the search gives way first (flex: 0 1 360px; narrow,
/// its field may shrink to nothing), then the folder's name is cut short.
fn lobby_bar(ui: &mut egui::Ui, t: &Tokens, bar: &Bar) -> Output {
    use crate::looks::bluearchive as ba;
    let Bar { folder, folder_tip, tab, page, query, status, focus_search, show_tabs, writing, .. } = *bar;
    let c = ba::colors(t);
    let mut out = Output::default();
    // Narrow (the tabs in the bar), the plate is padded 14 16; else 18 20.
    let (pad_left, pad_right) = if show_tabs { (14.0, 16.0) } else { (18.0, 20.0) };
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let painter = ui.painter().clone();
        let folder_label = folder.unwrap_or("Choose folder");
        let font = egui::FontId::new(19.0, crate::fonts::record());
        let natural = painter.layout_no_wrap(folder_label.to_string(), font.clone(), egui::Color32::PLACEHOLDER).size().x;
        // The plate round its icon (20) and name, 8 apart; at most 280 wide (.folder-button).
        let plate = pad_left + 20.0 + 8.0 + pad_right;
        let tabs: f32 = if show_tabs { 10.0 - 6.0 + Tab::ALL.iter().map(|each| ba::header_tab_galley(&painter, each.label(), *each == tab).size().x + 24.0).sum::<f32>() + 2.0 * (Tab::ALL.len() - 1) as f32 + 6.0 } else { 0.0 };
        let status_text = (!status.is_empty()).then(|| painter.layout_no_wrap(status.to_string(), egui::FontId::new(12.5, crate::fonts::bold()), egui::Color32::PLACEHOLDER));
        let chip = status_text.as_ref().map_or(0.0, |g| ba::chip_size(g).x + 6.0);
        // Rescan folder, 6 after the plate. The search keeps 40 (its padding and a letter) and
        // grows to 360.
        let fixed = plate + 6.0 + 36.0 + tabs + 6.0 + 40.0 + chip + 6.0 + 36.0 + 2.0;
        let (name_width, more) = crate::looks::future::fit_bar(ui.available_width(), fixed, natural.min(280.0 - plate), 320.0);
        let search_width = 40.0 + more;
        let name = crate::looks::neon::line(&painter, folder_label, font, 0.0, false, name_width);
        let sense = if writing { egui::Sense::hover() } else { egui::Sense::click() };
        let (rect, mut response) = ui.allocate_exact_size(egui::vec2(plate + name.size().x, 36.0), sense);
        crate::looks::future::trim(&mut response, |p| ba::inside_slant(rect, 0.0, 12.0, p));
        // Off while songs are written (.folder-button:disabled: half opacity).
        let dim = |color: egui::Color32| if writing { color.gamma_multiply(0.5) } else { color };
        let face = if response.hovered() && !writing { t.surface } else { c.pane };
        ui.painter().add(egui::Shape::convex_polygon(ba::slant(rect, 0.0, 12.0).to_vec(), dim(face), egui::Stroke::NONE));
        ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(6.0, rect.height())), 0.0, dim(t.accent));
        icons::paint(ui.painter(), Icon::Folder, egui::Rect::from_min_size(egui::pos2(rect.left() + pad_left, rect.center().y - 10.0), egui::vec2(20.0, 20.0)), dim(t.text));
        ui.painter().galley_with_override_text_color(egui::pos2(rect.left() + pad_left + 28.0, rect.center().y - name.size().y / 2.0), name, dim(t.text));
        if response.hovered() {
            response.clone().on_hover_text(folder_tip);
        }
        if response.clicked() {
            out.choose_folder = true;
        }
        rescan(ui, t, bar, &mut out);
        if show_tabs {
            ui.add_space(10.0 - 6.0);
            ui.spacing_mut().item_spacing.x = 2.0;
            for each in Tab::ALL {
                if ba::header_tab(ui, t, &c, each.label(), each == tab).clicked() {
                    out.tab = Some(each);
                }
            }
            ui.spacing_mut().item_spacing.x = 6.0;
        }
        // The search, the chip and Settings at the right (.search margin-left: auto).
        let after = search_width + chip + 6.0 + 36.0 + 2.0;
        ui.add_space((ui.available_width() - after).max(0.0));
        let mut text = query.to_string();
        // 36 tall (.search), the words in its middle.
        let field = egui::TextEdit::singleline(&mut text).hint_text(placeholder(tab, page)).desired_width((search_width - 24.0).max(0.0)).margin(egui::vec2(12.0, 9.0));
        let response = ui.add(field);
        if focus_search {
            focus_and_select(ui, &response, &text);
        }
        if response.changed() {
            out.query = Some(text);
        }
        if let Some(galley) = status_text {
            let (rect, _) = ui.allocate_exact_size(ba::chip_size(&galley), egui::Sense::hover());
            ba::paint_chip(ui.painter(), rect, t, &c, galley);
        }
        out.settings = icons::button(ui, Icon::Settings, 36.0, t.muted, egui::Color32::TRANSPARENT, "Settings").clicked();
    });
    out
}

/// Konosuba's sign board (konosuba.css .topbar, wide; `t`: the board's tokens): the folder's name
/// in the record font, the tabs as signboards hanging from chains (10 after it, 2 apart), then at
/// the right the search, the status and Settings. It never runs off the edge: the search gives
/// way first (flex: 0 1 360px), then the folder's name is cut short.
fn sign_board(ui: &mut egui::Ui, t: &Tokens, bar: &Bar) -> Output {
    use crate::looks::konosuba as kono;
    let Bar { folder, folder_tip, tab, page, query, status, focus_search, show_tabs, writing, .. } = *bar;
    let w = kono::wood(t.dark);
    let mut out = Output::default();
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let painter = ui.painter().clone();
        let folder_label = folder.unwrap_or("Choose folder");
        let font = egui::FontId::new(19.0, crate::fonts::record());
        let natural = painter.layout_no_wrap(folder_label.to_string(), font.clone(), egui::Color32::PLACEHOLDER).size().x;
        // .folder-button: padded 0 8 0 10 round its icon (20) and name, 8 apart; at most 280.
        let chrome = 10.0 + 20.0 + 8.0 + 8.0;
        let tabs: f32 = if show_tabs { 10.0 + Tab::ALL.iter().map(|each| kono::sign_width(kono::sign_galley(&painter, each.label(), *each == tab).size().x) + 2.0).sum::<f32>() - 2.0 + 6.0 } else { 0.0 };
        let status_text = painter.layout_no_wrap(status.to_string(), egui::FontId::new(12.5, crate::looks::studio::numbers_font(t)), egui::Color32::PLACEHOLDER);
        // .library-status: at least 112 wide.
        let status_width = status_text.size().x.max(112.0);
        // Rescan folder, 6 after the folder. The search keeps 40 (its padding and a letter) and
        // grows to 360.
        let fixed = chrome + 6.0 + 36.0 + tabs + 6.0 + 40.0 + 6.0 + status_width + 6.0 + 36.0 + 2.0;
        let (name_width, more) = crate::looks::future::fit_bar(ui.available_width(), fixed, natural.min(280.0 - chrome), 320.0);
        let search_width = 40.0 + more;
        let name = crate::looks::neon::line(&painter, folder_label, font, 0.0, false, name_width);
        let sense = if writing { egui::Sense::hover() } else { egui::Sense::click() };
        let (rect, response) = ui.allocate_exact_size(egui::vec2(chrome + name.size().x, 36.0), sense);
        let dim = |color: egui::Color32| if writing { color.gamma_multiply(0.5) } else { color };
        if response.hovered() && !writing {
            ui.painter().rect_filled(rect, t.radius, t.raised);
        }
        icons::paint(ui.painter(), Icon::Folder, egui::Rect::from_min_size(egui::pos2(rect.left() + 10.0, rect.center().y - 10.0), egui::vec2(20.0, 20.0)), dim(t.text));
        ui.painter().galley_with_override_text_color(egui::pos2(rect.left() + 38.0, rect.center().y - name.size().y / 2.0), name, dim(t.text));
        if response.hovered() {
            response.clone().on_hover_text(folder_tip);
        }
        if response.clicked() {
            out.choose_folder = true;
        }
        rescan(ui, t, bar, &mut out);
        if show_tabs {
            ui.add_space(10.0);
            ui.spacing_mut().item_spacing.x = 2.0;
            for each in Tab::ALL {
                if kono::signboard(ui, t, &w, each.label(), each == tab).clicked() {
                    out.tab = Some(each);
                }
            }
            ui.spacing_mut().item_spacing.x = 6.0;
        }
        // The search, the status and Settings at the right (.search margin-left: auto).
        let after = search_width + 6.0 + status_width + 6.0 + 36.0 + 2.0;
        ui.add_space((ui.available_width() - after).max(0.0));
        let mut text = query.to_string();
        // 36 tall (.search), padded 12 across.
        let hint = RichText::new(placeholder(tab, page)).color(t.muted);
        let field = egui::TextEdit::singleline(&mut text).hint_text(hint).text_color(t.text).desired_width((search_width - 24.0).max(0.0)).margin(egui::vec2(12.0, 9.0));
        let response = ui.add(field);
        if focus_search {
            focus_and_select(ui, &response, &text);
        }
        if response.changed() {
            out.query = Some(text);
        }
        let (rect, _) = ui.allocate_exact_size(egui::vec2(status_width, 36.0), egui::Sense::hover());
        ui.painter().galley_with_override_text_color(egui::pos2(rect.right() - status_text.size().x, rect.center().y - status_text.size().y / 2.0), status_text, t.muted);
        out.settings = icons::button(ui, Icon::Settings, 36.0, t.muted, egui::Color32::TRANSPARENT, "Settings").clicked();
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::testing;
    use music_backend::settings::{Accent, Look};

    /// The bar of `look`, 1180 wide, `frames` of input through it; gives what they did and the
    /// last frame's output.
    fn run(look: Look, can_rescan: bool, frames: Vec<Vec<egui::Event>>) -> (Output, egui::FullOutput) {
        let ctx = egui::Context::default();
        crate::app::still_style(&ctx);
        let t = crate::theme::tokens(look, false, Accent::Own);
        let bar = Bar { folder: Some("music"), folder_tip: "/music\nClick to choose another folder", can_rescan, tab: Tab::Songs, page: false, query: "", status: "263 tracks", focus_search: false, show_tabs: true, writing: false };
        let mut out = Output::default();
        // Two frames first: the bar fits itself to what it measured.
        let frames = [vec![vec![], vec![]], frames].concat();
        let mut last = None;
        for events in frames {
            last = Some(testing::frame(&ctx, egui::vec2(1180.0, 760.0), events, |ui| {
                let shown = egui::Panel::top("bar").exact_size(56.0).show(ui, |ui| show(ui, &t, &bar)).inner;
                out.rescan |= shown.rescan;
                out.choose_folder |= shown.choose_folder;
                out.settings |= shown.settings;
            }));
        }
        (out, last.expect("a frame"))
    }

    /// Click where `look`'s bar draws what's named `label`.
    fn click_on(look: Look, label: &str, can_rescan: bool) -> Output {
        let (_, drawn) = run(look, true, vec![vec![]]);
        let at = testing::bounds(&drawn, label).unwrap_or_else(|| panic!("{look:?}: no {label}")).center();
        run(look, can_rescan, testing::click(at)).0
    }

    #[test]
    fn rescan_folder_scans_the_folder_again_in_every_bar() {
        // The shared bar, Neon's signs, Future's status bar, Blue Archive's lobby bar, Konosuba's sign board.
        for look in [Look::Material, Look::Neon, Look::Future, Look::Bluearchive, Look::Konosuba] {
            let out = click_on(look, "Rescan folder", true);
            assert!(out.rescan && !out.choose_folder && !out.settings, "{look:?}");
            assert!(!click_on(look, "Rescan folder", false).rescan, "{look:?}: off with no folder, or while files are written");
        }
    }

    #[test]
    fn ctrl_f_selects_the_search_in_every_bar() {
        // main.js: search.focus(); search.select().
        for look in [Look::Material, Look::Neon, Look::Future, Look::Bluearchive, Look::Konosuba] {
            let ctx = egui::Context::default();
            crate::app::still_style(&ctx);
            let t = crate::theme::tokens(look, false, Accent::Own);
            for focus_search in [false, true, false, false] {
                let bar = Bar { folder: Some("music"), folder_tip: "", can_rescan: true, tab: Tab::Songs, page: false, query: "rain", status: "1 of 263 tracks", focus_search, show_tabs: true, writing: false };
                testing::frame(&ctx, egui::vec2(1180.0, 760.0), vec![], |ui| {
                    egui::Panel::top("bar").exact_size(56.0).show(ui, |ui| show(ui, &t, &bar));
                });
            }
            let field = ctx.memory(|m| m.focused()).unwrap_or_else(|| panic!("{look:?}: the search has the keyboard"));
            let range = egui::TextEdit::load_state(&ctx, field).and_then(|state| state.cursor.char_range());
            let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(4));
            assert_eq!(range.map(|r| r.sorted_cursors()), Some(all.sorted_cursors()), "{look:?}: its words selected");
        }
    }
}
