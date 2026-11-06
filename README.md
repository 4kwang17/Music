# Music Player

A local music player for Windows, macOS and Linux, written in Rust with egui. It plays MP3, FLAC,
WAV, OGG and M4A files from a folder on your computer. A terminal version shares the same playback
engine.

- Your library, read from a folder and its subfolders, with titles, artists, albums and cover art
  from the files' tags (or a `cover.jpg` / `folder.jpg` next to them).
- Search, sortable columns, shuffle, repeat (all or one) and a play queue: right-click a song and
  choose **Play next** or **Add to queue**.
- Playlists that other players can open, and your own photos for albums, artists, genres and
  playlists.
- Keyboard media keys and headset buttons work, and the song shows up in the Windows media flyout,
  the macOS Now Playing / Control Center and the Linux desktop's media controls (MPRIS).
- Remembers your music folder, volume, shuffle, repeat, the tab you were on, and the window's size
  (and whether it was maximized).

## Using the app

Run it with `cargo run --release -p music-app` (see [Building](#building)). It opens the project's
`music` folder (next to `core/`, `tui/` and `app/`) the first time; to use a different folder, pick
it with the folder button at the top left, and the app remembers it. To open another folder just
once, start it with the folder: `cargo run --release -p music-app -- <music folder>`. The ⟳ button
beside the folder button (**Rescan folder**) reads the folder again, for songs and playlists added or
changed outside the app. Opening the app a second time brings the open window to the front (on
Wayland, the desktop may only flag it as wanting attention).

| Key | Action |
|---|---|
| Space | Play or pause |
| Enter | Play the selected song |
| ↑ / ↓ | Move the selection |
| Shift+↑ / Shift+↓ | Select more songs |
| Ctrl+A (⌘A) | Select every song shown |
| ← / → | Skip back / forward 5 seconds |
| Ctrl+← / Ctrl+→ (⌘ on a Mac) | Previous / next song |
| Page Up / Page Down, Home / End | Move the selection a page, or to the first or last song |
| L | Open or close the full-window lyrics |
| Ctrl+F (⌘F) | Search (what's in the field is selected, to type over) |
| Esc | Clear the search, or go back from an album, artist, genre or playlist |
| Alt+↑ / Alt+↓ (⌥ on a Mac) | On a playlist's page, move the selected songs up or down |
| Delete | On a playlist's page, remove the selected songs from the playlist |

Double-click a song to play it. Playback continues through the list as it was shown, so searching
for an album and playing its first song plays that album. Click the playing song in the player to
show it in the Songs list.

Use the tabs at the top to browse by **Songs**, **Albums**, **Artists**, **Genres** or **Playlists**;
the app opens on the tab you left it on. Click an album, artist, genre or playlist to open its page,
which has **Play** and **Shuffle** buttons. A song credited to several artists ("Tak, Hatsune Miku")
is listed under each of them. The ⚙ button at the top right opens Settings, where the Albums,
Artists, Genres and Playlists tabs can each show cards with pictures or a list.

Settings also changes how the app looks, at once and remembered:

- **Color:** Match Windows (Match system elsewhere) follows the system's light or dark mode as it
  changes; Light or Dark keeps one.
- **Accent:** the look's own color, or one of ten others, for buttons, the playing song and
  selections.
- **Look:** nine designed looks, each in light and dark: Material Grey (the default), Glass (the
  playing song's cover glows behind frosted panels), Studio, Vinyl, Neon, Future, DJ, Konosuba and
  Blue Archive. Nothing in them moves on its own: covers and records stand still, and the window
  only redraws when something changes. On a narrow window each look keeps its colours and rows in
  the plain layout.

**Lossless:** on Windows, Settings → Sound → Lossless (exclusive) plays songs exactly as they're stored,
at their own sample rate and bit depth. Other apps can't play sound meanwhile, and the volume is set on
your speakers or DAC. The badge in the player shows Bit-perfect, Exclusive (MP3 and AAC), or Shared when
a song couldn't take the speakers.

**Lyrics:** the Lyrics tab beside Up next (or the L key for a full-window view) shows the song's lyrics,
highlighted line by line when they're synced. Lyrics come from the song file when it has them, otherwise
from LRCLIB (lrclib.net), a free lyrics database; they're kept in the app's cache and your files aren't
changed. Use **⋯ → Find lyrics…** on the Lyrics tab to pick other lyrics, paste or open your own
(`.lrc` or text), or **Sync…** plain lyrics by pressing Space as each line starts. Settings → Lyrics
turns online lookups off, adds NetEase as a second source, and can save lyrics as `.lrc` files beside
the songs.

To fix song details, select one or more songs (Ctrl-click, Shift-click or Ctrl+A; ⌘ on a Mac),
right-click and choose **Edit…**. You can change the title, artist, album and genre. Changes are saved
into the music files, so other players see them too. When editing several songs, only the fields you
fill in change. Everything else in the files (covers, track numbers, other apps' fields) stays as it
is. If a song can't be saved (a read-only file, say), the dialog lists it and why; the others are
saved. There's no undo, so to revert a change, edit the songs again. Settings → Advanced → **Find
genres…** looks up genres for the songs without one (from Apple Music and Deezer) and saves the ones
you keep.

### Playlists

To make a playlist, select songs, right-click and choose **Add to playlist ▸ New playlist…**, or use
**New playlist** on the Playlists tab. **Add to playlist ▸** adds songs to an existing one, skipping
songs it already has. Right-click a playlist, or use **⋯** on its page, to rename or delete it;
deleting a playlist keeps its songs in your library.

On a playlist's page, drag songs to put them in another order (Esc cancels a drag), or press
Alt+↑ / Alt+↓. Remove songs
with **Remove from playlist** or the Delete key. Moving works while the songs show in playlist
order, not while they're searched or sorted by a column (a third click on the column's header turns
sorting off).

Playlists are `.m3u8` files in the `My Playlists` folder inside your music folder, so other players
can open them too, and playlists copied there show up after a rescan. If a song's file is moved or
renamed, the playlist still lists it, greyed out as **Not found**; it plays again once the file is
back where it was and the folder is rescanned.

### Photos

Right-click an album, artist, genre or playlist and choose **Change photo…**, or drop an image file
on the big picture at the top of its page (on Windows, macOS and X11; Wayland doesn't pass dropped
files to the app). Photos are scaled down to 1200 pixels at most.

- **Albums:** the photo is saved into each of the album's music files as its cover, so other
  players show it too. The files' other details stay as they are. **Remove photo** takes the
  covers out of the files.
- **Artists, genres and playlists:** the photo is saved as a JPEG in the `.artwork` folder inside
  your music folder (in its `artists`, `genres` or `playlists` folder). Without a photo, an artist
  shows a cover from their songs, and a playlist shows the covers of four of its albums, or its
  first song's cover when it has songs from fewer albums.

## Building

There are no installers: build it with Cargo and run it from the project folder.

1. Install Rust from <https://rustup.rs> (1.95 or newer).
2. Platform tools:
   - **Windows:** the Microsoft C++ Build Tools (installed with Visual Studio or on their own).
   - **macOS:** the Xcode Command Line Tools: `xcode-select --install`.
   - **Linux:** a C compiler, `pkg-config`, and the ALSA and D-Bus development packages
     (Debian/Ubuntu: `sudo apt install build-essential pkg-config libasound2-dev libdbus-1-dev`;
     Fedora: `sudo dnf install gcc pkgconf alsa-lib-devel dbus-devel`). The window runs on Wayland
     or X11; the file pickers use the desktop's XDG portal (`xdg-desktop-portal`).
3. Build and run:

```
cargo run --release -p music-app
```

`cargo build --release` builds it (and the terminal player) into `target/release/`: the program is
`music-app` (`music-app.exe` on Windows). On Windows it carries its icon and the name Music Player,
which the taskbar and the media flyout show.

## Development

| Task | Command |
|---|---|
| Run the app | `cargo run --release -p music-app`, or add `-- <music folder>` for another folder |
| Run the terminal player | `cargo run -p music-player`, or add `-- <music folder>` for another folder |
| Draw a look without saving it | `cargo run --release -p music-app -- --look vinyl --dark` (also `--character aqua`) |
| Check Windows and macOS builds from Linux | `app/cross-check.sh` |
| Run all tests | `cargo test --workspace` |
| Play through the real sound device in a test | `cargo test -p music-core -- --ignored` |
| Make a small tagged test library | `cargo run -p music-core --example make_test_library --features test-util -- <folder>` |

The project is a Cargo workspace:

- `core/`: library scanning, tags, cover art, the play queue and the audio engine (rodio).
- `tui/`: the terminal player (ratatui).
- `backend/`: the app's backend (crate `music-backend`): library, playback, lyrics, playlists and
  photos. A UI starts it, calls its methods (`src/api/`) and listens to its events
  (`src/events.rs`); what the window shows is worked out in `src/view/` (search, sorting, groups,
  tap to sync).
- `app/`: the app (`music-app`, egui): the window and its screens in `src/ui/`, the layouts in
  `src/app/layouts.rs`, and each look's colours and drawings in `src/theme.rs` and `src/looks/`.
- `music/`: the music library both players open by default. Git ignores it, so audio files are
  never committed.
- `documents/`: the design specs, implementation plans and test checklists
  ([index](documents/README.md)). The checklists say what to check by hand on Windows, macOS and
  Linux.

Until November 2026 the app was a Tauri app with an HTML, CSS and JavaScript interface; the egui
app was matched to it, and comments in `app/` cite its files (`styles.css`, `looks/vinyl.css`,
`main.js`, …). They can still be read in the last commit that had them:
`git show 8947b32^:desktop/ui/looks/vinyl.css`.

The app keeps its settings and caches (tags, lyrics) under `com.musicplayer.desktop`: in
`%APPDATA%` and `%LOCALAPPDATA%` on Windows, `~/Library/Application Support` and `~/Library/Caches`
on macOS, and `~/.config` and `~/.cache` on Linux (the same folders the Tauri app used, so
settings carry over).

Earlier versions could time lyrics on the PC, cut out pictures for the looks, host a page for
phones and show names in other languages through aliases (Settings → Language). Those features are
gone. The files they left can be deleted to free space: the `models` folder in the cache folder (up
to about 600 MB), the `pictures` folder in the settings folder, and `aliases.json` there if you no
longer want your aliases.
