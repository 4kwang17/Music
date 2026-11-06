//! The player bar: the song with its cover, the controls and the seek bar,
//! and the volume.

use eframe::egui::{self, Align, Layout, RichText};
use music_backend::view::text::format_time;
use music_core::{PlayerState, Repeat};

use crate::model::{PlayerLine, badge, next_repeat, repeat_label};
use crate::theme::Tokens;
use crate::ui::icons::{self, Icon};

/// What the person did in the player bar this frame.
#[derive(Default)]
pub struct Output {
    pub toggle_play: bool,
    pub previous: bool,
    pub next: bool,
    pub shuffle: Option<bool>,
    pub repeat: Option<Repeat>,
    /// Seek here (the seek bar was let go).
    pub seek: Option<u64>,
    pub volume: Option<f32>,
    /// The playing song was clicked: show it in the Songs list (player.js player-track).
    pub reveal: bool,
}

/// Play/pause's tooltip (player.js).
pub const PLAY_TIP: &str = "Play or pause (Space)";

/// Previous's and Next's tooltips with their keys: ⌘ on macOS, Ctrl+ elsewhere (player.js).
pub fn skip_tips(mac: bool) -> (String, String) {
    let key = if mac { "⌘" } else { "Ctrl+" };
    (format!("Previous ({key}←)"), format!("Next ({key}→)"))
}

/// This system's Previous and Next tooltips.
fn tips() -> (String, String) {
    skip_tips(cfg!(target_os = "macos"))
}

/// The song's part of the bar answers a click with "Show in library" while a song is loaded.
fn track_button(ui: &egui::Ui, rect: egui::Rect, state: Option<&PlayerState>, out: &mut Output) {
    if state.is_none_or(|s| s.current.is_none()) {
        return;
    }
    let response = ui.interact(rect, ui.scope_id().with("player-track"), egui::Sense::click()).on_hover_text("Show in library");
    out.reveal |= response.clicked();
}

/// The seek bar's position while it's dragged, so it doesn't jump back until the seek lands.
#[derive(Default)]
pub struct Drag {
    seeking: Option<f64>,
    /// The volume before Mute, for unmuting.
    unmuted: Option<f32>,
}

/// `lossless`: exclusive output plays at full volume; the slider and Mute are off (player.js setLossless).
pub fn show(ui: &mut egui::Ui, t: &Tokens, line: &PlayerLine, state: Option<&PlayerState>, cover: Option<egui::TextureHandle>, drag: &mut Drag, lossless: bool) -> Output {
    let mut out = Output::default();
    // Without a sound output, the bar only says so (styles.css .player.no-audio).
    if let Some(error) = &line.error {
        ui.centered_and_justified(|ui| {
            ui.label(RichText::new(error).color(t.muted));
        });
        return out;
    }
    // DJ's booth: the transport on the plate, the waveform across it.
    if crate::looks::dj::in_booth(t, ui.ctx()) {
        return booth(ui, t, line, state, cover, drag, lossless);
    }
    // Blue Archive: the game's bottom menu, every width.
    if crate::looks::bluearchive::is_bluearchive(t) {
        return bottom_menu(ui, t, line, state, cover, drag, lossless);
    }
    let width = ui.available_width();
    // Studio's desk: hardware keys, a timeline ruler and a channel fader.
    let console = crate::looks::studio::on_desk(t, ui.ctx()).then(|| crate::looks::studio::gear(t.dark));
    // Vinyl's plinth: a square red start/stop button, a brushed strip and a pitch fader.
    let plinth = crate::looks::vinyl::in_room(t, ui.ctx()).then(|| crate::looks::vinyl::room(t.dark));
    // Neon, every width: a round Play (ringed in the club), the playback line in the accent and
    // the volume as .volume, glowing at night.
    let neon = (t.look == music_backend::settings::Look::Neon).then(|| crate::looks::neon::colors(t.dark, t.accent));
    let club = crate::looks::neon::in_club(t, ui.ctx());
    // Future, every width: the round Play (.play-button), the horizon (the accent's gradient, an
    // accent thumb; ticks every 24 on the bridge) and the volume as .volume.
    let future = (t.look == music_backend::settings::Look::Future).then(|| crate::looks::future::colors(t));
    let bridge = crate::looks::future::on_bridge(t, ui.ctx());
    // DJ, every width: the round Play (.play-button), the waveform (dj.css .horizon), the times
    // in the numbers font, the volume as .volume.
    let dj = t.look == music_backend::settings::Look::Dj;
    // Konosuba, every width: the round Play (in the accent on the counter), --horizon from gold
    // into the accent with a white thumb, the volume as .volume.
    let kono = crate::looks::konosuba::is_konosuba(t);
    let counter = crate::looks::konosuba::in_guild(t, ui.ctx());
    let side = (width * 0.28).clamp(220.0, 340.0);
    let (previous_tip, next_tip) = tips();
    ui.horizontal_centered(|ui| {
        // The song.
        let track = ui.allocate_ui_with_layout(egui::vec2(side, 56.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_size(egui::vec2(side, 56.0));
            let (rect, _) = ui.allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::hover());
            match &cover {
                Some(texture) => {
                    egui::Image::new(texture).corner_radius(t.radius_small).paint_at(ui, rect);
                }
                None => {
                    ui.painter().rect_filled(rect, t.radius_small, t.raised);
                }
            }
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.set_max_width(side - 60.0);
                ui.add_space(8.0);
                match &line.error {
                    Some(error) => {
                        ui.add(egui::Label::new(RichText::new(error).color(t.muted)).wrap());
                    }
                    None => {
                        ui.add(egui::Label::new(RichText::new(&line.title).color(t.text).strong()).truncate());
                        ui.add(egui::Label::new(RichText::new(&line.artist).color(t.muted).size(12.5)).truncate());
                    }
                }
            });
        });
        track_button(ui, track.response.rect, state, &mut out);
        // The controls and the seek bar.
        let middle = (width - 2.0 * side - 24.0).max(240.0);
        ui.allocate_ui_with_layout(egui::vec2(middle, 64.0), Layout::top_down(Align::Center), |ui| {
            ui.set_min_size(egui::vec2(middle, 64.0));
            let playing = state.is_some_and(|s| s.playing);
            if let Some(g) = &console {
                transport_keys(ui, t, g, state, playing, &mut out);
            }
            ui.horizontal(|ui| {
                if console.is_some() {
                    return;
                }
                let play_width = if neon.is_some() || future.is_some() || dj || kono { 42.0 + 8.0 } else { 48.0 };
                let row = 5.0 * 36.0 + play_width + 4.0 * 8.0;
                ui.add_space(((ui.available_width() - row) / 2.0).max(0.0));
                ui.spacing_mut().item_spacing.x = 8.0;
                let shuffle = state.is_some_and(|s| s.shuffle);
                let toggled = |on: bool| if on { t.accent } else { t.muted };
                if icons::button(ui, Icon::Shuffle, 36.0, toggled(shuffle), egui::Color32::TRANSPARENT, "Shuffle").clicked() {
                    out.shuffle = Some(!shuffle);
                }
                if icons::button(ui, Icon::Previous, 36.0, t.text, egui::Color32::TRANSPARENT, &previous_tip).clicked() {
                    out.previous = true;
                }
                if plinth.is_some() {
                    if crate::looks::vinyl::play_button(ui, playing).clicked() {
                        out.toggle_play = true;
                    }
                } else if kono {
                    // .play-button's margin: 6 more either side than the transport's gap of 6.
                    ui.add_space(4.0);
                    if crate::looks::konosuba::play_button(ui, t, playing, counter) {
                        out.toggle_play = true;
                    }
                    ui.add_space(4.0);
                } else if future.is_some() || dj {
                    // .play-button's margin: 6 more either side than the transport's gap of 6.
                    ui.add_space(4.0);
                    if crate::looks::future::play_button(ui, t, playing) {
                        out.toggle_play = true;
                    }
                    ui.add_space(4.0);
                } else if neon.is_some() {
                    // .play-button's margin: 6 more either side than the transport's gap of 6.
                    ui.add_space(4.0);
                    if crate::looks::neon::play_button(ui, t, playing, club) {
                        out.toggle_play = true;
                    }
                    ui.add_space(4.0);
                } else {
                    let (rect, response) = ui.allocate_exact_size(egui::vec2(48.0, 40.0), egui::Sense::click());
                    ui.painter().rect_filled(rect, 16.0, t.accent);
                    let icon = egui::Rect::from_center_size(rect.center(), egui::vec2(22.0, 22.0));
                    icons::paint(ui.painter(), if playing { Icon::Pause } else { Icon::Play }, icon, t.on_accent);
                    if response.on_hover_text(PLAY_TIP).clicked() {
                        out.toggle_play = true;
                    }
                }
                if icons::button(ui, Icon::Next, 36.0, t.text, egui::Color32::TRANSPARENT, &next_tip).clicked() {
                    out.next = true;
                }
                let repeat = state.map(|s| s.repeat).unwrap_or_default();
                let icon = if repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
                if icons::button(ui, icon, 36.0, toggled(repeat != Repeat::Off), egui::Color32::TRANSPARENT, repeat_label(repeat)).clicked() {
                    out.repeat = Some(next_repeat(repeat));
                }
            });
            ui.horizontal(|ui| {
                let position = state.map_or(0, |s| s.position_ms);
                let duration = state.and_then(|s| s.duration_ms);
                let shown = drag.seeking.map_or(position, |ms| ms as u64);
                // DJ's times read large, like a deck's display (dj.css .times).
                let times = |text: String| if dj { RichText::new(text).color(t.text).size(13.0).family(crate::fonts::numbers()).extra_letter_spacing(0.26) } else { RichText::new(text).color(t.muted).size(12.0).family(crate::fonts::numbers()) };
                ui.label(times(format_time(state.map(|_| shown))));
                let mut value = drag.seeking.unwrap_or(position as f64);
                let max = duration.unwrap_or(0).max(1) as f64;
                ui.spacing_mut().slider_width = (ui.available_width() - 56.0).max(80.0);
                let response = match (&console, &plinth) {
                    (None, None) if dj => {
                        let size = egui::vec2(ui.spacing().slider_width, 14.0);
                        let response = crate::looks::studio::slide(ui, &mut value, 0.0..=max, size, 1.5, duration.is_some());
                        let share = duration.map(|_| (value / max) as f32);
                        let hot = response.hovered() || response.dragged();
                        crate::looks::dj::paint_horizon(ui, response.rect, hot, t, share, 10.0, 14.0, t.text, false);
                        response
                    }
                    (None, None) if kono => {
                        let size = egui::vec2(ui.spacing().slider_width, 14.0);
                        let response = crate::looks::studio::slide(ui, &mut value, 0.0..=max, size, 6.5, duration.is_some());
                        let share = duration.map(|_| (value / max) as f32);
                        crate::looks::konosuba::paint_horizon(ui, &response, t, share);
                        response
                    }
                    (None, None) if let Some(c) = &future => {
                        let size = egui::vec2(ui.spacing().slider_width, 14.0);
                        let response = crate::looks::studio::slide(ui, &mut value, 0.0..=max, size, 6.5, duration.is_some());
                        let share = duration.map(|_| (value / max) as f32);
                        crate::looks::future::paint_horizon(ui, &response, t, c, share, bridge);
                        response
                    }
                    (None, None) if let Some(c) = &neon => {
                        let size = egui::vec2(ui.spacing().slider_width, 14.0);
                        let response = crate::looks::studio::slide(ui, &mut value, 0.0..=max, size, 6.5, duration.is_some());
                        let share = duration.map(|_| (value / max) as f32);
                        crate::looks::neon::paint_horizon(ui, &response, t, c, share);
                        response
                    }
                    (Some(g), _) => {
                        let size = egui::vec2(ui.spacing().slider_width, 18.0);
                        let response = crate::looks::studio::slide(ui, &mut value, 0.0..=max, size, 0.0, duration.is_some());
                        let share = duration.map(|_| (value / max) as f32);
                        crate::looks::studio::paint_ruler(ui, &response, t, g, share);
                        response
                    }
                    (None, Some(r)) => {
                        let size = egui::vec2(ui.spacing().slider_width, 18.0);
                        let response = crate::looks::studio::slide(ui, &mut value, 0.0..=max, size, 6.5, duration.is_some());
                        let share = duration.map(|_| (value / max) as f32);
                        crate::looks::vinyl::paint_strip(ui, &response, t, r, share);
                        response
                    }
                    (None, None) => {
                        let slider = egui::Slider::new(&mut value, 0.0..=max).show_value(false).trailing_fill(true);
                        ui.add_enabled(duration.is_some(), slider)
                    }
                };
                if response.dragged() || response.changed() {
                    drag.seeking = Some(value);
                }
                if response.drag_stopped() || (response.changed() && !response.dragged()) {
                    out.seek = drag.seeking.take().map(|ms| ms as u64);
                }
                ui.label(times(format_time(duration)));
            });
        });
        // The volume, and how the song reaches the speakers.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let volume = if lossless { 1.0 } else { state.map_or(0.7, |s| s.volume) };
            let mut value = volume;
            ui.spacing_mut().slider_width = 96.0;
            let full = "Lossless plays at full volume. Set the loudness on your speakers or DAC.";
            let slider = match (&console, &plinth) {
                (None, None) if neon.is_some() || future.is_some() || dj || kono => {
                    let mut level = value as f64;
                    let response = crate::looks::studio::slide(ui, &mut level, 0.0..=1.0, egui::vec2(112.0, 16.0), 6.0, !lossless);
                    value = level as f32;
                    crate::looks::neon::paint_volume(ui, response.rect, t, value, !lossless);
                    response
                }
                (Some(g), _) => {
                    let mut level = value as f64;
                    let response = crate::looks::studio::slide(ui, &mut level, 0.0..=1.0, egui::vec2(200.0, 28.0), 7.0, !lossless);
                    value = level as f32;
                    crate::looks::studio::paint_fader(ui, response.rect, t, g, value, !lossless);
                    response
                }
                (None, Some(_)) => {
                    let mut level = value as f64;
                    let response = crate::looks::studio::slide(ui, &mut level, 0.0..=1.0, egui::vec2(112.0, 22.0), 6.0, !lossless);
                    value = level as f32;
                    crate::looks::vinyl::paint_fader(ui, response.rect, t, value, !lossless);
                    response
                }
                (None, None) => ui.add_enabled(!lossless, egui::Slider::new(&mut value, 0.0..=1.0).show_value(false).trailing_fill(true)),
            };
            // The desk's and the plinth's faders are drawn dimmed in an enabled ui, so their note shows on hover.
            let slider = match (lossless, console.is_some() || plinth.is_some() || neon.is_some() || future.is_some() || dj || kono) {
                (true, true) => slider.on_hover_text(full),
                (true, false) => slider.on_disabled_hover_text(full),
                _ => slider,
            };
            if slider.changed() {
                out.volume = Some(value);
            }
            let muted = volume <= 0.0;
            if !lossless && icons::button(ui, if muted { Icon::Mute } else { Icon::Volume }, 32.0, t.muted, egui::Color32::TRANSPARENT, if muted { "Unmute" } else { "Mute" }).clicked() {
                if muted {
                    out.volume = Some(drag.unmuted.take().unwrap_or(0.7));
                } else {
                    drag.unmuted = Some(volume);
                    out.volume = Some(0.0);
                }
            }
            if let Some(output) = state.and_then(|s| s.output.as_ref()) {
                let label = ui.label(RichText::new(badge(output)).color(t.muted).size(12.0));
                // Why the song didn't play bit-perfect, when it didn't (player.js badge.title).
                if let Some(reason) = &output.reason {
                    label.on_hover_text(reason);
                }
            }
        });
    });
    out
}

/// DJ's transport on the plate (dj.css .player, wide; `t`: the plate's tokens): the waveform
/// across the full width, 24 in (34 tall, the white playhead always shown, 40 tall), then the
/// song at the left, the transport with the LCD (elapsed and remaining) in the middle and the
/// volume at the right (padded 48 24 4).
fn booth(ui: &mut egui::Ui, t: &Tokens, line: &PlayerLine, state: Option<&PlayerState>, cover: Option<egui::TextureHandle>, drag: &mut Drag, lossless: bool) -> Output {
    use crate::looks::dj;
    let mut out = Output::default();
    let area = ui.max_rect();
    let hw = dj::hardware(t.dark);
    // The waveform: the range input is 36 tall at 10; its playhead reaches 2 beyond it, and all
    // that's drawn answers.
    let wave = egui::Rect::from_min_max(egui::pos2(area.left() + 24.0, area.top() + 8.0), egui::pos2(area.right() - 24.0, area.top() + 48.0));
    let position = state.map_or(0, |s| s.position_ms);
    let duration = state.and_then(|s| s.duration_ms);
    let mut value = drag.seeking.unwrap_or(position as f64);
    let max = duration.unwrap_or(0).max(1) as f64;
    let mut wave_ui = ui.new_child(egui::UiBuilder::new().max_rect(wave));
    let response = crate::looks::studio::slide(&mut wave_ui, &mut value, 0.0..=max, wave.size(), 1.5, duration.is_some());
    let share = duration.map(|_| (value / max) as f32);
    let hot = response.hovered() || response.dragged();
    dj::paint_horizon(&wave_ui, response.rect, hot, t, share, 34.0, 40.0, egui::Color32::WHITE, true);
    if response.dragged() || response.changed() {
        drag.seeking = Some(value);
    }
    if response.drag_stopped() || (response.changed() && !response.dragged()) {
        out.seek = drag.seeking.take().map(|ms| ms as u64);
    }
    let row = egui::Rect::from_min_max(egui::pos2(area.left() + 24.0, area.top() + 48.0), egui::pos2(area.right() - 24.0, area.bottom() - 4.0));
    // The LCD shows where the song is (as dragged, while seeking).
    let shown = drag.seeking.map_or(position, |ms| ms as u64);
    let loaded = state.is_some_and(|s| s.current.is_some());
    let (elapsed, remaining) = dj::lcd(shown, duration, loaded);
    let words = dj::lcd_words(ui.painter(), &hw, &elapsed, &remaining);
    let lcd = dj::lcd_size(&words);
    // The transport: four buttons 36 across and Play 42 with 6 either side, 6 apart; 18 to the LCD.
    let transport = 4.0 * 36.0 + 42.0 + 12.0 + 4.0 * 6.0;
    let middle = transport + 18.0 + lcd.x;
    let side = ((row.width() - middle - 32.0) / 2.0).max(0.0);
    let left = egui::Rect::from_min_max(row.min, egui::pos2(row.left() + side, row.bottom()));
    let center = egui::Rect::from_min_max(egui::pos2(left.right() + 16.0, row.top()), egui::pos2(left.right() + 16.0 + middle, row.bottom()));
    let right = egui::Rect::from_min_max(egui::pos2(center.right() + 16.0, row.top()), row.max);
    // The song (.player-track: padded 2 8 2 4, the cover 38 across, 12 before the words).
    let painter = ui.painter().with_clip_rect(left.intersect(ui.clip_rect()));
    let picture = egui::Rect::from_min_size(egui::pos2(left.left() + 4.0, left.center().y - 19.0), egui::vec2(38.0, 38.0));
    painter.rect_filled(picture, t.radius_small, t.raised);
    if let Some(texture) = &cover {
        egui::Image::new(texture).corner_radius(t.radius_small).paint_at(ui, picture);
    }
    let width = (left.right() - 8.0 - picture.right() - 12.0).max(1.0);
    let title = dj::words(&painter, &line.title, 14.0, crate::fonts::bold(), 0.0, width);
    let artist = dj::words(&painter, &line.artist, 12.5, egui::FontFamily::Proportional, 0.0, width);
    let top = left.center().y - (title.size().y + artist.size().y) / 2.0;
    let x = picture.right() + 12.0;
    let below = title.size().y;
    // Under the names' hover areas, which only show the whole name: a click reaches it.
    track_button(ui, left, state, &mut out);
    dj::whole_on_hover(ui, &title, egui::pos2(x, top), &line.title, "transport-title");
    dj::whole_on_hover(ui, &artist, egui::pos2(x, top + below), &line.artist, "transport-artist");
    painter.galley_with_override_text_color(egui::pos2(x, top), title, t.text);
    painter.galley_with_override_text_color(egui::pos2(x, top + below), artist, t.muted);
    // The transport and the LCD side by side.
    let mut middle_ui = ui.new_child(egui::UiBuilder::new().max_rect(center).layout(Layout::left_to_right(Align::Center)));
    middle_ui.spacing_mut().item_spacing.x = 6.0;
    let playing = state.is_some_and(|s| s.playing);
    let shuffle = state.is_some_and(|s| s.shuffle);
    let toggled = |on: bool| if on { t.accent } else { t.muted };
    if icons::button(&mut middle_ui, Icon::Shuffle, 36.0, toggled(shuffle), egui::Color32::TRANSPARENT, "Shuffle").clicked() {
        out.shuffle = Some(!shuffle);
    }
    let (previous_tip, next_tip) = tips();
    if icons::button(&mut middle_ui, Icon::Previous, 36.0, t.text, egui::Color32::TRANSPARENT, &previous_tip).clicked() {
        out.previous = true;
    }
    middle_ui.add_space(6.0);
    if crate::looks::future::play_button(&mut middle_ui, t, playing) {
        out.toggle_play = true;
    }
    middle_ui.add_space(6.0);
    if icons::button(&mut middle_ui, Icon::Next, 36.0, t.text, egui::Color32::TRANSPARENT, &next_tip).clicked() {
        out.next = true;
    }
    let repeat = state.map(|s| s.repeat).unwrap_or_default();
    let icon = if repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
    if icons::button(&mut middle_ui, icon, 36.0, toggled(repeat != Repeat::Off), egui::Color32::TRANSPARENT, repeat_label(repeat)).clicked() {
        out.repeat = Some(next_repeat(repeat));
    }
    middle_ui.add_space(18.0 - 6.0);
    let (lcd_rect, _) = middle_ui.allocate_exact_size(lcd, egui::Sense::hover());
    dj::paint_lcd(middle_ui.painter(), lcd_rect, &hw, words);
    // The volume (.player-volume: Mute and .volume, 4 apart, at the right).
    let mut right_ui = ui.new_child(egui::UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)));
    right_ui.set_clip_rect(right.intersect(ui.clip_rect()));
    right_ui.spacing_mut().item_spacing.x = 4.0;
    let volume = if lossless { 1.0 } else { state.map_or(0.7, |s| s.volume) };
    let mut level = volume as f64;
    let slider = crate::looks::studio::slide(&mut right_ui, &mut level, 0.0..=1.0, egui::vec2(112.0, 16.0), 6.0, !lossless);
    crate::looks::neon::paint_volume(&right_ui, slider.rect, t, level as f32, !lossless);
    let slider = if lossless { slider.on_hover_text("Lossless plays at full volume. Set the loudness on your speakers or DAC.") } else { slider };
    if slider.changed() {
        out.volume = Some(level as f32);
    }
    let muted = volume <= 0.0;
    if !lossless && icons::button(&mut right_ui, if muted { Icon::Mute } else { Icon::Volume }, 36.0, t.muted, egui::Color32::TRANSPARENT, if muted { "Unmute" } else { "Mute" }).clicked() {
        if muted {
            out.volume = Some(drag.unmuted.take().unwrap_or(0.7));
        } else {
            drag.unmuted = Some(volume);
            out.volume = Some(0.0);
        }
    }
    if let Some(output) = state.and_then(|s| s.output.as_ref()) {
        let label = right_ui.label(RichText::new(badge(output)).color(t.muted).size(12.0));
        if let Some(reason) = &output.reason {
            label.on_hover_text(reason);
        }
    }
    out
}

/// Blue Archive's bottom menu (bluearchive.css .player, every width): the horizon across its top
/// edge, then three slanted white segments on the sky: the song with its cover at the left, the
/// transport with Play in its halo and the times under it in the middle, Mute and the volume at
/// the right.
fn bottom_menu(ui: &mut egui::Ui, t: &Tokens, line: &PlayerLine, state: Option<&PlayerState>, cover: Option<egui::TextureHandle>, drag: &mut Drag, lossless: bool) -> Output {
    use crate::looks::bluearchive as ba;
    let mut out = Output::default();
    let c = ba::colors(t);
    let area = ui.max_rect();
    let painter = ui.painter().clone();
    // The song (.player-track: padded 5 26 5 18, the cover 48 across, 12 before the words).
    let title = crate::looks::dj::words(&painter, &line.title, 14.0, crate::fonts::bold(), 0.0, f32::INFINITY);
    let artist = crate::looks::dj::words(&painter, &line.artist, 12.5, egui::FontFamily::Proportional, 0.0, f32::INFINITY);
    let words = title.size().x.max(artist.size().x);
    let m = ba::bottom_menu(area, 18.0 + 48.0 + 12.0 + words + 26.0);
    for segment in [m.track, m.controls, m.volume] {
        ba::paint_segment(&painter, segment, c.pane);
    }
    let picture = egui::Rect::from_min_size(egui::pos2(m.track.left() + 18.0, m.track.center().y - 24.0), egui::vec2(48.0, 48.0));
    let track_painter = painter.with_clip_rect(m.track.intersect(ui.clip_rect()));
    match &cover {
        Some(texture) => {
            track_painter.add(egui::epaint::RectShape::filled(picture, t.radius_small, egui::Color32::WHITE).with_texture(texture.id(), crate::app::cover_uv(texture.size_vec2(), picture.size())));
        }
        None => {
            track_painter.rect_filled(picture, t.radius_small, t.raised);
            icons::paint(&track_painter, Icon::Note, egui::Rect::from_center_size(picture.center(), egui::vec2(20.0, 20.0)), t.muted);
        }
    }
    let x = picture.right() + 12.0;
    let width = (m.track.right() - 26.0 - x).max(1.0);
    let title = crate::looks::dj::words(&painter, &line.title, 14.0, crate::fonts::bold(), 0.0, width);
    let artist = crate::looks::dj::words(&painter, &line.artist, 12.5, egui::FontFamily::Proportional, 0.0, width);
    let top = m.track.center().y - (title.size().y + artist.size().y) / 2.0;
    let below = title.size().y;
    // Under the names' hover areas, which only show the whole name: a click reaches it.
    track_button(ui, m.track, state, &mut out);
    crate::looks::dj::whole_on_hover(ui, &title, egui::pos2(x, top), &line.title, "menu-title");
    crate::looks::dj::whole_on_hover(ui, &artist, egui::pos2(x, top + below), &line.artist, "menu-artist");
    track_painter.galley_with_override_text_color(egui::pos2(x, top), title, t.text);
    track_painter.galley_with_override_text_color(egui::pos2(x, top + below), artist, t.muted);
    // The horizon: drag or click seeks.
    let position = state.map_or(0, |s| s.position_ms);
    let duration = state.and_then(|s| s.duration_ms);
    let mut value = drag.seeking.unwrap_or(position as f64);
    let max = duration.unwrap_or(0).max(1) as f64;
    let mut horizon_ui = ui.new_child(egui::UiBuilder::new().max_rect(m.horizon));
    let response = crate::looks::studio::slide(&mut horizon_ui, &mut value, 0.0..=max, m.horizon.size(), 6.5, duration.is_some());
    ba::paint_horizon(&horizon_ui, &response, t, &c, duration.map(|_| (value / max) as f32));
    if response.dragged() || response.changed() {
        drag.seeking = Some(value);
    }
    if response.drag_stopped() || (response.changed() && !response.dragged()) {
        out.seek = drag.seeking.take().map(|ms| ms as u64);
    }
    // The transport (6 apart, Play 6 further out either side) over the times (2 under it).
    let inner = m.controls.shrink2(egui::vec2(30.0, 3.0));
    let transport = egui::Rect::from_min_size(inner.min, egui::vec2(inner.width(), 42.0));
    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(transport).layout(Layout::left_to_right(Align::Center)));
    row.spacing_mut().item_spacing.x = 6.0;
    let playing = state.is_some_and(|s| s.playing);
    let shuffle = state.is_some_and(|s| s.shuffle);
    let toggled = |on: bool| if on { t.accent } else { t.muted };
    if icons::button(&mut row, Icon::Shuffle, 36.0, toggled(shuffle), egui::Color32::TRANSPARENT, "Shuffle").clicked() {
        out.shuffle = Some(!shuffle);
    }
    let (previous_tip, next_tip) = tips();
    if icons::button(&mut row, Icon::Previous, 36.0, t.text, egui::Color32::TRANSPARENT, &previous_tip).clicked() {
        out.previous = true;
    }
    row.add_space(6.0);
    if ba::play_button(&mut row, t, playing) {
        out.toggle_play = true;
    }
    row.add_space(6.0);
    if icons::button(&mut row, Icon::Next, 36.0, t.text, egui::Color32::TRANSPARENT, &next_tip).clicked() {
        out.next = true;
    }
    let repeat = state.map(|s| s.repeat).unwrap_or_default();
    let icon = if repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
    if icons::button(&mut row, icon, 36.0, toggled(repeat != Repeat::Off), egui::Color32::TRANSPARENT, repeat_label(repeat)).clicked() {
        out.repeat = Some(next_repeat(repeat));
    }
    // The times: "0:02 / 1:59" (as dragged, while seeking), the output's badge after them.
    let shown = drag.seeking.map_or(position, |ms| ms as u64);
    let times = format!("{} / {}", format_time(state.map(|_| shown)), format_time(duration));
    let font = egui::FontId::new(12.0, crate::fonts::numbers());
    let galley = painter.layout_no_wrap(times, font, t.muted);
    let output = state.and_then(|s| s.output.as_ref());
    let badge_galley = output.map(|o| painter.layout_no_wrap(badge(o), egui::FontId::new(11.0, egui::FontFamily::Proportional), t.muted));
    let badge_width = badge_galley.as_ref().map_or(0.0, |b| 4.0 + b.size().x + 12.0);
    let times_top = transport.bottom() + 2.0;
    let left = inner.center().x - (galley.size().x + badge_width) / 2.0;
    let times_right = left + galley.size().x;
    painter.galley(egui::pos2(left, times_top), galley, t.muted);
    if let Some(b) = badge_galley {
        let rect = egui::Rect::from_min_size(egui::pos2(times_right + 4.0, times_top + 1.0), egui::vec2(b.size().x + 12.0, 14.0));
        painter.rect_stroke(rect, t.radius_small, egui::Stroke::new(1.0, t.line), egui::StrokeKind::Inside);
        painter.galley(rect.center() - b.size() / 2.0, b, t.muted);
        // Why the song didn't play bit-perfect, over the badge as drawn (player.js badge.title).
        if let Some(reason) = output.and_then(|o| o.reason.as_ref()) {
            ui.interact(rect, ui.scope_id().with("output-badge"), egui::Sense::hover()).on_hover_text(reason);
        }
    }
    // The volume: Mute, then the slider, 4 apart.
    let mut right = ui.new_child(egui::UiBuilder::new().max_rect(m.volume.shrink2(egui::vec2(26.0, 10.0))).layout(Layout::left_to_right(Align::Center)));
    right.set_clip_rect(m.volume.intersect(ui.clip_rect()));
    right.spacing_mut().item_spacing.x = 4.0;
    let volume = if lossless { 1.0 } else { state.map_or(0.7, |s| s.volume) };
    let muted = volume <= 0.0;
    if lossless {
        right.add_space(36.0 + 4.0);
    } else if icons::button(&mut right, if muted { Icon::Mute } else { Icon::Volume }, 36.0, t.muted, egui::Color32::TRANSPARENT, if muted { "Unmute" } else { "Mute" }).clicked() {
        if muted {
            out.volume = Some(drag.unmuted.take().unwrap_or(0.7));
        } else {
            drag.unmuted = Some(volume);
            out.volume = Some(0.0);
        }
    }
    let mut level = volume as f64;
    let slider = crate::looks::studio::slide(&mut right, &mut level, 0.0..=1.0, egui::vec2(112.0, 16.0), 6.0, !lossless);
    crate::looks::neon::paint_volume(&right, slider.rect, t, level as f32, !lossless);
    let slider = if lossless { slider.on_hover_text("Lossless plays at full volume. Set the loudness on your speakers or DAC.") } else { slider };
    if slider.changed() {
        out.volume = Some(level as f32);
    }
    out
}

/// Studio's transport: square keys, Play lit green while playing, the toggles in the accent.
fn transport_keys(ui: &mut egui::Ui, t: &Tokens, g: &crate::looks::studio::Gear, state: Option<&PlayerState>, playing: bool, out: &mut Output) {
    use crate::looks::studio::key;
    ui.horizontal(|ui| {
        let small = egui::vec2(38.0, 34.0);
        let row = 4.0 * small.x + 46.0 + 4.0 * 6.0 + 12.0;
        ui.add_space(((ui.available_width() - row) / 2.0).max(0.0));
        ui.spacing_mut().item_spacing.x = 6.0;
        let shuffle = state.is_some_and(|s| s.shuffle);
        let toggled = |on: bool| if on { t.accent } else { t.text };
        if key(ui, g, Icon::Shuffle, small, toggled(shuffle), "Shuffle", false).clicked() {
            out.shuffle = Some(!shuffle);
        }
        let (previous_tip, next_tip) = tips();
        if key(ui, g, Icon::Previous, small, t.text, &previous_tip, false).clicked() {
            out.previous = true;
        }
        ui.add_space(6.0);
        let icon = if playing { Icon::Pause } else { Icon::Play };
        if key(ui, g, icon, egui::vec2(46.0, 40.0), t.text, PLAY_TIP, playing).clicked() {
            out.toggle_play = true;
        }
        ui.add_space(6.0);
        if key(ui, g, Icon::Next, small, t.text, &next_tip, false).clicked() {
            out.next = true;
        }
        let repeat = state.map(|s| s.repeat).unwrap_or_default();
        let icon = if repeat == Repeat::One { Icon::RepeatOne } else { Icon::Repeat };
        if key(ui, g, icon, small, toggled(repeat != Repeat::Off), repeat_label(repeat), false).clicked() {
            out.repeat = Some(next_repeat(repeat));
        }
    });
    ui.add_space(4.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_backend::settings::{Accent, Look};

    fn clicks_on_the_song(look: Look, current: Option<music_core::TrackId>) -> bool {
        let ctx = egui::Context::default();
        let t = crate::theme::tokens(look, false, Accent::Own);
        let state = PlayerState { current, playing: true, position_ms: 0, duration_ms: Some(60_000), volume: 0.7, shuffle: false, repeat: music_core::Repeat::Off, queue: vec![], up_next: vec![], output: None };
        let line = PlayerLine { title: "Rain".into(), artist: "Ada Lin".into(), error: None };
        // The song sits at the bar's left: its cover's middle.
        let at = egui::pos2(40.0, 40.0);
        let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let screen = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1180.0, 80.0)));
        let mut revealed = false;
        for events in [vec![egui::Event::PointerMoved(at)], vec![button(true)], vec![button(false)], vec![]] {
            let input = egui::RawInput { events, screen_rect: screen, ..Default::default() };
            ctx.run_ui(input, |ui| {
                let mut drag = Drag::default();
                revealed |= show(ui, &t, &line, Some(&state), None, &mut drag, false).reveal;
            })
            .textures_delta
            .clear();
        }
        revealed
    }

    #[test]
    fn previous_and_next_say_their_keys() {
        // player.js: `${mod}←`, mod "⌘" on a Mac, else "Ctrl+".
        assert_eq!(skip_tips(false), ("Previous (Ctrl+←)".to_string(), "Next (Ctrl+→)".to_string()));
        assert_eq!(skip_tips(true), ("Previous (⌘←)".to_string(), "Next (⌘→)".to_string()));
        assert_eq!(PLAY_TIP, "Play or pause (Space)");
    }

    #[test]
    fn clicking_the_playing_song_shows_it_in_the_library() {
        assert!(clicks_on_the_song(Look::Material, Some(3)));
        assert!(!clicks_on_the_song(Look::Material, None), "nothing loaded: nothing to show");
    }
}
