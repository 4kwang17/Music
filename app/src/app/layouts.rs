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
            (Look::Vinyl, _) if crate::looks::vinyl::in_room_at(t, width) => self.room(ui, t, current, offset),
            (Look::Neon, _) if crate::looks::neon::in_club_at(t, ui.ctx().viewport_rect().size()) => self.club(ui, t, current, offset),
            (Look::Future, _) if crate::looks::future::in_bridge_at(t, ui.ctx().viewport_rect().size()) => self.bridge(ui, t, current, offset),
            (Look::Dj, _) if crate::looks::dj::in_booth_at(t, ui.ctx().viewport_rect().size()) => self.booth(ui, t, current, offset),
            (Look::Bluearchive, _) => self.lobby(ui, t, current, offset),
            (Look::Konosuba, _) if crate::looks::konosuba::in_guild_at(t, ui.ctx().viewport_rect().size()) => self.guild(ui, t, current, offset),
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

    /// The player along the bottom, as a panel: Studio's console or Vinyl's plinth on a wide
    /// window, else the shared bar filled with `fill`.
    pub(super) fn console(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, fill: egui::Color32, current: Option<music_core::TrackId>) {
        use crate::looks::studio;
        // DJ's booth has its transport at the top, under the deck (and the lyrics view covers
        // the whole window): nothing along the bottom.
        if crate::looks::dj::in_booth(t, ui.ctx()) {
            return;
        }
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
        if crate::looks::vinyl::in_room(t, ui.ctx()) {
            use crate::looks::vinyl;
            let r = vinyl::room(t.dark);
            let wood = vinyl::wood_tokens(t, &r);
            let bottom = egui::Panel::bottom("player").exact_size(vinyl::PLINTH).frame(egui::Frame::new());
            bottom.show(ui, |ui| {
                let plinth = ui.max_rect();
                vinyl::paint_walnut(ui.painter(), plinth, &r);
                let inner = egui::Rect::from_min_max(plinth.min + egui::vec2(16.0, 10.0), plinth.max - egui::vec2(16.0, 4.0));
                let mut player_ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));
                // A button hovered on the wood lights up faintly (.icon-button:hover, --raised).
                player_ui.visuals_mut().widgets.hovered.bg_fill = wood.raised;
                self.player_bar(&mut player_ui, &wood, current);
            });
            return;
        }
        if crate::looks::neon::in_club(t, ui.ctx()) {
            use crate::looks::neon;
            let c = neon::colors(t.dark, t.accent);
            let chrome = neon::chrome_tokens(t, &c);
            let bottom = egui::Panel::bottom("player").exact_size(neon::CONSOLE).frame(egui::Frame::new());
            bottom.show(ui, |ui| {
                let pill = neon::console(ui.max_rect());
                neon::paint_chrome(ui, pill, &c, t.dark);
                let mut player_ui = ui.new_child(egui::UiBuilder::new().max_rect(pill.shrink2(egui::vec2(36.0, 5.0))));
                // A button hovered on the chrome lights up (.icon-button:hover, --raised).
                player_ui.visuals_mut().widgets.hovered.bg_fill = chrome.raised;
                self.player_bar(&mut player_ui, &chrome, current);
            });
            return;
        }
        if crate::looks::future::on_bridge(t, ui.ctx()) {
            // The control strip: the surface at 85 % with a line of the accent along its top
            // (future.css .player, wide), padded 6 20 4 12.
            let strip = crate::looks::future::colors(t).strip;
            let margin = egui::Margin { left: 12, right: 20, top: 6, bottom: 4 };
            let bottom = egui::Panel::bottom("player").exact_size(crate::looks::future::STRIP).frame(egui::Frame::new().fill(strip).inner_margin(margin));
            bottom.show(ui, |ui| {
                let whole = ui.max_rect() + margin;
                ui.painter().with_clip_rect(whole).hline(whole.x_range(), whole.top() + 0.5, egui::Stroke::new(1.0, t.accent));
                self.player_bar(ui, t, current);
            });
            return;
        }
        if crate::looks::bluearchive::is_bluearchive(t) {
            // The bottom menu: no bar of its own, the sky behind its segments; the horizon across
            // its top edge reaches 7 above it.
            let bottom = egui::Panel::bottom("player").exact_size(crate::looks::bluearchive::PLAYER).frame(egui::Frame::new());
            bottom.show(ui, |ui| {
                let rect = ui.max_rect();
                ui.set_clip_rect(rect.expand2(egui::vec2(0.0, 7.0)).with_max_y(rect.bottom()));
                self.player_bar(ui, t, current);
            });
            return;
        }
        if crate::looks::konosuba::in_guild(t, ui.ctx()) {
            // The counter: the controls on the oak, a dark edge along its top (konosuba.css
            // .player, wide: 84 tall, padded 6 20 4 12 inside its 3-point border).
            use crate::looks::konosuba as kono;
            let w = kono::wood(t.dark);
            let bottom = egui::Panel::bottom("player").exact_size(kono::COUNTER).frame(egui::Frame::new());
            bottom.show(ui, |ui| {
                let counter = ui.max_rect();
                kono::paint_wood(ui, ui.painter(), counter, &w);
                kono::paint_edge(ui.painter(), counter, 0);
                let inner = egui::Rect::from_min_max(counter.min + egui::vec2(12.0, kono::EDGE + 6.0), counter.max - egui::vec2(20.0, 4.0));
                let wood = kono::counter_tokens(t, &w);
                let mut player_ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));
                // A button hovered on the oak lights up faintly (.icon-button:hover, --raised).
                player_ui.visuals_mut().widgets.hovered.bg_fill = wood.raised;
                self.player_bar(&mut player_ui, &wood, current);
            });
            return;
        }
        let bottom = egui::Panel::bottom("player").exact_size(80.0).frame(egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(16, 8)));
        bottom.show(ui, |ui| self.player_bar(ui, t, current));
    }

    /// Konosuba on a wide window (konosuba.css, min-width 981px): the sign board across the top
    /// with the tabs as signboards, the wall on the left with the character's motif, the
    /// adventurer card and the quest log, the quest board (the library) on the right and the
    /// counter along the bottom, all of oak.
    fn guild(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, current: Option<music_core::TrackId>, offset: Option<f32>) {
        use crate::looks::konosuba as kono;
        let w = kono::wood(t.dark);
        self.console(ui, t, t.surface, current);
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let g = kono::guild(ui.max_rect());
            // The sign board: padded 0 16 0 10, its dark edge along its bottom.
            kono::paint_wood(ui, ui.painter(), g.top, &w);
            kono::paint_edge(ui.painter(), g.top, 2);
            let bar = egui::Rect::from_min_max(g.top.min + egui::vec2(10.0, 0.0), g.top.max - egui::vec2(16.0, kono::EDGE));
            let bar_t = kono::bar_tokens(t, &w);
            let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(bar));
            bar_ui.set_clip_rect(g.top);
            {
                let v = bar_ui.visuals_mut();
                v.override_text_color = Some(bar_t.text);
                v.text_edit_bg_color = Some(bar_t.raised);
                v.widgets.inactive.bg_fill = bar_t.raised;
                v.widgets.inactive.weak_bg_fill = bar_t.raised;
                v.widgets.hovered.bg_fill = bar_t.raised;
                v.widgets.hovered.weak_bg_fill = bar_t.raised;
            }
            self.top_bar(&mut bar_ui, &bar_t, true);
            // The quest board: the library on the oak, its lines darker.
            kono::paint_wood(ui, ui.painter(), g.library, &w);
            let board = kono::board_tokens(t);
            // The notices 10 in from the board's sides (.tl-scroll padding), the heads at its top.
            let list = egui::Rect::from_min_max(g.library.min + egui::vec2(10.0, 0.0), g.library.max - egui::vec2(10.0, 0.0));
            let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list));
            list_ui.set_clip_rect(g.library);
            // egui fades a list's cut edge into the window's background, not the oak: none.
            list_ui.spacing_mut().scroll.fade.strength = 0.0;
            self.library(&mut list_ui, &board, current, offset);
            self.wall(ui, t, &w, g.panel, current);
        });
    }

    /// The guild's wall: the oak, the character's motif behind the adventurer card, the card and
    /// the quest log (Up next or the lyrics) under it.
    fn wall(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, w: &crate::looks::konosuba::Wood, panel: egui::Rect, current: Option<music_core::TrackId>) {
        use crate::looks::konosuba as kono;
        kono::paint_wood(ui, ui.painter(), panel, w);
        kono::paint_edge(ui.painter(), panel, 1);
        kono::paint_motif(ui, panel, t);
        let (title, artist, album) = self.panel_names(current);
        let cover = current.and_then(|id| self.covers.get(ui.ctx(), id));
        let song = kono::Playing { title: &title, artist: &artist, album: &album, loaded: current.is_some(), cover: cover.as_ref(), progress: self.progress() };
        if kono::paint_card(ui, t, panel, &song) {
            self.open_view();
        }
        let log = kono::quest_log(panel, &kono::card(panel));
        kono::paint_quest_log(ui.painter(), log, t);
        let mut log_ui = ui.new_child(egui::UiBuilder::new().max_rect(log));
        log_ui.set_clip_rect(log.intersect(ui.clip_rect()));
        log_ui.spacing_mut().scroll.fade.strength = 0.0;
        // .panel-tabs: 10 from the top.
        log_ui.add_space(10.0);
        let tabs = crate::ui::panel::tabs(&mut log_ui, t, self.panel_tab, current.is_some());
        self.apply_panel_top(ui.ctx(), tabs);
        self.panel_body(&mut log_ui, t);
    }

    /// Blue Archive at every width (bluearchive.css): the lobby bar across the top with its
    /// stripes, the tabs as the Tasks screen's column down the left (from 860 points; in the bar
    /// below that), the library and (above 980) the panel as see-through white panes on the sky,
    /// the bottom menu along the bottom.
    fn lobby(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, current: Option<music_core::TrackId>, offset: Option<f32>) {
        use crate::looks::bluearchive as ba;
        let c = ba::colors(t);
        self.console(ui, t, t.surface, current);
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let mut area = ui.max_rect();
            area.max.y += ba::PLAYER;
            let l = ba::lobby(area);
            // The lobby bar: padded 0 16 0 10, its stripes behind it.
            ba::paint_stripes(ui.painter(), l.top, &c);
            let bar = egui::Rect::from_min_max(l.top.min + egui::vec2(10.0, 0.0), l.top.max - egui::vec2(16.0, 0.0));
            let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(bar));
            bar_ui.set_clip_rect(l.top);
            self.top_bar(&mut bar_ui, t, l.column.is_none());
            if l.column.is_some() {
                for (i, (tab, rect)) in Tab::ALL.into_iter().zip(ba::column_tabs(area, Tab::ALL.len())).enumerate() {
                    if ba::column_tab(ui, t, &c, rect, tab.label(), tab == self.tab, i).clicked() {
                        self.set_tab(tab);
                    }
                }
            }
            ba::paint_pane(ui.painter(), l.library, t, &c);
            let list = l.library.shrink2(egui::vec2(10.0, 4.0));
            let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list));
            list_ui.set_clip_rect(list);
            // egui fades a list's cut edge into the window's background, not the pane's: none.
            list_ui.spacing_mut().scroll.fade.strength = 0.0;
            self.library(&mut list_ui, t, current, offset);
            ba::paint_corner(ui.painter(), l.library, t.radius_dialog, t.accent);
            if let Some(panel) = l.panel {
                ba::paint_pane(ui.painter(), panel, t, &c);
                let mut panel_ui = ui.new_child(egui::UiBuilder::new().max_rect(panel));
                panel_ui.set_clip_rect(panel);
                panel_ui.spacing_mut().scroll.fade.strength = 0.0;
                self.panel(&mut panel_ui, t, current);
                ba::paint_corner(ui.painter(), panel, t.radius_dialog, t.accent);
            }
        });
    }

    /// Neon on a wide window (neon.css, min-width 980px): the marquee across the top, the signs
    /// (the top bar) under it, the jukebox's centred column and the chrome console, on the wall.
    fn club(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, current: Option<music_core::TrackId>, offset: Option<f32>) {
        use crate::looks::neon;
        self.console(ui, t, t.surface, current);
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let c = neon::club(ui.max_rect());
            self.marquee(ui, t, c.marquee, current);
            let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(c.top.shrink2(egui::vec2(24.0, 6.0))));
            self.top_bar(&mut bar_ui, t, true);
            // The jukebox: the surface at 92 %, 14 round at the top.
            let face = egui::Color32::from_rgba_unmultiplied(t.surface.r(), t.surface.g(), t.surface.b(), 235);
            ui.painter().rect_filled(c.library, egui::CornerRadius { nw: 14, ne: 14, sw: 14, se: 14 }, face);
            // In from its rounded edges as the shared library is from the window's.
            let list = egui::Rect::from_min_max(c.library.min + egui::vec2(12.0, 6.0), c.library.max - egui::vec2(12.0, 6.0));
            let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list));
            list_ui.set_clip_rect(list);
            self.library(&mut list_ui, t, current, offset);
        });
    }

    /// Future on a wide window (future.css, min-width 981px): the status bar across the top, the
    /// data feed (the library) on the left, the radial viewport in the middle, the trajectory (Up
    /// next or the lyrics) on the right and the control strip along the bottom, on the grid.
    fn bridge(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, current: Option<music_core::TrackId>, offset: Option<f32>) {
        use crate::looks::future;
        let c = future::colors(t);
        self.console(ui, t, t.surface, current);
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let b = future::bridge(ui.max_rect());
            // The status bar: ▸ SYS (700 12px numbers, spaced 0.14em) before the top bar's parts.
            ui.painter().rect_filled(b.top, 0.0, c.status_bar);
            ui.painter().hline(b.top.x_range(), b.top.bottom() - 0.5, egui::Stroke::new(1.0, t.line));
            let sys_at = egui::pos2(b.top.left() + 10.0, b.top.center().y);
            let sys = future::paint_label(ui.painter(), sys_at, "▸ SYS", 12.0, 1.68, t.accent);
            let bar = egui::Rect::from_min_max(egui::pos2(sys_at.x + sys + 6.0, b.top.top()), egui::pos2(b.top.right() - 16.0, b.top.bottom() - 1.0));
            let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(bar));
            bar_ui.set_clip_rect(bar);
            self.top_bar(&mut bar_ui, t, true);
            // The data feed: its label (700 11px numbers, spaced 0.24em, padded 10 16 4), then the
            // library with the shared layout's margins.
            let label = future::readout(ui.painter(), "DATA FEED", 11.0, 2.64, f32::INFINITY).size().y;
            let head = 10.0 + label + 4.0;
            future::paint_label(ui.painter(), egui::pos2(b.library.left() + 16.0, b.library.top() + 10.0 + label / 2.0), "DATA FEED", 11.0, 2.64, t.accent);
            // No inset of its own: the rows carry their 8/16 padding (future.css .library, .row).
            let list = egui::Rect::from_min_max(egui::pos2(b.library.left(), b.library.top() + head), b.library.max - egui::vec2(0.0, 4.0));
            let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list));
            list_ui.set_clip_rect(list);
            self.library(&mut list_ui, t, current, offset);
            // The viewport.
            let (title, artist, album) = self.panel_names(current);
            let cover = current.and_then(|id| self.covers.get(ui.ctx(), id));
            let song = future::Playing { title: &title, artist: &artist, album: &album, loaded: current.is_some(), cover: cover.as_ref(), progress: self.progress() };
            if future::paint_viewport(ui, t, &c, b.np, &song) {
                self.open_view();
            }
            // The trajectory: Up next (or the lyrics) under its label.
            ui.painter().rect_filled(b.queue, 0.0, c.queue);
            future::paint_label(ui.painter(), egui::pos2(b.queue.left() + 16.0, b.queue.top() + 10.0 + label / 2.0), "TRAJECTORY", 11.0, 2.64, t.accent);
            let body = egui::Rect::from_min_max(egui::pos2(b.queue.left(), b.queue.top() + head), b.queue.max);
            let mut body_ui = ui.new_child(egui::UiBuilder::new().max_rect(body));
            body_ui.set_clip_rect(body);
            body_ui.add_space(10.0);
            let tabs = crate::ui::panel::tabs(&mut body_ui, t, self.panel_tab, current.is_some());
            self.apply_panel_top(ui.ctx(), tabs);
            self.panel_body(&mut body_ui, t);
        });
    }

    /// DJ on a wide window (dj.css, min-width 980px): the deck across the top on the plate (Deck A
    /// the playing song in its jog wheel, Deck B Up next or the lyrics), the transport under it
    /// with the waveform, the browser's bar, then the crates down the left and the songs.
    fn booth(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, current: Option<music_core::TrackId>, offset: Option<f32>) {
        use crate::looks::dj;
        let hw = dj::hardware(t.dark);
        egui::CentralPanel::default().frame(egui::Frame::new().fill(t.bg)).show(ui, |ui| {
            let b = dj::booth(ui.max_rect());
            // The deck: Deck A and Deck B on one plate.
            let deck = dj::plate_tokens(t, &hw, 0.12);
            dj::paint_plate(ui.painter(), b.deck_a.union(b.deck_b), &hw);
            let (title, artist, album) = self.panel_names(current);
            let cover = current.and_then(|id| self.covers.get(ui.ctx(), id));
            let song = dj::Playing { title: &title, artist: &artist, album: &album, loaded: current.is_some(), cover: cover.as_ref() };
            if dj::paint_deck_a(ui, &deck, &hw, b.deck_a, &song) {
                self.open_view();
            }
            // Deck B: a shade darker, a faint line at its left; Up next (or the lyrics) as a cue list.
            ui.painter().rect_filled(b.deck_b, 0.0, egui::Color32::from_black_alpha(46));
            ui.painter().vline(b.deck_b.left() + 0.5, b.deck_b.y_range(), egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 26)));
            let mut deck_ui = ui.new_child(egui::UiBuilder::new().max_rect(b.deck_b));
            deck_ui.set_clip_rect(b.deck_b);
            deck_ui.visuals_mut().widgets.hovered.bg_fill = deck.raised;
            // egui fades a list's cut edge into the window's background, not the plate's: none.
            deck_ui.spacing_mut().scroll.fade.strength = 0.0;
            deck_ui.add_space(8.0);
            let tabs = crate::ui::panel::tabs(&mut deck_ui, &deck, self.panel_tab, current.is_some());
            self.apply_panel_top(ui.ctx(), tabs);
            self.panel_body(&mut deck_ui, &deck);
            // The transport: the plate again, a faint line along its top.
            dj::paint_plate(ui.painter(), b.transport, &hw);
            ui.painter().hline(b.transport.x_range(), b.transport.top() + 0.5, egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 20)));
            let transport = dj::plate_tokens(t, &hw, 0.14);
            let mut player_ui = ui.new_child(egui::UiBuilder::new().max_rect(b.transport));
            player_ui.set_clip_rect(b.transport);
            // A button hovered on the plate lights up faintly (.icon-button:hover, --raised).
            player_ui.visuals_mut().widgets.hovered.bg_fill = transport.raised;
            self.player_bar(&mut player_ui, &transport, current);
            // The browser's bar: lines above and below it, padded 0 16 0 10.
            let edge = egui::Stroke::new(1.0, t.line);
            ui.painter().hline(b.top.x_range(), b.top.top() + 0.5, edge);
            ui.painter().hline(b.top.x_range(), b.top.bottom() - 0.5, edge);
            let bar = egui::Rect::from_min_max(egui::pos2(b.top.left() + 10.0, b.top.top() + 1.0), egui::pos2(b.top.right() - 16.0, b.top.bottom() - 1.0));
            let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(bar));
            bar_ui.set_clip_rect(bar);
            self.top_bar(&mut bar_ui, t, false);
            // The crates: the tabs down the left.
            dj::paint_crates(ui.painter(), b.crates, t);
            for (i, (tab, rect)) in Tab::ALL.into_iter().zip(dj::crate_tabs(b.crates, Tab::ALL.len())).enumerate() {
                let selected = tab == self.tab;
                if dj::crate_tab(ui, t, &hw, rect, tab.label(), selected, i).clicked() {
                    self.set_tab(tab);
                }
            }
            // The songs, with the shared layout's margins.
            let list = b.library.shrink2(egui::vec2(12.0, 4.0));
            let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list));
            list_ui.set_clip_rect(list);
            self.library(&mut list_ui, t, current, offset);
        });
    }

    /// The marquee: the playing cover and its names lit up on the left, Up next (or the lyrics)
    /// on the right.
    fn marquee(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, rect: egui::Rect, current: Option<music_core::TrackId>) {
        use crate::looks::neon;
        let c = neon::colors(t.dark, t.accent);
        let m = neon::marquee(rect);
        neon::paint_marquee(ui.painter(), rect, t, &c);
        let cover = current.and_then(|id| self.covers.get(ui.ctx(), id));
        neon::paint_cover(ui, t, m.cover, cover.as_ref());
        // The cover opens the lyrics view; only its rounded square answers.
        let response = ui.interact(m.cover, ui.scope_id().with("neon-cover"), egui::Sense::click());
        let on = |p: Option<egui::Pos2>| p.is_some_and(|p| neon::inside_rounded(m.cover, 10.0, p));
        if on(response.hover_pos()) {
            response.clone().on_hover_text("Full-window lyrics (L)");
        }
        if response.clicked() && on(response.interact_pointer_pos()) {
            self.open_view();
        }
        let (title, artist, album) = self.panel_names(current);
        let words = ui.painter().with_clip_rect(m.inner.intersect(ui.clip_rect()));
        neon::paint_words(&words, t, m.words, current.is_some().then_some(title.as_str()), &artist, &album);
        let body = egui::Rect::from_min_max(m.upnext.min + egui::vec2(2.0, 0.0), m.upnext.max);
        let mut body_ui = ui.new_child(egui::UiBuilder::new().max_rect(body));
        body_ui.set_clip_rect(body);
        body_ui.add_space(10.0);
        let tabs = crate::ui::panel::tabs(&mut body_ui, t, self.panel_tab, current.is_some());
        self.apply_panel_top(ui.ctx(), tabs);
        self.panel_body(&mut body_ui, t);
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
        let tabs = crate::ui::panel::tabs(&mut unit_ui, t, self.panel_tab, current.is_some());
        self.apply_panel_top(ui.ctx(), tabs);
        self.panel_body(&mut unit_ui, t);
    }

    /// Vinyl on a wide window (vinyl.css, min-width 980px): the shop sign along the top, the
    /// turntable on its walnut plinth on the left with the booklet under it, the crate on the
    /// right with the tabs as cardboard dividers, the plinth with the controls along the bottom.
    fn room(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, current: Option<music_core::TrackId>, offset: Option<f32>) {
        use crate::looks::vinyl;
        let r = vinyl::room(t.dark);
        self.console(ui, t, t.surface, current);
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let l = vinyl::listening(ui.max_rect());
            vinyl::paint_sign(ui.painter(), l.top, &r);
            let bar = egui::Rect::from_min_max(l.top.min + egui::vec2(10.0, 0.0), l.top.max - egui::vec2(16.0, 4.0));
            let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(bar));
            self.top_bar(&mut bar_ui, t, false);
            self.crate_dividers(ui, &r, l.library);
            let list = egui::Rect::from_min_max(egui::pos2(l.library.left() + 12.0, l.library.top() + vinyl::BAND + 4.0), l.library.max - egui::vec2(12.0, 0.0));
            let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list));
            list_ui.set_clip_rect(list);
            self.library(&mut list_ui, t, current, offset);
            self.turntable(ui, t, &r, l.panel, current);
        });
    }

    /// The crate's top: a band of cardboard with the tabs standing in it as dividers.
    fn crate_dividers(&mut self, ui: &mut egui::Ui, r: &crate::looks::vinyl::Room, library: egui::Rect) {
        use crate::looks::vinyl;
        let band = egui::Rect::from_min_size(library.min, egui::vec2(library.width(), vinyl::BAND));
        ui.painter().rect_filled(band, 0.0, r.cardboard_front);
        let galleys: Vec<_> = Tab::ALL.iter().map(|tab| ui.painter().layout_no_wrap(tab.label().to_string(), egui::FontId::new(14.0, crate::fonts::record()), egui::Color32::PLACEHOLDER)).collect();
        let widths: Vec<f32> = galleys.iter().map(|g| g.size().x).collect();
        let selected = Tab::ALL.iter().position(|&tab| tab == self.tab).unwrap_or(0);
        // Each divider answers over its whole slot in the band, wherever it stands.
        let resting = vinyl::dividers(library, &widths, selected, None);
        let mut hovered = None;
        let mut clicked = None;
        for (i, rect) in resting.iter().enumerate() {
            let slot = egui::Rect::from_min_max(egui::pos2(rect.left(), band.top()), egui::pos2(rect.right(), band.bottom()));
            let response = ui.interact(slot, ui.scope_id().with(("divider", i)), egui::Sense::click());
            if response.hovered() {
                hovered = Some(i);
            }
            if response.clicked() {
                clicked = Some(i);
            }
        }
        for (i, (rect, galley)) in vinyl::dividers(library, &widths, selected, hovered).into_iter().zip(galleys).enumerate() {
            vinyl::paint_divider(ui.painter(), rect, r, i == selected, galley);
        }
        if let Some(i) = clicked {
            self.set_tab(Tab::ALL[i]);
        }
    }

    /// The turntable: the playing record on the walnut, the names under it, the tonearm as far
    /// across as the song was last heard to be, and the booklet (Up next, lyrics) under them.
    fn turntable(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, r: &crate::looks::vinyl::Room, panel: egui::Rect, current: Option<music_core::TrackId>) {
        use crate::looks::vinyl;
        vinyl::paint_walnut(ui.painter(), panel, r);
        let deck = vinyl::turntable(panel, ui.ctx().viewport_rect().height());
        let cover = current.and_then(|id| self.covers.get(ui.ctx(), id));
        vinyl::paint_record(ui, deck.center, deck.radius, r, t.accent, cover.as_ref(), &vinyl::ON_PLINTH);
        let disc = egui::Rect::from_center_size(deck.center, egui::vec2(2.0 * deck.radius, 2.0 * deck.radius));
        // The record is round (a round button): its square's corners don't open the view.
        let record = ui.interact(disc, ui.scope_id().with("vinyl-record"), egui::Sense::click()).on_hover_text("Full-window lyrics (L)");
        if record.clicked() && record.interact_pointer_pos().is_some_and(|p| p.distance(deck.center) <= deck.radius) {
            self.open_view();
        }
        let (title, artist, album) = self.panel_names(current);
        let names = egui::Rect::from_min_max(egui::pos2(panel.left() + 24.0, disc.bottom() + 16.0), egui::pos2(panel.right() - 24.0, deck.np.bottom()));
        let mut names_ui = ui.new_child(egui::UiBuilder::new().max_rect(names).layout(egui::Layout::top_down(egui::Align::Center)));
        names_ui.set_clip_rect(names.intersect(panel));
        let title = if title.is_empty() { "Nothing playing".to_string() } else { title };
        names_ui.add(egui::Label::new(egui::RichText::new(title).color(r.on_wood).size(24.0).family(crate::fonts::record())).truncate());
        names_ui.add_space(2.0);
        if !artist.is_empty() {
            names_ui.add(egui::Label::new(egui::RichText::new(artist).color(r.on_wood)).truncate());
        }
        if !album.is_empty() {
            names_ui.add(egui::Label::new(egui::RichText::new(album).color(r.on_wood_muted).size(13.0)).truncate());
        }
        // The tonearm stands over the record (.np::after), where the song was last heard to be.
        vinyl::paint_tonearm(ui.painter(), deck.arm, vinyl::arm_angle(current.is_some(), self.progress()));
        // The booklet under them; on a short window it keeps room for its tabs, over the names,
        // so Up next and the lyrics can still be reached.
        let top = (deck.np.bottom() + 4.0).min(panel.bottom() - 84.0);
        let booklet = egui::Rect::from_min_max(egui::pos2(panel.left() + 18.0, top), egui::pos2(panel.right() - 18.0, panel.bottom()));
        vinyl::paint_booklet(ui.painter(), booklet, r);
        let mut page_ui = ui.new_child(egui::UiBuilder::new().max_rect(booklet.shrink2(egui::vec2(0.0, 2.0))));
        page_ui.set_clip_rect(booklet);
        page_ui.add_space(10.0);
        let tabs = crate::ui::panel::tabs(&mut page_ui, t, self.panel_tab, current.is_some());
        self.apply_panel_top(ui.ctx(), tabs);
        self.panel_body(&mut page_ui, t);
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
                self.set_tab(tab);
            }
        }
    }

}
