//! The Settings dialog (index.html #settings-dialog, settings.js): each choice
//! is reported as it's made; the app applies and saves it. Scrolls on short
//! windows; Esc, Close or a click outside closes it.

use eframe::egui::{self, Color32, RichText};
use music_backend::settings::{Appearance, ColorMode, Language, Look, View, Views};

use crate::prefs::{ACCENTS, CHARACTERS, Horizon, LOOKS, Prefs, Preview, aliases_text, genres_text, lyrics_files_text, lyrics_progress_text, match_system_label, preview, swatch};
use crate::theme::Tokens;

/// A choice made in the dialog.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Appearance(Appearance),
    Language(Language),
    /// A browse tab ("albums", …) shown as cards or a list.
    View(&'static str, View),
    Lossless(bool),
    LyricsOnline(bool),
    LyricsNetease(bool),
    LyricsFiles(bool),
    LookAgain,
    EditAliases,
    FindGenres,
    Close,
}

fn heading(ui: &mut egui::Ui, t: &Tokens, text: &str) {
    ui.add_space(18.0);
    ui.label(RichText::new(text).size(12.5).strong().color(t.muted));
    ui.add_space(4.0);
}

/// A row's top rule (styles.css .setting-row's border-top).
fn rule(ui: &mut egui::Ui, t: &Tokens) {
    let y = ui.cursor().top();
    ui.painter().hline(ui.max_rect().x_range(), y, egui::Stroke::new(1.0, t.line));
    ui.add_space(8.0);
}

fn help(ui: &mut egui::Ui, t: &Tokens, text: &str) {
    if !text.is_empty() {
        ui.add(egui::Label::new(RichText::new(text).size(12.5).color(t.muted)).wrap());
    }
}

/// A row of radio choices with its label on the left (styles.css .view-choice).
fn choices<T: PartialEq + Copy>(ui: &mut egui::Ui, t: &Tokens, label: &str, options: &[(T, &str)], current: T) -> Option<T> {
    rule(ui, t);
    let mut chosen = None;
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for (value, name) in options.iter().rev() {
                // Blue Archive's checkmarks are green (#settings-dialog input[type=radio]).
                let radio = if crate::looks::bluearchive::is_bluearchive(t) { crate::looks::bluearchive::radio(ui, t, current == *value, name) } else { ui.radio(current == *value, *name) };
                if radio.clicked() && current != *value {
                    chosen = Some(*value);
                }
            }
        });
    });
    ui.add_space(8.0);
    chosen
}

/// A switch row: the label and its switch, the help under them.
fn switch(ui: &mut egui::Ui, t: &Tokens, label: &str, on: bool, enabled: bool, helps: &[&str]) -> Option<bool> {
    rule(ui, t);
    let mut changed = None;
    ui.horizontal(|ui| {
        ui.add_enabled(enabled, egui::Label::new(label));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut value = on;
            if ui.add_enabled(enabled, egui::Checkbox::without_text(&mut value)).changed() {
                changed = Some(value);
            }
        });
    });
    for text in helps {
        help(ui, t, text);
    }
    ui.add_space(4.0);
    changed
}

/// A row with a button on the right (Edit aliases…, Look again…, Find genres…).
fn button_row(ui: &mut egui::Ui, t: &Tokens, label: &str, button: &str, enabled: bool, helps: &[&str]) -> bool {
    rule(ui, t);
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let b = egui::Button::new(button).corner_radius(t.radius).min_size(egui::vec2(0.0, 32.0));
            clicked = crate::looks::future::cut_button(ui, t, b, t.raised, enabled).clicked();
        });
    });
    for text in helps {
        help(ui, t, text);
    }
    ui.add_space(4.0);
    clicked
}

/// The accent swatches: 26-point circles, the chosen one ringed (previews.css, styles.css).
fn swatches(ui: &mut egui::Ui, t: &Tokens, current: music_backend::settings::Accent, dark: bool, own: (Color32, Color32)) -> Option<music_backend::settings::Accent> {
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        // 26-point swatches 8 apart (styles.css .swatches).
        ui.spacing_mut().item_spacing.x = 8.0;
        for (accent, name) in ACCENTS {
            let (rect, response) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
            let circle = rect;
            let painter = ui.painter();
            match swatch(accent, dark) {
                Some(color) => {
                    painter.circle_filled(circle.center(), 13.0, color);
                }
                None => {
                    // The look's own: its accent on the right half, the colour on it on the left
                    // (conic-gradient from 12 o'clock, clockwise).
                    painter.circle_filled(circle.center(), 13.0, own.1);
                    let half: Vec<egui::Pos2> = (0..=16).map(|i| circle.center() + egui::Vec2::angled(-std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 16.0) * 13.0).collect();
                    painter.add(egui::Shape::convex_polygon(half, own.0, egui::Stroke::NONE));
                }
            }
            painter.circle_stroke(circle.center(), 13.0, egui::Stroke::new(1.0, Color32::from_black_alpha(30)));
            if current == accent {
                painter.circle_stroke(circle.center(), 16.0, egui::Stroke::new(2.0, t.accent));
            }
            let response = response.on_hover_text(name);
            if response.clicked() && current != accent {
                chosen = Some(accent);
            }
        }
    });
    chosen
}

/// The tile background's gradient as a texture, made once per look and colour mode.
fn gradient_texture(ctx: &egui::Context, p: &Preview) -> egui::TextureHandle {
    let id = egui::Id::unique(("look-gradient", format!("{:?}{}", p.bg, p.diagonal)));
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    let (w, h) = (96usize, 72usize);
    let pixels = (0..w * h).map(|i| crate::prefs::gradient_at(p, (i % w) as f32 + 0.5, (i / w) as f32 + 0.5, w as f32, h as f32)).collect();
    let image = egui::ColorImage::new([w, h], pixels);
    let texture = ctx.load_texture("look-gradient", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    texture
}

/// One look tile's drawing (previews.css): window, panel, title, line, play button, playback line.
pub fn paint_preview(painter: &egui::Painter, rect: egui::Rect, p: &Preview) {
    let at = |x: f32, y: f32| rect.min + egui::vec2(rect.width() * x, rect.height() * y);
    if p.bg.len() == 1 {
        painter.rect_filled(rect, 8.0, p.bg[0].1);
    } else {
        // A gradient: drawn once into a small texture (4:3, as every tile), then filling the
        // rounded window, so its corners clip as CSS's overflow: hidden does.
        let texture = gradient_texture(painter.ctx(), p);
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.add(egui::epaint::RectShape::filled(rect, 8.0, Color32::WHITE).with_texture(texture.id(), uv));
    }
    painter.rect_stroke(rect, 8.0, egui::Stroke::new(1.0, p.line), egui::StrokeKind::Inside);
    let panel = egui::Rect::from_min_max(at(0.10, 0.14), at(0.90, 0.74));
    painter.rect_filled(panel, p.radius, p.surface);
    let (title_y, line_y) = if p.meters.is_some() { (0.44, 0.58) } else { (0.24, 0.38) };
    if let Some([centre, middle, rim]) = p.meters {
        // CSS background-position: (box − image) × %, so 6% and 34% across, 8% down.
        for x in [0.06, 0.34] {
            let at = panel.min + egui::vec2(panel.width() * (1.0 - 0.24) * x, panel.height() * (1.0 - 0.30) * 0.08);
            let meter = egui::Rect::from_min_size(at, egui::vec2(panel.width() * 0.24, panel.height() * 0.30));
            painter.rect_filled(meter, 1.0, rim);
            painter.rect_filled(meter.shrink2(meter.size() * 0.18), 1.0, middle);
            painter.rect_filled(meter.shrink2(meter.size() * 0.34), 1.0, centre);
        }
    }
    painter.rect_filled(egui::Rect::from_min_size(at(0.18, title_y), egui::vec2(rect.width() * 0.44, rect.height() * 0.08)), 2.0, p.text);
    let line = egui::Rect::from_min_size(at(0.18, line_y), egui::vec2(rect.width() * if p.meters.is_some() { 0.46 } else { 0.30 }, rect.height() * 0.06));
    if p.meters.is_some() {
        // Studio's clip: the accent, faint, with a bar on its left.
        painter.rect_filled(line, 2.0, p.accent.gamma_multiply(0.22));
        painter.rect_filled(egui::Rect::from_min_size(line.min, egui::vec2(2.0, line.height())), 0.0, p.accent);
    } else {
        painter.rect_filled(line, 2.0, p.muted);
    }
    let side = rect.width() * 0.16;
    let play = egui::Rect::from_min_size(egui::pos2(rect.right() - rect.width() * 0.16 - side, rect.top() + rect.height() * 0.46), egui::vec2(side, side));
    painter.rect_filled(play, side * p.play_round, p.accent);
    let horizon = egui::Rect::from_min_size(at(0.0, 0.86), egui::vec2(rect.width(), rect.height() * 0.04));
    match &p.horizon {
        Horizon::Solid(color) => {
            painter.rect_filled(horizon, 0.0, *color);
        }
        Horizon::Dashed(color) => {
            let mut x = horizon.left();
            while x < horizon.right() {
                painter.rect_filled(egui::Rect::from_min_max(egui::pos2(x, horizon.top()), egui::pos2((x + 2.0).min(horizon.right()), horizon.bottom())), 0.0, *color);
                x += 4.0;
            }
        }
        Horizon::Thirds(colors) => {
            for (i, color) in colors.iter().enumerate() {
                let third = horizon.width() / 3.0;
                painter.rect_filled(egui::Rect::from_min_size(horizon.min + egui::vec2(third * i as f32, 0.0), egui::vec2(third, horizon.height())), 0.0, *color);
            }
        }
    }
}

/// The look tiles: five a row, the chosen one ringed and its name bold.
fn look_tiles(ui: &mut egui::Ui, t: &Tokens, current: Look, dark: bool) -> Option<Look> {
    let mut chosen = None;
    let (gap_x, gap_y, columns) = (10.0, 14.0, 5usize);
    let width = (ui.available_width() - gap_x * (columns - 1) as f32) / columns as f32;
    let tile = egui::vec2(width, width * 0.75 + 22.0);
    for row in LOOKS.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap_x;
            for (look, name) in row {
                let (rect, response) = ui.allocate_exact_size(tile, egui::Sense::click());
                let picture = egui::Rect::from_min_size(rect.min, egui::vec2(width, width * 0.75));
                paint_preview(ui.painter(), picture, &preview(*look, dark));
                let on = current == *look;
                if on {
                    ui.painter().rect_stroke(picture.expand(2.0), 10.0, egui::Stroke::new(2.0, t.accent), egui::StrokeKind::Outside);
                }
                // The chosen look's name in bold (styles.css .look-tile input:checked ~ .look-name).
                let family = if on { crate::fonts::bold() } else { egui::FontFamily::Proportional };
                let galley = ui.painter().layout_no_wrap(name.to_string(), egui::FontId::new(12.5, family), if on { t.text } else { t.muted });
                ui.painter().galley(egui::pos2(picture.center().x - galley.size().x / 2.0, picture.bottom() + 5.0), galley, t.text);
                if response.clicked() && !on {
                    chosen = Some(*look);
                }
            }
        });
        ui.add_space(gap_y);
    }
    chosen
}

const LANGUAGES: [(Language, &str); 4] = [(Language::System, "System"), (Language::En, "English"), (Language::Kr, "한국어"), (Language::Jp, "日本語")];

/// Draw the dialog; `own` is the look's own accent and the colour on it (the first swatch).
pub fn show(ctx: &egui::Context, t: &Tokens, prefs: &Prefs, dark: bool, own: (Color32, Color32)) -> Vec<Change> {
    let mut changes = Vec::new();
    let s = &prefs.settings;
    let a = s.appearance;
    let frame = egui::Frame::new().fill(t.surface).corner_radius(t.radius_dialog).inner_margin(24).stroke(egui::Stroke::new(1.0, t.line));
    let screen = ctx.content_rect();
    let width = (screen.width() - 32.0).min(640.0);
    let shown = crate::looks::future::modal(egui::Modal::new(egui::Id::unique("settings-dialog")), t, frame).show(ctx, |ui| crate::looks::future::cut_panel(ui, t, egui::Margin::same(24), |ui| {
        ui.set_width(width - 48.0);
        if crate::looks::bluearchive::is_bluearchive(t) {
            crate::looks::bluearchive::title_strip(ui, t, "Settings", egui::Margin::same(24));
        } else {
            ui.label(RichText::new("Settings").size(22.0).family(crate::fonts::record()).color(t.text));
        }
        let strip = if crate::looks::bluearchive::is_bluearchive(t) { crate::looks::bluearchive::TITLE_STRIP_EXTRA } else { 0.0 };
        egui::ScrollArea::vertical().max_height((screen.height() - 32.0 - 48.0 - 90.0 - strip).max(120.0)).auto_shrink([false, true]).show(ui, |ui| {
            // Room for the scroll bar on the right.
            ui.set_max_width(width - 48.0 - 16.0);
            heading(ui, t, "Appearance");
            let modes = [(ColorMode::System, match_system_label()), (ColorMode::Light, "Light"), (ColorMode::Dark, "Dark")];
            if let Some(mode) = choices(ui, t, "Color", &modes, a.color_mode) {
                changes.push(Change::Appearance(Appearance { color_mode: mode, ..a }));
            }
            rule(ui, t);
            ui.label("Accent");
            if let Some(accent) = swatches(ui, t, a.accent, dark, own) {
                changes.push(Change::Appearance(Appearance { accent, ..a }));
            }
            ui.add_space(8.0);
            rule(ui, t);
            ui.label("Look");
            ui.add_space(4.0);
            if let Some(look) = look_tiles(ui, t, a.look, dark) {
                changes.push(Change::Appearance(Appearance { look, ..a }));
            }
            if a.look == Look::Konosuba
                && let Some(character) = choices(ui, t, "Character", &CHARACTERS, a.character)
            {
                changes.push(Change::Appearance(Appearance { character, ..a }));
            }

            heading(ui, t, "Language & aliases");
            rule(ui, t);
            ui.horizontal(|ui| {
                ui.label("Language");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let name = LANGUAGES.iter().find(|l| l.0 == s.language).map_or("System", |l| l.1);
                    egui::ComboBox::from_id_salt("language").selected_text(name).show_ui(ui, |ui| {
                        for (language, label) in LANGUAGES {
                            if ui.selectable_label(s.language == language, label).clicked() && s.language != language {
                                changes.push(Change::Language(language));
                            }
                        }
                    });
                });
            });
            help(ui, t, "Names that have an alias in this language show in it.");
            ui.add_space(4.0);
            if button_row(ui, t, "Aliases", "Edit aliases…", true, &[&aliases_text(prefs.aliases)]) {
                changes.push(Change::EditAliases);
            }

            if s.lossless_available {
                heading(ui, t, "Sound");
                let text = "Plays songs exactly as they're stored, at their own sample rate and bit depth. Other apps can't play sound while Music Player has the speakers. Set the loudness on your speakers or DAC.";
                if let Some(on) = switch(ui, t, "Lossless (exclusive)", s.lossless, true, &[text]) {
                    changes.push(Change::Lossless(on));
                }
            }

            heading(ui, t, "Lyrics");
            let progress = lyrics_progress_text(s.lyrics_checked, s.lyrics_total);
            let online_help = "Song titles, artists, albums and lengths are sent to lrclib.net, a free lyrics database.";
            if let Some(on) = switch(ui, t, "Look up lyrics online", s.lyrics_online, true, &[online_help, &progress]) {
                changes.push(Change::LyricsOnline(on));
            }
            let netease_help = "Titles and artists of songs LRCLIB has no synced lyrics for are sent to music.163.com (NetEase Cloud Music).";
            if let Some(on) = switch(ui, t, "Also look up lyrics on NetEase", s.lyrics_netease, s.lyrics_online, &[netease_help]) {
                changes.push(Change::LyricsNetease(on));
            }
            let files = lyrics_files_text(s.lyrics_files_saved, s.lyrics_files_failed);
            if let Some(on) = switch(ui, t, "Save lyrics as .lrc files beside songs", s.lyrics_files, true, &["Other players and this app on other PCs read them.", &files]) {
                changes.push(Change::LyricsFiles(on));
            }
            let again = prefs.look_again.clone().unwrap_or_default();
            if button_row(ui, t, "Songs without lyrics", "Look again for songs without lyrics", s.lyrics_online, &[&again]) {
                changes.push(Change::LookAgain);
            }

            heading(ui, t, "Library views");
            let views = [("albums", "Albums"), ("artists", "Artists"), ("genres", "Genres"), ("playlists", "Playlists")];
            for (tab, label) in views {
                let current = view_of(&s.views, tab);
                if let Some(view) = choices(ui, t, label, &[(View::Cards, "Cards"), (View::List, "List")], current) {
                    changes.push(Change::View(tab, view));
                }
            }

            heading(ui, t, "Advanced");
            let genres_help = "Album and artist names are sent to Apple (iTunes Search) and Deezer to look genres up.";
            if button_row(ui, t, &genres_text(prefs.genres_missing), "Find genres…", prefs.genres_missing > 0 && !prefs.busy, &[genres_help]) {
                changes.push(Change::FindGenres);
            }
        });
        ui.add_space(16.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let close = egui::Button::new(RichText::new("Close").color(t.on_accent)).fill(t.accent).corner_radius(t.radius).min_size(egui::vec2(0.0, 36.0));
            if crate::looks::neon::glowing(ui, t, |ui| crate::looks::future::cut_button(ui, t, close, t.accent, true)).clicked() {
                changes.push(Change::Close);
            }
        });
        crate::looks::bluearchive::dialog_corner(ui, t, egui::Margin::same(24));
    }));
    if shown.should_close() && !changes.contains(&Change::Close) {
        changes.push(Change::Close);
    }
    changes
}

/// A browse tab's view in `views`.
pub fn view_of(views: &Views, tab: &str) -> View {
    match tab {
        "albums" => views.albums,
        "artists" => views.artists,
        "genres" => views.genres,
        _ => views.playlists,
    }
}
