//! The app: the backend, what it said last, and the window's screens.

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use eframe::egui;
use music_backend::backend::{self, Backend, Paths};
use music_backend::Event;
use music_backend::settings::Appearance;
use music_backend::view::naming::resolve_language;
use music_core::PlayerState;

use crate::model::{Empty, Model, Tab};

use crate::Args;
use crate::events::{self, MainQueue, MainRunner};
use crate::perf::{self, Stats};

pub struct MusicApp {
    backend: Arc<Backend>,
    events: Receiver<Event>,
    main: MainRunner,
    args: Args,
    stats: Stats,
    /// `MUSIC_PERF=1`: the numbers on screen, drawing every frame.
    overlay: bool,
    appearance: Appearance,
    model: Model,
    tab: Tab,
    /// The music folder's name, shown on the folder button.
    folder: Option<String>,
    player: Option<PlayerState>,
    /// Put the cursor in the search field at the next frame.
    focus_search: bool,
    /// Keep this row of the Songs list in view at the next frame (the keyboard moved to it).
    scroll_to: Option<usize>,
    /// How many rows the Songs list shows (Page Up/Down).
    page_rows: usize,
    /// The window's size and place as last drawn, saved on exit.
    place: Option<music_backend::settings::WindowPlace>,
    /// Whether the window's kept position was checked against the monitor (first frame).
    placed: bool,
    covers: crate::covers::Covers,
    lyrics: crate::nowplaying::LyricsLoader,
    /// The song whose lyrics were asked for (`None` inside: nothing playing).
    lyrics_for: Option<Option<music_core::TrackId>>,
    panel_lines: crate::ui::lyrics::Lines,
    view_lines: crate::ui::lyrics::Lines,
    /// The full-window lyrics view is open.
    view_open: bool,
    panel_tab: music_backend::settings::PanelTab,
    /// Up next's heading for the list playback continues through.
    context_label: String,
    /// When the player's position last arrived, to tell where the song is between updates.
    position_at: std::time::Instant,
    /// A short note at the bottom of the window, and until when it shows.
    toast: Option<(String, std::time::Instant)>,
    /// Playback calls, off the UI thread (they open files and the sound device).
    playback: crate::worker::Worker<Arc<Backend>>,
    /// The playing song's cover, blurred: the lyrics view's background (and Glass's).
    backdrop: crate::frost::Frost,
    /// `MUSIC_FROST=1`: the blurred cover behind see-through panels.
    frost: bool,
    drag: crate::ui::player::Drag,
    /// Measuring: how far the Songs list has scrolled by itself.
    autoscroll: f32,
    /// The tokens drawn with, and whether they're dark (redone when either changes).
    theme: Option<(crate::theme::Tokens, bool)>,
}

/// Nothing moves on its own: no animations, instant scrolling, a steady caret.
pub fn still_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.animation_time = 0.0;
        style.scroll_animation = egui::style::ScrollAnimation::none();
        style.visuals.text_cursor.blink = false;
    });
}

impl MusicApp {
    pub fn new(cc: &eframe::CreationContext, args: Args, listener: Option<crate::instance::Listener>) -> MusicApp {
        let ctx = &cc.egui_ctx;
        if let Some(listener) = listener {
            let ctx = ctx.clone();
            listener.on_show(move || raise(&ctx));
        }
        // Names sort in the system's language, as the web UI's did.
        music_backend::view::text::use_language(system_languages().first().map(String::as_str));
        still_style(ctx);
        crate::fonts::install(ctx);
        let paths = paths(&args);
        let (events_tx, events) = events::channel(ctx);
        let (queue, main) = MainQueue::new(ctx);
        let backend = backend::start(paths, events_tx, args.folder.clone());
        if let Some(seconds) = args.seconds {
            perf::quit_after(ctx, seconds);
        }
        if let Some(path) = &args.shot {
            perf::shoot_later(ctx, path.clone());
        }
        let stats = Stats::new(std::time::Instant::now());
        let view_open = args.view;
        let (appearance, language, panel_tab) = {
            let settings = backend::lock(&backend.settings);
            (settings.appearance, settings.language, settings.panel_tab)
        };
        let mut model = Model::new();
        model.set_language(resolve_language(language, &system_languages()));
        model.set_aliases(backend.get_aliases());
        let mut folder = None;
        if let Ok(library) = backend.get_library() {
            folder = library.root_name.clone();
            model.set_library(library);
        }
        let player = backend.get_state().ok();
        let overlay = perf::overlay_on();
        let covers = crate::covers::Covers::new(Arc::clone(&backend));
        let playback = crate::worker::Worker::new(Arc::clone(&backend));
        // The OS's media keys and now playing: their callbacks run on this (the UI) thread.
        let ui = music_backend::media::MediaUi {
            run_on_main: Box::new({
                let queue = queue.clone();
                move |job| queue.push(job)
            }),
            raise: Box::new({
                let ctx = ctx.clone();
                move || raise(&ctx)
            }),
        };
        music_backend::media::init(&backend, window_handle(cc), ui);
        MusicApp { backend, events, main, args, stats, overlay, appearance, theme: None, model, tab: Tab::Songs, folder, player, focus_search: false, scroll_to: None, page_rows: 15, place: None, placed: false, playback, lyrics: crate::nowplaying::LyricsLoader::new(), lyrics_for: None, panel_lines: Default::default(), view_lines: Default::default(), view_open, panel_tab, context_label: crate::nowplaying::context_label(""), position_at: std::time::Instant::now(), toast: None, backdrop: crate::frost::Frost::new(), frost: crate::frost::on(), covers, drag: Default::default(), autoscroll: 0.0 }
    }

    /// Draw with the look and colour mode chosen, following the system's light or dark.
    fn keep_theme(&mut self, ctx: &egui::Context) {
        let a = self.appearance;
        let dark = crate::theme::is_dark(a.color_mode, ctx.system_theme());
        let tokens = crate::theme::tokens(a.look, dark, a.accent);
        if self.theme != Some((tokens, dark)) {
            crate::theme::apply(ctx, &tokens, dark);
            self.theme = Some((tokens, dark));
        }
    }

    /// A window kept on a monitor that's gone comes back where it can be seen (once, at start).
    /// Checked against every monitor there is now; Wayland gives no positions, so nothing to check.
    fn bring_on_screen(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        self.placed = true;
        let Some(window) = frame.winit_window() else { return };
        let Ok(position) = window.outer_position() else { return };
        let size = window.outer_size();
        let monitors: Vec<crate::place::Area> = window
            .available_monitors()
            .map(|m| {
                let (p, s) = (m.position(), m.size());
                [p.x as f32, p.y as f32, s.width as f32, s.height as f32]
            })
            .collect();
        let scale = window.scale_factor() as f32;
        let area = [position.x as f32, position.y as f32, size.width as f32, size.height as f32];
        if !crate::place::reachable(area, &monitors, 120.0 * scale, 40.0 * scale) {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(40.0, 40.0)));
        }
    }

    /// Search for `text`; a new search starts at the top of the list (tracklist.js setQuery).
    fn search(&mut self, text: &str) {
        if self.model.set_query(text) && !self.model.visible().is_empty() {
            self.scroll_to = Some(0);
        }
    }

    /// Do what the keyboard asks (keys.rs).
    fn apply_keys(&mut self, ctx: &egui::Context) {
        use crate::keys::{Action, action};
        // Only a text field keeps its keys; a button or slider Tab moved to doesn't (main.js).
        let focus = crate::keys::key_focus(ctx);
        let typing = focus == crate::keys::KeyFocus::Text;
        let pressed: Vec<(egui::Key, egui::Modifiers)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                    _ => None,
                })
                .collect()
        });
        for (key, mods) in pressed {
            let Some(act) = action(key, mods, typing) else { continue };
            // Enter still presses a focused button.
            if act == Action::PlaySelected && focus == crate::keys::KeyFocus::Widget {
                continue;
            }
            ctx.input_mut(|i| i.consume_key(mods, key));
            let rows = self.model.visible().len() as isize;
            match act {
                Action::PlayPause => {
                    self.playback.run(|b| { let _ = b.toggle_play(); });
                }
                Action::PlaySelected => {
                    let row = self.model.focus().or_else(|| (rows > 0).then_some(0));
                    if let Some(row) = row {
                        let (ids, start) = self.model.play_request(row);
                        self.play_list(ids, start);
                    }
                }
                Action::Move(step) => self.model.move_focus(step, false),
                Action::Extend(step) => self.model.move_focus(step, true),
                Action::Page(pages) => self.model.move_focus(pages * self.page_rows as isize, false),
                Action::First => self.model.move_focus(-rows, false),
                Action::Last => self.model.move_focus(rows, false),
                Action::SelectAll => self.model.select_all(),
                Action::Seek(by) => {
                    if let Some(player) = &self.player {
                        let to = (player.position_ms as i64 + by).max(0) as u64;
                        let to = player.duration_ms.map_or(to, |d| to.min(d));
                        self.playback.run(move |b| { let _ = b.seek(to); });
                    }
                }
                Action::Previous => {
                    self.playback.run(|b| { let _ = b.previous_track(); });
                }
                Action::Next => {
                    self.playback.run(|b| { let _ = b.next_track(); });
                }
                Action::FocusSearch => self.focus_search = true,
                Action::LyricsView => self.view_open = !self.view_open,
                Action::Escape if self.view_open => self.view_open = false,
                Action::Escape => {
                    if !self.model.query().is_empty() {
                        self.search("");
                    } else if typing {
                        ctx.memory_mut(|m| {
                            if let Some(id) = m.focused() {
                                m.surrender_focus(id);
                            }
                        });
                    }
                }
            }
            if matches!(act, Action::Move(_) | Action::Extend(_) | Action::Page(_) | Action::First | Action::Last) {
                self.scroll_to = self.model.focus();
            }
        }
    }

    /// Play `ids` from `start`, the list as shown; Up next is headed by the search that made it.
    fn play_list(&mut self, ids: Vec<music_core::TrackId>, start: usize) {
        self.context_label = crate::nowplaying::context_label(self.model.query());
        self.playback.run(move |b| drop(b.play_context(ids, start)));
    }

    /// Where the song is now: the last position heard, moved on by the time since while playing.
    fn position_now(&self) -> u64 {
        let Some(player) = &self.player else { return 0 };
        if !player.playing {
            return player.position_ms;
        }
        let at = player.position_ms + self.position_at.elapsed().as_millis() as u64;
        player.duration_ms.map_or(at, |d| at.min(d))
    }

    /// Show `text` at the bottom of the window for a few seconds.
    fn show_toast(&mut self, ctx: &egui::Context, text: &str) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(4);
        self.toast = Some((text.to_string(), until));
        ctx.request_repaint_after(std::time::Duration::from_secs(4));
    }

    /// Do what was clicked in the lyrics.
    fn apply_lyrics(&mut self, ctx: &egui::Context, out: crate::ui::lyrics::Output) {
        if let Some(ms) = out.seek {
            self.playback.run(move |b| drop(b.seek(ms)));
        }
        if out.retry {
            self.lyrics_for = None;
        }
        if out.find || out.settings {
            self.show_toast(ctx, "Coming in a later version");
        }
    }

    /// Wake the window when the next lyric line starts (once per line; nothing moves in between).
    fn wake_for_next_line(&self, ctx: &egui::Context) {
        let Some(player) = &self.player else { return };
        if !player.playing {
            return;
        }
        let now = self.position_now();
        if let Some(next) = crate::nowplaying::next_line_at(self.lyrics.shown.lines(), now) {
            ctx.request_repaint_after(std::time::Duration::from_millis(next - now));
        }
    }

    /// The panel's chosen tab, kept in the settings (saved within a second).
    fn set_panel_tab(&mut self, tab: music_backend::settings::PanelTab) {
        self.panel_tab = tab;
        backend::lock(&self.backend.settings).panel_tab = tab;
        self.backend.settings_dirty.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// Do what was clicked in Up next.
    fn apply_up_next(&mut self, out: crate::ui::upnext::Output) {
        if let Some(index) = out.jump_queue {
            self.playback.run(move |b| drop(b.jump_to_queue(index)));
        }
        if let Some(index) = out.jump_context {
            self.playback.run(move |b| drop(b.jump_to_context(index)));
        }
        if let Some(index) = out.remove {
            self.playback.run(move |b| drop(b.remove_from_queue(index)));
        }
        if out.clear {
            self.playback.run(|b| drop(b.clear_queue()));
        }
    }

    /// Do what was clicked in the player bar.
    fn apply_player(&mut self, out: crate::ui::player::Output) {
        let run = |job: PlaybackJob| self.playback.run(job);
        if out.toggle_play {
            run(Box::new(|b| drop(b.toggle_play())));
        }
        if out.previous {
            run(Box::new(|b| drop(b.previous_track())));
        }
        if out.next {
            run(Box::new(|b| drop(b.next_track())));
        }
        if let Some(on) = out.shuffle {
            run(Box::new(move |b| drop(b.set_shuffle(on))));
        }
        if let Some(mode) = out.repeat {
            run(Box::new(move |b| drop(b.set_repeat(mode))));
        }
        if let Some(ms) = out.seek {
            run(Box::new(move |b| drop(b.seek(ms))));
        }
        if let Some(volume) = out.volume {
            run(Box::new(move |b| drop(b.set_volume(volume))));
        }
    }

    /// Pick a music folder (the picker waits on its own thread), then scan it.
    fn choose_folder(&self) {
        let backend = self.backend.clone();
        std::thread::spawn(move || {
            if let Some(folder) = rfd::FileDialog::new().set_title("Choose music folder").pick_folder() {
                backend.open_folder(folder);
            }
        });
    }

    fn take_events(&mut self) {
        let events: Vec<Event> = self.events.try_iter().collect();
        for event in events {
            match event {
                Event::LibraryChanged => {
                    if let Ok(library) = self.backend.get_library() {
                        self.folder = library.root_name.clone();
                        self.model.set_library(library);
                        self.covers.clear();
                    }
                }
                Event::LibraryScan(p) => self.model.set_scan(p.done, p.total),
                Event::PlayerState(state) => {
                    self.player = Some(state);
                    self.position_at = std::time::Instant::now();
                }
                Event::PlayerPosition(p) => {
                    if let Some(player) = &mut self.player {
                        player.position_ms = p.position_ms;
                        player.duration_ms = p.duration_ms.or(player.duration_ms);
                        self.position_at = std::time::Instant::now();
                    }
                }
                // The song's lyrics were found or chosen: ask again.
                Event::LyricsChanged(changed) if Some(Some(changed.track_id)) == self.lyrics_for => self.lyrics_for = None,
                _ => {}
            }
        }
    }
}

impl MusicApp {
    /// The toast and the perf numbers, over everything.
    fn draw_overlays(&mut self, ui: &mut egui::Ui, tokens: &crate::theme::Tokens) {
        if let Some((text, until)) = &self.toast {
            if std::time::Instant::now() < *until {
                let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("toast")));
                let at = ui.ctx().viewport_rect().center_bottom() - egui::vec2(0.0, 110.0);
                let galley = painter.layout_no_wrap(text.clone(), egui::FontId::proportional(14.0), tokens.on_accent);
                let rect = egui::Rect::from_center_size(at, galley.size() + egui::vec2(28.0, 16.0));
                painter.rect_filled(rect, 999.0, tokens.accent);
                painter.galley(rect.center() - galley.size() / 2.0, galley, tokens.on_accent);
            } else {
                self.toast = None;
            }
        }
        if self.overlay {
            let summary = self.stats.summary(std::time::Instant::now());
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("perf")));
            let font = egui::FontId::monospace(12.0);
            painter.text(egui::pos2(8.0, 8.0), egui::Align2::LEFT_TOP, summary.to_string(), font, egui::Color32::from_rgb(255, 80, 80));
            ui.ctx().request_repaint();
        }
    }

    /// The now-playing panel: the cover and names, then Up next or the lyrics.
    fn panel(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, current: Option<music_core::TrackId>) {
        use music_backend::settings::PanelTab;
        let song = current.and_then(|id| self.model.track(id));
        let (title, artist, album) = song.map_or((String::new(), String::new(), String::new()), |s| {
            (s.title.clone(), s.artist.clone().unwrap_or_else(|| "Unknown artist".into()), s.album.clone().unwrap_or_default())
        });
        let cover = current.and_then(|id| self.covers.get(ui.ctx(), id));
        let names = crate::ui::panel::Names { title: &title, artist: &artist, album: &album };
        let top = crate::ui::panel::top(ui, t, cover.as_ref(), &names, self.panel_tab);
        if top.open_view {
            self.view_open = true;
        }
        if let Some(tab) = top.tab {
            self.set_panel_tab(tab);
        }
        let inner = egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 4));
        inner.show(ui, |ui| match self.panel_tab {
            PanelTab::UpNext => {
                let rows = crate::nowplaying::up_next_rows(self.player.as_ref(), &self.context_label);
                let out = crate::ui::upnext::show(ui, t, &self.model, &rows);
                self.apply_up_next(out);
            }
            PanelTab::Lyrics => {
                let position = self.position_now();
                let out = crate::ui::lyrics::show(ui, t, &self.lyrics.shown, position, &mut self.panel_lines, &crate::ui::lyrics::PANEL, "panel-lyrics");
                self.apply_lyrics(ui.ctx(), out);
            }
        });
    }
}

impl eframe::App for MusicApp {
    /// Runs before each frame, and also while the window is hidden whenever something asks for a
    /// repaint: the OS's media controls and the backend's events are kept up there, not in `ui`.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.main.run_pending();
        self.take_events();
        if self.args.play && !self.model.visible().is_empty() {
            self.args.play = false;
            let (ids, start) = self.model.play_request(0);
            self.play_list(ids, start);
        }
        // The playing song's lyrics, asked for when the song changes.
        let current = self.player.as_ref().and_then(|p| p.current);
        if self.lyrics_for != Some(current) {
            self.lyrics_for = Some(current);
            self.lyrics.request(current, &self.backend, ctx);
        }
        self.lyrics.take();
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.stats.frame(std::time::Instant::now());
        if !self.placed {
            self.bring_on_screen(ui.ctx(), frame);
        }
        // The size from the window's area in points (Wayland gives no inner rect); the position
        // only where the system tells it.
        self.place = ui.ctx().input(|i| {
            let size = i.viewport_rect().size();
            let outer = i.viewport().outer_rect;
            (size.x > 0.0 && size.y > 0.0).then(|| music_backend::settings::WindowPlace {
                width: size.x,
                height: size.y,
                x: outer.map(|r| r.min.x),
                y: outer.map(|r| r.min.y),
            })
        }).or(self.place);
        self.keep_theme(ui.ctx());
        self.apply_keys(ui.ctx());
        let tokens = self.theme.map(|(t, _)| t).expect("kept above");
        let current = self.player.as_ref().and_then(|p| p.current);
        let offset = self.args.autoscroll.then(|| {
            let page = ui.available_height();
            let total = self.model.visible().len() as f32 * tokens.row_height;
            self.autoscroll = if self.autoscroll + page >= total { 0.0 } else { self.autoscroll + page };
            ui.ctx().request_repaint();
            self.autoscroll
        });
        // Frosted: the blurred cover fills the window and the panels let it show through.
        let mut fills = (tokens.bg, tokens.surface);
        if self.frost {
            let rect = ui.ctx().viewport_rect();
            if let Some(texture) = self.backdrop.backdrop(ui.ctx(), &self.backend, current) {
                let uv = cover_uv(texture.size_vec2(), rect.size());
                ui.painter().image(texture.id(), rect, uv, egui::Color32::WHITE);
                fills = (tokens.bg.gamma_multiply(0.55), tokens.surface.gamma_multiply(0.6));
            }
        }
        if self.view_open {
            let line = self.model.player_line(current, self.backend.audio_error.as_deref());
            let cover = current.and_then(|id| self.covers.get(ui.ctx(), id));
            let bottom = egui::Panel::bottom("player").exact_size(80.0).frame(egui::Frame::new().fill(tokens.surface).inner_margin(egui::Margin::symmetric(16, 8)));
            let player = bottom.show(ui, |ui| crate::ui::player::show(ui, &tokens, &line, self.player.as_ref(), cover.clone(), &mut self.drag)).inner;
            self.apply_player(player);
            let backdrop = self.backdrop.backdrop(ui.ctx(), &self.backend, current);
            let song = current.and_then(|id| self.model.track(id));
            let (title, artist) = song.map_or((String::new(), String::new()), |s| (s.title.clone(), s.artist.clone().unwrap_or_else(|| "Unknown artist".into())));
            let position = self.position_now();
            let view = egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
                let song = crate::ui::view::Song { title: &title, artist: &artist, cover: cover.as_ref() };
                crate::ui::view::show(ui, &tokens, &song, backdrop.as_ref(), &self.lyrics.shown, position, &mut self.view_lines)
            });
            let out = view.inner;
            if out.close {
                self.view_open = false;
            }
            self.apply_lyrics(ui.ctx(), out.lyrics);
            self.wake_for_next_line(ui.ctx());
            self.draw_overlays(ui, &tokens);
            return;
        }
        let top = egui::Panel::top("topbar").exact_size(56.0).frame(egui::Frame::new().fill(fills.0).inner_margin(egui::Margin::symmetric(10, 0)));
        let bar = top.show(ui, |ui| {
            let status = if self.tab == Tab::Songs { self.model.status() } else { String::new() };
            crate::ui::topbar::show(ui, &tokens, self.folder.as_deref(), self.tab, self.model.query(), &status, std::mem::take(&mut self.focus_search))
        });
        let bar = bar.inner;
        if bar.choose_folder {
            self.choose_folder();
        }
        if let Some(tab) = bar.tab {
            self.tab = tab;
        }
        if let Some(query) = bar.query {
            self.search(&query);
        }
        let line = self.model.player_line(current, self.backend.audio_error.as_deref());
        let cover = current.and_then(|id| self.covers.get(ui.ctx(), id));
        let bottom = egui::Panel::bottom("player").exact_size(80.0).frame(egui::Frame::new().fill(fills.1).inner_margin(egui::Margin::symmetric(16, 8)));
        let player = bottom.show(ui, |ui| crate::ui::player::show(ui, &tokens, &line, self.player.as_ref(), cover, &mut self.drag)).inner;
        self.apply_player(player);
        // The now-playing panel, on windows wide enough for it (styles.css: 980 points).
        if ui.ctx().viewport_rect().width() >= 980.0 {
            let right = egui::Panel::right("panel").exact_size(320.0).resizable(false).frame(egui::Frame::new().fill(fills.1));
            right.show(ui, |ui| self.panel(ui, &tokens, current));
        }
        let empty = match self.tab {
            Tab::Songs => self.model.empty(),
            // Albums, Artists, Genres and Playlists come in a later phase.
            _ => Some(Empty { title: "Coming in a later version".into(), text: format!("{} will show here.", self.tab.label()), action: None }),
        };
        egui::CentralPanel::default().frame(egui::Frame::new().fill(fills.0).inner_margin(egui::Margin::symmetric(12, 4))).show(ui, |ui| match empty {
            Some(empty) => {
                if crate::ui::empty::show(ui, &empty, &tokens) {
                    match empty.action.as_deref() {
                        Some("Clear search") => self.search(""),
                        Some(_) => self.choose_folder(),
                        None => {}
                    }
                }
            }
            None => {
                self.page_rows = ((ui.available_height() / tokens.row_height) as usize).saturating_sub(2).max(1);
                let out = crate::ui::songs::show(ui, &mut self.model, &tokens, current, self.scroll_to.take(), offset);
                if let Some((ids, start)) = out.play {
                    self.play_list(ids, start);
                }
            }
        });
        self.wake_for_next_line(ui.ctx());
        self.draw_overlays(ui, &tokens);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        backend::lock(&self.backend.settings).panel_tab = self.panel_tab;
        if self.args.seconds.is_some() {
            println!("{}", self.stats.summary(std::time::Instant::now()));
        }
        if let Some(place) = self.place {
            backend::lock(&self.backend.settings).window = Some(place);
            let _ = backend::save_settings_now(&self.backend);
        } else {
            backend::save_settings_if_dirty(&self.backend);
        }
    }
}

/// The system's preferred languages as BCP 47 tags, first first.
pub fn system_languages() -> Vec<String> {
    sys_locale::get_locales().collect()
}

/// Bring the window to the front (a second launch, or the OS's media controls asked).
pub fn raise(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}

/// The window's HWND, which Windows' media controls need.
#[cfg(windows)]
fn window_handle(cc: &eframe::CreationContext) -> Option<*mut std::ffi::c_void> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as *mut std::ffi::c_void),
        _ => None,
    }
}

#[cfg(not(windows))]
fn window_handle(_cc: &eframe::CreationContext) -> Option<*mut std::ffi::c_void> {
    None
}

/// A playback call for the worker.
type PlaybackJob = Box<dyn FnOnce(&Arc<Backend>) + Send>;

/// The app's folders: its own (as Tauri gave them), or `--data`'s.
pub fn paths(args: &Args) -> Paths {
    match &args.data {
        Some(dir) => Paths::in_dirs(dir.join("config"), dir.join("cache")),
        None => Paths::for_identifier(crate::APP_ID).expect("this system has config and cache folders"),
    }
}

/// The part of a picture of `image` size that covers `area` (CSS `object-fit: cover`), as UVs.
pub fn cover_uv(image: egui::Vec2, area: egui::Vec2) -> egui::Rect {
    let (image_aspect, area_aspect) = (image.x / image.y.max(1.0), area.x / area.y.max(1.0));
    if image_aspect > area_aspect {
        let w = area_aspect / image_aspect;
        egui::Rect::from_min_max(egui::pos2(0.5 - w / 2.0, 0.0), egui::pos2(0.5 + w / 2.0, 1.0))
    } else {
        let h = image_aspect / area_aspect;
        egui::Rect::from_min_max(egui::pos2(0.0, 0.5 - h / 2.0), egui::pos2(1.0, 0.5 + h / 2.0))
    }
}
