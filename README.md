# Music Player

A local music player for Windows and macOS, written in Rust. It plays MP3, FLAC, WAV, OGG and
M4A files from a folder on your computer. A terminal version shares the same playback engine.

- Your library, read from a folder and its subfolders, with titles, artists, albums and cover art
  from the files' tags (or a `cover.jpg` / `folder.jpg` next to them).
- Search, sortable columns, shuffle, repeat (all or one) and a play queue: right-click a song and
  choose **Play next** or **Add to queue**.
- Playlists that other players can open, and your own photos for albums, artists, genres and
  playlists.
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
| Esc | Clear the search, or go back from an album, artist, genre or playlist |
| Alt+↑ / Alt+↓ (⌥ on a Mac) | On a playlist's page, move the selected songs up or down |
| Delete | On a playlist's page, remove the selected songs from the playlist |

Double-click a song to play it. Playback continues through the list as it was shown, so searching
for an album and playing its first song plays that album.

Use the tabs at the top to browse by **Songs**, **Albums**, **Artists**, **Genres** or **Playlists**.
Click an album, artist, genre or playlist to open its page, which has **Play** and **Shuffle**
buttons. A song credited to several artists ("Tak, Hatsune Miku") is listed under each of them. The
⚙ button at the top right opens Settings, where the Albums, Artists, Genres and Playlists tabs can
each show cards with pictures or a list.

Settings also changes how the app looks, at once and remembered:

- **Color:** Match Windows (Match system on a Mac) follows the system's light or dark mode as it
  changes; Light or Dark keeps one.
- **Accent:** the look's own color, or one of ten others, for buttons, the playing song and
  selections.
- **Look:** nine designed looks, each in light and dark: Material Grey (the default), Glass (the
  playing song's cover glows behind frosted panels), Studio, Vinyl, Neon, Future, DJ, Konosuba and
  Blue Archive.

**Lossless:** on Windows, Settings → Sound → Lossless (exclusive) plays songs exactly as they're stored,
at their own sample rate and bit depth. Other apps can't play sound meanwhile, and the volume is set on
your speakers or DAC. The badge in the player shows Bit-perfect, Exclusive (MP3 and AAC), or Shared when
a song couldn't take the speakers.

**Lyrics:** the Lyrics tab beside Up next (or the L key for a full-window view) shows the song's lyrics,
highlighted line by line when they're synced. Lyrics come from the song file when it has them, otherwise
from LRCLIB (lrclib.net), a free lyrics database; they're kept in the app's cache and your files aren't
changed. Use **Find lyrics…** to pick other lyrics, and Settings → Lyrics to turn online lookups off.

To fix song details, select one or more songs (Ctrl-click, Shift-click or Ctrl+A; ⌘ on a Mac),
right-click and choose **Edit…**. You can change the title, artist, album and genre. Changes are saved
into the music files, so other players see them too. When editing several songs, only the fields you
fill in change. Everything else in the files (covers, track numbers, other apps' fields) stays as it
is. If a song can't be saved (a read-only file, say), the dialog lists it and why; the others are
saved. There's no undo, so to revert a change, edit the songs again.

**Video features:** Settings → Appearance → Video features off leaves a lighter app that only plays
music: no videos, no YouTube tab and nothing downloading. Your songs and downloaded videos stay where
they are, and downloads still waiting carry on when it's turned back on.

**Videos on Linux:** with [mpv](https://mpv.io) installed, a song's video plays in mpv's own window,
following the song, instead of over its cover. Closing the window leaves that video closed until
another one comes up; Show videos turns them off. Without mpv, videos play over the cover.

### Playing on your phone

Settings → Phones & other devices → **Host on this network** lets a phone or any other device on the
same Wi-Fi browse your library and playlists and play songs in its browser, with nothing to install.
The sound plays on that device, and hosting lasts while the app is open.

Open the address Settings shows (like `http://192.168.1.20:8734`) and enter the code shown beside it.
Each device asks once; **New code** signs every device out. If a device can't connect, allow Music
Player through the PC's firewall.

Hosting is off until you turn it on, answers only devices on your home network, and can't change
anything. The connection isn't encrypted, so use it on networks you trust. Songs play in the formats
the device's browser supports; a song it can't play (OGG or Opus on older iPhones, say) is skipped.

### Playlists

To make a playlist, select songs, right-click and choose **Add to playlist ▸ New playlist…**, or use
**New playlist** on the Playlists tab. **Add to playlist ▸** adds songs to an existing one, skipping
songs it already has. Right-click a playlist, or use **⋯** on its page, to rename or delete it;
deleting a playlist keeps its songs in your library.

On a playlist's page, drag songs to put them in another order, or press Alt+↑ / Alt+↓. Remove songs
with **Remove from playlist** or the Delete key. Moving works while the songs show in playlist
order, not while they're searched or sorted by a column (a third click on the column's header turns
sorting off).

Playlists are `.m3u8` files in the `My Playlists` folder inside your music folder, so other players
can open them too, and playlists copied there show up after a rescan. If a song's file is moved or
renamed, the playlist still lists it, greyed out as **Not found**; it plays again once the file is
back where it was and the folder is rescanned.

### Photos

Right-click an album, artist, genre or playlist and choose **Change photo…**, or drop an image file
on the big picture at the top of its page. Photos are scaled down to 1200 pixels at most.

- **Albums:** the photo is saved into each of the album's music files as its cover, so other
  players show it too. The files' other details stay as they are. **Remove photo** takes the
  covers out of the files.
- **Artists, genres and playlists:** the photo is saved as a JPEG in the `.artwork` folder inside
  your music folder (in its `artists`, `genres` or `playlists` folder). Without a photo, an artist
  shows a cover from their songs, and a playlist shows the covers of four of its albums, or its
  first song's cover when it has songs from fewer albums.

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
- `desktop/web/`: the page phones open when hosting is on, served by `desktop/src/host/`.
- `desktop/ui-dev/`: helpers for working on the interface. `mock-tauri.js` fakes the backend so
  `ui/` can be opened in a normal browser.
- `music/`: the music library both players open by default. Git ignores it, so audio files are
  never committed.

The app keeps its settings and tag cache in `%APPDATA%` and `%LOCALAPPDATA%` under
`com.musicplayer.desktop` on Windows, and in `~/Library/Application Support` and `~/Library/Caches`
on macOS.
