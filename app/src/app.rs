//! The app: the backend, what it said last, and the window's screens.

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use eframe::egui;
use music_backend::backend::{self, Backend, Paths};
use music_backend::Event;

use crate::Args;
use crate::events::{self, MainQueue, MainRunner};

pub struct MusicApp {
    backend: Arc<Backend>,
    events: Receiver<Event>,
    main: MainRunner,
    #[allow(dead_code)] // the media controls take it (later)
    queue: MainQueue,
    #[allow(dead_code)] // measuring options (later)
    args: Args,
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
        let paths = Paths::for_identifier(crate::APP_ID).expect("this system has config and cache folders");
        let (events_tx, events) = events::channel(ctx);
        let (queue, main) = MainQueue::new(ctx);
        let backend = backend::start(paths, events_tx, args.folder.clone());
        MusicApp { backend, events, main, queue, args }
    }

    fn take_events(&mut self) {
        for _event in self.events.try_iter() {}
    }
}

impl eframe::App for MusicApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.main.run_pending();
        self.take_events();
        egui::CentralPanel::default().show(ui, |ui| {
            ui.label("Music Player");
        });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        backend::save_settings_if_dirty(&self.backend);
    }
}
