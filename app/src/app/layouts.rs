//! How the window is laid out: the shared layout (the top bar, the library, the now-playing
//! panel on the right, the player along the bottom), and each look's own layout on windows wide
//! enough for it (looks/*.css `@media (min-width: 980px)` or 981px). Narrow windows keep the
//! shared layout in every look, with the look's colours and rows.

use eframe::egui;

use super::MusicApp;
use crate::model::Tab;

impl MusicApp {
    /// Lay the window out for the look in `t` and the window's width.
    pub(super) fn arrange(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, fills: (egui::Color32, egui::Color32), current: Option<music_core::TrackId>, offset: Option<f32>) {
        use music_backend::settings::Look;
        let width = ui.ctx().viewport_rect().width();
        match (t.look, t.glass) {
            (Look::Glass, Some(glass)) if width >= 981.0 => self.floating(ui, t, &glass, current, offset),
            (Look::Studio, _) if crate::looks::studio::on_desk_at(t, width) => self.desk(ui, t, current, offset),
            _ => self.standard(ui, t, fills, current, offset),
        }
    }

    /// The shared layout: the top bar, the player bar along the bottom, the panel on the right
    /// (on windows wide enough for it), the library in the middle. `fills` are the bars' and panes'.
    pub(super) fn standard(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, fills: (egui::Color32, egui::Color32), current: Option<music_core::TrackId>, offset: Option<f32>) {
        let top = egui::Panel::top("topbar").exact_size(56.0).frame(egui::Frame::new().fill(fills.0).inner_margin(egui::Margin::symmetric(10, 0)));
        top.show(ui, |ui| self.top_bar(ui, t, true));
        self.console(ui, t, fills.1, current);
        // The now-playing panel, on windows wide enough for it (styles.css: 980 points).
        if ui.ctx().viewport_rect().width() >= 980.0 {
            let right = egui::Panel::right("panel").exact_size(320.0).resizable(false).frame(egui::Frame::new().fill(fills.1));
            right.show(ui, |ui| self.panel(ui, t, current));
        }
        let central = egui::CentralPanel::default().frame(egui::Frame::new().fill(fills.0).inner_margin(egui::Margin::symmetric(12, 4)));
        central.show(ui, |ui| self.library(ui, t, current, offset));
    }

    /// The player along the bottom, as a panel: Studio's console on a wide window, else the
    /// shared bar filled with `fill`.
    pub(super) fn console(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, fill: egui::Color32, current: Option<music_core::TrackId>) {
        use crate::looks::studio;
        if studio::on_desk(t, ui.ctx()) {
            let g = studio::gear(t.dark);
            let bottom = egui::Panel::bottom("player").exact_size(studio::CONSOLE).frame(egui::Frame::new());
            bottom.show(ui, |ui| {
                studio::paint_console(ui.painter(), ui.max_rect(), &g);
                let inner = ui.max_rect().shrink2(egui::vec2(16.0, 8.0));
                let mut player_ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));
                self.player_bar(&mut player_ui, &studio::console_tokens(t, &g), current);
            });
            return;
        }
        let bottom = egui::Panel::bottom("player").exact_size(80.0).frame(egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(16, 8)));
        bottom.show(ui, |ui| self.player_bar(ui, t, current));
    }

    /// Studio on a wide window (studio.css, min-width 981px): the meter bridge along the top,
    /// monitors at both edges, the arrangement in the middle, the rack on the right and the
    /// console along the bottom.
    fn desk(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, current: Option<music_core::TrackId>, offset: Option<f32>) {
        use crate::looks::studio;
        let g = studio::gear(t.dark);
        let playing = self.player.as_ref().is_some_and(|p| p.playing);
        self.console(ui, t, t.surface, current);
        egui::CentralPanel::default().frame(egui::Frame::new().fill(t.bg)).show(ui, |ui| {
            let mut area = ui.max_rect();
            area.max.y += studio::CONSOLE;
            let d = studio::desk(area);
            studio::paint_bridge(ui.painter(), d.top, &g, playing);
            let bar = egui::Rect::from_min_max(d.top.min + egui::vec2(studio::BRIDGE, 0.0), d.top.max - egui::vec2(10.0, 1.0));
            let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(bar));
            self.top_bar(&mut bar_ui, t, true);
            studio::paint_monitor(ui.painter(), d.left_monitor, &g);
            studio::paint_monitor(ui.painter(), d.right_monitor, &g);
            // The DAW screen, between the gear's edges.
            let edge = egui::Stroke::new(1.0, g.gear_edge);
            ui.painter().vline(d.library.left() + 0.5, d.library.y_range(), edge);
            ui.painter().vline(d.library.right() - 0.5, d.library.y_range(), edge);
            let list = d.library.shrink2(egui::vec2(12.0, 4.0));
            let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list));
            list_ui.set_clip_rect(list);
            self.library(&mut list_ui, t, current, offset);
            self.rack(ui, t, &g, d.panel, current);
        });
    }

    /// Studio's rack: now playing and Up next (or the lyrics) as two units.
    fn rack(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, g: &crate::looks::studio::Gear, panel: egui::Rect, current: Option<music_core::TrackId>) {
        use crate::looks::studio;
        studio::paint_rack(ui.painter(), panel, g);
        let inner = panel.shrink(10.0);
        let np = egui::Rect::from_min_size(inner.min, egui::vec2(inner.width(), 148.0));
        let (title, artist, album) = self.panel_names(current);
        let cover = current.and_then(|id| self.covers.get(ui.ctx(), id));
        let names = crate::ui::panel::Names { title: &title, artist: &artist, album: &album };
        if studio::np_unit(ui, t, g, np, cover.as_ref(), &names) {
            self.open_view();
        }
        let unit = egui::Rect::from_min_max(egui::pos2(inner.left(), np.bottom() + 10.0), inner.max);
        studio::paint_unit(ui.painter(), unit, g);
        let content = egui::Rect::from_min_max(unit.min + egui::vec2(0.0, 8.0), unit.max - egui::vec2(0.0, 8.0));
        let mut unit_ui = ui.new_child(egui::UiBuilder::new().max_rect(content));
        unit_ui.set_clip_rect(content);
        unit_ui.add_space(4.0);
        let tabs = crate::ui::panel::tabs(&mut unit_ui, t, self.panel_tab);
        self.apply_panel_top(tabs);
        self.panel_body(&mut unit_ui, t);
    }

    /// Glass on a wide window (glass.css, min-width 981px): a tab pill on the left, the library and
    /// the panel as rounded frosted windows, the player as a pill under them.
    fn floating(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, glass: &crate::theme::Glass, current: Option<music_core::TrackId>, offset: Option<f32>) {
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let area = ui.max_rect();
            let inner = egui::Rect::from_min_max(area.min + egui::vec2(22.0, 22.0), area.max - egui::vec2(22.0, 14.0));
            let (gap, tabs_w, panel_w, player_h) = (18.0, 76.0, 340.0, 84.0);
            let content = egui::Rect::from_min_max(inner.min, egui::pos2(inner.right(), inner.bottom() - player_h - gap));
            let panel = egui::Rect::from_min_max(egui::pos2(content.right() - panel_w, content.top()), content.max);
            let library = egui::Rect::from_min_max(egui::pos2(content.left() + tabs_w + gap, content.top()), egui::pos2(panel.left() - gap, content.bottom()));
            let pane = |ui: &mut egui::Ui, rect: egui::Rect, radius: f32| {
                ui.painter().rect(rect, radius, glass.pane, egui::Stroke::new(1.0, glass.edge), egui::StrokeKind::Inside);
            };
            // The library window, with its own bar (folder, search, status) at the top.
            pane(ui, library, 28.0);
            let bar = egui::Rect::from_min_size(library.min, egui::vec2(library.width(), 56.0));
            ui.painter().rect_filled(bar, egui::CornerRadius { nw: 28, ne: 28, sw: 0, se: 0 }, t.surface.gamma_multiply(0.3));
            let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(egui::vec2(16.0, 0.0))));
            self.top_bar(&mut bar_ui, t, false);
            let list = egui::Rect::from_min_max(egui::pos2(library.left() + 14.0, bar.bottom() + 4.0), library.max - egui::vec2(14.0, 14.0));
            let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list));
            list_ui.set_clip_rect(list);
            self.library(&mut list_ui, t, current, offset);
            // The now-playing window.
            pane(ui, panel, 28.0);
            let mut panel_ui = ui.new_child(egui::UiBuilder::new().max_rect(panel.shrink2(egui::vec2(4.0, 6.0))));
            panel_ui.set_clip_rect(panel.shrink(2.0));
            self.panel(&mut panel_ui, t, current);
            // The tab pill, floating left, a little above the middle.
            self.tab_pill(ui, t, glass, egui::pos2(content.left(), content.center().y - 49.0));
            // The ornament: the controls on a pill under the windows.
            let player_w = (panel.right() - library.left()).min(760.0);
            let center_x = (library.left() + panel.right()) / 2.0;
            let player = egui::Rect::from_center_size(egui::pos2(center_x, inner.bottom() - player_h / 2.0), egui::vec2(player_w, player_h));
            pane(ui, player, 999.0);
            let mut player_ui = ui.new_child(egui::UiBuilder::new().max_rect(player.shrink2(egui::vec2(20.0, 6.0))));
            self.player_bar(&mut player_ui, t, current);
        });
    }

    /// Glass's tabs: a vertical pill of icons with their names, centred on `center_left`'s height.
    fn tab_pill(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, glass: &crate::theme::Glass, center_left: egui::Pos2) {
        use crate::ui::icons::{self, Icon};
        let (button, gap) = (egui::vec2(64.0, 56.0), 6.0);
        let height = 5.0 * button.y + 4.0 * gap + 20.0;
        let pill = egui::Rect::from_min_size(egui::pos2(center_left.x, center_left.y - height / 2.0), egui::vec2(76.0, height));
        ui.painter().rect(pill, 38.0, glass.pane, egui::Stroke::new(1.0, glass.edge), egui::StrokeKind::Inside);
        let icons = [Icon::TabSongs, Icon::TabAlbums, Icon::TabArtists, Icon::TabGenres, Icon::TabPlaylists];
        for (i, (tab, icon)) in Tab::ALL.into_iter().zip(icons).enumerate() {
            let rect = egui::Rect::from_min_size(pill.min + egui::vec2(6.0, 10.0 + i as f32 * (button.y + gap)), button);
            let response = ui.interact(rect, ui.scope_id().with(("tab", i)), egui::Sense::click());
            if tab == self.tab {
                ui.painter().rect_filled(rect, 22.0, t.surface.gamma_multiply(0.75));
            } else if response.hovered() {
                ui.painter().rect_filled(rect, 22.0, t.container.gamma_multiply(0.6));
            }
            let picture = egui::Rect::from_center_size(rect.center_top() + egui::vec2(0.0, 20.0), egui::vec2(22.0, 22.0));
            icons::paint(ui.painter(), icon, picture, t.text);
            let label = rect.center_bottom() - egui::vec2(0.0, 10.0);
            ui.painter().text(label, egui::Align2::CENTER_CENTER, tab.label(), egui::FontId::proportional(10.5), t.text);
            if response.clicked() {
                self.tab = tab;
            }
        }
    }

}
