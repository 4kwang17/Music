//! The app: the backend, what it said last, and the window's screens.

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use eframe::egui;
use music_backend::backend::{self, Backend, Paths};
use music_backend::Event;
use music_backend::settings::Appearance;
use music_backend::view::naming::resolve_language;
use music_core::PlayerState;

use crate::model::Model;

use crate::Args;
use crate::events::{self, MainQueue, MainRunner};
use crate::perf::{self, Stats};

pub struct MusicApp {
    backend: Arc<Backend>,
    events: Receiver<Event>,
    main: MainRunner,
    #[allow(dead_code)] // the media controls take it (later)
    queue: MainQueue,
    args: Args,
    stats: Stats,
    /// `MUSIC_PERF=1`: the numbers on screen, drawing every frame.
    overlay: bool,
    appearance: Appearance,
    model: Model,
    player: Option<PlayerState>,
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
    pub fn new(cc: &eframe::CreationContext, args: Args) -> MusicApp {
        let ctx = &cc.egui_ctx;
        // Names sort in the system's language, as the web UI's did.
        music_backend::view::text::use_language(system_languages().first().map(String::as_str));
        still_style(ctx);
        crate::fonts::install(ctx);
        let paths = match &args.data {
            Some(dir) => Paths::in_dirs(dir.join("config"), dir.join("cache")),
            None => Paths::for_identifier(crate::APP_ID).expect("this system has config and cache folders"),
        };
        let (events_tx, events) = events::channel(ctx);
        let (queue, main) = MainQueue::new(ctx);
        let backend = backend::start(paths, events_tx, args.folder.clone());
        if let Some(seconds) = args.seconds {
            perf::quit_after(ctx, seconds);
        }
        let stats = Stats::new(std::time::Instant::now());
        let (appearance, language) = {
            let settings = backend::lock(&backend.settings);
            (settings.appearance, settings.language)
        };
        let mut model = Model::new();
        model.set_language(resolve_language(language, &system_languages()));
        model.set_aliases(backend.get_aliases());
        if let Ok(library) = backend.get_library() {
            model.set_library(library);
        }
        let player = backend.get_state().ok();
        let overlay = perf::overlay_on();
        MusicApp { backend, events, main, queue, args, stats, overlay, appearance, theme: None, model, player, autoscroll: 0.0 }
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

    fn take_events(&mut self) {
        let events: Vec<Event> = self.events.try_iter().collect();
        for event in events {
            match event {
                Event::LibraryChanged => {
                    if let Ok(library) = self.backend.get_library() {
                        self.model.set_library(library);
                    }
                }
                Event::LibraryScan(p) => self.model.set_scan(p.done, p.total),
                Event::PlayerState(state) => self.player = Some(state),
                Event::PlayerPosition(p) => {
                    if let Some(player) = &mut self.player {
                        player.position_ms = p.position_ms;
                        player.duration_ms = p.duration_ms.or(player.duration_ms);
                    }
                }
                _ => {}
            }
        }
    }
}

impl eframe::App for MusicApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.stats.frame(std::time::Instant::now());
        self.main.run_pending();
        self.take_events();
        self.keep_theme(ui.ctx());
        let tokens = self.theme.map(|(t, _)| t).expect("kept above");
        let current = self.player.as_ref().and_then(|p| p.current);
        let offset = self.args.autoscroll.then(|| {
            let page = ui.available_height();
            let total = self.model.visible().len() as f32 * tokens.row_height;
            self.autoscroll = if self.autoscroll + page >= total { 0.0 } else { self.autoscroll + page };
            ui.ctx().request_repaint();
            self.autoscroll
        });
        egui::CentralPanel::default().show(ui, |ui| match self.model.empty() {
            Some(empty) => {
                if crate::ui::empty::show(ui, &empty, &tokens) && empty.action.as_deref() == Some("Clear search") {
                    self.model.set_query("");
                }
            }
            None => {
                let out = crate::ui::songs::show(ui, &mut self.model, &tokens, current, None, offset);
                if let Some((ids, start)) = out.play {
                    let _ = self.backend.play_context(ids, start);
                }
            }
        });
        if self.overlay {
            let summary = self.stats.summary(std::time::Instant::now());
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("perf")));
            let font = egui::FontId::monospace(12.0);
            painter.text(egui::pos2(8.0, 8.0), egui::Align2::LEFT_TOP, summary.to_string(), font, egui::Color32::from_rgb(255, 80, 80));
            ui.ctx().request_repaint();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.args.seconds.is_some() {
            println!("{}", self.stats.summary(std::time::Instant::now()));
        }
        backend::save_settings_if_dirty(&self.backend);
    }
}

/// The system's preferred languages as BCP 47 tags, first first.
pub fn system_languages() -> Vec<String> {
    sys_locale::get_locales().collect()
}
