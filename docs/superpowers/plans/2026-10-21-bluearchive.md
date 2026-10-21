# Blue Archive game-style look Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the Blue Archive look the game's lobby, Tasks-screen and MomoTalk style, and a user-chosen lobby image kept on this PC.

**Architecture:** A transparent PNG saved by a new core function goes to `lobby.png` in the app config folder and is served as `artwork://localhost/lobby`. The UI shows it via a `has-lobby` class and a `--lobby` variable only under Blue Archive. The track list reads its row height and cover display from CSS variables, so the look can turn rows into task cards. Everything visual lives in `looks/bluearchive.css`.

**Tech Stack:** Rust (image crate, Tauri 2), plain ES modules, CSS; `node --test`, `cargo test`, Playwright against `desktop/ui-dev/mock-tauri.js`.

**Spec:** `docs/superpowers/specs/2026-10-21-bluearchive-design.md`

## Global Constraints

- No game art, logos or characters in the repo or installer; drawings are CSS and inline SVG `data:` URLs only.
- The lobby image is kept only in `app_config_dir/lobby.png` (next to `settings.json`); never in `music/`, never sent anywhere.
- Lobby image: PNG keeping transparency, shrunk to fit 2048 × 2048 (Lanczos3) when larger.
- Copy, exact: row label "Lobby image"; buttons "Choose image…", "Change…", "Remove"; help "Kept on this PC only. Transparent PNGs look best."
- Only Blue Archive changes visibly; every other look keeps 32 px rows, no cover cells, no cover requests.
- Main-window lobby image: bottom right, height ≤ 85% of the window, width ≤ 45%, `pointer-events: none`, `aria-hidden`.
- Panels at least 88% opaque; text keeps 4.5:1 against the panel composited over the sky; `__contrast()` reports no failures.
- Task cards: 64 px card + 8 px gap = `--row-height: 72px`; cover 40 px; narrow layouts (< 860 px) put the tabs back in the header and hide the full view's lobby image.
- Error text for an unreadable image is core's existing "Couldn't open that image: …" (the spec's "Couldn't read that image" was an example, and the photo feature already uses "open").
- Row height is read at list creation, on every `rebuild()` and on `relayout()` (after a look change). It doesn't depend on window width, so no resize listener (the spec's "when the window resizes" is covered by the narrow layout keeping 72 px).
- Don't run `cargo fmt` (repo isn't rustfmt-formatted). Lint: `cargo clippy --workspace --all-targets -- -D warnings`.
- Never kill `music-desktop` by name; test copies by PID only; don't rebuild `target\release` while the user's copy runs.
- Commits end with:
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` and
  `Claude-Session: https://claude.ai/code/session_01KebHY9Y8fBP2P45MNy3SXU`

## Review Focus

1. Switching look while scrolled far down the song list: the same songs stay in view (scroll keeps the first visible row index), not a jump to some other place. → Task 4 test `keepTopRow`.
2. Cancelling the image picker or picking an unreadable file: nothing changes, an existing lobby image stays. → Task 2 test `a_failed_prepare_keeps_the_old_lobby`, Task 3 harness check with `?pickCancel`.
3. Switching away from Blue Archive with Settings open: the Lobby image row hides and the image leaves the window at once; switching back brings both back. → Task 3 harness check.
4. Clicking ▶ on a card in a playlist page: plays, doesn't start a drag or reorder. → Task 4 harness check.
5. A lobby image deleted outside the app: no broken-image icon anywhere (CSS background, 404 just paints nothing). → Task 2 test `lobby_address_404s_without_a_file`, Task 6 harness check.

---

### Task 1: `prepare_lobby` in core

**Files:**
- Modify: `core/src/artwork.rs` (next to `prepare_photo`; tests in its `mod tests`)
- Modify: `core/src/lib.rs` if `prepare_photo` is re-exported there (re-export `prepare_lobby` the same way)

**Interfaces:**
- Produces: `pub fn prepare_lobby(path: &Path) -> anyhow::Result<Vec<u8>>` (PNG bytes), `pub const MAX_LOBBY_SIZE: u32 = 2048`.

- [ ] **Step 1: Write the failing tests** in `core/src/artwork.rs` `mod tests` (use the existing `png(path, w, h, rgba)` helper and `tempfile` as other tests do):

```rust
#[test]
fn lobby_keeps_transparency() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.png");
    png(&path, 20, 30, [10, 120, 200, 128]);
    let bytes = prepare_lobby(&path).unwrap();
    let image = image::load_from_memory(&bytes).unwrap();
    assert_eq!(image::guess_format(&bytes).unwrap(), image::ImageFormat::Png);
    assert_eq!((image.width(), image.height()), (20, 30));
    assert_eq!(image.to_rgba8()[(5, 5)].0, [10, 120, 200, 128]);
}

#[test]
fn lobby_shrinks_to_fit_2048() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.png");
    png(&path, 3000, 1500, [0, 0, 0, 255]);
    let image = image::load_from_memory(&prepare_lobby(&path).unwrap()).unwrap();
    assert_eq!((image.width(), image.height()), (2048, 1024));
}

#[test]
fn lobby_refuses_a_text_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("note.png");
    fs::write(&path, "not an image").unwrap();
    assert!(prepare_lobby(&path).is_err());
}
```

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p music-core lobby`
Expected: compile error, `prepare_lobby` not found.

- [ ] **Step 3: Implement `prepare_lobby`**: `decode_upright(path)`, resize with `FilterType::Lanczos3` to fit `MAX_LOBBY_SIZE` when either side is larger, `to_rgba8()`, encode with `image::codecs::png::PngEncoder`; `.context("Couldn't open that image")` like `prepare_photo`.

- [ ] **Step 4: Run to verify they pass**

Run: `cargo test -p music-core lobby` → 3 passed. Then `cargo test -p music-core` → all pass.

- [ ] **Step 5: Commit** `feat(core): prepare a lobby image as PNG keeping transparency`

---

### Task 2: Store and serve the lobby image (desktop)

**Files:**
- Create: `desktop/src/lobby.rs`
- Modify: `desktop/src/backend.rs` (`Paths.lobby_file`, `setup`, `test_state`), `desktop/src/photos.rs` (`artwork_response_for`), `desktop/src/commands.rs` (two commands, `SettingsDto.lobby`), `desktop/src/main.rs` (`mod lobby`, register commands)

**Interfaces:**
- Consumes: `music_core::prepare_lobby` (Task 1).
- Produces:
  - `pub fn save_lobby(file: &Path, image: &Path) -> Result<(), String>`: prepare, create the parent folder, write `lobby.png.tmp` beside it, rename over `file`.
  - `pub fn remove_lobby(file: &Path) -> Result<(), String>`: remove; `NotFound` is Ok.
  - `pub fn lobby_response(file: &Path) -> Response<Vec<u8>>`: `image/png` with `max-age=31536000, immutable`, or 404.
  - Paths field `pub lobby_file: PathBuf` = `app_config_dir()?.join("lobby.png")`.
  - Commands `set_lobby_image(image_path: String) -> Result<u64, String>` and `remove_lobby_image() -> Result<u64, String>`; both bump `photo_version` (`fetch_add(1) + 1`) and return the new value.
  - `SettingsDto.lobby: bool` (serialized `lobby`) = `paths.lobby_file.is_file()`.
  - `artwork_response_for`: when the request path is exactly `/lobby`, return `lobby_response(&state.paths.lobby_file)` before the music-folder lookup.

- [ ] **Step 1: Write the failing tests** in `desktop/src/lobby.rs` `mod tests` (PNG input via `music_core::testutil::solid_png(64, [200, 30, 30])` written to a temp file):
  - `saving_writes_a_png_and_removing_deletes_it`: `save_lobby` → `file.is_file()`, bytes start with `\x89PNG`; `remove_lobby` → not a file; `remove_lobby` again → `Ok(())`.
  - `a_failed_prepare_keeps_the_old_lobby`: save a good image, then `save_lobby` with a text file → `Err` containing "Couldn't open that image", file bytes unchanged, no `lobby.png.tmp` left.
  - `lobby_address_serves_png`: after saving, `lobby_response(&file)` status 200 and header `content-type: image/png`.
  - `lobby_address_404s_without_a_file`: `lobby_response` on a missing path → 404.
  - In `commands.rs` tests (or `backend.rs` tests, wherever `settings_dto` is reachable): `settings_dto_reports_the_lobby`: `test_state` with `paths.lobby_file` in a temp dir → `settings_dto(&state).lobby == false`; write a file there → `true`.

- [ ] **Step 2: Run to verify they fail**

Run: `cargo test -p music-desktop lobby`
Expected: compile errors (module/functions/field missing).

- [ ] **Step 3: Implement** `lobby.rs`, the `Paths` field (and `test_state`'s `lobby_file: PathBuf::new()`), `SettingsDto.lobby`, the two commands, the `/lobby` branch in `artwork_response_for`, `mod lobby` + `generate_handler!` entries. Commands run the file work in `tauri::async_runtime::spawn_blocking` like `find_genre`. Error strings: pass through the core error with `format!("{e:#}")` so the toast reads "Couldn't open that image: …".

- [ ] **Step 4: Run to verify they pass**

Run: `cargo test -p music-desktop` → all pass. `cargo clippy --workspace --all-targets -- -D warnings` → clean.

- [ ] **Step 5: Commit** `feat(desktop): keep a lobby image in the config folder and serve it`

---

### Task 3: Lobby image in Settings and the window state

**Files:**
- Modify: `desktop/ui/js/appearance.js` (pure `showsLobby`), `desktop/ui/js/api.js` (`lobbyUrl`), `desktop/ui/index.html` (row under Look), `desktop/ui/js/settings.js`, `desktop/ui/js/main.js`, `desktop/ui-dev/mock-tauri.js`
- Test: `desktop/ui-dev/tests/appearance.test.mjs`

**Interfaces:**
- Consumes: commands and `SettingsDto.lobby` from Task 2.
- Produces:
  - `export function showsLobby(look: string, lobby: boolean): boolean` in appearance.js: true only for `look === "bluearchive" && lobby`.
  - `export function lobbyUrl(version: number): string` in api.js: `${convertFileSrc("lobby", "artwork")}?v=${version}`.
  - main.js `applyLobby()`: toggles `has-lobby` on `<html>` and sets/removes `--lobby: url("…")` on `<html>`'s style, from `state.appearance.look`, `state.lobby` (bool) and `state.lobbyVersion`. Called after `setAppearance` succeeds and after choose/remove.
  - settings.js: options `onChooseLobby`, `onRemoveLobby`; method `showLobby({ look, lobby, url })` hides `#lobby-row` unless `look === "bluearchive"`, shows "Choose image…" alone without an image, else the preview (`#lobby-preview` background = url), "Change…" and "Remove". `open(...)` gains a sixth argument with the same shape and calls `showLobby`; the look radios' change also re-calls `showLobby` with the newly checked look.
  - index.html, inside the Appearance section after `.look-row`:
    `<div class="setting-row lobby-row" id="lobby-row" hidden>` with `<span id="lobby-label">Lobby image</span>`, `<span class="lobby-preview" id="lobby-preview" aria-hidden="true" hidden></span>`, buttons `#lobby-choose.button-secondary` and `#lobby-remove.button-secondary`, and `<p class="setting-help" id="lobby-help">Kept on this PC only. Transparent PNGs look best.</p>`.
  - Mock: `settingsDto().lobby` (initially `params.has("lobby")`), `set_lobby_image` (sets it true, returns `++photoVersion`), `remove_lobby_image` (false, `++photoVersion`), `convertFileSrc("lobby","artwork")` → a `data:image/svg+xml` silhouette on a transparent background (a simple standing figure in two blues); `?lobbyFails` makes `set_lobby_image` throw `"Couldn't open that image: The image format could not be determined"`.

- [ ] **Step 1: Write the failing test** in `appearance.test.mjs`:

```js
test("showsLobby is only for Blue Archive with an image", () => {
  assert.equal(showsLobby("bluearchive", true), true);
  assert.equal(showsLobby("bluearchive", false), false);
  assert.equal(showsLobby("dusk", true), false);
});
```

- [ ] **Step 2: Run to verify it fails**

Run: `node --test "desktop/ui-dev/tests/*.test.mjs"`
Expected: FAIL, `showsLobby` is not exported.

- [ ] **Step 3: Implement** the Interfaces above. main.js: `state.lobby = loaded.lobby` in the settings load; `state.lobbyVersion = photoVersion()` once photos load; `chooseLobby`: `pick_image` → null does nothing → `set_lobby_image({ imagePath })` → on success `state.lobby = true`, `state.lobbyVersion = version`, `applyLobby()`, `settings.showLobby(...)`; errors go through `toast(String(e))`. `removeLobby` likewise with `remove_lobby_image`. Pass the lobby shape as `open`'s sixth argument.

- [ ] **Step 4: Run to verify it passes**

Run: `node --test "desktop/ui-dev/tests/*.test.mjs"` → all pass (26).

- [ ] **Step 5: Harness check** (serve `desktop/ui` with `python -m http.server`, Playwright with `mock-tauri.js` init script, fresh origin): in Dusk, Settings shows no Lobby image row; choose Blue Archive → row appears with "Choose image…" only; Choose → preview, "Change…", "Remove" appear, `<html>` has `has-lobby` and `--lobby`; switch to Dusk with Settings open → row hidden, `has-lobby` gone; back → both back; Remove → class gone. `?pickCancel`: Choose changes nothing. `?lobbyFails`: toast shows the error, nothing changes.

- [ ] **Step 6: Commit** `feat(desktop): choose a lobby image in Settings for Blue Archive`

---

### Task 4: Track list row height, cover and ▶ cells, progress

**Files:**
- Modify: `desktop/ui/js/tracklist.js`, `desktop/ui/js/main.js`, `desktop/ui/styles.css` (default `--row-height: 32px` on `.tl-scroll`; `.cell.cover, .cell.go { display: none }`)
- Create: `desktop/ui-dev/tests/tracklist.test.mjs`

**Interfaces:**
- Produces (tracklist.js):
  - `export function rowRange(scrollTop, viewport, count, rowHeight, overscan = OVERSCAN) -> { first, last }` (the arithmetic `render()` does today).
  - `export function scrollToShow(index, rowHeight, scrollTop, viewport) -> number` (the new `scrollTop`; `ensureVisible`'s arithmetic).
  - `export function keepTopRow(scrollTop, oldHeight, newHeight) -> number`: `Math.floor(scrollTop / oldHeight) * newHeight`.
  - `ROW_HEIGHT` export is removed; a `let rowHeight` per list, read as `parseFloat(getComputedStyle(scroller).getPropertyValue("--row-height")) || 32` at creation and in `rebuild()`. Every use of `ROW_HEIGHT` (render, spacer, ensureVisible, `DRAG_EDGE`, `showGap`, drop line, `pageSize`, `reveal`) uses it.
  - `createTrackList(root, { onPlay, onMenu, onMove, coverOf })`: `coverOf(id) -> url`. Rows get `<span class="cell cover"></span>` (after `title`… keep `children` destructuring in step) and `<span class="cell go" aria-hidden="true">▶</span>` appended after `time`. `fillRow` sets the cover cell's `style.backgroundImage = url("…")` only when `getComputedStyle(scroller).getPropertyValue("--row-covers").trim() === "1"` (read with the row height, not per row) and the row has an id; otherwise clears it.
  - Click on `.cell.go`: `play(index)` and `stopPropagation()`; `pointerdown` on `.cell.go` doesn't start a drag.
  - `api.relayout()`: re-read `--row-height`/`--row-covers`, `scroller.scrollTop = keepTopRow(...)`, `rebuild()`.
  - `api.setProgress(fraction)`: sets `--progress` (0–1) on the pool's `.row.current`, and remembers it so `fillRow` applies it to a row that becomes current; other rows get `--progress` removed.
  - main.js: `coverOf: (id) => coverUrl(id, generation())` for both lists; after `setAppearance` succeeds call `tracklist.relayout(); pageList.relayout();`; `player-position` listener and `renderPlayer` call `setProgress(durationMs ? positionMs / durationMs : 0)` on both lists.
  - main.js tabs: a `keydown` on `.tabs`: ArrowLeft/ArrowUp → previous tab, ArrowRight/ArrowDown → next (wrapping), `setTab`, focus the new tab, `preventDefault()` + `stopPropagation()` (so ←/→ don't seek while on a tab).

- [ ] **Step 1: Write the failing tests** in `tracklist.test.mjs`:

```js
import assert from "node:assert/strict";
import { test } from "node:test";
import { keepTopRow, rowRange, scrollToShow } from "../../ui/js/tracklist.js";

test("rowRange draws the rows in view plus overscan, for any row height", () => {
  assert.deepEqual(rowRange(0, 320, 345, 32, 6), { first: 0, last: 16 });
  assert.deepEqual(rowRange(720, 360, 345, 72, 6), { first: 4, last: 21 });
  assert.deepEqual(rowRange(24000, 360, 345, 72, 6), { first: 327, last: 345 });
});

test("scrollToShow scrolls just enough to show a row", () => {
  assert.equal(scrollToShow(10, 72, 0, 360), 432); // 10*72 + 72 - 360
  assert.equal(scrollToShow(2, 72, 500, 360), 144);
  assert.equal(scrollToShow(5, 72, 300, 360), 300); // already visible
});

test("keepTopRow keeps the first visible row when the height changes", () => {
  assert.equal(keepTopRow(3200, 32, 72), 7200);
  assert.equal(keepTopRow(7250, 72, 32), 3200);
});
```

- [ ] **Step 2: Run to verify they fail**

Run: `node --test "desktop/ui-dev/tests/*.test.mjs"`
Expected: FAIL, exports missing. (tracklist.js imports only `format.js` and `groups.js`, so it loads under node.)

- [ ] **Step 3: Implement** the Interfaces above.

- [ ] **Step 4: Run to verify they pass**

Run: `node --test "desktop/ui-dev/tests/*.test.mjs"` → all pass (29).

- [ ] **Step 5: Harness check, Dusk** (styles not yet changed for Blue Archive): rows are 32 px, no cover/▶ cells visible, no `cover` requests from rows (`performance.getEntriesByType("resource")` has no new cover URLs after scrolling); End/Page Down, drag-reorder in a playlist and double-click play still work; Left/Right on a focused tab switch tabs without seeking; Up/Down too. Temporarily set `--row-height: 72px; --row-covers: 1` on `.tl-scroll` via devtools JS and call nothing else → after a look-change path (`relayout`) the last song is reachable and fully visible.

- [ ] **Step 6: Commit** `feat(desktop): track rows take their height and covers from the look`

---

### Task 5: Blue Archive layout: lobby bar, sky, panels, tab column, task cards, player deck

**Files:**
- Modify: `desktop/ui/looks/bluearchive.css` (header comment keeps "no game logos, characters or artwork")

**Interfaces:**
- Consumes: `--row-height`, `--row-covers`, `.cell.cover`, `.cell.go`, `--progress` on `.row.current` (Task 4).

- [ ] **Step 1: Write the styles** (spec §2.1), all scoped by this stylesheet being on:
  - `.folder-button` as a slanted white plate with a blue notch (`::before`); `#library-status` as a slanted stat chip with a music-note `data:` SVG icon; a halo accent at the bar's right end.
  - `body` background: the existing `--sky` plus 2–3 cloud `data:` SVGs (white, 70–90% opacity; dark mode uses `#2a4268`-ish clouds).
  - `.library`, `.panel`, `.player`, `.dialog`: `background: color-mix(in srgb, var(--surface) 90%, transparent)`; a blue corner triangle `::after` on `.library`, `.panel`, `.dialog`.
  - Title strips: `.dialog-title` and `.panel-tab[aria-selected="true"]`: blue band, white text, yellow slash `::before`.
  - Player deck: `.player-track`, `.player-controls`, `.player-volume` each a slanted white segment (`clip-path` parallelogram), play button keeps the halo.
  - Tab column, ≥ 860 px: `.app` grid gains an empty 168 px left column in the library row (`grid-template-columns: 168px minmax(0, 1fr) 320px`, areas `"top top top" ". library panel" "player player player"`; at ≤ 980 px `168px minmax(0, 1fr) 0`, keeping the panel hiding). The tabs stay in the header's markup and are placed over that column with `.tabs { position: fixed; top: 56px; left: 0; bottom: 80px; width: 168px; flex-direction: column }`. `fixed`, not `absolute`: `.topbar` is `position: relative` for its stripes and would otherwise be the containing block. Slanted tabs stacked, the chosen one blue with white text and the existing halo. Check that the full lyrics view and dialogs still cover the tabs.
  - Under 860 px: tabs back in the header (undo the absolute placement, single library column).
  - Task cards: `.tl-scroll { --row-height: 72px; --row-covers: 1 }`; `.row` a 64 px white card (`margin-block: 4px`, radius 6 px, shadow) with grid columns `mark | title-block | genre | cover | time | go`; title bold over artist · album muted (use `grid-template-areas` with `.title` row 1 and `.artist`/`.album` in row 2); `.genre` a small slanted tag; `.cell.cover` 40 px square with `background-size: cover` over a music-note tile; `.cell.go` a slanted yellow (`--halo`) ▶ block, `cursor: pointer`; `.row.current` blue left edge and a bottom gauge `::after` with `width: calc(var(--progress, 0) * 100%)` in `--look-accent`; `.row.missing` grey card; selected and focused keep the existing selection color / focus ring.
  - `.tl-head`: slim strip of slanted sort chips, same column template as the cards.
- [ ] **Step 2: Harness check** at 1280 × 800 and 820 × 700, light and dark: screenshots of Songs, an album page, Albums cards, a playlist page; `window.__contrast()` (inject `desktop/ui-dev/contrast.js`) → `failures: []` in both modes; scroll to the end → the last card fully visible; Page Down / End land correctly; ▶ on a card in a playlist plays that song and doesn't reorder; the playing card's gauge grows over a few seconds (mock emits positions); text over panels checked by sampling the composited panel color against `--text`/`--muted` ≥ 4.5:1. Switch to Dusk → identical to before Task 4 (compare with a screenshot taken at the start of Task 4).
- [ ] **Step 3: Run the UI tests**: `node --test "desktop/ui-dev/tests/*.test.mjs"` → all pass.
- [ ] **Step 4: Commit** `feat(desktop): Blue Archive lobby bar, task cards and category column`

---

### Task 6: MomoTalk lyrics, full-view strip, and the lobby image layers

**Files:**
- Modify: `desktop/ui/index.html` (`.lv-side` gets `<div class="lv-lobby" aria-hidden="true"></div>` as its first child; `.lv-glass` gets `<div class="lv-chathead" aria-hidden="true"><span class="lv-chat-title" id="lv-chat-title"></span><span class="lv-chat-artist" id="lv-chat-artist"></span></div>` before the lines), `desktop/ui/js/lyrics.js` (fill the two chat spans where it fills `lv-title`/`lv-artist`), `desktop/ui/styles.css` (`.lv-lobby, .lv-chathead { display: none }` by default), `desktop/ui/looks/bluearchive.css`

**Interfaces:**
- Consumes: `has-lobby` / `--lobby` on `<html>` (Task 3).

- [ ] **Step 1: Write the markup, lyrics.js lines and styles** (spec §2.1 lyrics, §2.2 placement):
  - Bubbles: `.lyrics-lines.synced .lyric` grey received bubble left-aligned; `.lyric.sung` blue sent bubble right-aligned with white text; `.lyric.sung ~ .lyric` faded received (opacity ~0.55); earlier lines `.lyric:has(~ .lyric.sung)` full-opacity grey. Bubble tails via `::before` triangles. Keeps the full view's existing scale of the sung line.
  - `.lv-chathead`: shown under Blue Archive; pink (`#f4a6c0`-ish band, dark text ≥ 4.5:1) strip at the top of `.lv-glass` with title and artist.
  - Main-window image: `.has-lobby .app::before` (`.app { position: relative; isolation: isolate }`), `position: absolute; right: 0; bottom: 80px` (above the player), `height: min(85vh, …)`, `width: 45vw`, `background: var(--lobby) no-repeat right bottom / contain`, `z-index: -1`, `pointer-events: none`. Panels' 90% surface lets it show through.
  - Full view: `.has-lobby .lv-lobby` shown, filling `.lv-side` with `background: var(--lobby) no-repeat center bottom / contain`; `.has-lobby .lv-cover` shrinks to a 72 px thumbnail beside `.lv-names` (the FLIP in lyrics.js targets whatever size the cover has, so no JS change). Under 860 px: `.lv-lobby` hidden and the cover back to normal.
- [ ] **Step 2: Harness check** (mock `?lobby`), light and dark, 1280 × 800: screenshots of the main window with and without an image; full view opened from the playing cover (morph lands on the thumbnail; clicking the thumbnail closes) and from the Lyrics tab; Lyrics tab bubbles with a sung line in the middle; 820 px full view hides the image. `__contrast()` → no failures. Lobby URL answering 404 (point `--lobby` at a missing data URL) → no broken-image icon. Dusk with `?lobby` → no image anywhere, lyrics unchanged.
- [ ] **Step 3: Run the UI tests**: `node --test "desktop/ui-dev/tests/*.test.mjs"` → all pass.
- [ ] **Step 4: Commit** `feat(desktop): MomoTalk lyrics and the lobby image in Blue Archive`

---

### Task 7: Real app check

**Files:** none (fixes found here go in the task that owns the code, with a ledger ruling).

- [ ] **Step 1:** Full checks: `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `node --test "desktop/ui-dev/tests/*.test.mjs"` → all pass.
- [ ] **Step 2:** If the user's `music-desktop` is running (`Get-Process music-desktop`), build to a separate target dir (`$env:CARGO_TARGET_DIR="target\ba-check"`); else `cd desktop; cargo tauri build --no-bundle`. Launch the test copy with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9223`.
- [ ] **Step 3:** Over CDP: switch to Blue Archive, choose a transparent PNG (generate one in the scratchpad), check `artwork://localhost/lobby` is `image/png`, the image shows in the window and the full view, `lobby.png` exists in `%APPDATA%\com.musicplayer.desktop\`, nothing new under `music/`; switch look away and back; Remove → file gone. Restore the user's look afterwards. Close the test copy by PID.
- [ ] **Step 4:** Ledger the result (no commit unless a fix was needed).
