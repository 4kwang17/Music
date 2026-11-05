# egui everywhere, phase 2: the egui shell on every system — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A new egui app, `music-app`, that opens the library and plays it on Windows, macOS and Linux: top bar with tabs and search, the Songs list, the player bar, the keyboard shortcuts, one instance, the OS media controls, settings and window size kept, the Material look in light and dark, and one frosted panel to prove the blur on each system.

**Architecture:** `app/` is an eframe (glow) binary that starts `music_backend::start` inside eframe's creator, receives `Event`s on a channel (each send asks egui to repaint), and keeps a view model (`model.rs`) built on phase 1's `music_backend::view`. Drawing code is thin; everything testable lives in pure functions and the model. Nothing animates (spec §6.2): egui's animation time is 0, wheel scrolling is instant, the caret doesn't blink, and the window redraws only on input or events.

**Tech Stack:** Rust 2024; eframe/egui/egui_extras 0.37 (glow, wayland, x11); `fontdb` (system fonts); `sys-locale` (system language); `rfd` (pickers); `interprocess` (single instance); `image` (covers); `glow` (the frosted panel's shaders, from `spikes/egui-test/src/gfx.rs`).

**Spec:** `docs/superpowers/specs/2026-11-05-egui-everywhere-design.md` (§2, §4.2, §5 Window/Songs/Player/Input, §6.2, §7, §8 phase 2, §9)

## Global Constraints

- The Tauri app keeps working: `desktop/` doesn't change, except that its single-instance check also finds a running `music-app` (spec §10) — that part is deferred to phase 6 with a ledger ruling if it needs Tauri changes.
- `music-app` builds with `cargo build --release -p music-app` on Linux, and `cargo check --release -p music-app --target x86_64-pc-windows-msvc` and `--target aarch64-apple-darwin` pass from Linux.
- No animation: `style.animation_time = 0.0`, `style.scroll_animation = ScrollAnimation::none()`, `visuals.text_cursor.blink = false`; no `request_repaint_after` loops; nothing calls `request_repaint` except events, input and the perf overlay.
- Window: title "Music Player", 1180 × 760 by default, at least 820 × 520 (as `tauri.conf.json`); app id `com.musicplayer.desktop`.
- The app's folders are `Paths::for_identifier("com.musicplayer.desktop")`; the settings file stays readable by the Tauri app (new fields only, with defaults).
- Names sort in the system's language: the app calls `music_backend::view::text::use_language(first system locale)` before the first library arrives.
- User-facing text is the web UI's, character for character (status line, empty states, tooltips).
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Branch `egui-shell` from `main`.

## Review Focus

1. **An empty or missing music folder, and no sound device**: the window opens, says what the web UI says ("No music folder" empty state; `audio_error` in the player bar) and doesn't panic. Test in Task 5 (model) and Task 8 (player state without an engine).
2. **A library of 10,000 songs**: scrolling the Songs list keeps goal 5's numbers; search filters on each keystroke without a visible stall. Measured in Task 6 with `--autoscroll`.
3. **Korean and Japanese** titles show (not boxes) and can be typed into search with the IME. Font test in Task 3; IME is on the Windows/Mac checklist (Task 14).
4. **Second launch** while the first is running brings the first forward and exits, on every system. Test in Task 10.
5. **Idle costs nothing**: paused and untouched, the app does not redraw. Measured in Task 2's overlay (redraws per second) and on the checklist.

---

## File Structure

| File | Responsibility |
|---|---|
| `app/Cargo.toml`, `app/build.rs` | the crate; on Windows `build.rs` embeds the icon and a version resource ("Music Player") |
| `app/src/main.rs` | arguments, single instance, eframe options, start |
| `app/src/app.rs` | `MusicApp`: owns the backend, the model and the screens; `eframe::App::update` |
| `app/src/events.rs` | `ChannelEvents` (the backend's `Events`) and the main-thread queue for `media` |
| `app/src/model.rs` | the view model: library, shown tracks, search, sort, selection, status line, player state |
| `app/src/keys.rs` | the README's keyboard table as a pure function |
| `app/src/instance.rs` | single instance over a local socket |
| `app/src/fonts.rs` | system UI and CJK fonts |
| `app/src/theme.rs` | look tokens (Material), accents, colour mode, applied to egui's style |
| `app/src/ui/{topbar,songs,player,empty}.rs` | the screens |
| `app/src/covers.rs` | cover textures by track id |
| `app/src/frost.rs` | the frosted panel (Dual Kawase blur from the spike) |
| `app/src/perf.rs` | the perf overlay and `--seconds` summary (the spike's `stats.rs`) |
| `app/icon.png`, `app/icon.ico` | copied from `desktop/icons/` |
| `backend/src/api/library.rs` | `cover_image` (Task 8) |
| `backend/src/settings.rs` | `window` setting (Task 12) |
| `docs/superpowers/checklists/2026-11-05-egui-shell.md` | the Windows/Mac run (Task 14) |

---

### Task 1: The crate, the window and the backend's events

**Files:** Create `app/Cargo.toml`, `app/src/main.rs`, `app/src/app.rs`, `app/src/events.rs`; Modify root `Cargo.toml` (members + `app`; `default-members` unchanged until phase 6).

**Interfaces:**
- Produces: `pub struct ChannelEvents { tx: Sender<Event>, ctx: egui::Context }` implementing `music_backend::Events` (send = `tx.send` then `ctx.request_repaint()`); `pub fn channel(ctx: &egui::Context) -> (Arc<ChannelEvents>, Receiver<Event>)`.
- Produces: `pub struct MainQueue` with `pub fn new(ctx: &egui::Context) -> (MainQueue, MainRunner)`; `MainQueue::push(Box<dyn FnOnce() + Send>)` requests a repaint; `MainRunner::run_pending(&self)` runs every queued closure (called at the start of `update`). Used for `media`'s `run_on_main` (Task 11).
- Produces: `MusicApp::new(cc: &eframe::CreationContext, args: Args) -> MusicApp` that applies the no-animation style, calls `view::text::use_language`, and starts the backend with `Paths::for_identifier`, `ChannelEvents` and the folder argument.
- `on_exit` calls `backend::save_settings_if_dirty`.

- [ ] **Step 1: Tests** in `events.rs`:

```rust
#[test]
fn events_sent_by_the_backend_arrive_in_order() {
    let ctx = egui::Context::default();
    let (events, rx) = channel(&ctx);
    events.send(Event::LibraryChanged);
    events.send(Event::PhotosChanged);
    let names: Vec<_> = rx.try_iter().map(|e| e.name()).collect();
    assert_eq!(names, ["library-changed", "photos-changed"]);
}

#[test]
fn queued_closures_run_on_the_ui_thread_in_order() {
    let ctx = egui::Context::default();
    let (queue, runner) = MainQueue::new(&ctx);
    let seen = Arc::new(Mutex::new(Vec::new()));
    for i in 0..3 { let seen = Arc::clone(&seen); queue.push(Box::new(move || seen.lock().unwrap().push(i))); }
    assert!(seen.lock().unwrap().is_empty(), "nothing runs until the UI drains the queue");
    runner.run_pending();
    assert_eq!(*seen.lock().unwrap(), [0, 1, 2]);
}
```

- [ ] **Step 2: Run:** `cargo test -p music-app events` → FAIL (crate missing).
- [ ] **Step 3: Implement** the crate (eframe `default-features = false, features = ["glow", "wayland", "x11", "default_fonts", "accesskit"]`), the window options from Global Constraints, `MusicApp` with an empty `update` that drains events.
- [ ] **Step 4: Run** the tests → PASS; then `cargo run --release -p music-app -- --seconds 3` (Task 2 adds `--seconds`; until then run it and close the window) → a window titled "Music Player" opens and the process exits 0.
- [ ] **Step 5: Commit:** `feat(app): an egui window that starts the backend`

---

### Task 2: The perf overlay and `--seconds`

**Files:** Create `app/src/perf.rs`; Modify `main.rs` (args `--seconds N`, `--autoscroll`), `app.rs`.

**Interfaces:**
- Produces: `pub struct Stats` with `new()`, `frame(&mut self, at: Instant)`, `summary(&self) -> Summary`; `pub struct Summary { pub frames: usize, pub fps: f64, pub median_ms: f64, pub worst_ms: f64, pub hitches: usize, pub redraws_per_s: f64 }`. A hitch is a frame over 1.5× the median (the spike's rule). CPU is read as in the spike (`/proc/self/stat` on Linux; `None` elsewhere).
- `MUSIC_PERF=1` draws the numbers top-left and repaints continuously **only then**; without it the overlay is off and nothing repaints by itself. `--seconds N` quits after N s and prints `Summary` to stdout as one line.

- [ ] **Step 1: Tests** in `perf.rs`: `summary_counts_frames_and_hitches` — feed frame times of 7 ms ×20 and one 20 ms frame → `frames 21`, `median_ms` ≈ 7, `worst_ms` ≈ 20, `hitches 1`; `idle_has_no_redraws` — a `Stats` fed two frames 10 s apart → `redraws_per_s` < 0.5.
- [ ] **Step 2: Run** → FAIL. **Step 3: Implement.** **Step 4: Run** → PASS; `cargo run --release -p music-app -- --seconds 5` prints one summary line and exits 0.
- [ ] **Step 5: Commit:** `feat(app): the perf overlay and --seconds`

---

### Task 3: System fonts, with Korean and Japanese

**Files:** Create `app/src/fonts.rs`.

**Interfaces:**
- Produces: `pub fn ui_families() -> &'static [&'static str]` per system (Windows: "Segoe UI", "Malgun Gothic", "Yu Gothic UI", "Microsoft YaHei"; macOS: "SF Pro Text", "Helvetica Neue", "Apple SD Gothic Neo", "Hiragino Sans"; Linux: "Noto Sans", "Cantarell", "DejaVu Sans", "Noto Sans CJK KR", "Noto Sans CJK JP"); `pub fn load(db: &fontdb::Database, families: &[&str]) -> Vec<(String, Vec<u8>)>` (each family found, its regular face's bytes; a collection's face index kept); `pub fn install(ctx: &egui::Context)` builds `FontDefinitions` with the found families first in `Proportional` and `Monospace`, egui's defaults last.

- [ ] **Step 1: Test** (runs on the machine it's built on):

```rust
#[test]
fn the_ui_font_and_korean_and_japanese_fallbacks_are_found() {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let fonts = load(&db, ui_families());
    assert!(!fonts.is_empty(), "no UI font found");
    let covers = |c: char| fonts.iter().any(|(_, bytes)| face_has(bytes, c));
    assert!(covers('가'), "no Korean font");
    assert!(covers('あ'), "no Japanese font");
}
```

`face_has(bytes, char) -> bool` is a test helper using `ttf_parser` (a `fontdb` dependency) to look the glyph up.
- [ ] **Step 2–4:** FAIL → implement → PASS.
- [ ] **Step 5: Commit:** `feat(app): system fonts with Korean and Japanese`

---

### Task 4: The Material look, accents and colour mode

**Files:** Create `app/src/theme.rs`.

**Interfaces:**
- Consumes: `music_backend::settings::{Appearance, ColorMode, Accent, Look}`.
- Produces: `pub struct Tokens { pub bg, surface, raised, line, text, muted, accent, on_accent, select, container: Color32, pub radius_small, radius, radius_large: f32, pub row_height: f32 }`; `pub fn tokens(look: Look, dark: bool, accent: Accent) -> Tokens` (every look uses Material's tokens until phase 5; the accent's colour from `accents.css`, `Accent::Own` → the look's); `pub fn is_dark(mode: ColorMode, system: Option<egui::Theme>) -> bool` (System follows the system, else light); `pub fn apply(ctx: &egui::Context, t: &Tokens, dark: bool)` sets visuals (panel fill = bg, window fill = surface, selection = select, rounding from the radii, no strokes on widgets: "tone, not lines") and the no-animation style.
- `container` = CSS `color-mix(in srgb, accent 16%, surface)`; `select` = accent at 14% alpha (light), 16% (dark).

- [ ] **Step 1: Tests:** `material_tokens_match_the_css` (light bg `#f9f9f9`, surface `#f3f3f3`, text `#1b1b1b`, accent `#5d5f5f`; dark bg `#131313`, text `#e3e3e3`, accent `#c6c6c7`; radius 12, large 16, row 32); `an_accent_replaces_the_looks_own` (Teal light `#0f766e`, dark `#2dd4bf`, Own → look's); `container_mixes_accent_into_surface` (light Own: 16% of `#5d5f5f` into `#f3f3f3` per channel, rounded); `system_colour_mode_follows_the_system` (System + Some(Dark) → dark, System + None → light, Dark → dark, Light + Some(Dark) → light).
- [ ] **Step 2–4:** FAIL → implement → PASS.
- [ ] **Step 5: Commit:** `feat(app): the Material look, accents and colour mode`

---

### Task 5: The view model

**Files:** Create `app/src/model.rs`.

**Interfaces:**
- Consumes: `LibraryDto`, `PlayerState`, `Alias`, `Language`; phase 1's `view::{naming, songs, text}`.
- Produces: `pub enum Tab { Songs, Albums, Artists, Genres, Playlists }`; `pub struct Model` with:
  - `set_library(&mut self, lib: LibraryDto)`, `set_aliases(&mut self, rows: Vec<Alias>)`, `set_language(&mut self, lang: Lang)` (each rebuilds shown tracks and `SongSearch` once);
  - `set_query(&mut self, text: &str)`, `visible(&self) -> &[usize]` (indexes into `shown()`, after search and sort), `shown(&self) -> &[ShownTrack]`;
  - `click_header(&mut self, key: SortKey)` (none → ascending → descending → none, as tracklist.js), `sort(&self) -> Option<(SortKey, bool)>`;
  - selection over visible rows: `click_row(&mut self, row: usize, ctrl: bool, shift: bool)`, `select_all(&mut self)`, `move_focus(&mut self, delta: isize, extend: bool)`, `selected_ids(&self) -> Vec<TrackId>`, `focus(&self) -> Option<usize>`; a new query or sort keeps only selected songs still visible (tracklist.js `rebuild`);
  - `play_request(&self, row: usize) -> (Vec<TrackId>, usize)` (the list as shown, and where to start);
  - `status(&self) -> String` (main.js `renderStatus` for the Songs tab: "Scanning 3 of 10", "Scanning…", "351 tracks", "12 of 351 tracks");
  - `empty(&self) -> Option<Empty>` with `pub struct Empty { pub title: String, pub text: String, pub action: Option<String> }` for the web UI's empty states on the Songs tab (no folder, empty folder, "No matches" with "Clear search").
- [ ] **Step 1: Tests** (`model.rs`), one per bullet: `sorting_cycles_ascending_descending_off`, `search_and_sort_compose`, `shift_click_selects_a_range_and_ctrl_click_toggles`, `a_new_query_keeps_only_visible_selected_songs`, `play_request_is_the_list_as_shown`, `status_reads_as_in_the_web_ui`, `empty_states_for_no_folder_an_empty_folder_and_no_matches`. Copy the empty-state strings from `desktop/ui/js/main.js` `renderEmpty`.
- [ ] **Step 2–4:** FAIL → implement → PASS.
- [ ] **Step 5: Commit:** `feat(app): the view model for the Songs list`

---

### Task 6: The Songs list

**Files:** Create `app/src/ui/songs.rs`, `app/src/ui/empty.rs`; Modify `app.rs`.

- Draws `Model::visible()` with `egui_extras::TableBuilder` (`body.rows` virtualises): columns #, Title, Artist, Album, Genre, Time (`--cols`: 32 px, 2.2fr, 1.4fr, 1.4fr, 0.9fr, 64 px), row height `Tokens::row_height`; header buttons call `click_header` and show ▲/▼; selected and current rows on `container` as pills (Material); the playing row's number shows a still ♪ (no animated bars, §6.2). Click/Ctrl/Shift as `click_row`; double-click plays `play_request`. Empty state from `Model::empty`.
- `--autoscroll` (with `--seconds`) scrolls the list one page per frame and wraps, for the measurement below.

- [ ] **Step 1:** Generate a 10,000-song test library once: `cargo run -p music-core --example make_test_library --features test-util -- <scratch>/big` with the example's own count option if it has one; otherwise copy its files to 10,000 (record what you did in the ledger).
- [ ] **Step 2: Measure:** `MUSIC_PERF=1 cargo run --release -p music-app -- <scratch>/big --seconds 20 --autoscroll` → median frame at the refresh rate, worst ≤ 33 ms, ≤ 5 hitches per 5 s (goal 5). Record the line in the ledger.
- [ ] **Step 3:** `cargo run --release -p music-app -- <scratch>/big --seconds 10` without perf, untouched → summary `redraws_per_s` < 1 while paused (Review Focus 5).
- [ ] **Step 4: Commit:** `feat(app): the Songs list`

---

### Task 7: The top bar, tabs and search

**Files:** Create `app/src/ui/topbar.rs`; Modify `app.rs`.

- Folder button (folder name, or "Choose folder"): `rfd::FileDialog::pick_folder` on a background thread, then `backend.open_folder`. Tabs Songs, Albums, Artists, Genres, Playlists as pills (selected on `container`); only Songs has content in this phase, the others show the empty state "Coming in a later version" **(my call; replaced in phase 4)**. Search field with the web UI's placeholders per tab; `set_query` on change. Status line from `Model::status`. Settings ⚙ button present but inert until phase 4.

- [ ] **Step 1:** Model test for the search placeholder per tab: `placeholders_match_the_web_ui` (copy `PLACEHOLDERS` from main.js: "Search songs, artists, albums", "Search albums", …) with `pub fn placeholder(tab: Tab) -> &'static str` in `model.rs`.
- [ ] **Step 2–4:** FAIL → implement → PASS; run the app: tabs switch, typing filters, the status line counts.
- [ ] **Step 5: Commit:** `feat(app): the top bar, tabs and search`

---

### Task 8: The player bar and covers

**Files:** Create `app/src/ui/player.rs`, `app/src/covers.rs`; Modify `backend/src/api/library.rs`, `app.rs`.

**Interfaces:**
- Produces (backend): `pub fn cover_image(&self, track_id: TrackId) -> Option<Vec<u8>>` on `Backend` (the bytes `cover_response_for` serves, without HTTP).
- Produces (app): `pub struct Covers` with `get(&mut self, ctx, backend, id) -> Option<TextureHandle>`; decodes on a background thread with `image`, keeps at most 256 textures (least recently used dropped), requests a repaint when one is ready.
- Player bar: cover (48 px, `radius_small`), title and artist (shown names), previous / play-pause (rounded square, 16 px corners) / next, position and duration (`format_time`), a seek slider (`backend.seek` on release), volume slider (`set_volume`), shuffle toggle, repeat cycle (off → all → one), the lossless badge text when `output` is set, `audio_error` text when the engine is missing. Position from `player-position` events (no timer).

- [ ] **Step 1: Test** (backend, `api/library.rs`): `cover_image_gives_a_songs_cover_bytes` — a library with one tagged song carrying a PNG cover (testutil) → `Some(bytes)` that `image::load_from_memory` reads; an unknown id → `None`.
- [ ] **Step 2: Test** (app, `model.rs`): `player_state_without_an_engine_shows_the_audio_error` — `Model::player_line(state: Option<&PlayerState>, audio_error: Option<&str>) -> PlayerLine { title, artist, error }` returns the error text when there's no state.
- [ ] **Step 3–4:** FAIL → implement → PASS; run the app and play a song: it plays, the bar follows, seek and volume work.
- [ ] **Step 5: Commit:** `feat(app): the player bar with covers`

---

### Task 9: Keyboard shortcuts

**Files:** Create `app/src/keys.rs`; Modify `app.rs`.

**Interfaces:**
- Produces: `pub enum Action { PlayPause, PlaySelected, Move(isize), Extend(isize), SelectAll, Seek(i64), Previous, Next, FocusSearch, Escape }`; `pub fn action(key: egui::Key, mods: egui::Modifiers, typing: bool) -> Option<Action>` — the README's table with `mods.command` for Ctrl/⌘; while a text field has focus (`typing`) only Escape and the Ctrl/⌘ combinations act. ←/→ seek 5000 ms; Ctrl/⌘+←/→ previous/next.

- [ ] **Step 1: Test** `the_readme_keyboard_table` — one assertion per README row (Space, Enter, ↑/↓, Shift+↑/↓, Ctrl+A, ←/→, Ctrl+←/→, Ctrl+F, Esc) plus `typing` cases: Space while typing → None; Esc while typing → Escape.
- [ ] **Step 2–4:** FAIL → implement → PASS; apply actions in `update`.
- [ ] **Step 5: Commit:** `feat(app): the keyboard shortcuts`

---

### Task 10: One instance

**Files:** Create `app/src/instance.rs`; Modify `main.rs`, `app.rs`.

**Interfaces:**
- Produces: `pub enum Claim { First(Listener), Second }`; `pub fn claim(name: &str) -> Claim` (an `interprocess` local socket named from `name`: a namespaced name where supported, else a socket file in the runtime or temp dir); a second claim connects, writes `show\n` and returns `Second`. `Listener::on_show(self, f: impl Fn() + Send + 'static)` runs `f` for each `show` on a thread. The app's `f` sends `ViewportCommand::Visible(true)`, `Minimized(false)` and `Focus`, then requests a repaint. The name is `"com.musicplayer.desktop.egui"`.

- [ ] **Step 1: Test** `a_second_claim_reaches_the_first`: claim a unique name (with the process id) → `First`; `on_show` counts into an `AtomicUsize`; a second `claim` of the same name → `Second`; within 2 s the count is 1.
- [ ] **Step 2–4:** FAIL → implement → PASS; launch the app twice: the second exits at once and the first comes forward.
- [ ] **Step 5: Commit:** `feat(app): one instance; a second launch shows the first`

---

### Task 11: The OS media controls

**Files:** Modify `app.rs`.

- After the window exists, call `music_backend::media::init(&backend, hwnd, MediaUi { run_on_main: queue.push, show: … })` where `hwnd` is the window's on Windows (from `cc`'s raw window handle, `RawWindowHandle::Win32`), `None` elsewhere; `show` sends the same viewport commands as Task 10. The backend already calls `media::update` on every state change.

- [ ] **Step 1:** Check `media::MediaUi`'s fields and `init`'s needs in `backend/src/media.rs`; the queue from Task 1 is the main-thread runner.
- [ ] **Step 2:** On Linux: play a song, `playerctl -l` lists the player and `playerctl metadata title` gives its title; `playerctl play-pause` pauses it. Record the output in the ledger.
- [ ] **Step 3: Commit:** `feat(app): media keys and the OS's now playing`

---

### Task 12: Window size kept

**Files:** Modify `backend/src/settings.rs`, `app/src/main.rs`, `app.rs`.

**Interfaces:**
- Produces: `pub struct WindowPlace { pub width: f32, pub height: f32, pub x: Option<f32>, pub y: Option<f32> }` and `Settings::window: Option<WindowPlace>` (`#[serde(default)]`, skipped when `None`); the app opens at it (clamped to the minimum size), and saves the inner size (and outer position where the system gives one) on exit with `save_settings_now`.

- [ ] **Step 1: Tests** (settings.rs): `the_window_place_round_trips_and_old_files_open` — a file without `window` loads `None`; one with `{"window":{"width":1000,"height":700}}` loads it with no position; a saved one reads back equal.
- [ ] **Step 2–4:** FAIL → implement → PASS; resize the app, quit, start again: same size.
- [ ] **Step 5: Commit:** `feat: the egui app keeps its window size`

---

### Task 13: One frosted panel

**Files:** Create `app/src/frost.rs` (from `spikes/egui-test/src/gfx.rs`: the blur chain, `Target`, `Program`, without the drifting backdrop and the card SDF beyond a rounded rect); Modify `app.rs`, `ui/player.rs`.

- With `MUSIC_FROST=1`, the window's background is the playing song's cover, blurred and still, and the player bar is a frosted pane over it (blur of what's behind it, `surface` at 60% on top). The blur is redrawn only when the cover or the window size changes (spec §4.2); otherwise the cached texture is drawn. This is a check for phase 2's risk (spec §7), replaced by the Glass look in phase 3 **(spec's call)**.

- [ ] **Step 1: Test** `the_blur_is_redrawn_only_when_its_input_changes` on a pure `pub struct FrostCache { key: Option<(TrackId, [u32; 2])> }` with `fn needs_redraw(&mut self, cover: Option<TrackId>, size: [u32; 2]) -> bool`: first call true, same inputs false, new size true, new cover true.
- [ ] **Step 2–4:** FAIL → implement → PASS; `MUSIC_FROST=1 MUSIC_PERF=1 cargo run --release -p music-app -- --seconds 10` while playing → frosted bar visible, goal 5's numbers hold, and `redraws_per_s` while paused and untouched < 1.
- [ ] **Step 5: Commit:** `feat(app): a frosted player bar to check the blur on each system`

---

### Task 14: Every system, the checklist, and the phase's checks

**Files:** Create `app/build.rs` (Windows resource via `winresource` as a build-dependency, only for `target_os = "windows"`), `app/icon.ico`, `app/icon.png`, `docs/superpowers/checklists/2026-11-05-egui-shell.md`; Modify `README.md` (Development table: `cargo run -p music-app` "Run the new egui app (preview: Songs only)").

- [ ] **Step 1:** `cargo check --release -p music-app --target x86_64-pc-windows-msvc` and `--target aarch64-apple-darwin` → no errors. Fix what fails (cfg'd code paths).
- [ ] **Step 2:** Write the checklist, in the backend-split checklist's format (table: # / What / How / Linux / Windows / Mac): build and run; settings carried over; library listed; play, pause, seek, volume, shuffle, repeat; media keys and the OS's now playing; second launch; window size kept; Korean and Japanese shown; Korean and Japanese typed into search (IME, composition shown); `MUSIC_FROST=1` frosted bar draws; `MUSIC_PERF=1` numbers; idle redraws < 1/s. Fill the Linux column myself.
- [ ] **Step 3: Run every check:** `cargo test --workspace --all-targets --no-fail-fast` (only the 3 known sidecar failures), `cargo clippy --workspace --all-targets` (only the known `media.rs` warning), `node --test` in `desktop/ui-dev/tests` (76), `git diff main --stat -- desktop/` empty.
- [ ] **Step 4: Commit:** `docs: checklist for the egui shell on Windows and macOS; README runs music-app`
- [ ] **Step 5:** Final review, then merge `egui-shell` into `main` (`Merge branch 'egui-shell': phase 2, the egui shell on every system`).
