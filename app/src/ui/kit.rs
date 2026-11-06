//! Pieces the dialogs share (styles.css .dialog, .field, .dialog-problem, buttons).

use eframe::egui::{self, Color32, RichText};

use crate::theme::Tokens;

/// A dialog's padding (.dialog: 22 24 20).
const MARGIN: egui::Margin = egui::Margin { left: 24, right: 24, top: 22, bottom: 20 };

/// A modal dialog `width` wide (narrower in a small window), its frame as .dialog's.
/// Gives what `content` gave and whether Esc or a click outside asked it to close.
pub fn modal<R>(ctx: &egui::Context, id: &str, t: &Tokens, width: f32, content: impl FnOnce(&mut egui::Ui) -> R) -> (R, bool) {
    let frame = egui::Frame::new().fill(t.surface).corner_radius(t.radius_dialog).inner_margin(MARGIN).stroke(egui::Stroke::new(1.0, t.line));
    let width = (ctx.content_rect().width() - 32.0).min(width) - 48.0;
    let margin = frame.inner_margin;
    let shown = crate::looks::future::modal(egui::Modal::new(egui::Id::unique(id)), t, frame).show(ctx, |ui| {
        crate::looks::future::cut_panel(ui, t, margin, |ui| {
            ui.set_width(width);
            // Fields and boxes in a dialog have the look's corners, not the window's pills.
            let corners = egui::CornerRadius::same(t.radius.min(255.0) as u8);
            let widgets = &mut ui.visuals_mut().widgets;
            for w in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active, &mut widgets.open] {
                w.corner_radius = corners;
            }
            let inner = content(ui);
            crate::looks::bluearchive::dialog_corner(ui, t, margin);
            inner
        })
    });
    let close = shown.should_close();
    (shown.inner, close)
}

/// The most a dialog's scrolling part may take, leaving room for its title and buttons.
pub fn room(ctx: &egui::Context, t: &Tokens, taken: f32) -> f32 {
    // Blue Archive's title strip is taller than a plain title.
    let strip = if crate::looks::bluearchive::is_bluearchive(t) { crate::looks::bluearchive::TITLE_STRIP_EXTRA } else { 0.0 };
    (ctx.content_rect().height() - 32.0 - 42.0 - taken - strip).max(120.0)
}

pub fn title(ui: &mut egui::Ui, t: &Tokens, text: &str) {
    if crate::looks::bluearchive::is_bluearchive(t) {
        crate::looks::bluearchive::title_strip(ui, t, text, MARGIN);
        return;
    }
    ui.label(RichText::new(text).size(22.0).family(crate::fonts::record()).color(t.text));
    ui.add_space(12.0);
}

pub fn muted(ui: &mut egui::Ui, t: &Tokens, text: &str, size: f32) -> egui::Response {
    ui.label(RichText::new(text).size(size).color(t.muted))
}

/// A one-line text field as .field input: `placeholder` in italics, off when `enabled` is false.
pub fn text_field(ui: &mut egui::Ui, t: &Tokens, text: &mut String, placeholder: &str, enabled: bool, width: f32) -> egui::text_edit::TextEditOutput {
    let hint = RichText::new(placeholder).italics().color(t.muted);
    let edit = egui::TextEdit::singleline(text).hint_text(hint).desired_width(width).margin(egui::vec2(10.0, 8.0)).interactive(enabled);
    if enabled {
        edit.show(ui)
    } else {
        ui.scope(|ui| {
            ui.multiply_opacity(0.55);
            edit.show(ui)
        })
        .inner
    }
}

/// A labelled field (.field: the label over the input).
pub fn field(ui: &mut egui::Ui, t: &Tokens, label: &str, text: &mut String, placeholder: &str, enabled: bool) -> egui::text_edit::TextEditOutput {
    muted(ui, t, label, 12.5);
    ui.add_space(2.0);
    let out = text_field(ui, t, text, placeholder, enabled, f32::INFINITY);
    ui.add_space(10.0);
    out
}

pub fn primary(ui: &mut egui::Ui, t: &Tokens, label: &str, enabled: bool) -> egui::Response {
    let button = egui::Button::new(RichText::new(label).color(t.on_accent)).fill(t.accent).corner_radius(t.radius).min_size(egui::vec2(0.0, 36.0));
    crate::looks::neon::glowing(ui, t, |ui| crate::looks::future::cut_button(ui, t, button, t.accent, enabled))
}

pub fn secondary(ui: &mut egui::Ui, t: &Tokens, label: &str, enabled: bool) -> egui::Response {
    let button = egui::Button::new(RichText::new(label).color(t.text)).fill(t.raised).corner_radius(t.radius).min_size(egui::vec2(0.0, 36.0));
    crate::looks::future::cut_button(ui, t, button, t.raised, enabled)
}

/// A smaller secondary button (Also try's names, the sync tools).
pub fn small(ui: &mut egui::Ui, t: &Tokens, label: &str, enabled: bool) -> egui::Response {
    let button = egui::Button::new(RichText::new(label).size(12.5).color(t.text)).fill(t.raised).corner_radius(t.radius).min_size(egui::vec2(0.0, 28.0)).truncate();
    crate::looks::future::cut_button(ui, t, button, t.raised, enabled)
}

/// A summary and a line per problem, on the raised colour (.dialog-problem).
pub fn problem_box(ui: &mut egui::Ui, t: &Tokens, lines: &[String]) {
    let Some((summary, details)) = lines.split_first() else { return };
    ui.add_space(14.0);
    egui::Frame::new().fill(t.raised).corner_radius(t.radius).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::vertical().max_height(148.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.label(RichText::new(summary).size(12.5).strong().color(t.accent));
            for line in details {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("•").size(12.5).color(t.text));
                    ui.add(egui::Label::new(RichText::new(line).size(12.5).color(t.text)).wrap());
                });
            }
        });
    });
}

/// A line under a field saying what's wrong, in the accent (.field-problem, .alias-problem).
pub fn problem(ui: &mut egui::Ui, t: &Tokens, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(12.5).color(t.accent)).wrap());
}

/// The names under a focused field that hold what's typed (a datalist), clicked to fill it.
/// Gives the one clicked.
pub fn suggest(ui: &mut egui::Ui, t: &Tokens, field: &egui::Response, names: &[&str]) -> Option<String> {
    // The frame a press outside takes the focus away still draws the list, so the press lands on it.
    if names.is_empty() || !(field.has_focus() || field.lost_focus()) {
        return None;
    }
    // Esc closes the list (a datalist's), not the dialog: the field lets go of the keyboard.
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        field.surrender_focus();
        return None;
    }
    let mut picked = None;
    // Above the dialog, which a click inside brings to the front of its own order.
    let area = egui::Area::new(field.id.with("suggest")).order(egui::Order::Tooltip).fixed_pos(field.rect.left_bottom() + egui::vec2(0.0, 2.0));
    area.show(ui.ctx(), |ui| {
        egui::Frame::new().fill(t.surface).stroke(egui::Stroke::new(1.0, t.line)).corner_radius(t.radius).inner_margin(4).show(ui, |ui| {
            ui.set_width(field.rect.width() - 8.0);
            for name in names {
                let row = egui::Button::new(RichText::new(*name).color(t.text)).fill(Color32::TRANSPARENT).frame_when_inactive(false).min_size(egui::vec2(ui.available_width(), 26.0)).truncate();
                // Pressed, not clicked: the field keeps the focus until the press ends.
                if ui.add(row).is_pointer_button_down_on() {
                    picked = Some(name.to_string());
                }
            }
        });
    });
    picked
}

/// A label in a box `size` big, at its left, cut short with … when it doesn't fit.
pub fn boxed_label(ui: &mut egui::Ui, size: egui::Vec2, text: RichText) -> egui::Response {
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_size(size);
        ui.add(egui::Label::new(text).truncate())
    })
    .inner
}
