//! The keyboard (README's table; main.js's keydown handler).

use eframe::egui::{Key, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    PlayPause,
    PlaySelected,
    /// Move the selection this many rows (↑/↓).
    Move(isize),
    /// Select more songs this many rows (Shift+↑/↓).
    Extend(isize),
    /// A page down (1) or up (-1).
    Page(isize),
    First,
    Last,
    SelectAll,
    /// Skip back or forward this many ms.
    Seek(i64),
    Previous,
    Next,
    FocusSearch,
    /// Clear the search (or leave the field).
    Escape,
    /// L: open or close the full-window lyrics.
    LyricsView,
    /// Alt+↑/↓: move the selected songs one place in an open playlist.
    Nudge(isize),
    /// Delete: take the selected songs out of an open playlist.
    Remove,
}

/// The action for `key` with `mods` (`mods.command` is Ctrl, or ⌘ on a Mac); `typing` while a
/// text field has the focus: then the field keeps its keys, except Ctrl/⌘+F and Esc.
pub fn action(key: Key, mods: Modifiers, typing: bool) -> Option<Action> {
    let command = mods.command;
    match key {
        Key::F if command => return Some(Action::FocusSearch),
        Key::Escape => return Some(Action::Escape),
        _ if typing => return None,
        _ => {}
    }
    Some(match key {
        Key::Space if !command => Action::PlayPause,
        Key::Enter if !command => Action::PlaySelected,
        Key::ArrowLeft if command => Action::Previous,
        Key::ArrowRight if command => Action::Next,
        Key::ArrowLeft => Action::Seek(-5000),
        Key::ArrowRight => Action::Seek(5000),
        Key::A if command => Action::SelectAll,
        // Alt+↑/↓ moves playlist rows (main.js checks Alt before Shift).
        Key::ArrowUp if mods.alt => Action::Nudge(-1),
        Key::ArrowDown if mods.alt => Action::Nudge(1),
        Key::Delete if !command => Action::Remove,
        Key::ArrowUp if mods.shift => Action::Extend(-1),
        Key::ArrowDown if mods.shift => Action::Extend(1),
        Key::ArrowUp => Action::Move(-1),
        Key::ArrowDown => Action::Move(1),
        Key::PageUp => Action::Page(-1),
        Key::PageDown => Action::Page(1),
        Key::L if !command && !mods.alt => Action::LyricsView,
        Key::Home => Action::First,
        Key::End => Action::Last,
        _ => return None,
    })
}

/// Whether `action` applies while the full-window lyrics cover the library: playback keys do,
/// the list's keys don't (the list is hidden; Enter would replace what's playing from it).
pub fn applies_in_view(action: Action) -> bool {
    !matches!(
        action,
        Action::PlaySelected
            | Action::Move(_)
            | Action::Extend(_)
            | Action::Page(_)
            | Action::First
            | Action::Last
            | Action::SelectAll
            | Action::FocusSearch
            | Action::Nudge(_)
            | Action::Remove
    )
}

/// Whether the window's own keys apply: not while a dialog (`dialog`) or a menu is open, which
/// handle their keys themselves (main.js; menu.js stops the keys it uses).
pub fn keys_free(ctx: &eframe::egui::Context, dialog: bool) -> bool {
    !dialog && !eframe::egui::Popup::is_any_open(ctx)
}

/// What has the keyboard: a text field, another widget (Tab moved there), or nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyFocus {
    Text,
    Widget,
    Nothing,
}

pub fn key_focus(ctx: &eframe::egui::Context) -> KeyFocus {
    if ctx.text_edit_focused() {
        KeyFocus::Text
    } else if ctx.memory(|m| m.focused()).is_some() {
        KeyFocus::Widget
    } else {
        KeyFocus::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers::NONE;
    const SHIFT: Modifiers = Modifiers::SHIFT;
    const COMMAND: Modifiers = Modifiers::COMMAND;

    #[test]
    fn the_readme_keyboard_table() {
        assert_eq!(action(Key::Space, NONE, false), Some(Action::PlayPause));
        assert_eq!(action(Key::Enter, NONE, false), Some(Action::PlaySelected));
        assert_eq!(action(Key::ArrowUp, NONE, false), Some(Action::Move(-1)));
        assert_eq!(action(Key::ArrowDown, NONE, false), Some(Action::Move(1)));
        assert_eq!(action(Key::ArrowUp, SHIFT, false), Some(Action::Extend(-1)));
        assert_eq!(action(Key::ArrowDown, SHIFT, false), Some(Action::Extend(1)));
        assert_eq!(action(Key::A, COMMAND, false), Some(Action::SelectAll));
        assert_eq!(action(Key::ArrowLeft, NONE, false), Some(Action::Seek(-5000)));
        assert_eq!(action(Key::ArrowRight, NONE, false), Some(Action::Seek(5000)));
        assert_eq!(action(Key::ArrowLeft, COMMAND, false), Some(Action::Previous));
        assert_eq!(action(Key::ArrowRight, COMMAND, false), Some(Action::Next));
        assert_eq!(action(Key::F, COMMAND, false), Some(Action::FocusSearch));
        assert_eq!(action(Key::Escape, NONE, false), Some(Action::Escape));
        assert_eq!(action(Key::PageDown, NONE, false), Some(Action::Page(1)));
        assert_eq!(action(Key::PageUp, NONE, false), Some(Action::Page(-1)));
        assert_eq!(action(Key::Home, NONE, false), Some(Action::First));
        assert_eq!(action(Key::End, NONE, false), Some(Action::Last));
        assert_eq!(action(Key::A, NONE, false), None, "a letter alone does nothing");
    }

    #[test]
    fn a_text_field_keeps_its_keys_except_search_and_escape() {
        for key in [Key::Space, Key::Enter, Key::ArrowLeft, Key::ArrowUp, Key::Home] {
            assert_eq!(action(key, NONE, true), None, "{key:?}");
        }
        assert_eq!(action(Key::A, COMMAND, true), None, "Ctrl+A selects the field's text");
        assert_eq!(action(Key::ArrowRight, COMMAND, true), None, "the field moves by word");
        assert_eq!(action(Key::F, COMMAND, true), Some(Action::FocusSearch));
        assert_eq!(action(Key::Escape, NONE, true), Some(Action::Escape));
    }

    /// Draw `ui` for a few frames (focus requests land on the next one), then ask what has focus.
    fn focus_after(mut ui: impl FnMut(&mut eframe::egui::Ui)) -> KeyFocus {
        let ctx = eframe::egui::Context::default();
        for _ in 0..3 {
            ctx.run_ui(Default::default(), |root| ui(root)).textures_delta.clear();
        }
        key_focus(&ctx)
    }

    #[test]
    fn a_focused_button_is_not_typing() {
        assert_eq!(focus_after(|ui| { ui.button("x").request_focus(); }), KeyFocus::Widget);
        let mut text = String::new();
        assert_eq!(focus_after(|ui| { ui.text_edit_singleline(&mut text).request_focus(); }), KeyFocus::Text);
        assert_eq!(focus_after(|ui| { let _ = ui.button("x"); }), KeyFocus::Nothing);
    }

    #[test]
    fn l_toggles_the_lyrics_view_and_esc_closes_it_first() {
        assert_eq!(action(Key::L, NONE, false), Some(Action::LyricsView));
        assert_eq!(action(Key::L, NONE, true), None, "typing an l");
        assert_eq!(action(Key::L, COMMAND, false), None);
        assert_eq!(action(Key::L, Modifiers::ALT, false), None);
    }

    #[test]
    fn an_open_right_click_menu_keeps_the_keys() {
        use eframe::egui;
        let ctx = egui::Context::default();
        let at = egui::pos2(50.0, 50.0);
        let pointer = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
        let frames = [vec![egui::Event::PointerMoved(at)], vec![pointer(true)], vec![pointer(false)], vec![], vec![]];
        assert!(keys_free(&ctx, false));
        assert!(!keys_free(&ctx, true), "a dialog has them");
        for events in frames {
            let input = egui::RawInput { events, ..Default::default() };
            ctx.run_ui(input, |ui| {
                let row = ui.allocate_rect(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(200.0, 100.0)), egui::Sense::click());
                row.context_menu(|ui| {
                    ui.label("Play next");
                });
            })
            .textures_delta
            .clear();
        }
        assert!(!keys_free(&ctx, false), "the menu has them");
    }

    #[test]
    fn alt_arrows_and_delete_on_a_playlist_page() {
        assert_eq!(action(Key::ArrowUp, Modifiers::ALT, false), Some(Action::Nudge(-1)));
        assert_eq!(action(Key::ArrowDown, Modifiers::ALT, false), Some(Action::Nudge(1)));
        assert_eq!(action(Key::ArrowDown, Modifiers::ALT | Modifiers::SHIFT, false), Some(Action::Nudge(1)), "Alt comes first (main.js)");
        assert_eq!(action(Key::Delete, NONE, false), Some(Action::Remove));
        assert_eq!(action(Key::Delete, NONE, true), None, "deleting a letter");
    }

    #[test]
    fn the_hidden_list_ignores_its_keys_while_the_view_is_open() {
        for action in [Action::PlaySelected, Action::Move(1), Action::Extend(-1), Action::Page(1), Action::First, Action::Last, Action::SelectAll, Action::FocusSearch, Action::Nudge(1), Action::Remove] {
            assert!(!applies_in_view(action), "{action:?}");
        }
        for action in [Action::PlayPause, Action::Seek(5000), Action::Previous, Action::Next, Action::Escape, Action::LyricsView] {
            assert!(applies_in_view(action), "{action:?}");
        }
    }
}
