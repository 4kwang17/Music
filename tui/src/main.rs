mod app;
mod ui;

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Result, bail};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

use app::App;

fn main() -> Result<()> {
    let root = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(default_music_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    if !root.is_dir() {
        bail!("not a directory: {}", root.display());
    }

    println!("Scanning {} ...", root.display());
    let library = music_core::scan(&root, None, |_, _| {});
    if library.tracks.is_empty() {
        bail!(
            "no audio files (mp3/flac/wav/ogg/m4a) found in {}\nusage: music-player [MUSIC_DIR]",
            root.display()
        );
    }

    let mut app = App::new(library)?;
    let terminal = ratatui::init();
    let result = run(terminal, &mut app);
    ratatui::restore();
    result
}

fn default_music_dir() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    let dir = PathBuf::from(home).join("Music");
    dir.is_dir().then_some(dir)
}

fn run(mut terminal: DefaultTerminal, app: &mut App) -> Result<()> {
    while !app.should_quit {
        terminal.draw(|f| ui::draw(f, app))?;
        if event::poll(Duration::from_millis(200))?
            && let Event::Key(key) = event::read()?
        {
            // Windows reports both press and release; only act on presses.
            if key.kind == KeyEventKind::Press {
                handle_key(app, key.code, key.modifiers);
            }
        }
        app.tick();
    }
    Ok(())
}

fn handle_key(app: &mut App, code: KeyCode, mods: KeyModifiers) {
    if mods.contains(KeyModifiers::CONTROL) && code == KeyCode::Char('c') {
        app.should_quit = true;
        return;
    }

    if app.searching {
        match code {
            KeyCode::Esc => {
                app.searching = false;
                app.clear_search();
            }
            KeyCode::Enter => app.searching = false,
            KeyCode::Backspace => app.pop_search(),
            KeyCode::Up => app.move_selection(-1),
            KeyCode::Down => app.move_selection(1),
            KeyCode::Char(c) => app.push_search(c),
            _ => {}
        }
        return;
    }

    match code {
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Esc if !app.search.is_empty() => app.clear_search(),
        KeyCode::Up | KeyCode::Char('k') => app.move_selection(-1),
        KeyCode::Down | KeyCode::Char('j') => app.move_selection(1),
        KeyCode::PageUp => app.move_selection(-10),
        KeyCode::PageDown => app.move_selection(10),
        KeyCode::Home | KeyCode::Char('g') => app.select_first(),
        KeyCode::End | KeyCode::Char('G') => app.select_last(),
        KeyCode::Enter => app.play_selected(),
        KeyCode::Char(' ') => app.toggle_pause(),
        KeyCode::Char('n') => app.next(),
        KeyCode::Char('p') => app.previous(),
        KeyCode::Char('x') => app.stop(),
        KeyCode::Left => app.seek_by(-5),
        KeyCode::Right => app.seek_by(5),
        KeyCode::Char('+') | KeyCode::Char('=') => app.change_volume(0.05),
        KeyCode::Char('-') => app.change_volume(-0.05),
        KeyCode::Char('s') => app.toggle_shuffle(),
        KeyCode::Char('r') => app.cycle_repeat(),
        KeyCode::Char('c') => app.jump_to_current(),
        KeyCode::Char('/') => app.searching = true,
        _ => {}
    }
}
