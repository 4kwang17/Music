//! The app: the backend, what it said last, and the window's screens.

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use eframe::egui;
use music_backend::backend::{self, Backend, Paths};
use music_backend::Event;
use music_backend::settings::Appearance;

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
        still_style(ctx);
        crate::fonts::install(ctx);
        let paths = Paths::for_identifier(crate::APP_ID).expect("this system has config and cache folders");
        let (events_tx, events) = events::channel(ctx);
        let (queue, main) = MainQueue::new(ctx);
        let backend = backend::start(paths, events_tx, args.folder.clone());
        if let Some(seconds) = args.seconds {
            perf::quit_after(ctx, seconds);
        }
        let stats = Stats::new(std::time::Instant::now());
        let appearance = backend::lock(&backend.settings).appearance;
        MusicApp { backend, events, main, queue, args, stats, overlay: perf::overlay_on(), appearance, theme: None }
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
        for _event in self.events.try_iter() {}
    }
}

impl eframe::App for MusicApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.stats.frame(std::time::Instant::now());
        self.main.run_pending();
        self.take_events();
        self.keep_theme(ui.ctx());
        egui::CentralPanel::default().show(ui, |ui| {
            ui.label("Music Player");
        });
        if self.overlay {
            let summary = self.stats.summary(std::time::Instant::now());
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("perf")));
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
