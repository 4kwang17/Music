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
    let side = (width * 0.28).clamp(220.0, 340.0);
    ui.horizontal_centered(|ui| {
        // The song.
        ui.allocate_ui_with_layout(egui::vec2(side, 56.0), Layout::left_to_right(Align::Center), |ui| {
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
                let play_width = if neon.is_some() || future.is_some() { 42.0 + 8.0 } else { 48.0 };
                let row = 5.0 * 36.0 + play_width + 4.0 * 8.0;
                ui.add_space(((ui.available_width() - row) / 2.0).max(0.0));
                ui.spacing_mut().item_spacing.x = 8.0;
                let shuffle = state.is_some_and(|s| s.shuffle);
                let toggled = |on: bool| if on { t.accent } else { t.muted };
                if icons::button(ui, Icon::Shuffle, 36.0, toggled(shuffle), egui::Color32::TRANSPARENT, "Shuffle").clicked() {
                    out.shuffle = Some(!shuffle);
                }
                if icons::button(ui, Icon::Previous, 36.0, t.text, egui::Color32::TRANSPARENT, "Previous").clicked() {
                    out.previous = true;
                }
                if plinth.is_some() {
                    if crate::looks::vinyl::play_button(ui, playing).clicked() {
                        out.toggle_play = true;
                    }
                } else if future.is_some() {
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
                    if response.on_hover_text(if playing { "Pause" } else { "Play" }).clicked() {
                        out.toggle_play = true;
                    }
                }
                if icons::button(ui, Icon::Next, 36.0, t.text, egui::Color32::TRANSPARENT, "Next").clicked() {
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
                ui.label(RichText::new(format_time(state.map(|_| shown))).color(t.muted).size(12.0).family(crate::fonts::numbers()));
                let mut value = drag.seeking.unwrap_or(position as f64);
                let max = duration.unwrap_or(0).max(1) as f64;
                ui.spacing_mut().slider_width = (ui.available_width() - 56.0).max(80.0);
                let response = match (&console, &plinth) {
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
                ui.label(RichText::new(format_time(duration)).color(t.muted).size(12.0).family(crate::fonts::numbers()));
            });
        });
        // The volume, and how the song reaches the speakers.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let volume = if lossless { 1.0 } else { state.map_or(0.7, |s| s.volume) };
            let mut value = volume;
            ui.spacing_mut().slider_width = 96.0;
            let full = "Lossless plays at full volume. Set the loudness on your speakers or DAC.";
            let slider = match (&console, &plinth) {
                (None, None) if neon.is_some() || future.is_some() => {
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
            let slider = match (lossless, console.is_some() || plinth.is_some() || neon.is_some() || future.is_some()) {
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
                ui.label(RichText::new(badge(output)).color(t.muted).size(12.0));
            }
        });
    });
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
        if key(ui, g, Icon::Previous, small, t.text, "Previous", false).clicked() {
            out.previous = true;
        }
        ui.add_space(6.0);
        let icon = if playing { Icon::Pause } else { Icon::Play };
        if key(ui, g, icon, egui::vec2(46.0, 40.0), t.text, if playing { "Pause" } else { "Play" }, playing).clicked() {
            out.toggle_play = true;
        }
        ui.add_space(6.0);
        if key(ui, g, Icon::Next, small, t.text, "Next", false).clicked() {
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
