# Music Player

A local music player for Windows and macOS, written in Rust. It plays MP3, FLAC, WAV, OGG and
M4A files from a folder on your computer. A terminal version shares the same playback engine.

- Your library, read from a folder and its subfolders, with titles, artists, albums and cover art
  from the files' tags (or a `cover.jpg` / `folder.jpg` next to them).
- Search, sortable columns, shuffle, repeat (all or one) and a play queue: right-click a song and
  choose **Play next** or **Add to queue**.
- Keyboard media keys and headset buttons work, and the song shows up in the Windows media flyout
  and the macOS Now Playing / Control Center.
- Remembers your music folder, volume, shuffle, repeat and window size.

## Using the desktop app

The app opens the project's `music` folder (next to `core/`, `tui/` and `desktop/`). To use a
different folder, pick it with the folder button at the top left; the app remembers your choice.

| Key | Action |
|---|---|
| Space | Play or pause |
| Enter | Play the selected song |
| ↑ / ↓ | Move the selection |
| Shift+↑ / Shift+↓ | Select more songs |
| Ctrl+A (⌘A) | Select every song shown |
| ← / → | Skip back / forward 5 seconds |
| Ctrl+← / Ctrl+→ (⌘ on a Mac) | Previous / next song |
| Ctrl+F (⌘F) | Search |
| Esc | Clear the search, or go back from an album, artist or genre |

Double-click a song to play it. Playback continues through the list as it was shown, so searching
for an album and playing its first song plays that album.

Use the tabs at the top to browse by **Songs**, **Albums**, **Artists** or **Genres**. Click an album,
artist or genre to open its page, which has **Play** and **Shuffle** buttons. A song credited to
several artists ("Tak, Hatsune Miku") is listed under each of them.

To fix song details, select one or more songs (Ctrl-click, Shift-click or Ctrl+A; ⌘ on a Mac),
right-click and choose **Edit…**. You can change the title, artist, album and genre. Changes are saved
into the music files, so other players see them too. When editing several songs, only the fields you
fill in change. Everything else in the files (covers, track numbers, other apps' fields) stays as it
is. If a song can't be saved (a read-only file, say), the dialog lists it and why; the others are
saved. There's no undo, so to revert a change, edit the songs again.

## Building

Everything builds with Rust and the Tauri CLI; no Node.js is needed.

1. Install Rust from <https://rustup.rs> (1.90 or newer).
2. Install the Tauri CLI: `cargo install tauri-cli --version "^2" --locked`
3. Platform tools:
   - **Windows:** Microsoft C++ Build Tools (installed with Visual Studio or on their own).
     WebView2 is already part of Windows 10 and 11.
   - **macOS:** Xcode Command Line Tools: `xcode-select --install`

### Windows installer

```
cd desktop
cargo tauri build
```

This produces two installers:

- `target/release/bundle/nsis/Music Player_0.1.0_x64-setup.exe`: the one to send to friends.
  It installs for the current user, without asking for admin rights.
- `target/release/bundle/msi/Music Player_0.1.0_x64_en-US.msi`

### macOS app (Apple Silicon and Intel)

On a Mac:

```
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cd desktop
cargo tauri build --target universal-apple-darwin
```

The disk image is `target/universal-apple-darwin/release/bundle/dmg/Music Player_0.1.0_universal.dmg`.
It runs on both Apple Silicon and Intel Macs. The app itself is in `…/bundle/macos/Music Player.app`.

## For friends: opening the app the first time

The app isn't signed with a paid developer certificate, so your computer warns you the first time.

**Windows:** if "Windows protected your PC" appears, click **More info**, then **Run anyway**.

**macOS:** open the `.dmg` and drag **Music Player** into **Applications**. Then:

1. In Applications, Control-click (or right-click) **Music Player** and choose **Open**, then **Open** again.
2. If macOS only offers **Done** or **Move to Trash**, open **System Settings → Privacy & Security**,
   scroll down and click **Open Anyway** next to the Music Player message.
3. If it says the app "is damaged", run this once in Terminal, then open it again:
   `xattr -cr "/Applications/Music Player.app"`

## Development

| Task | Command |
|---|---|
| Run the desktop app | `cargo run -p music-desktop`, or add `-- <music folder>` for another folder |
| Run the terminal player | `cargo run -p music-player`, or add `-- <music folder>` for another folder |
| Run all tests | `cargo test --workspace` |
| Play through the real sound device in a test | `cargo test -p music-core -- --ignored` |
| Make a small tagged test library | `cargo run -p music-core --example make_test_library --features test-util -- <folder>` |

The project is a Cargo workspace:

- `core/`: library scanning, tags, cover art, the play queue and the audio engine (rodio).
- `tui/`: the terminal player (ratatui).
- `desktop/`: the Tauri app. The Rust backend is in `src/`; the interface is plain HTML, CSS and
  JavaScript in `ui/`.
- `desktop/ui-dev/`: helpers for working on the interface. `mock-tauri.js` fakes the backend so
  `ui/` can be opened in a normal browser.
- `music/`: the music library both players open by default. Git ignores it, so audio files are
  never committed.

The app keeps its settings and tag cache in `%APPDATA%` and `%LOCALAPPDATA%` under
`com.musicplayer.desktop` on Windows, and in `~/Library/Application Support` and `~/Library/Caches`
on macOS.
