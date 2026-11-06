# Music Player desktop app (Windows + macOS) design

> **Superseded** 2026-11-06: the Tauri app was replaced by the egui app (`specs/2026-11-05-egui-everywhere-design.md`) and deleted. Kept as a record.

Date: 2026-10-20
Status: approved in chat; awaiting written-spec review

## 1. Goal

Turn the existing Rust terminal music player into a double-clickable desktop
application for Windows and macOS. The user will share it with a few friends as
installers. The terminal player keeps working, and both apps share one playback
and library core.

### Decisions (from the user)

| Topic | Decision |
|---|---|
| Audience | Friends / a few people: real installers, unsigned, with "how to open" notes |
| GUI framework | Tauri 2 (stable 2.12.x; Tauri 3 is still alpha and is not used) |
| UI code | Plain HTML/CSS/JS ES modules, no npm packages, no bundler |
| macOS builds | The user builds on their own Mac; no CI |
| Extras beyond the TUI | Tags & album art, media keys & OS media controls, play queue |
| Later phase | Auto lyrics, after this build is complete (out of scope here) |
| App name | "Music Player", bundle identifier `com.musicplayer.desktop` |

## 2. Workspace layout

The single-crate project becomes a Cargo workspace (`resolver = "3"`, edition 2024):

```
MUSIC/
  Cargo.toml              workspace: members = ["core", "tui", "desktop"]
  core/                   crate `music-core` (lib)
    src/lib.rs
    src/library.rs        Track, Library, scan(), tag reading, sorting
    src/cache.rs          scan cache (JSON)
    src/cover.rs          cover-art lookup
    src/queue.rs          PlayQueue: pure ordering logic, no audio
    src/output.rs         AudioOutput: owns the OS audio device on its own thread
    src/engine.rs         Engine: PlayQueue + rodio Player + error handling
  tui/                    crate `music-player` (bin name unchanged)
    src/main.rs, app.rs, ui.rs   (moved from src/, now built on music-core)
  desktop/                crate `music-desktop` (Tauri app)
    Cargo.toml, build.rs, tauri.conf.json, capabilities/default.json
    icons/                icon.svg source + generated platform icons
    src/main.rs           entry point, plugins, setup, protocol
    src/commands.rs       #[tauri::command] handlers
    src/backend.rs        AppState, background scan, ticker thread
    src/media.rs          OS media controls (souvlaki)
    src/settings.rs       persisted settings
    ui/                   index.html, styles.css, js/*.js
  docs/                   this spec and the implementation plan
  README.md               build steps (Windows, macOS) + notes for friends
```

## 3. music-core

### 3.1 Library (`library.rs`)

```rust
pub type TrackId = u32;              // index into Library::tracks

pub struct TrackMeta {               // Serialize + Deserialize (cached)
    pub title: String,               // tag title, else file stem
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub duration_ms: Option<u64>,
}

pub struct Track { pub id: TrackId, pub path: PathBuf, pub folder: String, pub meta: TrackMeta }
pub struct Library { pub root: PathBuf, pub tracks: Vec<Track> }

pub fn scan(root: &Path, cache: Option<&Path>, progress: impl FnMut(usize, usize)) -> Library
```

- Extensions: mp3, flac, wav, ogg, oga, m4a, mp4, aac (case-insensitive), the same as the TUI.
- Two phases. First walk the tree to collect paths, following symlinks the
  way the TUI does. Then read metadata with `progress(done, total)`.
- Tags come from `lofty`, using the primary tag or else the first tag. Duration comes from
  `lofty` properties. Unreadable files are still listed with file-stem titles.
- `folder` is the parent directory relative to `root`.
- Sort order sets the `TrackId`s. The key is (artist key, album, disc, track, path),
  where artist key = album artist, else artist. Comparison is case-insensitive.
  Tracks with no artist and no album sort last, by path.

### 3.2 Scan cache (`cache.rs`)

- JSON file `{ "version": 1, "root": "...", "entries": [{ "path", "mtime_ms", "size", "meta" }] }`.
- An entry is reused only when path, mtime and size all match. Otherwise the tags are re-read.
- After every scan the cache is rewritten with the current files only, so
  deleted files are pruned. Switching to another root rebuilds it.
- A missing, corrupt or wrong-version file is ignored and the scan does a full read.
  Cache problems never fail a scan.
- The TUI passes no cache, so its behaviour is unchanged. The desktop app passes
  `<app cache dir>/library-cache.json`.

### 3.3 Cover art (`cover.rs`)

`pub fn find_cover(track: &Path) -> Option<Cover>` with `Cover { data: Vec<u8>, mime: String }`:

1. The embedded picture of type CoverFront, else the first embedded picture.
2. Else the first image in the track's folder named `cover|folder|front|album` with
   the extension `.jpg|.jpeg|.png`, matched case-insensitively.

### 3.4 Play queue rules (`queue.rs`, pure logic, fully unit-tested)

```rust
pub enum Repeat { Off, All, One }          // serialized "off" | "all" | "one"
pub enum Jump { Queue(usize), Context(usize) }     // index into queue / into order

pub struct PlayQueue { /* context, order, pos, queue, current, shuffle, repeat, rng */ }
```

- **Context:** `set_context(ids, start)` snapshots the list the user played from
  (the whole library or the current search results). It sets
  `current = ids[start]`. Later changes to the search do not affect it. The user
  queue is kept.
- **Order:** with shuffle off, `order = 0..n` and `pos = start`. With shuffle on,
  `order = [start] + Fisher–Yates(rest)` and `pos = 0`. The RNG is xorshift64, seeded
  from the clock in production and fixed in tests.
- **`next()`** (manual Next and automatic advance):
  1. If the user queue is non-empty, pop its front and play it (`from_queue = true`).
     `pos` does not move.
  2. Else, if `pos + 1 < len`, move `pos` forward and play `context[order[pos]]`.
  3. Else, at the end: with `Repeat::All` or `Repeat::One`, wrap to `pos = 0`,
     reshuffling first when shuffle is on. With shuffle, the first track of the new
     order must not equal the last one played when `len > 1`. `advance()` never gets
     here under Repeat One, so in practice this only wraps on a manual Next or a
     skip after a failure.
  4. Else return `None`, clear `current` and set `pos = None`, so a later Play starts over.
- **`advance()`** (end of track): with `Repeat::One` it returns `current` again.
  Otherwise it is `next()`.
- **`previous()`:** when the current track came from the queue, return to the
  context track at `pos`. Else, if `pos > 0`, step back. Else, at `pos == 0`,
  wrap to the last track with `Repeat::All`, otherwise return the current track
  again (a restart). The rule that restarts the track after 3 seconds lives in the
  engine, because it needs the playback position.
- **`set_shuffle(on)`:** rebuild `order` so the current context track stays current.
  When turning shuffle on, that track becomes `order[0]` and `pos = 0`.
- **Queue editing:**
  - `play_next(ids)` inserts at the front, keeping the order of `ids`.
  - `add_to_queue(ids)` appends.
  - `remove_from_queue(i)` and `clear_queue()` edit the queue.
  - `jump(Jump::Queue(i))` removes queue items `0..=i` and plays item `i`.
  - `jump(Jump::Context(k))` sets `pos = k` and plays it.
- **`upcoming(limit)`:** returns the full user queue, then up to `limit`
  context entries `(TrackId, order index)` after `pos`. With `Repeat::All`
  and no shuffle, the list continues from the start after the end.
- **`clear()`** resets everything; it is used when the library changes. **`stop()`**
  clears `current` only.

### 3.5 Audio output and engine (`output.rs`, `engine.rs`)

- **`AudioOutput::open()`:** spawns a dedicated thread that opens the default device
  (`rodio::DeviceSinkBuilder::open_default_sink()`, `log_on_drop(false)`). That thread
  sends back a clone of the `Mixer` and then blocks until `AudioOutput` is dropped.
  This keeps the non-`Send` device sink on one thread, so `Engine` can be `Send` and
  live in a `Mutex` in the desktop app.
- **`Engine`** owns `Arc<Library>`, `PlayQueue`, a `rodio::Player` connected to the
  mixer, the volume (clamped to 0.0–1.5 as in the TUI) and the current duration.
  Its API covers:
  - `play_context`, `toggle_play`, `next`, `previous` (restarts the track after 3 s),
    `seek(Duration)`, `seek_by(secs)`
  - `set_volume`, `set_shuffle`, `set_repeat`
  - queue edits mirroring `PlayQueue`
  - `stop`, `set_library` (stops playback and clears the queue)
  - `tick() -> bool`: true if the track changed
  - `state() -> PlayerState`
  - `take_error() -> Option<String>`
- **Loading** a track: open the file, `Decoder::try_from(file)`, `clear()`,
  `append()`, `play()`. The duration is the decoder's `total_duration()`, else the
  metadata duration.
- **Failures:** an unplayable file sets an error message ("Couldn't play X: …") and
  the engine moves on with `next()` (never `advance()`, so Repeat One cannot loop on
  a broken file). It stops after `context + queue` consecutive failures.
- **`tick()`:** if there is a current track and the player is empty, call `advance()` and load the result.
- **`PlayerState`** (Serialize, camelCase): `current`, `playing`, `positionMs`,
  `durationMs`, `volume`, `shuffle`, `repeat`, `queue: [TrackId]`,
  `upNext: [{ track, orderIndex }]` (limit 50).

## 4. TUI (`tui/`)

- The code moves from `src/` into the `tui` crate. `App` keeps only UI state:
  list state, the visible ids, the search text and mode, the status line and the quit flag.
- Playback goes through `music_core::Engine`. Enter calls `play_context(visible, selected)`.
  Key bindings are unchanged.
- The list shows the tag title, with artist and album dimmed. Search also matches
  artist and album.
- Behaviour changes, accepted in the design review:
  - Next and previous follow the snapshotted context, not the live filter.
  - Shuffle uses a shuffled order instead of picking at random each time.
  - The default order is the tag-based library sort.
  - Unplayable files are skipped instead of stopping playback.

## 5. Desktop app (`desktop/`)

### 5.1 Backend

- Dependencies:
  - `tauri` 2.12
  - `tauri-build` 2.7
  - `tauri-plugin-dialog` 2.x: the folder picker, called from Rust
  - `tauri-plugin-single-instance` 2.x: a second launch focuses the main window
  - `tauri-plugin-window-state` 2.x: remembers window size and position
  - `souvlaki` 0.8
  - `serde`, `serde_json`
- `#![windows_subsystem = "windows"]` in release, so no console window appears.
- `AppState`:
  - `engine: Mutex<Option<Engine>>`: `None` when no audio device opened; the UI
    shows a banner and browsing still works
  - `library: RwLock<Arc<Library>>`
  - `settings: Mutex<Settings>` with a dirty flag
  - `scan_generation: AtomicU64`: results from a superseded scan are dropped
- Startup:
  1. Load settings.
  2. Pick the library dir: the CLI argument, else the saved `libraryDir`,
     else the project's `music/` folder if it exists, else none (the UI shows
     "Choose your music folder"). The terminal player also defaults to `music/`.
     (Changed later on 2026-10-20 from `~/Music`, which is the Apple Music library.)
  3. Open the engine and apply the saved volume, shuffle and repeat.
  4. Start the background scan and the ticker.
- **Ticker thread** (every 200 ms):
  - lock the engine and run `tick()`
  - emit `player-state` on changes and `player-position` while playing
  - emit `player-error` for `take_error()`
  - update the media controls
  - save the settings when dirty (at most once a second)
  Playback and auto-advance therefore keep working while the window is minimized.
- **Lock rule:** never call into the OS media controls or emit events while holding the
  engine lock. Take a snapshot, drop the lock, then act.
- **Commands** (JS uses camelCase argument names):
  - library: `get_library`, `choose_folder` (dialog then rescan), `rescan`
  - playback: `get_state`, `play_context(trackIds, startIndex)`, `toggle_play`,
    `next_track`, `previous_track`, `stop`, `seek(positionMs)`, `set_volume(volume)`,
    `set_shuffle(on)`, `set_repeat(mode)`
  - queue: `play_next(trackIds)`, `add_to_queue(trackIds)`, `remove_from_queue(index)`,
    `clear_queue`, `jump_to_queue(index)`, `jump_to_context(orderIndex)`
  - Errors return a string that the UI shows as a toast.
- **Events:**
  - `library-scan {done,total}`, throttled to 10 per second
  - `library-changed {}`; the UI then calls `get_library`
  - `player-state`, `player-position {positionMs,durationMs}`, `player-error {message}`
- **Cover protocol:** a custom URI scheme `cover`, built in JS with
  `convertFileSrc("<id>", "cover")` plus `?g=<scan generation>`. It returns the image
  bytes with the right MIME type, or 404.
- **CSP:**
  `default-src 'self'; img-src 'self' data: cover: http://cover.localhost; style-src 'self' 'unsafe-inline'`
  Tauri adds its own IPC sources to this.
- **Settings:** `<app config dir>/settings.json` holds
  `{ libraryDir, volume, shuffle, repeat }`. An unreadable file falls back to defaults.

### 5.2 OS media controls (`media.rs`)

- `souvlaki::MediaControls` is created on the main thread in `setup`. On Windows it
  needs the main window's HWND, taken from its raw window handle.
- **OS to app:** Play, Pause, Toggle, Next, Previous, Stop, SetPosition and Seek events
  call the same engine operations as the UI commands. After each one the app emits
  `player-state`.
- **App to OS:** metadata (title, artist, album, duration, and the cover written to
  `<app cache dir>/now-playing.<ext>` and passed as a `file://` URL) and the playback
  state (playing, paused or stopped, with the position). The calls are routed through
  `run_on_main_thread`, which handles the case where the controls are not `Send`.
- If the media controls fail to initialize, the app logs it and carries on without
  them; this is not fatal.

### 5.3 UI (`desktop/ui/`)

- **Layout:**
  - a header with the folder button (name of the current root), Rescan, search, the
    track count and scan progress
  - the main track table: Title, Artist, Album, Time
  - a right panel with the large cover, title, artist and album, and **Up next**:
    a Queue section with remove and clear, then "Next from Library / Search"
  - a bottom player bar: small cover, title and artist, previous / play-pause / next,
    a seek bar with elapsed and total time, shuffle, repeat (off, all, one), and
    volume with click-to-mute
- **Track table:**
  - virtualized: fixed row height, only the visible rows plus a buffer are in the DOM
  - single selection
  - sortable by clicking a column header (ascending, then descending); the default is
    library order
- **Interaction:**
  - Double-click or Enter plays the track, with the current filtered and sorted view
    as the context.
  - Right-click shows a custom menu with Play, Play next and Add to queue. The native
    webview menu is suppressed.
  - Double-clicking an Up next item jumps to it.
- **Keyboard** (ignored while typing in the search box, except Esc):
  - Space: play/pause
  - Enter: play the selected track
  - ↑/↓: move the selection
  - ←/→: seek 5 s
  - Ctrl/⌘+←/→: previous/next
  - Ctrl/⌘+F: search
  - Esc: clear the search
- **Theme:** follows the OS light/dark setting through CSS custom properties
  (`prefers-color-scheme`).
- **Modules:**
  - `js/api.js`: invoke, listen and cover-URL wrappers around `window.__TAURI__`,
    with `withGlobalTauri: true`
  - `js/tracklist.js`
  - `js/player.js`
  - `js/upnext.js`
  - `js/menu.js`
  - `js/format.js`
  - `js/main.js`
- The right panel is laid out so a Lyrics tab can be added in the lyrics phase.

### 5.4 Window and packaging

- **Window:** 1180×760 by default, 820×520 minimum, titled "Music Player".
- **Bundle targets:** `nsis`, `msi`, `app`, `dmg`; category Music.
  - Windows NSIS installs per user (`installMode: currentUser`), so no admin prompt.
  - macOS uses `signingIdentity: "-"` (ad-hoc) and a minimum system version of 11.0.
    The universal build uses `--target universal-apple-darwin`.
- **Icons:** generated from `desktop/icons/icon.svg` with `tauri icon`.
- **Tauri CLI:** `cargo install tauri-cli --version "^2" --locked`. This needs no Node
  on the Mac. `npx @tauri-apps/cli@2` also works where Node is installed.
- **README:**
  - Windows build: `cargo tauri build` in `desktop/`, producing
    `target/release/bundle/nsis/*.exe` and `msi/*.msi`
  - macOS build: Xcode Command Line Tools, rustup targets
    `aarch64-apple-darwin` and `x86_64-apple-darwin`, then
    `cargo tauri build --target universal-apple-darwin`, producing a universal `.dmg`
  - friend notes: on Windows, SmartScreen "More info → Run anyway"; on macOS,
    right-click → Open or System Settings → Privacy & Security → "Open Anyway",
    with `xattr -cr "/Applications/Music Player.app"` as the fallback

## 6. Error handling summary

| Situation | Behaviour |
|---|---|
| No audio device | App opens, banner "No audio output device", playback commands return an error |
| Unplayable file | Toast "Couldn't play X", skip to next; stop after all candidates fail |
| Seek unsupported | Toast "Seek failed: …", playback continues |
| Folder missing / unreadable | Empty library with "Choose your music folder" |
| Corrupt cache / settings | Ignored; defaults or full rescan |
| Media controls unavailable | Logged; app works without them |

## 7. Testing

- **`music-core`**, written test-first:
  - `queue.rs` unit tests for every rule in §3.4, using a fixed seed
  - `library.rs` / `cache.rs` tests on a temp dir of generated WAV files, some tagged
    through `lofty` in the test: tag fallback, sort order, cache reuse when mtime and
    size match, re-read when the file changes
  - `cover.rs` tests: embedded picture vs folder image
- **Audio smoke test:** an `#[ignore]` engine test plays a generated WAV for ~300 ms and
  asserts that the position advanced. It is run manually on a machine with audio.
- **TUI:** builds; the error paths are checked as before.
- **UI:** `ui/` is served in a browser with a mocked `window.__TAURI__`, used for
  verification only and not shipped. The checks are screenshots, no console errors,
  sorting, search, the context menu and the virtual list scrolling 10k rows.
- **Real app:** the debug app is launched with a generated test library. Screenshots
  confirm the cover, the advancing progress and auto-advance. A simulated
  media-key press (`VK_MEDIA_PLAY_PAUSE`) must pause playback.
- **Packaging:** `cargo tauri build` on Windows produces the NSIS and MSI installers,
  and the built exe launches. macOS is verified by the user on their Mac.

## 8. Out of scope

- Lyrics, which is the next phase. Track metadata (title, artist, album, duration) and
  the right panel are designed so it can be added without restructuring.
- Album and artist grid views, and saved playlists.
- Multiple library folders, and file-system watching (Rescan is manual).
- Multi-select in the track table.
- Gapless playback, and following audio-device changes.
- Auto-update, code signing and notarization, and CI.
