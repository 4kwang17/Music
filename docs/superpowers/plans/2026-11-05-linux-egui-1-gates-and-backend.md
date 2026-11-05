# Linux egui UI, plan 1 of 6: gates and the shared backend Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Settle the three risks the egui UI can't start without (Korean IME, egui's small hitches, loading
libmpv at run time), then move everything in `desktop/src/` that isn't Tauri glue into a new `music-backend`
crate, with the Tauri app behaving exactly as before on Linux, Windows and macOS.

**Architecture:** Phase 0 works in the throwaway `spikes/egui-test/`. Phase 1 first removes the Tauri ties
inside `desktop/` (the `http` crate for responses, `Paths` without Tauri, an `Events` trait, an `Arc<Backend>`
instead of `AppHandle`, command bodies as `Backend` methods), each step leaving the app working; then a pure
move puts those modules into `backend/`. `desktop/` keeps only Tauri setup, command wrappers, mpv's window and
WebKit settings.

**Tech Stack:** Rust 2024, Tauri 2.12, egui/eframe 0.37 (glow), libmpv, `http` 1, `dirs` 6, `libloading` 0.8.

**Spec:** `docs/superpowers/specs/2026-11-04-linux-egui-ui-design.md` (§4.1, §7, §8 phases 0–1). Later plans
cover phases 2–6 and are written after this one lands, using what the gates found.

## Global Constraints

- Windows and macOS keep the Tauri/WebKit app; its behaviour and the web UI (`desktop/ui/`, `desktop/web/`)
  don't change. No file under `desktop/ui/` or `desktop/web/` is edited by this plan.
- `music-backend` must not depend on `tauri` (checked: `cargo tree -p music-backend -e normal | grep -c tauri`
  prints `0`).
- Events keep their names and JSON exactly: the web UI listens for `player-state`, `player-position`,
  `player-error`, `library-scan`, `library-changed`, `playlists-changed`, `photos-changed`, `lyrics-changed`,
  `lyrics-progress`, `lyrics-files`, `lyrics-recognized`, `timing-progress`, `timing-model`,
  `picture-changed`, `cutout-model`, `youtube-tools`, `youtube-jobs`.
- Commands keep their names, arguments, return types, and whether they are `async` (a non-async Tauri command
  runs on the main thread; turning an async one sync would freeze the window).
- Data stays in the same folders: Tauri's `app_config_dir()` / `app_cache_dir()` for `com.musicplayer.desktop`.
- Windows and macOS can't be compile-checked on this laptop (measured: `ring` needs MSVC's `lib.exe`,
  `objc2-exception-helper` needs Apple's clang). Their check is the person's run (Task 9). Code under
  `#[cfg(windows)]` / `#[cfg(target_os = "macos")]` is moved verbatim, never rewritten, in this plan.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Work on branch `linux-egui`.

## Review Focus

1. **An event sent while the backend is still being built** (the lyrics pass or the cutter firing during
   start-up) must be dropped quietly, not panic, and the first scan's events must still arrive. Pinned by
   Task 6's `starting_scans_the_folder_and_says_so`.
2. **An event's JSON changing shape** (a unit payload becoming `{}` instead of `null`, a camelCase field
   losing its rename) silently stops the web UI updating. Pinned by Task 5's
   `each_event_keeps_its_name_and_json`.
3. **A command wrapper losing `async`** freezes the window while it works (lyrics search, scans, tag edits).
   Pinned by Task 7's step that diffs the wrappers' `async` against today's list.
4. **Settings found in a different folder on Windows or macOS** would look like a reset app (default look,
   no music folder). Pinned on Linux by Task 4's `paths_match_tauris_folders`; on Windows/macOS by Task 9's
   checklist line "your look, accent, volume and music folder are as you left them".
5. **Media keys and the Windows media flyout** need the window handle after the window exists; if it goes
   missing they die silently. Pinned by Task 9's checklist (media keys and flyout on Windows, Control Center on
   macOS, MPRIS via `playerctl status` on Linux).

---

## Phase 0: gates (throwaway, in `spikes/egui-test/`)

No TDD here: each gate is a measurement or a check by the person, and its result is written into
`spikes/egui-test/README.md` under a `## Gates` heading. Commit `spikes/egui-test/` on this branch with the
gates (it stays out of the workspace; `target/` is ignored).

### Task 1: Korean and Japanese typing in egui (IME gate)

**Files:**
- Modify: `spikes/egui-test/src/main.rs` (a `--ime` mode)
- Modify: `spikes/egui-test/README.md`

**Interfaces:** none (throwaway).

- [ ] **Step 1: Add `--ime`**: a screen with a `TextEdit::singleline` (search-box sized) and a
  `TextEdit::multiline` (lyrics-box sized), both with the spike's Noto Sans CJK fonts, and under them the last
  20 `egui::Event::Ime(..)` events received, also printed to stderr. Run:
  `cd spikes/egui-test && cargo run --release -- --ime` → the window opens with both fields.
- [ ] **Step 2: Hand to the person** (IBus can't be driven from a script on GNOME Wayland). They check, with
  IBus on Hangul, then a Japanese engine if installed:
  1. Type `안녕하세요 음악`: the syllable being composed shows inline at the cursor, and the text comes out right.
  2. Backspace in the middle of a syllable removes one jamo, not the syllable.
  3. Japanese `おんがく` → convert → `音楽`, with the candidate window near the field.
  4. Ctrl+A, Delete; paste `하츠네 미쿠` with Ctrl+V.
  5. Click the other field mid-syllable: the syllable is kept, not lost or doubled.
- [ ] **Step 3: If any check fails on Wayland**, rerun the same checks under XWayland:
  `env -u WAYLAND_DISPLAY XMODIFIERS=@im=ibus cargo run --release -- --ime`.
- [ ] **Step 4: Record** each check's result for Wayland (and XWayland if run) in README `## Gates`, and the
  decision: Wayland passes → egui as planned; only XWayland passes → the egui app forces X11 (later plans add
  that); neither passes → stop and bring it to the person before phase 1.
- [ ] **Step 5: Commit** `spikes/egui-test/` — `spike(egui): IME gate`.

### Task 2: Trace egui's remaining hitches

The spike had 2–12 hitches per 5 s in the lyrics view (worst 14–28 ms at a 6.9 ms median); goal 1 allows ≤ 5.

**Files:**
- Modify: `spikes/egui-test/src/stats.rs`, `spikes/egui-test/src/main.rs`, `spikes/egui-test/src/gfx.rs`
- Modify: `spikes/egui-test/README.md`

- [ ] **Step 1: Record per frame**: CPU time spent in `update` (an `Instant` around it), GPU time of the paint
  callback (a `glow::TIME_ELAPSED` query around it, read back a frame later), whether a new lyric line started,
  whether egui's font atlas changed this frame (new glyphs uploaded), and whether a texture was created or
  re-uploaded by the spike itself.
- [ ] **Step 2: Log each hitch** (interval > 1.5× median, the stats' existing rule) to stderr with that frame's
  record and the two frames before it.
- [ ] **Step 3: Measure** three 20 s runs of the lyrics view on the Intel GPU, window in front:
  `cargo run --release -- --seconds 20 2>&1 | grep -E "hitch|final"`.
- [ ] **Step 4: Fix and re-measure what's cheap.** If hitches line up with new lines or atlas changes, lay
  out the next three lines a second ahead (warming their glyphs) and measure again; if with GPU time, note
  which pass. Hitches with no CPU or GPU spike are counted as the compositor's.
- [ ] **Step 5: Record** in README `## Gates`: a table of causes with counts per 5 s before and after, and the
  fixes later plans must carry into `linux/` (phase 3). Exit: every hitch has a named cause or is the
  compositor's.
- [ ] **Step 6: Commit** — `spike(egui): trace hitches`.

### Task 3: libmpv loaded at run time

**Files:**
- Modify: `spikes/egui-test/Cargo.toml` (add `libloading = "0.8"`; the `video` feature no longer links mpv)
- Modify: `spikes/egui-test/src/video.rs` (replace `#[link(name = "mpv")] extern` with a function table)

- [ ] **Step 1: Load libmpv with `libloading`**: a `struct Api` of the `unsafe extern "C" fn` pointers the
  spike calls today, loaded from `$MUSIC_LIBMPV` if set, else `libmpv.so.2`, else `libmpv.so`. Failing to load
  returns `Err(String)` naming the files tried; the spike then prints `videos off: <error>` and runs the lyrics
  view.
- [ ] **Step 2: Check it still plays**: `cargo run --release --features video -- --video --fast --seconds 20`
  → `mpv: vaapi decoder, 60 video fps` and window fps in the measured 65–74 range on Intel.
- [ ] **Step 3: Check it starts without libmpv**:
  `MUSIC_LIBMPV=libmpv-missing.so cargo run --release --features video -- --video --seconds 5` → prints
  `videos off:` and exits normally after 5 s; `ldd target/release/egui-test | grep -c mpv` prints `0`.
- [ ] **Step 4: Record** in README `## Gates`, then commit — `spike(egui): load libmpv at run time`.

---

## Phase 1: the shared backend

Every task ends with `cargo test -p music-desktop` (later `-p music-backend` too) passing, and
`node --test "desktop/ui-dev/tests/*.test.mjs"` passing untouched. Before Task 4, record the baseline:
`cargo test -p music-desktop 2>&1 | grep "test result"` (465 tests at the time of writing).

### Task 4: Responses and folders without Tauri

**Files:**
- Modify: `desktop/Cargo.toml` (add `http = "1"`, `dirs = "6"`)
- Modify: `desktop/src/lobby.rs`, `desktop/src/pictures.rs`, `desktop/src/video.rs`, `desktop/src/photos.rs`,
  `desktop/src/backend.rs` (`tauri::http::…` → `http::…`, including tests)
- Modify: `desktop/src/backend.rs` (`Paths` constructors; `setup` uses them)
- Test: `desktop/src/backend.rs` tests module

**Interfaces:**
- Produces: `Paths::in_dirs(config_dir: PathBuf, cache_dir: PathBuf) -> Paths` (fills `settings_file`,
  `cache_file`, `video_links_file`, `aliases_file` exactly as `setup` does today);
  `Paths::for_identifier(identifier: &str) -> Option<Paths>` = `in_dirs(dirs::config_dir()?.join(id),
  dirs::cache_dir()?.join(id))`. Responses stay `http::Response<Vec<u8>>` — the type `tauri::http`
  re-exports, so the protocol handlers pass them to Tauri unchanged **(deviation from the spec's `Reply`
  struct: same intent, no conversion code)**.

- [ ] **Step 1: Write the failing test** (needs `tauri`'s `test` feature in `[dev-dependencies]`):

```rust
#[test]
fn paths_match_tauris_folders() {
    let app = tauri::test::mock_app();
    let identifier = &app.config().identifier;
    let paths = Paths::for_identifier(identifier).unwrap();
    assert_eq!(paths.config_dir, app.path().app_config_dir().unwrap());
    assert_eq!(paths.cache_dir, app.path().app_cache_dir().unwrap());
    assert_eq!(paths.settings_file, paths.config_dir.join("settings.json"));
    assert_eq!(paths.cache_file, paths.cache_dir.join("library-cache.json"));
}
```

- [ ] **Step 2: Run** `cargo test -p music-desktop paths_match_tauris_folders` → FAIL: no `for_identifier`.
- [ ] **Step 3: Implement** both constructors; `setup` calls `Paths::for_identifier(&app.config().identifier)`
  (error if `None`). Switch the five files to `http::`.
- [ ] **Step 4: Run** `cargo test -p music-desktop` → all pass, same count + 1.
  `grep -rn "tauri::http" desktop/src` → nothing.
- [ ] **Step 5: Commit** — `refactor(desktop): responses and folders without Tauri types`.

### Task 5: Events as a type

**Files:**
- Create: `desktop/src/events.rs`
- Modify: `desktop/src/backend.rs`, `desktop/src/commands.rs` (their event payload structs move to
  `events.rs`; `use` updated), `desktop/src/main.rs` (`mod events;`)

**Interfaces:**
- Produces, in `events.rs`:
  - `pub enum Event` with one variant per event, `#[derive(Clone, Debug)]`:
    `PlayerState(PlayerState)`, `PlayerPosition(Position)`, `PlayerError(PlayerError)`,
    `LibraryScan(ScanProgress)`, `LibraryChanged`, `PlaylistsChanged`, `PhotosChanged`,
    `LyricsChanged(LyricsChanged)`, `LyricsProgress(LyricsProgress)`, `LyricsFiles(LyricsFiles)`,
    `LyricsRecognized(LyricsRecognized)`, `TimingProgress(TimingProgress)`, `TimingModel(TimingModel)`,
    `PictureChanged(PictureChanged)`, `CutoutModel(CutoutModel)`, `YouTubeTools(ToolsDto)`,
    `YouTubeJobs(YouTubeJobs)`.
  - `impl Event { pub fn name(&self) -> &'static str; pub fn payload(&self) -> serde_json::Value }` —
    names as in Global Constraints; the three unit variants' payload is `Value::Null` (what `emit(name, ())`
    sends today).
  - `pub trait Events: Send + Sync + 'static { fn send(&self, event: Event); }`
  - `#[cfg(test)] #[derive(Default)] pub struct Recorder(Mutex<Vec<Event>>)` implementing `Events`, with
    `pub fn names(&self) -> Vec<&'static str>`.
  - The payload structs move here unchanged (fields, `Serialize`, renames), gaining `Debug` where they lack
    it (including `JobDto`), except `CutoutModel`, which owns its strings (`state: String`,
    `error: Option<String>`) instead of borrowing.
- Consumes: nothing yet; Task 6 wires it in.

- [ ] **Step 1: Write the failing test**, one assertion per variant, with today's JSON:

```rust
#[test]
fn each_event_keeps_its_name_and_json() {
    let cases: Vec<(Event, &str, serde_json::Value)> = vec![
        (Event::LibraryChanged, "library-changed", json!(null)),
        (Event::PlaylistsChanged, "playlists-changed", json!(null)),
        (Event::PhotosChanged, "photos-changed", json!(null)),
        (Event::LibraryScan(ScanProgress { done: 3, total: 10 }), "library-scan", json!({"done": 3, "total": 10})),
        (Event::PlayerPosition(Position { position_ms: 1500, duration_ms: Some(200_000) }), "player-position",
            json!({"positionMs": 1500, "durationMs": 200000})),
        (Event::LyricsChanged(LyricsChanged { track_id: 7 }), "lyrics-changed", json!({"trackId": 7})),
        // …one row for each remaining variant, its JSON copied from what the struct serializes today
    ];
    for (event, name, payload) in cases {
        assert_eq!(event.name(), name);
        assert_eq!(event.payload(), payload, "{name}");
    }
}
```

  Before writing the rows, read each struct's fields and serde attributes as they are now, and write the JSON
  they produce today (field types like `duration_ms: Option<u64>` decide the literal). Every variant gets a row.
- [ ] **Step 2: Run** `cargo test -p music-desktop each_event_keeps` → FAIL: `events` doesn't exist.
- [ ] **Step 3: Implement `events.rs`** and move the payload structs.
- [ ] **Step 4: Run** `cargo test -p music-desktop` → all pass.
- [ ] **Step 5: Commit** — `refactor(desktop): events as a type`.

### Task 6: The backend without `AppHandle`

`AppHandle` today does three jobs in `backend.rs`, `media.rs`, `photos.rs` and `host/control.rs`: reach the
state, emit events, and keep both alive in background threads. One `Arc<Backend>` does all three.

**Files:**
- Modify: `desktop/src/backend.rs` (`Backend`, `start`, every `&AppHandle` → `&Arc<Backend>`, every
  `app.emit(..)` → `backend.events.send(Event::..)`, `WindowNotify`/`YouTubeNotify` hold `Weak<Backend>`)
- Modify: `desktop/src/media.rs` (`MediaState` becomes a field of `AppState`; `init(backend, window)`)
- Modify: `desktop/src/photos.rs`, `desktop/src/host/control.rs` (`AppSource(Weak<Backend>)`)
- Modify: `desktop/src/commands.rs` (mechanically: `State<'_, AppState>` → `State<'_, Arc<Backend>>`,
  `app.state::<AppState>()` → the backend, `app.emit` → `events.send`)
- Create: `desktop/src/webview.rs` (`TauriEvents`, `apply_color_mode`, `allow_local_files` moved from
  `backend.rs` and `video.rs`)
- Modify: `desktop/src/main.rs` (setup builds the backend)
- Test: `desktop/src/backend/testing.rs` (`#[cfg(test)] pub(crate) mod testing;` in `backend.rs`)

**Interfaces:**
- Consumes: `Paths::in_dirs` (Task 4), `Event`, `Events`, `Recorder` (Task 5).
- Produces:
  - `pub struct Backend { state: AppState, pub events: Arc<dyn Events>, me: Weak<Backend> }` with
    `impl Deref<Target = AppState>`, and `pub fn arc(&self) -> Arc<Backend>` (upgrades `me`).
  - `pub fn start(paths: Paths, events: Arc<dyn Events>, root_arg: Option<PathBuf>) -> Arc<Backend>`, which
    calls `start_with_output(.., AudioOutput::open_default().map_err(|e| format!("{e:#}")))`.
  - `pub fn start_with_output(paths: Paths, events: Arc<dyn Events>, root_arg: Option<PathBuf>,
    output: Result<AudioOutput, String>) -> Arc<Backend>`: builds `AppState` inside `Arc::new_cyclic`
    (closures given to the lyrics pass, cutter and YouTube capture the `Weak` and do nothing when it no longer
    upgrades, as `try_state` does today), then, once the `Arc` exists, does what `setup` does after
    `app.manage` today (settings into the lyrics pass, timing, ticker, first scan, YouTube queue, hosting) in
    the same order.
  - Functions that took `&AppHandle` take `&Arc<Backend>`: `start_scan`, `start_timing`, `emit_state`,
    `with_engine`, `edit_tracks`, `cover_response_for`, `photos::artwork_response_for`,
    `host::control::{start_if_on, set_hosting}`, `media::{set_shown_names, cover_changed, update}`.
  - `media::init(backend: &Arc<Backend>, window: Option<*mut c_void>)`, called on the main thread (souvlaki's
    controls live in a thread-local); desktop passes the main window's `hwnd` on Windows, `None` elsewhere.
  - `webview::TauriEvents(AppHandle)` implementing `Events` as `app.emit(event.name(), event.payload())`.
  - `webview::apply_color_mode(app: &AppHandle, mode: ColorMode)` (moved unchanged).
  - `testing::started() -> (TempDir, Arc<Backend>, Arc<Recorder>)`: a temp config/cache, `settings.json`
    with `{"lyricsOnline": false, "videoFeatures": false}`, a music folder with one 1 s
    `music_core::testutil::write_wav` file, `start_with_output(.., Ok(music_core::testutil::virtual_output()))`,
    and returns once `library-changed` was recorded (panics after 5 s).
  - Tauri state is `app.manage(backend)` with type `Arc<Backend>`; `RunEvent::Exit` reads it the same way.

- [ ] **Step 1: Write the failing test** in `backend/testing.rs`:

```rust
#[test]
fn starting_scans_the_folder_and_says_so() {
    let (_dir, backend, recorder) = started();
    let names = recorder.names();
    let scan = names.iter().position(|n| *n == "library-scan").expect("library-scan sent");
    let changed = names.iter().position(|n| *n == "library-changed").expect("library-changed sent");
    assert!(scan < changed);
    assert_eq!(library_dto(&backend).tracks.len(), 1);
}
```

- [ ] **Step 2: Run** `cargo test -p music-desktop starting_scans` → FAIL: no `start_with_output`.
- [ ] **Step 3: Implement** `Backend` and `start_with_output`, then convert the listed functions and modules.
  `setup` in `main.rs` becomes: paths → `backend::start(paths, Arc::new(TauriEvents(handle)),
  std::env::args().nth(1).map(PathBuf::from))` → `apply_color_mode` with the loaded setting →
  `allow_local_files` → `app.manage(backend.clone())` → `media::init(&backend, window handle)`.
- [ ] **Step 4: Run** `cargo test -p music-desktop` → all pass. `grep -rn "AppHandle\|Emitter\|try_state"
  desktop/src --include=*.rs | grep -v "commands.rs\|main.rs\|webview.rs"` → nothing.
- [ ] **Step 5: Run the app** `cargo run --release -p music-desktop` for 20 s and play a song: the list fills,
  the position moves, lyrics show, no panic in the terminal. (The person repeats this in Task 9.)
- [ ] **Step 6: Commit** — `refactor(desktop): the backend runs without AppHandle`.

### Task 7: Commands as `Backend` methods

**Files:**
- Create: `desktop/src/api/mod.rs` and one file per group: `library.rs` (get_library, open_folder, rescan,
  edit_tracks), `photos.rs` (photos and pictures, cut-outs), `playlists.rs`, `lyrics.rs` (every lyrics and
  timing command, `lyrics_dto`, `found_dto`, `netease_dto`, `chosen_lyrics`, `closest_first`,
  `queries_with`, `recognized_credit`, `state_dto` and their tests), `player.rs` (get_state, play_context …
  jump_to_context, set_shown_names), `settings.rs` (get_settings, set_* settings, aliases, set_view,
  set_appearance, genres), `youtube.rs`, `host.rs`
- Modify: `desktop/src/commands.rs` (wrappers only), `desktop/src/backend.rs` (`keep_own_lyrics` etc. stay
  where they are; `api/` calls them)
- Test: `desktop/src/api/player.rs`, `desktop/src/api/playlists.rs` test modules

**Interfaces:**
- Consumes: `Backend`, `testing::started` (Task 6).
- Produces: `impl Backend` methods named exactly as today's commands, same arguments minus `app`/`state`, same
  return types. Methods that spawn threads take `self: &Arc<Self>`. Exceptions:
  - The file pickers stay in `commands.rs` only: `pick_image`, `pick_images`, `pick_lyrics_file`.
  - `choose_folder` stays a command: it picks, then calls the new
    `Backend::open_folder(self: &Arc<Self>, folder: PathBuf)` (what it does after picking today).
  - `mpv_video` stays in desktop (mpv.rs is Tauri-side).
  - `set_appearance` returns the `SettingsDto`; the wrapper then calls `webview::apply_color_mode`.
  - The ten commands that wrap their work in `tauri::async_runtime::spawn_blocking` keep doing so in the
    wrapper; the `Backend` method is the plain blocking work inside it.
- Each wrapper is one call, e.g.
  `pub async fn play_context(b: State<'_, Arc<Backend>>, track_ids: Vec<TrackId>, start_index: usize) ->
  Result<(), String> { b.play_context(track_ids, start_index) }`.

- [ ] **Step 1: Write the failing tests:**

```rust
// api/player.rs
#[test]
fn playing_a_song_sends_the_player_state() {
    let (_dir, backend, recorder) = started();
    let id = library_dto(&backend).tracks[0].id;
    backend.play_context(vec![id], 0).unwrap();
    assert!(recorder.names().contains(&"player-state"));
    assert_eq!(backend.get_state().unwrap().current, Some(id));
}

// api/playlists.rs
#[test]
fn creating_a_playlist_says_playlists_changed() {
    let (_dir, backend, recorder) = started();
    let library = library_dto(&backend);
    let made = backend.create_playlist("Mix".into(), vec![library.tracks[0].id], library.generation).unwrap();
    assert!(made.playlists.iter().any(|p| p.name == "Mix"));
    assert!(recorder.names().contains(&"playlists-changed"));
}
```

- [ ] **Step 2: Run** `cargo test -p music-desktop -- playing_a_song creating_a_playlist` → FAIL: no such
  methods.
- [ ] **Step 3: Move each command's body** into its `api/` file; move the `commands.rs` tests with the
  helpers they test; reduce `commands.rs` to wrappers. Keep every wrapper `async` exactly where it is today.
- [ ] **Step 4: Check `async` is unchanged** (no output means unchanged):

```bash
wrappers() { grep -A1 '#\[tauri::command\]' | grep -oE 'pub (async )?fn [a-z_]+' | sort; }
diff <(git show HEAD:desktop/src/commands.rs | wrappers) <(wrappers < desktop/src/commands.rs)
```
- [ ] **Step 5: Run** `cargo test -p music-desktop` → all pass (test count unchanged + 2).
- [ ] **Step 6: Commit** — `refactor(desktop): commands are Backend methods`.

### Task 8: Move it into `backend/`

**Files:**
- Create: `backend/Cargo.toml`, `backend/src/lib.rs`
- Move (`git mv desktop/src/X backend/src/X`): `aliases.rs audio16k.rs backend.rs backend/ api/ cutout.rs
  cutter.rs events.rs genres.rs host/ lobby.rs pictures.rs lyrics/ media.rs model.rs photos.rs playlists.rs
  recognize/ settings.rs textmatch.rs timing/ youtube/ video.rs videolinks.rs`
- Stay in `desktop/src/`: `main.rs`, `commands.rs`, `mpv.rs`, `webview.rs`
- Modify: `Cargo.toml` (workspace `members` and `default-members` gain `"backend"`), `desktop/Cargo.toml`
- Modify: `backend/src/host/mod.rs` (`include_str!` paths: `../../../desktop/web/…`,
  `../../../desktop/ui/js/groups.js`, `…/format.js`; the files themselves don't move)

**Interfaces:**
- Produces: crate `music-backend` (`backend/`), `lib.rs` declaring the moved modules `pub` and re-exporting
  `pub use backend::{AppState, Backend, Paths, start, start_with_output}; pub use events::{Event, Events};`.
  `Recorder` and `testing` become `#[cfg(any(test, feature = "test-util"))]` with a `test-util` feature, so
  `linux/` can use them later.
- `backend/Cargo.toml`: every `desktop` dependency except `tauri*`, `tauri-build` and `webkit2gtk`; `libc`
  under `cfg(target_os = "linux")` and `windows-sys` under `cfg(windows)` as today (model.rs uses them);
  dev-dependencies `music-core` with `test-util`, `tempfile`. `desktop/Cargo.toml` keeps `tauri*`,
  `webkit2gtk`, `libc` (mpv.rs), `serde`, `serde_json`, `http` and gains `music-backend = { path =
  "../backend" }`. `paths_match_tauris_folders` stays in `desktop` (it needs Tauri).

- [ ] **Step 1: Move the files** with `git mv` (so history follows) and write the two `Cargo.toml`s and
  `lib.rs`. In `desktop/`, `use crate::X` for a moved module becomes `use music_backend::X`.
- [ ] **Step 2: Build** `cargo build -p music-backend -p music-desktop` → no errors, no new warnings.
- [ ] **Step 3: Run** `cargo test -p music-backend -p music-desktop 2>&1 | grep "test result"` → the two counts
  add up to the Task 7 count.
- [ ] **Step 4: Check** `cargo tree -p music-backend -e normal | grep -c tauri` → `0`; `node --test
  "desktop/ui-dev/tests/*.test.mjs"` → all pass; `git status --short desktop/ui desktop/web` → nothing.
- [ ] **Step 5: Run the app** for 20 s as in Task 6 Step 5, and open the phone page
  (Settings → hosting on, open the address with `curl -s <address> | head -5`) → the page's HTML.
- [ ] **Step 6: Commit** — `refactor: the backend is its own crate`.

### Task 9: Checklist and the person's runs

**Files:**
- Create: `docs/superpowers/checklists/2026-11-05-backend-split.md`
- Modify: `README.md` (development section only, if it lists crates: add `backend/`)

- [ ] **Step 1: Write the checklist**, one line per check, each with what "right" looks like, for each of
  Windows, macOS and Linux:
  - Build: `cargo build --release -p music-desktop` → finishes.
  - Your look, accent, volume and music folder are as you left them (same settings folder).
  - The library loads; double-click plays; next/previous, seek, shuffle, repeat.
  - Media keys play/pause; the song shows in the Windows media flyout / macOS Control Center / on Linux
    `playerctl metadata title` prints it.
  - Lossless on (Windows): the badge shows Bit-perfect or Exclusive.
  - Lyrics show and highlight; Find lyrics… searches.
  - Edit… one song's title, then edit it back.
  - Create, rename and delete a playlist.
  - YouTube tab: a search returns results.
  - Hosting on: the phone page opens and plays.
  - A second launch focuses the running window.
- [ ] **Step 2: Run the Linux column myself** where it can be scripted (build, start, `playerctl`, phone page
  with `curl`), and mark the rest for the person.
- [ ] **Step 3: Hand over**: ask the person to run the checklist on their Windows PC and Mac; fix anything
  they report (each fix with a test where the backend is at fault) before merging `linux-egui` into
  `master`.
- [ ] **Step 4: Commit** — `docs: checklist for the backend split`.
