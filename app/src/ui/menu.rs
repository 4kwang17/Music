//! The right-click menus (main.js songMenu, groupMenu): items off when they
//! can't apply, Add to playlist ▸ as a submenu. Drawing only; what an item
//! does is the app's.

use eframe::egui;

use crate::theme::Tokens;

/// The item chosen.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    Play,
    PlayNext,
    AddToQueue,
    NewPlaylist,
    AddTo(String),
    Edit,
    RemoveFromPlaylist,
    ChangePhoto,
    RemovePhoto,
    Rename,
    Delete,
}

/// A song's menu, for the selection.
pub struct SongMenu {
    /// Songs selected (entries not found left out).
    pub selected: usize,
    pub scanning: bool,
    /// Playlists A–Z.
    pub playlists: Vec<String>,
    /// On a playlist's page: Remove from playlist.
    pub in_playlist: bool,
}

/// A group's menu.
pub struct GroupMenu {
    pub empty: bool,
    /// The group has a photo of its own to remove (albums always may).
    pub own_photo: bool,
    pub playlist: bool,
    pub playlists: Vec<String>,
    /// A page's ⋯: only the photo and playlist items (main.js detail-more).
    pub page: bool,
}

fn item(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    let clicked = ui.add_enabled(enabled, egui::Button::new(label)).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// Add to playlist ▸: New playlist…, then each playlist.
fn add_to(ui: &mut egui::Ui, t: &Tokens, playlists: &[String], enabled: bool) -> Option<Choice> {
    let mut chosen = None;
    ui.add_enabled_ui(enabled, |ui| {
        ui.menu_button("Add to playlist", |ui| {
            panel(ui, t, |ui| {
                if item(ui, "New playlist…", true) {
                    chosen = Some(Choice::NewPlaylist);
                }
                if !playlists.is_empty() {
                    ui.separator();
                }
                for name in playlists {
                    if item(ui, name, true) {
                        chosen = Some(Choice::AddTo(name.clone()));
                    }
                }
            });
        });
    });
    chosen
}

/// A menu's items on Future's cut panel (.menu); as they are elsewhere.
fn panel(ui: &mut egui::Ui, t: &Tokens, content: impl FnOnce(&mut egui::Ui)) {
    let margin = ui.style().spacing.menu_margin;
    crate::looks::future::cut_panel(ui, t, margin, content);
}

/// `response`'s right-click menu: in Future on a cut panel, its own frame left out.
pub fn context(response: &egui::Response, t: &Tokens, content: impl FnOnce(&mut egui::Ui)) {
    if t.look != music_backend::settings::Look::Future {
        response.context_menu(content);
        return;
    }
    egui::Popup::context_menu(response).style(crate::looks::future::menu_style).show(|ui| panel(ui, t, content));
}

/// The menu a button (`response`) opens: in Future on a cut panel.
pub fn popup(response: &egui::Response, t: &Tokens, content: impl FnOnce(&mut egui::Ui)) {
    if t.look != music_backend::settings::Look::Future {
        egui::Popup::menu(response).show(content);
        return;
    }
    egui::Popup::menu(response).style(crate::looks::future::menu_style).show(|ui| panel(ui, t, content));
}

/// The Lyrics tab's ⋯ (main.js lyrics-more): Find lyrics…, on while a song is loaded.
pub fn lyrics(ui: &mut egui::Ui, playing: bool) -> bool {
    item(ui, "Find lyrics…", playing)
}

/// The song menu for a right-clicked row (`found`: it has a song that can play).
pub fn songs(ui: &mut egui::Ui, t: &Tokens, menu: &SongMenu, found: bool) -> Option<Choice> {
    let none = menu.selected == 0;
    let mut chosen = None;
    if item(ui, "Play", found) {
        chosen = Some(Choice::Play);
    }
    if item(ui, "Play next", !none) {
        chosen = Some(Choice::PlayNext);
    }
    if item(ui, "Add to queue", !none) {
        chosen = Some(Choice::AddToQueue);
    }
    chosen = add_to(ui, t, &menu.playlists, !none).or(chosen);
    let edit = if menu.selected == 1 { "Edit…".to_string() } else { format!("Edit {} songs…", music_backend::view::text::format_number(menu.selected)) };
    if item(ui, &edit, !none && !menu.scanning) {
        chosen = Some(Choice::Edit);
    }
    if menu.in_playlist {
        ui.separator();
        if item(ui, "Remove from playlist", true) {
            chosen = Some(Choice::RemoveFromPlaylist);
        }
    }
    chosen
}

/// An album's, artist's, genre's or playlist's menu.
pub fn group(ui: &mut egui::Ui, t: &Tokens, menu: &GroupMenu) -> Option<Choice> {
    let mut chosen = None;
    if !menu.page {
        if item(ui, "Play", !menu.empty) {
            chosen = Some(Choice::Play);
        }
        chosen = add_to(ui, t, &menu.playlists, !menu.empty).or(chosen);
        ui.separator();
    }
    if item(ui, "Change photo…", true) {
        chosen = Some(Choice::ChangePhoto);
    }
    if item(ui, "Remove photo", menu.own_photo) {
        chosen = Some(Choice::RemovePhoto);
    }
    if menu.playlist {
        ui.separator();
        if item(ui, "Rename…", true) {
            chosen = Some(Choice::Rename);
        }
        if item(ui, "Delete playlist…", true) {
            chosen = Some(Choice::Delete);
        }
    }
    chosen
}
