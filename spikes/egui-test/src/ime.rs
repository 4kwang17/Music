//! `--ime`: two text fields to check Korean and Japanese typing (IBus) in egui.
//! Every IME event egui receives is listed under them and printed to stderr.

use std::collections::VecDeque;

use eframe::egui;

pub struct Ime {
    line: String,
    text: String,
    events: VecDeque<String>,
    /// `$IME_STATUS`: a file the typing script reads (window and field focus, the texts).
    status: Option<std::path::PathBuf>,
    focused_once: bool,
}

impl Ime {
    pub fn new() -> Self {
        let status = std::env::var_os("IME_STATUS").map(Into::into);
        Ime { line: String::new(), text: String::new(), events: VecDeque::new(), status, focused_once: false }
    }
}

impl eframe::App for Ime {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        for event in ctx.input(|i| i.events.clone()) {
            if let egui::Event::Ime(ime) = event {
                let line = format!("{ime:?}");
                eprintln!("ime: {line}");
                self.events.push_front(line);
                self.events.truncate(20);
            }
        }
        // Keep drawing so the status file stays fresh for the typing script.
        ctx.request_repaint();
        egui::CentralPanel::default().show_inside(ui, |ui| {
            ui.style_mut().override_font_id = Some(egui::FontId::proportional(20.0));
            ui.heading("Type Korean and Japanese (IBus)");
            ui.label("Search box:");
            let line = ui.add(egui::TextEdit::singleline(&mut self.line).desired_width(480.0));
            if !self.focused_once {
                line.request_focus();
                self.focused_once = true;
            }
            ui.add_space(12.0);
            ui.label("Lyrics box:");
            let text = ui.add(egui::TextEdit::multiline(&mut self.text).desired_width(640.0).desired_rows(6));
            if let Some(path) = &self.status {
                let window = ui.ctx().input(|i| i.focused);
                let field = if line.has_focus() { "line" } else if text.has_focus() { "text" } else { "none" };
                let json = format!(
                    "{{\"window\":{window},\"field\":\"{field}\",\"line\":{:?},\"text\":{:?}}}",
                    self.line, self.text
                );
                let _ = std::fs::write(path, json);
            }
            ui.add_space(12.0);
            ui.label("Last IME events (newest first):");
            for line in &self.events {
                ui.monospace(line);
            }
        });
    }
}
