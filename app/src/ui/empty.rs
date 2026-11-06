//! What a list says when it has nothing to show.

use eframe::egui;

use crate::model::Empty;
use crate::theme::Tokens;

/// Draw `empty` in the middle of `ui`; true when its button was clicked.
pub fn show(ui: &mut egui::Ui, empty: &Empty, t: &Tokens) -> bool {
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() / 2.0 - 60.0).max(24.0));
        ui.label(egui::RichText::new(&empty.title).size(26.0).family(crate::fonts::record()).color(t.text));
        ui.add_space(6.0);
        ui.label(egui::RichText::new(&empty.text).color(t.muted));
        if let Some(action) = &empty.action {
            ui.add_space(14.0);
            let button = egui::Button::new(egui::RichText::new(action).color(t.on_accent)).fill(t.accent).corner_radius(t.pill());
            clicked = crate::looks::neon::glowing_round(ui, t, t.pill(), |ui| crate::looks::future::cut_button(ui, t, button, t.accent, true)).clicked();
        }
    });
    clicked
}
