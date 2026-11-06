//! Music Player's egui app: the same window on Windows, macOS and Linux.
//!
//!   cargo run --release -p music-app -- [music folder] [--seconds N] [--autoscroll] [--data DIR]
//!   (checking: [--shot FILE] [--play] [--view] [--tab albums] [--page N] [--dialog new|rename|delete|settings|edit|edit2|lyrics|lyrics-own|lyrics-sync|genres|aliases] [--look NAME] [--character NAME] [--dark] [--size WxH])

// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod aliasedit;
mod app;
mod covers;
mod edit;
mod events;
mod findgenres;
mod findlyrics;
mod fonts;
mod frost;
mod instance;
mod jobs;
mod keys;
mod looks;
mod model;
mod nowplaying;
mod perf;
mod prefs;
mod photos;
mod songlist;
mod toasts;
mod place;
mod theme;
mod ui;
mod worker;

use std::path::PathBuf;

use eframe::egui;

/// The app's id: its folders, and the name the system knows it by.
pub const APP_ID: &str = "com.musicplayer.desktop";

/// What the command line asks for.
#[derive(Clone, Debug, Default)]
pub struct Args {
    /// A music folder to open instead of the saved one.
    pub folder: Option<PathBuf>,
    /// Quit after this many seconds and print the perf summary (measuring).
    pub seconds: Option<u64>,
    /// Scroll the Songs list by itself (measuring).
    pub autoscroll: bool,
    /// Keep settings and caches here instead of the app's folders (measuring and testing).
    pub data: Option<PathBuf>,
    /// Save a screenshot here after 3 seconds, then quit (checking how it looks).
    pub shot: Option<PathBuf>,
    /// Play the library from its first song once it's loaded (checking and measuring).
    pub play: bool,
    /// Open the full-window lyrics at start (checking how it looks).
    pub view: bool,
    /// Start on this tab ("albums", …) (checking how it looks).
    pub tab: Option<String>,
    /// Open the page of this group on that tab, counted from 0 (checking how it looks).
    pub page: Option<usize>,
    /// Open a dialog: "new", or "rename"/"delete" for the first playlist, or "settings" (checking how it looks).
    pub dialog: Option<String>,
    /// Draw with this look (and Konosuba character, and dark) without saving it (checking how it looks).
    pub look: Option<String>,
    pub character: Option<String>,
    pub dark: bool,
    /// Open the window this size in points, instead of the saved size (checking how it looks).
    pub size: Option<[f32; 2]>,
}

fn args() -> Args {
    let mut args = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--seconds" => args.seconds = it.next().and_then(|v| v.parse().ok()),
            "--autoscroll" => args.autoscroll = true,
            "--data" => args.data = it.next().map(PathBuf::from),
            "--shot" => args.shot = it.next().map(PathBuf::from),
            "--play" => args.play = true,
            "--view" => args.view = true,
            "--tab" => args.tab = it.next(),
            "--page" => args.page = it.next().and_then(|v| v.parse().ok()),
            "--dialog" => args.dialog = it.next(),
            "--look" => args.look = it.next(),
            "--character" => args.character = it.next(),
            "--dark" => args.dark = true,
            "--size" => args.size = it.next().and_then(|v| v.split_once('x').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))),
            _ => args.folder = Some(PathBuf::from(arg)),
        }
    }
    args
}

/// The single-instance name (instance.rs).
const INSTANCE: &str = "com.musicplayer.desktop.egui";

fn main() -> eframe::Result {
    let args = args();
    // A run with its own folders (--data) is a separate app; it doesn't claim the instance.
    let listener = match args.data {
        Some(_) => None,
        None => match instance::claim(INSTANCE) {
            instance::Claim::Second => return Ok(()),
            instance::Claim::First(listener) => Some(listener),
        },
    };
    let paths = app::paths(&args);
    let (size, position, maximized) = place::opening(music_backend::settings::load(&paths.settings_file).window);
    let size = args.size.unwrap_or(size);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Music Player")
        .with_app_id(APP_ID)
        .with_inner_size(size)
        .with_min_inner_size(place::MIN_SIZE);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    if let Some(position) = position {
        viewport = viewport.with_position(position);
    }
    // Maximized again as it was left (not when a size is asked for): once the window is open at
    // its normal place and that place is checked against the monitors (app.rs bring_on_screen),
    // so going back to normal never puts it on a monitor that's gone.
    let maximize = maximized && args.size.is_none();
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Glow, ..Default::default() };
    eframe::run_native("Music Player", options, Box::new(move |cc| Ok(Box::new(app::MusicApp::new(cc, args, listener, maximize)))))
}
