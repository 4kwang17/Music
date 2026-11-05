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
        Key::ArrowUp if mods.shift => Action::Extend(-1),
        Key::ArrowDown if mods.shift => Action::Extend(1),
        Key::ArrowUp if !mods.alt => Action::Move(-1),
        Key::ArrowDown if !mods.alt => Action::Move(1),
        Key::PageUp => Action::Page(-1),
        Key::PageDown => Action::Page(1),
        Key::Home => Action::First,
        Key::End => Action::Last,
        _ => return None,
    })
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
}
