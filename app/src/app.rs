//! The app: the backend, what it said last, and the window's screens.

use std::sync::Arc;
use std::sync::mpsc::Receiver;

use eframe::egui;
use music_backend::backend::{self, Backend, Paths};
use music_backend::Event;
use music_backend::settings::Appearance;
use music_backend::view::naming::resolve_language;
use music_core::PlayerState;

use crate::model::{Model, Tab};

use crate::Args;
use crate::events::{self, MainQueue, MainRunner};
use crate::perf::{self, Stats};

mod layouts;
mod tools;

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
    photos: crate::photos::Photos,
    /// Playlist and photo changes, run off the UI thread.
    jobs: crate::jobs::Jobs,
    /// The backend's events' sending end (Settings' counts wake the window while it's open).
    channel: Arc<crate::events::ChannelEvents>,
    /// The open Settings dialog.
    settings: Option<crate::prefs::Prefs>,
    /// Lossless (exclusive) output is on: the volume is full and locked.
    lossless: bool,
    /// The Language setting as last chosen.
    language: music_backend::settings::Language,
    /// The open name dialog (a new playlist, a rename) or confirm dialog (a delete).
    name_dialog: Option<crate::ui::dialogs::NameDialog>,
    /// The browse entry whose menu is open, as it was when right-clicked.
    menu_group: Option<(usize, crate::model::PageGroup)>,
    /// Where the open page's picture was drawn (a dropped image lands there).
    picture_rect: Option<egui::Rect>,
    confirm: Option<crate::ui::dialogs::ConfirmDialog>,
    /// Cards or a list, per browse tab.
    views: music_backend::settings::Views,
    lyrics: crate::nowplaying::LyricsLoader,
    /// The song (and its tags) whose lyrics were asked for (`None` inside: nothing playing).
    lyrics_for: Option<Option<crate::nowplaying::LyricsKey>>,
    /// The playing song's names the OS media controls were last told.
    shown_names: Option<music_backend::media::ShownNames>,
    panel_lines: crate::ui::lyrics::Lines,
    view_lines: crate::ui::lyrics::Lines,
    /// The full-window lyrics view is open.
    view_open: bool,
    /// The songs whose covers the view's picture may be, for the song playing (its own first, then
    /// its album's); made again for another song or library.
    view_covers: Option<(music_core::TrackId, Vec<music_core::TrackId>)>,
    panel_tab: music_backend::settings::PanelTab,
    /// Up next's heading for the list playback continues through.
    context_label: String,
    /// When the player's position last arrived, to tell where the song is between updates.
    position_at: std::time::Instant,
    /// The notes at the bottom of the window.
    toasts: crate::toasts::Toasts,
    /// Playback calls, off the UI thread (they open files and the sound device).
    playback: crate::worker::Worker<Arc<Backend>>,
    /// The playing song's cover, blurred: the lyrics view's background (and Glass's).
    backdrop: crate::frost::Frost,
    drag: crate::ui::player::Drag,
    /// Measuring: how far the Songs list has scrolled by itself.
    autoscroll: f32,
    /// The tokens drawn with, and whether they're dark (redone when either changes).
    theme: Option<(crate::theme::Tokens, bool)>,
    /// Writes of music files on their way (edits, genres, album photos): no folder change meanwhile.
    writes: usize,
    /// The open Edit dialog.
    edit: Option<crate::edit::EditForm>,
    /// The open report dialog.
    report: Option<crate::ui::edit::Report>,
    /// The open Find lyrics dialog.
    find_lyrics: Option<crate::findlyrics::FindLyrics>,
    /// The open Find genres dialog.
    find_genres: Option<crate::findgenres::FindGenres>,
    /// The Find genres run whose lookups go on (0: none); its thread stops when it changes.
    genre_run: Arc<std::sync::atomic::AtomicU64>,
    /// The open Edit aliases dialog.
    alias_editor: Option<crate::aliasedit::AliasEditor>,
    /// The look whose fonts are installed.
    fonts_for: Option<music_backend::settings::Look>,
    /// What the window's title bar was last told to be (light, dark or the system's), and the
    /// system's theme and the window's focus then.
    title_bar: Option<(egui::SystemTheme, Option<egui::Theme>, bool)>,
    /// Maximize the window once its normal place is checked (it was left maximized).
    maximize: bool,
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
    /// `maximize`: the window was left maximized; it's maximized once its normal place is checked.
    pub fn new(cc: &eframe::CreationContext, args: Args, listener: Option<crate::instance::Listener>, maximize: bool) -> MusicApp {
        let ctx = &cc.egui_ctx;
        if let Some(listener) = listener {
            let ctx = ctx.clone();
            listener.on_show(move || raise(&ctx));
        }
        // Names sort in the system's language, as the web UI's did.
        music_backend::view::text::use_language(system_languages().first().map(String::as_str));
        still_style(ctx);
        let paths = paths(&args);
        let (events_tx, events) = events::channel(ctx);
        let channel = Arc::clone(&events_tx);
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
        let (appearance, language, panel_tab, views, lossless, saved_tab, place) = {
            let settings = backend::lock(&backend.settings);
            // Exclusive output exists only on Windows (SettingsDto lossless_available).
            (settings.appearance, settings.language, settings.panel_tab, settings.views.clone(), settings.lossless && cfg!(windows), settings.library_tab, settings.window)
        };
        let mut model = Model::new();
        model.set_language(resolve_language(language, &system_languages()));
        model.set_aliases(backend.get_aliases());
        let mut folder = None;
        if let Ok(library) = backend.get_library() {
            folder = library.root_name.clone();
            model.set_library(library);
        }
        let unreadable = backend.get_playlists().map(|playlists| model.set_playlists(playlists)).unwrap_or_default();
        if let Ok(photos) = backend.get_photos() {
            model.set_photos(photos);
        }
        // The tab left open last time (main.js savedTab); --tab before it.
        let tab = args.tab.as_deref().and_then(|name| Tab::ALL.into_iter().find(|t| t.label().eq_ignore_ascii_case(name))).unwrap_or(Tab::from_setting(saved_tab));
        let player = backend.get_state().ok();
        let overlay = perf::overlay_on();
        let covers = crate::covers::Covers::new(Arc::clone(&backend));
        let photos = crate::photos::Photos::new(Arc::clone(&backend));
        let jobs = crate::jobs::Jobs::new(Arc::clone(&backend));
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
        // The look's fonts before the first frame: titles ask for the record font by name.
        let look = args.look.as_deref().and_then(look_named).unwrap_or(appearance.look);
        crate::fonts::install(ctx, look);
        let mut app = MusicApp { backend, events, main, args, stats, overlay, appearance, theme: None, model, tab, folder, player, focus_search: false, scroll_to: None, page_rows: 15, place, placed: false, playback, lyrics: crate::nowplaying::LyricsLoader::new(), lyrics_for: None, shown_names: None, panel_lines: Default::default(), view_lines: Default::default(), view_open, view_covers: None, panel_tab, context_label: crate::nowplaying::context_label(""), position_at: std::time::Instant::now(), toasts: Default::default(), backdrop: crate::frost::Frost::new(), covers, photos, jobs, channel, settings: None, lossless, language, name_dialog: None, menu_group: None, picture_rect: None, confirm: None, views, drag: Default::default(), autoscroll: 0.0, writes: 0, edit: None, report: None, find_lyrics: None, find_genres: None, genre_run: Default::default(), alias_editor: None, fonts_for: Some(look), title_bar: None, maximize };
        app.report_unreadable(&cc.egui_ctx, unreadable);
        app
    }

    /// Say which playlist files couldn't be read (each once; main.js setPlaylists).
    fn report_unreadable(&mut self, ctx: &egui::Context, names: Vec<String>) {
        for name in names {
            self.show_toast(ctx, &format!("Couldn't read the playlist {name}"));
        }
    }

    fn set_playlists(&mut self, ctx: &egui::Context, playlists: music_backend::playlists::PlaylistsDto) {
        let unreadable = self.model.set_playlists(playlists);
        self.report_unreadable(ctx, unreadable);
    }

    /// Draw with the look and colour mode chosen, following the system's light or dark.
    fn keep_theme(&mut self, ctx: &egui::Context) {
        let mut a = self.appearance;
        // --look, --character and --dark: checking how a look draws, without saving it.
        if let Some(look) = self.args.look.as_deref().and_then(look_named) {
            a.look = look;
        }
        if let Some(name) = &self.args.character
            && let Some((character, _)) = crate::prefs::CHARACTERS.iter().find(|(_, n)| n.eq_ignore_ascii_case(name))
        {
            a.character = *character;
        }
        if self.args.dark {
            a.color_mode = music_backend::settings::ColorMode::Dark;
        }
        let dark = crate::theme::is_dark(a.color_mode, ctx.system_theme());
        // The title bar the system draws is light or dark with the window (webview.rs), told
        // once per change.
        // Told again when the system's theme changes or the window gets the focus back: Windows
        // puts the system's theme back on the title bar on a settings change (winit doesn't keep
        // the one asked for).
        let title_bar = crate::theme::title_bar(a.color_mode);
        let key = (title_bar, ctx.system_theme(), ctx.input(|i| i.focused));
        if self.title_bar != Some(key) {
            self.title_bar = Some(key);
            ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(title_bar));
        }
        let tokens = crate::theme::tokens_of(a, dark);
        // The look's fonts, read again only when the look changes.
        if self.fonts_for != Some(a.look) {
            crate::fonts::install(ctx, a.look);
            self.fonts_for = Some(a.look);
        }
        if self.theme != Some((tokens, dark)) {
            crate::theme::apply(ctx, &tokens, dark);
            self.theme = Some((tokens, dark));
        }
    }

    /// A window kept on a monitor that's gone comes back where it can be seen (once, at start).
    /// Checked against every monitor there is now; Wayland gives no positions, so nothing to check.
    fn bring_on_screen(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        self.placed = true;
        self.move_on_screen(ctx, frame);
        // Maximized as it was left, over a normal place that's on a monitor.
        if std::mem::take(&mut self.maximize) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
    }

    /// Move the window to the primary monitor's corner when too little of it is on any monitor
    /// (one unplugged since). Systems that don't say where windows are (Wayland) skip it.
    fn move_on_screen(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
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

    /// Search for `text` where the person is; a new search starts at the top of the list (tracklist.js setQuery).
    fn search(&mut self, text: &str) {
        // Only a song list scrolls to a row (a browse tab's groups don't take it).
        if self.model.search(self.tab, text) && (self.tab == Tab::Songs || self.model.page_open()) {
            self.scroll_to = Some(0);
        }
    }

    /// Show `tab` (the tab bars and the keys): its page closes and the search clears, even for
    /// the tab already shown (main.js setTab).
    fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.model.choose_tab();
    }

    /// Do what the keyboard asks (keys.rs).
    fn apply_keys(&mut self, ctx: &egui::Context) {
        use crate::keys::{Action, action};
        // A dialog or an open menu has the keyboard (main.js; menu.js stops the keys it handles):
        // Esc closes the menu, the arrows move in it, not in the list behind it.
        if !crate::keys::keys_free(ctx, self.dialog_open()) {
            return;
        }
        // Esc during a drag of rows only cancels it (the list sees it), and nothing else acts.
        if ctx.dragged_id().is_some() {
            return;
        }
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
            if self.view_open && !crate::keys::applies_in_view(act) {
                continue;
            }
            // Enter still presses a focused button.
            if act == Action::PlaySelected && focus == crate::keys::KeyFocus::Widget {
                continue;
            }
            ctx.input_mut(|i| i.consume_key(mods, key));
            let tab = self.tab;
            let rows = self.model.list(tab).map_or(0, |list| list.len()) as isize;
            let moves = |model: &mut Model, delta: isize, extend: bool| {
                if let Some(list) = model.list(tab) {
                    list.move_focus(delta, extend);
                }
            };
            match act {
                Action::PlayPause => {
                    self.playback.run(|b| { let _ = b.toggle_play(); });
                }
                Action::PlaySelected => {
                    let request = self.model.list(tab).and_then(|list| {
                        let row = list.focus().or_else(|| (rows > 0).then_some(0))?;
                        list.play_request(row)
                    });
                    if let Some((ids, start)) = request {
                        self.play_list(ids, start);
                    }
                }
                Action::Move(step) => moves(&mut self.model, step, false),
                Action::Extend(step) => moves(&mut self.model, step, true),
                Action::Page(pages) => moves(&mut self.model, pages * self.page_rows as isize, false),
                Action::First => moves(&mut self.model, -rows, false),
                Action::Last => moves(&mut self.model, rows, false),
                Action::SelectAll => {
                    if let Some(list) = self.model.list(tab) {
                        list.select_all();
                    }
                }
                Action::Nudge(delta) => self.nudge(ctx, delta),
                Action::Remove => self.remove_from_playlist(ctx),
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
                Action::LyricsView if self.view_open => self.view_open = false,
                Action::LyricsView => self.open_view(),
                Action::Escape if self.view_open => self.view_open = false,
                // Esc clears the search first, then leaves an open page (main.js).
                Action::Escape => {
                    if !self.model.search_text(tab).is_empty() {
                        self.search("");
                    } else if self.model.page_open() {
                        self.model.close_page();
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
                self.scroll_to = self.model.list(tab).and_then(|list| list.focus());
            }
        }
    }

    /// Play `ids` from `start`, the list as shown; Up next is headed by the page or the search that made it.
    fn play_list(&mut self, ids: Vec<music_core::TrackId>, start: usize) {
        let label = self.model.play_label(self.tab);
        self.play_labeled(ids, start, label);
    }

    fn play_labeled(&mut self, ids: Vec<music_core::TrackId>, start: usize, label: String) {
        self.context_label = label;
        self.playback.run(move |b| drop(b.play_context(ids, start)));
    }

    /// The song menu for the list in front, as the selection is now.
    fn song_menu(&mut self) -> crate::ui::menu::SongMenu {
        let selected = self.model.list(self.tab).map_or(0, |list| list.selected_ids().len());
        let in_playlist = self.model.playlist_page().is_some();
        let playlists = self.model.add_to_playlist_items().into_iter().skip(1).collect();
        crate::ui::menu::SongMenu { selected, scanning: self.model.scanning(), playlists, in_playlist }
    }

    /// A song menu's choice, for the selection in the list in front (`row`: the right-clicked one).
    fn song_choice(&mut self, ctx: &egui::Context, choice: crate::ui::menu::Choice, row: usize) {
        use crate::ui::menu::Choice;
        let Some(list) = self.model.list(self.tab) else { return };
        let ids = list.selected_ids();
        let request = list.play_request(row);
        let generation = self.model.generation();
        let title = ids.first().and_then(|&id| self.model.track(id)).map(|t| t.title.clone()).unwrap_or_default();
        let count = ids.len();
        match choice {
            Choice::Play => {
                if let Some((ids, start)) = request {
                    self.play_list(ids, start);
                }
            }
            Choice::PlayNext => self.jobs.run_free(ctx, move |b| match b.play_next(ids) {
                Ok(()) => crate::jobs::Done::toast(crate::model::queued_message("Playing next", count, &title)),
                Err(error) => crate::jobs::Done::toast(error),
            }),
            Choice::AddToQueue => self.jobs.run_free(ctx, move |b| match b.add_to_queue(ids) {
                Ok(()) => crate::jobs::Done::toast(crate::model::queued_message("Added to queue", count, &title)),
                Err(error) => crate::jobs::Done::toast(error),
            }),
            Choice::NewPlaylist => self.name_dialog = Some(crate::ui::dialogs::NameDialog::new(crate::ui::dialogs::NameFor::New { ids, generation })),
            Choice::AddTo(name) => self.add_to_playlist(ctx, name, ids, generation),
            Choice::Edit => self.open_edit(ctx, ids, generation),
            Choice::RemoveFromPlaylist => self.remove_from_playlist(ctx),
            _ => {}
        }
    }

    /// A group menu's choice (main.js groupMenu).
    fn group_choice(&mut self, ctx: &egui::Context, choice: crate::ui::menu::Choice, group: crate::model::PageGroup) {
        use crate::model::PageGroup;
        use crate::ui::menu::Choice;
        let generation = self.model.generation();
        let ids = group.track_ids().to_vec();
        match choice {
            Choice::Play => self.play_labeled(ids, 0, format!("Next from {}", group.title())),
            Choice::NewPlaylist => self.name_dialog = Some(crate::ui::dialogs::NameDialog::new(crate::ui::dialogs::NameFor::New { ids, generation })),
            Choice::AddTo(name) => self.add_to_playlist(ctx, name, ids, generation),
            Choice::ChangePhoto => self.change_photo(ctx, &group, None),
            Choice::RemovePhoto => {
                let album = matches!(group, PageGroup::Album(_));
                let targets: Vec<_> = if album {
                    vec![self.model.photo_target(&group, generation, None)]
                } else {
                    // Every spelling's photo goes, so an older one doesn't show up in its place.
                    let names = self.model.photo_names(&group);
                    if names.is_empty() { vec![self.model.photo_target(&group, generation, None)] } else { names.iter().map(|n| self.model.photo_target(&group, generation, Some(n))).collect() }
                };
                let songs = music_backend::view::text::format_count(ids.len(), "song", "songs");
                // An album's photo is written into its songs: its toast stays until that's done.
                let lasting = self.toasts.key();
                if album {
                    self.toasts.show_lasting(lasting, &format!("Removing the photo from {songs}…"));
                    self.writes += 1;
                }
                self.jobs.run_free(ctx, move |b| {
                    let mut last = None;
                    for target in targets {
                        last = Some(b.remove_photo(target));
                    }
                    let mut done = match last {
                        Some(Err(error)) => crate::jobs::Done::toast(error),
                        Some(Ok(report)) if album => album_photo_done(&report, "Removed the photo from"),
                        _ => crate::jobs::Done::default(),
                    };
                    if album {
                        done.writing = Some(false);
                        done.closes = Some(lasting);
                    }
                    done
                });
            }
            Choice::Rename => {
                if let PageGroup::Playlist(g) = &group {
                    self.name_dialog = Some(crate::ui::dialogs::NameDialog::new(crate::ui::dialogs::NameFor::Rename(g.name.clone())));
                }
            }
            Choice::Delete => {
                if let PageGroup::Playlist(g) = &group {
                    self.confirm = Some(crate::ui::dialogs::ConfirmDialog::delete(&g.name));
                }
            }
            _ => {}
        }
    }

    /// Add songs (from scan `generation`) to the playlist `name`; the toast says how many.
    fn add_to_playlist(&mut self, ctx: &egui::Context, name: String, ids: Vec<music_core::TrackId>, generation: u64) {
        self.jobs.run_free(ctx, move |b| match b.add_to_playlist(name.clone(), ids, generation) {
            Ok(report) => crate::jobs::Done {
                toast: Some(music_backend::view::playlists::added_message(&name, report.added, report.skipped)),
                playlists: Some(report.playlists),
                ..Default::default()
            },
            Err(error) => crate::jobs::Done::toast(error),
        });
    }

    /// Change photo…: pick an image (or use `path`, a dropped file), then save it as the group's photo.
    fn change_photo(&mut self, ctx: &egui::Context, group: &crate::model::PageGroup, path: Option<std::path::PathBuf>) {
        let album = matches!(group, crate::model::PageGroup::Album(_));
        let target = self.model.photo_target(group, self.model.generation(), None);
        let songs = music_backend::view::text::format_count(group.track_ids().len(), "song", "songs");
        let notify = self.jobs.notifier(ctx);
        // An album's photo is written into its songs: its toast stays until that's done.
        let lasting = self.toasts.key();
        self.jobs.run_free(ctx, move |b| {
            let picked = path.or_else(|| rfd::FileDialog::new().add_filter("Images", &["jpg", "jpeg", "png", "webp", "gif", "bmp"]).pick_file());
            let Some(path) = picked else { return crate::jobs::Done::default() };
            if album {
                notify.send(crate::jobs::Done { writing: Some(true), lasting: Some((lasting, format!("Saving the photo into {songs}…"))), ..Default::default() });
            }
            let mut done = match b.set_photo(target, path.display().to_string()) {
                Err(error) => crate::jobs::Done::toast(error),
                Ok(report) if album => album_photo_done(&report, "Saved the photo in"),
                Ok(_) => crate::jobs::Done::default(),
            };
            if album {
                done.writing = Some(false);
                done.closes = Some(lasting);
            }
            done
        });
    }

    /// Open Settings, showing what's saved now (main.js openSettings).
    fn open_settings(&mut self) {
        let Ok(settings) = self.backend.get_settings() else { return };
        let aliases = self.backend.get_aliases().len();
        self.settings = Some(crate::prefs::Prefs { settings, aliases, genres_missing: self.model.songs_without_genre(), busy: self.model.scanning() || self.writes > 0, look_again: None });
        self.channel.set_settings_open(true);
    }

    /// The Settings dialog, and its choices applied at once and saved (main.js choose*).
    fn settings_dialog(&mut self, ctx: &egui::Context, t: &crate::theme::Tokens) {
        use crate::ui::settings::Change;
        use crate::jobs::Done;
        let Some(prefs) = &mut self.settings else { return };
        // Find genres waits for a scan (settings.js keeps the row current while open; the count
        // is made again when the library changes).
        prefs.busy = self.model.scanning() || self.writes > 0;
        let dark = self.theme.is_some_and(|(_, dark)| dark);
        let own = crate::theme::tokens_of(music_backend::settings::Appearance { accent: music_backend::settings::Accent::Own, ..prefs.settings.appearance }, dark);
        let changes = crate::ui::settings::show(ctx, t, prefs, dark, (own.accent, own.on_accent));
        for change in changes {
            let Some(prefs) = &mut self.settings else { return };
            match change {
                Change::Close => {
                    self.settings = None;
                    self.channel.set_settings_open(false);
                }
                Change::Appearance(appearance) => {
                    // Shown at once, then saved.
                    prefs.settings.appearance = appearance;
                    self.appearance = appearance;
                    self.jobs.run_free(ctx, move |b| match b.save_appearance(appearance) {
                        Ok(_) => Done::default(),
                        Err(_) => Done::toast("Couldn't save the appearance"),
                    });
                }
                Change::Language(language) => {
                    let before = prefs.settings.language;
                    prefs.settings.language = language;
                    self.language = language;
                    self.model.set_language(resolve_language(language, &system_languages()));
                    // A failed save puts the language back (main.js chooseLanguage).
                    self.jobs.run_free(ctx, move |b| match b.set_language(language) {
                        Ok(_) => Done::default(),
                        Err(_) => Done { language_back: Some((language, before)), ..Done::toast("Couldn't save the Language setting") },
                    });
                }
                Change::View(tab, view) => {
                    match tab {
                        "albums" => self.views.albums = view,
                        "artists" => self.views.artists = view,
                        "genres" => self.views.genres = view,
                        _ => self.views.playlists = view,
                    }
                    prefs.settings.views = self.views.clone();
                    self.jobs.run_free(ctx, move |b| match b.set_view(tab.to_string(), view) {
                        Ok(_) => Done::default(),
                        Err(error) => Done::toast(error),
                    });
                }
                Change::Lossless(on) => {
                    prefs.settings.lossless = on;
                    self.lossless = on && prefs.settings.lossless_available;
                    self.jobs.run_free(ctx, move |b| match b.set_lossless(on) {
                        Ok(_) => Done::default(),
                        Err(_) => Done::toast("Couldn't save the Lossless setting"),
                    });
                }
                Change::LyricsOnline(on) => {
                    prefs.settings.lyrics_online = on;
                    // Turned on: the playing song's lyrics are looked up, once the backend has the setting.
                    self.jobs.run_free(ctx, move |b| {
                        let mut done = match b.set_lyrics_online(on) {
                            Ok(_) => Done::default(),
                            Err(_) => Done::toast("Couldn't save the Lyrics setting"),
                        };
                        done.relookup = on;
                        done
                    });
                }
                Change::LyricsNetease(on) => {
                    prefs.settings.lyrics_netease = on;
                    self.jobs.run_free(ctx, move |b| match b.set_lyrics_netease(on) {
                        Ok(_) => Done::default(),
                        Err(_) => Done::toast("Couldn't save the Lyrics setting"),
                    });
                }
                Change::LyricsFiles(on) => {
                    prefs.settings.lyrics_files = on;
                    self.jobs.run_free(ctx, move |b| match b.set_lyrics_files(on) {
                        Ok(_) => Done::default(),
                        Err(_) => Done::toast("Couldn't save the Lyrics setting"),
                    });
                }
                Change::LookAgain => {
                    self.jobs.run_free(ctx, move |b| Done { look_again: Some(b.look_again_lyrics()), ..Done::default() });
                }
                Change::EditAliases => {
                    self.settings = None;
                    self.channel.set_settings_open(false);
                    self.open_aliases(None);
                }
                Change::FindGenres => {
                    self.settings = None;
                    self.channel.set_settings_open(false);
                    self.open_find_genres(ctx);
                }
            }
        }
    }

    /// The open dialogs, and what their answers do.
    fn dialogs(&mut self, ctx: &egui::Context, t: &crate::theme::Tokens) {
        use crate::ui::dialogs::{Answer, NameFor};
        if let Some(dialog) = &mut self.name_dialog {
            let backend = &self.backend;
            dialog.check(|name, renaming| backend.check_playlist_name(name.to_string(), renaming.map(str::to_string)));
            match crate::ui::dialogs::name(ctx, t, dialog) {
                Answer::Waiting => {}
                Answer::Cancel => self.name_dialog = None,
                Answer::Done => {
                    let Some(dialog) = self.name_dialog.take() else { return };
                    let Some(name) = dialog.ready() else { return };
                    match dialog.what {
                        NameFor::New { ids, generation } => self.jobs.run_free(ctx, move |b| match b.create_playlist(name.clone(), ids, generation) {
                            Ok(playlists) => {
                                // A song selected twice (on a playlist page) goes in once.
                                let added = playlists.playlists.iter().find(|p| p.name == name).map_or(0, |p| p.entries.len());
                                let toast = (added > 0).then(|| music_backend::view::playlists::added_message(&name, added, 0));
                                crate::jobs::Done { playlists: Some(playlists), toast, ..Default::default() }
                            }
                            Err(error) => crate::jobs::Done::toast(error),
                        }),
                        NameFor::Rename(old) if old != name => {
                            // Its page follows it now: the playlists may change before the answer comes.
                            self.model.follow_rename(&old, &name);
                            self.jobs.run_free(ctx, move |b| {
                                let mut done = crate::jobs::Done::playlists(b.rename_playlist(old, name));
                                done.renamed = true;
                                done
                            });
                        }
                        NameFor::Rename(_) => {}
                    }
                }
            }
        }
        if let Some(dialog) = &mut self.confirm {
            match crate::ui::dialogs::confirm(ctx, t, dialog) {
                Answer::Waiting => {}
                Answer::Cancel => self.confirm = None,
                Answer::Done => {
                    let Some(dialog) = self.confirm.take() else { return };
                    let name = dialog.playlist;
                    self.jobs.run_free(ctx, move |b| match b.delete_playlist(name.clone()) {
                        Ok(playlists) => crate::jobs::Done { playlists: Some(playlists), close: Some(name), ..Default::default() },
                        Err(error) => crate::jobs::Done::toast(error),
                    });
                }
            }
        }
    }

    /// Alt+↑/↓ on a playlist page: move the selected rows one place, while it shows in its own order.
    fn nudge(&mut self, ctx: &egui::Context, delta: isize) {
        let Some((name, revision, positions, movable)) = self.model.playlist_page() else { return };
        if !movable || positions.is_empty() {
            return;
        }
        let count = self.model.page().map_or(0, |p| p.songs.counts().1);
        let Some((to, moved)) = crate::model::nudge_plan(&positions, delta, count) else { return };
        self.jobs.run(ctx, move |b| {
            let mut done = crate::jobs::Done::playlists(b.move_in_playlist(name.clone(), positions, to, revision));
            if done.playlists.is_some() {
                done.select = Some((name, moved));
            }
            done
        });
    }

    /// The selected rows dragged into `gap` on a playlist page: they move there and stay selected.
    fn drop_rows(&mut self, ctx: &egui::Context, gap: usize) {
        let Some((name, revision, positions, movable)) = self.model.playlist_page() else { return };
        if !movable {
            return;
        }
        let Some((to, moved)) = crate::model::drop_plan(&positions, gap) else { return };
        self.jobs.run(ctx, move |b| {
            let mut done = crate::jobs::Done::playlists(b.move_in_playlist(name.clone(), positions, to, revision));
            if done.playlists.is_some() {
                done.select = Some((name, moved));
            }
            done
        });
    }

    /// The player's song was clicked: the Songs list shows it, selected (main.js onReveal).
    fn reveal_playing(&mut self) {
        let Some(id) = self.player.as_ref().and_then(|p| p.current) else { return };
        if self.tab != Tab::Songs || self.model.page_open() {
            self.set_tab(Tab::Songs);
        }
        if let Some(row) = self.model.reveal(id) {
            self.scroll_to = Some(row);
        }
    }

    /// Delete on a playlist page: take the selected rows out.
    fn remove_from_playlist(&mut self, ctx: &egui::Context) {
        let Some((name, revision, positions, _)) = self.model.playlist_page() else { return };
        if positions.is_empty() {
            return;
        }
        self.jobs.run(ctx, move |b| crate::jobs::Done::playlists(b.remove_from_playlist(name, positions, revision)));
    }

    /// Apply the changes that finished (jobs.rs).
    fn take_jobs(&mut self, ctx: &egui::Context) {
        for done in self.jobs.take() {
            if done.renamed {
                self.model.rename_done();
            }
            if let Some(name) = &done.close
                && self.model.page_is_playlist(name)
            {
                self.model.close_page();
            }
            if let Some(playlists) = done.playlists {
                self.set_playlists(ctx, playlists);
            } else if done.reload
                && let Ok(playlists) = self.backend.get_playlists()
            {
                self.set_playlists(ctx, playlists);
            }
            if let Some((name, keys)) = done.select {
                // The moved songs stay selected, at their new places, and in view.
                self.scroll_to = self.model.select_in_playlist(&name, &keys).or(self.scroll_to);
            }
            // Back to the language before, unless another was chosen since (its own save decides).
            if let Some((failed, before)) = done.language_back
                && self.language == failed
            {
                self.language = before;
                self.model.set_language(resolve_language(before, &system_languages()));
                if let Some(prefs) = &mut self.settings {
                    prefs.settings.language = before;
                }
            }
            if done.relookup {
                self.lyrics_for = None;
            }
            if let (Some(count), Some(prefs)) = (done.look_again, &mut self.settings) {
                prefs.look_again = Some(crate::prefs::look_again_text(Some(count)));
            }
            match done.writing {
                Some(true) => self.writes += 1,
                Some(false) => self.writes = self.writes.saturating_sub(1),
                None => {}
            }
            // The write's lasting toast goes before what it says when done (main.js writingAlbum).
            if let Some((key, text)) = &done.lasting {
                self.toasts.show_lasting(*key, text);
            }
            if let Some(key) = done.closes {
                self.toasts.close(key);
            }
            // A job that panicked can't say what it held: let go of all of it (it shouldn't happen;
            // a write in its right place ends its own way).
            if done.panicked {
                self.toasts.close_lasting();
                self.writes = 0;
                if let Some(form) = &mut self.edit {
                    form.saving = false;
                }
                if let Some(editor) = &mut self.alias_editor {
                    editor.saving = false;
                }
            }
            if let Some(text) = done.toast {
                self.show_toast(ctx, &text);
            }
            if let Some(reply) = done.reply {
                self.apply_reply(ctx, reply);
            }
        }
    }

    /// How far the playing song is, 0–1 (0 when its length isn't known), from the position last
    /// heard: it moves with the player's position events and with nothing else.
    fn progress(&self) -> f32 {
        let Some(player) = &self.player else { return 0.0 };
        let duration = player.duration_ms.unwrap_or(0);
        if duration == 0 { 0.0 } else { (player.position_ms as f32 / duration as f32).clamp(0.0, 1.0) }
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

    /// Show `text` at the bottom of the window for a few seconds (under any shown already).
    fn show_toast(&mut self, ctx: &egui::Context, text: &str) {
        self.toasts.show(text, std::time::Instant::now());
        ctx.request_repaint();
    }

    /// Do what was clicked in the lyrics.
    fn apply_lyrics(&mut self, ctx: &egui::Context, out: crate::ui::lyrics::Output) {
        if let Some(ms) = out.seek {
            self.playback.run(move |b| drop(b.seek(ms)));
        }
        if out.retry {
            self.lyrics_for = None;
        }
        if out.settings {
            self.open_settings();
        }
        if out.find {
            self.open_find_lyrics(ctx);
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

    /// The lyrics view's picture for `current`: the first of its own and its album's covers that
    /// it has (`None` inside while that one is still being read), from the covers already kept.
    fn view_cover(&mut self, ctx: &egui::Context, current: Option<music_core::TrackId>) -> Option<(music_core::TrackId, Option<egui::TextureHandle>)> {
        let id = current?;
        if self.view_covers.as_ref().is_none_or(|(of, _)| *of != id) {
            self.view_covers = Some((id, self.model.cover_ids_for(id)));
        }
        let (_, ids) = self.view_covers.as_ref()?;
        let covers = &mut self.covers;
        crate::covers::first_cover(ids, |id| covers.lookup(ctx, id))
    }

    /// Open the full-window lyrics with the sung line in view (lyrics.js openView → recenter).
    fn open_view(&mut self) {
        self.view_open = true;
        self.view_lines.recenter();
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
        if out.reveal {
            self.reveal_playing();
        }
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
        if self.writes > 0 {
            return;
        }
        let backend = self.backend.clone();
        std::thread::spawn(move || {
            if let Some(folder) = rfd::FileDialog::new().set_title("Choose music folder").pick_folder() {
                backend.open_folder(folder);
            }
        });
    }

    /// Scan the music folder again (main.js rescan-button; a failure says why).
    fn rescan(&mut self, ctx: &egui::Context) {
        if self.writes > 0 {
            return;
        }
        self.jobs.run_free(ctx, |b| match b.rescan() {
            Ok(()) => crate::jobs::Done::default(),
            Err(error) => crate::jobs::Done::toast(error),
        });
    }

    fn take_events(&mut self, ctx: &egui::Context) {
        let events: Vec<Event> = self.events.try_iter().collect();
        for event in events {
            match event {
                Event::LibraryChanged => {
                    if let Ok(library) = self.backend.get_library() {
                        self.folder = library.root_name.clone();
                        self.model.set_library(library);
                        self.covers.clear();
                        self.view_covers = None;
                        if let Some(prefs) = &mut self.settings {
                            prefs.genres_missing = self.model.songs_without_genre();
                        }
                    }
                    // The backend reads the playlists again before a new library: their songs
                    // are the new scan's (otherwise the old ids would name other songs meanwhile).
                    if let Ok(playlists) = self.backend.get_playlists() {
                        self.set_playlists(ctx, playlists);
                    }
                }
                Event::LibraryScan(p) => self.model.set_scan(p.done, p.total),
                Event::LyricsProgress(p) => {
                    if let Some(prefs) = &mut self.settings {
                        (prefs.settings.lyrics_checked, prefs.settings.lyrics_total) = (p.checked, p.total);
                    }
                }
                Event::LyricsFiles(p) => {
                    if let Some(prefs) = &mut self.settings {
                        (prefs.settings.lyrics_files_saved, prefs.settings.lyrics_files_failed) = (p.saved, p.failed);
                    }
                }
                Event::PlaylistsChanged => {
                    if let Ok(playlists) = self.backend.get_playlists() {
                        self.set_playlists(ctx, playlists);
                    }
                }
                Event::PhotosChanged => {
                    if let Ok(photos) = self.backend.get_photos() {
                        self.model.set_photos(photos);
                    }
                }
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
                // Playback couldn't go on (a file gone, the sound device lost): say why (main.js).
                Event::PlayerError(error) => self.show_toast(ctx, &error.message),
                // The song's lyrics were found or chosen: ask again.
                Event::LyricsChanged(changed) if self.lyrics_for.as_ref().and_then(Option::as_ref).is_some_and(|key| key.track() == changed.track_id) => self.lyrics_for = None,
                _ => {}
            }
        }
    }
}

impl MusicApp {
    /// The top bar: the folder, the tabs (unless a look shows them elsewhere), search, the status line.
    fn top_bar(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, show_tabs: bool) {
        let status = self.model.status_line(self.tab);
        let focus = std::mem::take(&mut self.focus_search);
        let folder_tip = crate::model::folder_tip(self.model.root());
        let writing = self.writes > 0;
        let can_rescan = self.model.root().is_some() && !writing;
        let shown = crate::ui::topbar::Bar { folder: self.folder.as_deref(), folder_tip: &folder_tip, can_rescan, tab: self.tab, page: self.model.page_open(), query: self.model.search_text(self.tab), status: &status, focus_search: focus, show_tabs, writing };
        let bar = crate::ui::topbar::show(ui, t, &shown);
        if bar.choose_folder {
            self.choose_folder();
        }
        if bar.rescan {
            self.rescan(ui.ctx());
        }
        if let Some(tab) = bar.tab {
            self.set_tab(tab);
        }
        if bar.settings {
            self.open_settings();
        }
        if let Some(query) = bar.query {
            self.search(&query);
        }
    }

    fn player_bar(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, current: Option<music_core::TrackId>) {
        let line = self.model.player_line(current, self.backend.audio_error.as_deref());
        let cover = current.and_then(|id| self.covers.get(ui.ctx(), id));
        let out = crate::ui::player::show(ui, t, &line, self.player.as_ref(), cover, &mut self.drag, self.lossless);
        self.apply_player(out);
    }

    /// The library: an open page, the Songs list, or a browse tab's groups; or what it says instead.
    fn library(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, current: Option<music_core::TrackId>, offset: Option<f32>) {
        // No folder, no music in it, or the first scan: said over every tab and page (main.js
        // #empty); and on the Songs list, a search that matches nothing.
        let page = self.model.page_open();
        if let Some(empty) = self.model.empty(self.tab, page) {
            if crate::ui::empty::show(ui, &empty, t) {
                match empty.action.as_deref() {
                    Some("Clear search") => self.search(""),
                    Some(_) => self.choose_folder(),
                    None => {}
                }
            }
            return;
        }
        if page {
            self.page(ui, t, current, offset);
            return;
        }
        if self.tab != Tab::Songs {
            self.browse(ui, t);
            return;
        }
        // A page is what shows under the column heads (about 40 points; 42 under Konosuba's).
        let heads = if crate::looks::konosuba::is_konosuba(t) { 42.0 } else { 40.0 };
        self.page_rows = (((ui.available_height() - heads) / t.row_height) as usize).max(1);
        let progress = self.progress();
        let song_menu = self.song_menu();
        let mut chosen = None;
        let mut menu = |ui: &mut egui::Ui, row: usize, found: bool| {
            if let Some(choice) = crate::ui::menu::songs(ui, t, &song_menu, found) {
                chosen = Some((choice, row));
            }
        };
        let scroll_to = self.scroll_to.take();
        let covers = &mut self.covers;
        let out = crate::ui::songs::show(ui, self.model.songs(), t, current, progress, scroll_to, offset, "songs", &mut menu, &mut |ctx, id| covers.get(ctx, id));
        if let Some((ids, start)) = out.play {
            self.play_list(ids, start);
        }
        if let Some((choice, row)) = chosen {
            self.song_choice(ui.ctx(), choice, row);
        }
    }

    /// A browse tab: its groups as cards or a list (Settings' views).
    fn browse(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens) {
        use music_backend::settings::View;
        let tab = self.tab;
        let view = match tab {
            Tab::Albums => self.views.albums,
            Tab::Artists => self.views.artists,
            Tab::Genres => self.views.genres,
            _ => self.views.playlists,
        };
        let entries = self.model.entries(tab);
        let empty = self.model.group_empty(tab);
        let mut source = Source { covers: &mut self.covers, photos: &mut self.photos, kind: photo_kind(tab), version: self.model.photos().1 };
        let model = &self.model;
        // The group as it was when right-clicked: a scan meanwhile may put another at its place.
        let held = self.menu_group.clone();
        let mut chosen = None;
        let mut menu = |ui: &mut egui::Ui, index: usize| {
            let Some(group) = held.clone().filter(|(i, _)| *i == index).map(|(_, g)| g).or_else(|| model.group_at(tab, index)) else { return };
            if let Some(choice) = crate::ui::menu::group(ui, t, &model.group_menu(&group)) {
                chosen = Some((choice, group));
            }
        };
        let out = crate::ui::browse::show(ui, t, &entries, view == View::List, &empty, tab == Tab::Playlists, tab == Tab::Albums, tab == Tab::Genres, &mut source, &mut menu);
        if let Some(index) = out.open {
            self.model.open_page(tab, index);
            self.scroll_to = Some(0);
        }
        if let Some(index) = out.right_clicked {
            self.menu_group = self.model.group_at(tab, index).map(|g| (index, g));
        }
        if out.new_playlist {
            let generation = self.model.generation();
            self.name_dialog = Some(crate::ui::dialogs::NameDialog::new(crate::ui::dialogs::NameFor::New { ids: Vec::new(), generation }));
        }
        if let Some((choice, group)) = chosen {
            self.group_choice(ui.ctx(), choice, group);
        }
    }

    /// An open page: its header, then its songs.
    fn page(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens, current: Option<music_core::TrackId>, offset: Option<f32>) {
        let (Some((title, subtitle, meta)), Some(picture)) = (self.model.page_lines(), self.model.page_picture()) else { return };
        let kind = match &self.model.page().map(|p| p.group.clone()) {
            Some(crate::model::PageGroup::Genre(_)) => music_core::artwork::PhotoKind::Genre,
            Some(crate::model::PageGroup::Playlist(_)) => music_core::artwork::PhotoKind::Playlist,
            _ => music_core::artwork::PhotoKind::Artist,
        };
        let Some(group) = self.model.page_group() else { return };
        // An image file dragged over the picture can be dropped there (where the system gives
        // dropped files: not on Wayland).
        let dragging = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        let pointer = ui.ctx().input(|i| i.pointer.latest_pos());
        let over = |rect: Option<egui::Rect>| rect.zip(pointer).is_some_and(|(r, p)| r.contains(p));
        let header = crate::ui::page::Header { title: &title, subtitle: subtitle.as_deref(), meta: &meta, picture: &picture, drop_target: dragging && over(self.picture_rect) };
        let mut source = Source { covers: &mut self.covers, photos: &mut self.photos, kind, version: self.model.photos().1 };
        let group_menu = crate::ui::menu::GroupMenu { page: true, ..self.model.group_menu(&group) };
        let mut chosen = None;
        let mut menu = |ui: &mut egui::Ui| {
            if let Some(choice) = crate::ui::menu::group(ui, t, &group_menu) {
                chosen = Some(choice);
            }
        };
        let head = crate::ui::page::show(ui, t, &header, &mut source, &mut menu);
        self.picture_rect = head.picture;
        if let Some(choice) = chosen {
            self.group_choice(ui.ctx(), choice, group.clone());
        }
        let dropped = ui.ctx().input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(path) = dropped.filter(|_| over(head.picture)) {
            self.change_photo(ui.ctx(), &group, Some(path));
        }
        if head.back {
            self.model.close_page();
            return;
        }
        let tab = self.tab;
        let ids = self.model.list(tab).map(|list| list.ids()).unwrap_or_default();
        if head.play && !ids.is_empty() {
            self.play_list(ids, 0);
        } else if head.shuffle && !ids.is_empty() {
            let start = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as usize) % ids.len();
            self.playback.run(|b| drop(b.set_shuffle(true)));
            self.play_list(ids, start);
        }
        ui.add_space(4.0);
        let scroll_to = self.scroll_to.take();
        let song_menu = self.song_menu();
        let mut chosen = None;
        let mut menu = |ui: &mut egui::Ui, row: usize, found: bool| {
            if let Some(choice) = crate::ui::menu::songs(ui, t, &song_menu, found) {
                chosen = Some((choice, row));
            }
        };
        let progress = self.progress();
        let covers = &mut self.covers;
        let mut cover = |ctx: &egui::Context, id| covers.get(ctx, id);
        let Some(page) = self.model.page() else { return };
        let out = match &mut page.songs {
            crate::model::PageSongs::Songs(list) => crate::ui::songs::show(ui, list, t, current, progress, scroll_to, offset, "page", &mut menu, &mut cover),
            crate::model::PageSongs::Playlist(list) => crate::ui::songs::show(ui, list, t, current, progress, scroll_to, offset, "page", &mut menu, &mut cover),
        };
        if let Some((ids, start)) = out.play {
            self.play_list(ids, start);
        }
        if let Some(row) = out.scroll_to {
            self.scroll_to = Some(row);
        }
        if let Some(gap) = out.drop {
            self.drop_rows(ui.ctx(), gap);
        }
        if let Some((choice, row)) = chosen {
            self.song_choice(ui.ctx(), choice, row);
        }
    }

    /// The toast and the perf numbers, over everything.
    fn draw_overlays(&mut self, ui: &mut egui::Ui, tokens: &crate::theme::Tokens) {
        // The toasts stacked 8 apart, the newest at the bottom, 96 above the window's foot
        // (styles.css .toasts); the window wakes only when one's time is up.
        let now = std::time::Instant::now();
        if let Some(next) = self.toasts.expire(now) {
            ui.ctx().request_repaint_after(next.saturating_duration_since(now));
        }
        let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("toasts")));
        let viewport = ui.ctx().viewport_rect();
        let mut bottom = viewport.bottom() - 96.0;
        for toast in self.toasts.shown().iter().rev() {
            let galley = painter.layout_no_wrap(toast.text.clone(), egui::FontId::proportional(14.0), tokens.on_accent);
            let size = galley.size() + egui::vec2(28.0, 16.0);
            let rect = egui::Rect::from_min_size(egui::pos2(viewport.center().x - size.x / 2.0, bottom - size.y), size);
            painter.rect_filled(rect, 999.0, tokens.accent);
            painter.galley(rect.center() - galley.size() / 2.0, galley, tokens.on_accent);
            bottom = rect.top() - 8.0;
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
        let (title, artist, album) = self.panel_names(current);
        let cover = current.and_then(|id| self.covers.get(ui.ctx(), id));
        let names = crate::ui::panel::Names { title: &title, artist: &artist, album: &album };
        let top = crate::ui::panel::top(ui, t, cover.as_ref(), &names, self.panel_tab, current.is_some());
        self.apply_panel_top(ui.ctx(), top);
        self.panel_body(ui, t);
    }

    /// The playing song's title, artist and album (no title when nothing plays).
    fn panel_names(&self, current: Option<music_core::TrackId>) -> (String, String, String) {
        self.model.panel_names(current)
    }

    fn apply_panel_top(&mut self, ctx: &egui::Context, top: crate::ui::panel::Output) {
        if top.open_view {
            self.open_view();
        }
        if top.find_lyrics {
            self.open_find_lyrics(ctx);
        }
        if let Some(tab) = top.tab {
            self.set_panel_tab(tab);
            self.panel_lines.recenter();
        }
    }

    /// The panel's chosen tab: Up next or the lyrics.
    fn panel_body(&mut self, ui: &mut egui::Ui, t: &crate::theme::Tokens) {
        use music_backend::settings::PanelTab;
        // Deck B's cue list is padded 0 8 8 (dj.css .upnext-list, wide).
        let margin = if crate::looks::dj::in_booth(t, ui.ctx()) { egui::Margin { left: 8, right: 8, top: 0, bottom: 0 } } else { egui::Margin::symmetric(10, 4) };
        let inner = egui::Frame::new().inner_margin(margin);
        inner.show(ui, |ui| match self.panel_tab {
            PanelTab::UpNext => {
                let rows = crate::nowplaying::up_next_rows(self.player.as_ref(), &self.context_label);
                let out = crate::ui::upnext::show(ui, t, &self.model, &rows);
                self.apply_up_next(out);
            }
            PanelTab::Lyrics => {
                let position = self.position_now();
                let size = match t.look {
                    music_backend::settings::Look::Vinyl => &crate::looks::vinyl::PANEL_LYRICS,
                    music_backend::settings::Look::Bluearchive => &crate::looks::bluearchive::PANEL_LYRICS,
                    _ => &crate::ui::lyrics::PANEL,
                };
                let out = crate::ui::lyrics::show(ui, t, &self.lyrics.shown, position, &mut self.panel_lines, size, "panel-lyrics");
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
        self.take_events(ctx);
        self.take_jobs(ctx);
        // --dialog: once the playlists are read.
        if let Some(which) = self.args.dialog.clone() {
            use crate::ui::dialogs::{ConfirmDialog, NameDialog, NameFor};
            let first = self.model.add_to_playlist_items().into_iter().nth(1);
            let generation = self.model.generation();
            match (which.as_str(), first) {
                ("settings", _) => self.open_settings(),
                ("new", _) => self.name_dialog = Some(NameDialog::new(NameFor::New { ids: Vec::new(), generation })),
                ("rename", Some(name)) => self.name_dialog = Some(NameDialog::new(NameFor::Rename(name))),
                ("delete", Some(name)) => self.confirm = Some(ConfirmDialog::delete(&name)),
                ("lyrics" | "lyrics-own" | "lyrics-sync", _) if self.player.as_ref().is_some_and(|p| p.current.is_some()) => {
                    self.open_find_lyrics(ctx);
                    if let Some(find) = &mut self.find_lyrics
                        && which != "lyrics"
                    {
                        find.show_own(true);
                        find.file_read("[ar:Ada Lin]\n[00:01.20]Morning comes over the field\n[00:04.50]and the birds\nwake up one by one\n\nI stay a while".into());
                        if which == "lyrics-sync" {
                            find.open_sync();
                            if let Some(sync) = find.sync_mut() {
                                sync.tap(1200);
                                sync.tap(4500);
                            }
                        }
                    }
                }
                ("aliases", _) => self.open_aliases(None),
                ("genres", _) if !self.model.visible().is_empty() => self.open_find_genres(ctx),
                ("edit" | "edit2", _) if !self.model.visible().is_empty() => {
                    let count = if which == "edit2" { 2 } else { 1 };
                    let ids = self.model.tracks().iter().take(count).map(|t| t.id).collect();
                    self.open_edit(ctx, ids, generation);
                }
                _ => {}
            }
            if self.dialog_open() || which == "new" {
                self.args.dialog = None;
            }
        }
        // --page: once the library has that group.
        if let Some(index) = self.args.page
            && self.model.group_counts(self.tab).1 > index
        {
            self.args.page = None;
            self.model.open_page(self.tab, index);
        }
        if self.args.play && !self.model.visible().is_empty() {
            self.args.play = false;
            if let Some((ids, start)) = self.model.play_request(0) {
                self.play_list(ids, start);
            }
        }
        // The playing song's lyrics, asked for when the song or its tags change.
        let current = self.player.as_ref().and_then(|p| p.current);
        let song = current.and_then(|id| self.model.track(id));
        let tags = song.map(|s| &s.track);
        if crate::nowplaying::lyrics_wanted(&self.lyrics_for, current, tags) {
            self.lyrics_for = Some(current.map(|id| crate::nowplaying::LyricsKey::of(id, tags)));
            self.lyrics.request(current, &self.backend, ctx);
        }
        self.lyrics.take();
        // The OS media controls show the song's names as this window does, told when they change
        // (off the UI thread: telling them waits on the player).
        if let Some(id) = current
            && let Some(names) = crate::nowplaying::shown_names_to_send(self.shown_names.as_ref(), id, self.model.track(id))
        {
            self.shown_names = Some(names.clone());
            self.playback.run(move |b| b.set_shown_names(names.track_id, names.title, names.artist, names.album));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.stats.frame(std::time::Instant::now());
        if !self.placed {
            self.bring_on_screen(ui.ctx(), frame);
        }
        // The size from the window's area in points (Wayland gives no inner rect); the position
        // only where the system tells it. Maximized, the place before is kept to go back to.
        let (now, maximized) = ui.ctx().input(|i| {
            let size = i.viewport_rect().size();
            let outer = i.viewport().outer_rect;
            let now = (size.x > 0.0 && size.y > 0.0).then(|| music_backend::settings::WindowPlace {
                width: size.x,
                height: size.y,
                x: outer.map(|r| r.min.x),
                y: outer.map(|r| r.min.y),
                maximized: false,
            });
            (now, i.viewport().maximized.unwrap_or(false))
        });
        self.place = crate::place::kept(self.place, now, maximized);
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
        let viewport = ui.ctx().viewport_rect();
        // Behind everything: Glass's gradient and the playing cover, blurred, under its veil (also
        // the lyrics view's background).
        // Studio's teleprompter stands in a dark room: no cover behind it.
        // Vinyl's lyrics view on the plinth is walnut, with no cover behind it either.
        let room = crate::looks::vinyl::in_room_at(&tokens, viewport.width());
        // Neon's club is on its wall, the lyrics view too: no cover behind it.
        let club = crate::looks::neon::in_club_at(&tokens, viewport.size());
        // Future's bridge: the lyrics view is a readout on the grid, no cover behind it.
        let bridge = crate::looks::future::in_bridge_at(&tokens, viewport.size());
        // DJ's booth: the lyrics view is a booth display, black, no cover behind it.
        let booth = crate::looks::dj::in_booth_at(&tokens, viewport.size());
        // Konosuba's guild: the lyrics view is a scroll on the oak, no cover behind it.
        let guild = crate::looks::konosuba::in_guild_at(&tokens, viewport.size());
        let wants_cover = tokens.glass.is_some() || (self.view_open && tokens.look != music_backend::settings::Look::Studio && !room && !club && !bridge && !booth && !guild);
        // The lyrics view's picture, and the cover blurred behind it: the song's own, else one of
        // its album's (main.js coverIdsFor).
        let view_cover = if self.view_open { self.view_cover(ui.ctx(), current) } else { None };
        let blurred = if self.view_open { view_cover.as_ref().map(|(id, _)| *id) } else { current };
        let cover_backdrop = if wants_cover { self.backdrop.backdrop(ui.ctx(), &self.backend, blurred) } else { None };
        let mut fills = (tokens.bg, tokens.surface);
        if tokens.look == music_backend::settings::Look::Vinyl {
            // A faint paper grain behind everything (vinyl.css body).
            ui.painter().rect_filled(viewport, 0.0, tokens.bg);
            crate::looks::vinyl::paint_grain(ui, viewport, &crate::looks::vinyl::room(tokens.dark));
            fills.0 = egui::Color32::TRANSPARENT;
        }
        if tokens.look == music_backend::settings::Look::Future {
            // The faint grid behind everything (future.css body, every width).
            ui.painter().rect_filled(viewport, 0.0, tokens.bg);
            crate::looks::future::paint_grid(ui.painter(), viewport, crate::looks::future::colors(&tokens).grid);
            fills.0 = egui::Color32::TRANSPARENT;
        }
        if tokens.look == music_backend::settings::Look::Bluearchive {
            // The sky with its clouds behind everything (bluearchive.css body, every width).
            crate::looks::bluearchive::paint_sky(ui, viewport, &crate::looks::bluearchive::colors(&tokens));
            fills.0 = egui::Color32::TRANSPARENT;
        }
        if club {
            // The brick wall at night, white tile by day (neon.css body, wide).
            crate::looks::neon::paint_wall(ui, viewport, tokens.dark);
        }
        if let Some(glass) = tokens.glass {
            paint_gradient(ui.painter(), viewport, glass.gradient);
            if let Some(texture) = &cover_backdrop {
                ui.painter().image(texture.id(), viewport, cover_uv(texture.size_vec2(), viewport.size()), egui::Color32::WHITE);
                ui.painter().rect_filled(viewport, 0.0, glass.veil);
            }
            fills = (egui::Color32::TRANSPARENT, glass.pane);
        }
        if self.view_open {
            self.console(ui, &tokens, fills.1, current);
            let cover = view_cover.and_then(|(_, cover)| cover);
            let song = current.and_then(|id| self.model.track(id));
            let (title, artist) = song.map_or((String::new(), String::new()), |s| (s.title.clone(), s.artist.clone().unwrap_or_else(|| "Unknown artist".into())));
            let position = self.position_now();
            let view = egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
                let song = crate::ui::view::Song { title: &title, artist: &artist, cover: cover.as_ref() };
                crate::ui::view::show(ui, &tokens, &song, cover_backdrop.as_ref(), &self.lyrics.shown, position, &mut self.view_lines)
            });
            let out = view.inner;
            if out.close {
                self.view_open = false;
            }
            self.apply_lyrics(ui.ctx(), out.lyrics);
        } else {
            self.arrange(ui, &tokens, fills, current, offset);
        }
        self.wake_for_next_line(ui.ctx());
        self.dialogs(ui.ctx(), &tokens);
        self.settings_dialog(ui.ctx(), &tokens);
        self.more_dialogs(ui.ctx(), &tokens);
        self.draw_overlays(ui, &tokens);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        backend::lock(&self.backend.settings).panel_tab = self.panel_tab;
        // The tab shown, for next time (a tab asked for with --tab isn't kept).
        if self.args.tab.is_none() {
            backend::lock(&self.backend.settings).library_tab = self.tab.setting();
        }
        if self.args.seconds.is_some() {
            println!("{}", self.stats.summary(std::time::Instant::now()));
        }
        // A window opened at a size asked for (--size) doesn't keep it.
        if let Some(place) = self.place.filter(|_| self.args.size.is_none()) {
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

/// The look `--look` names ("vinyl", "bluearchive", "Blue Archive").
fn look_named(name: &str) -> Option<music_backend::settings::Look> {
    let name = name.replace(' ', "");
    crate::prefs::LOOKS.iter().find(|(_, n)| n.replace(' ', "").eq_ignore_ascii_case(&name)).map(|(look, _)| *look)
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

/// What an album photo change says (main.js savePhoto, removePhoto): a toast, or the report
/// dialog when songs couldn't be saved. The write is over either way.
fn album_photo_done(report: &music_backend::backend::EditReport, done: &str) -> crate::jobs::Done {
    use music_backend::view::text::format_count;
    let mut answer = if !report.failed.is_empty() {
        let lines = music_backend::view::messages::problem_lines(report);
        crate::jobs::Done::reply(crate::jobs::Reply::Report { title: "Some songs couldn't be saved".into(), lines })
    } else if report.updated == 0 && done.starts_with("Removed") {
        crate::jobs::Done::toast("These songs have no photo of their own")
    } else {
        crate::jobs::Done::toast(format!("{done} {}", format_count(report.updated, "song", "songs")))
    };
    answer.writing = Some(false);
    answer
}

/// Where a browse tab's pictures come from: covers, and the tab's kind of photo.
struct Source<'a> {
    covers: &'a mut crate::covers::Covers,
    photos: &'a mut crate::photos::Photos,
    kind: music_core::artwork::PhotoKind,
    version: u64,
}

impl crate::ui::browse::Pictures for Source<'_> {
    fn cover(&mut self, ctx: &egui::Context, id: music_core::TrackId) -> Option<egui::TextureHandle> {
        self.covers.get(ctx, id)
    }
    fn photo(&mut self, ctx: &egui::Context, key: &str) -> Option<egui::TextureHandle> {
        self.photos.get(ctx, self.kind, key, self.version)
    }
}

/// The kind of photo a tab's groups have (albums have covers only).
fn photo_kind(tab: Tab) -> music_core::artwork::PhotoKind {
    use music_core::artwork::PhotoKind;
    match tab {
        Tab::Genres => PhotoKind::Genre,
        Tab::Playlists => PhotoKind::Playlist,
        _ => PhotoKind::Artist,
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

/// Glass's background (CSS linear-gradient(135deg, a, b, c)): `a` at the top left, `c` at the
/// bottom right, `b` across the middle.
fn paint_gradient(painter: &egui::Painter, rect: egui::Rect, colors: [egui::Color32; 3]) {
    let mut mesh = egui::Mesh::default();
    let [a, b, c] = colors;
    for (pos, color) in [(rect.left_top(), a), (rect.right_top(), b), (rect.right_bottom(), c), (rect.left_bottom(), b)] {
        mesh.colored_vertex(pos, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}
