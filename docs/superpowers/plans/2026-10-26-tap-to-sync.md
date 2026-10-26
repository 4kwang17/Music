# Tap to sync Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Sync… step in Find lyrics… that times any lyrics by tapping Space as each line starts, re-taps
from a clicked line, and saves the result as the person's own synced lyrics.

**Architecture:** A pure `ui/js/sync.js` holds the lines, their times and the tap rules, and writes LRC.
`findlyrics.js` draws the step and drives the song through a small `player` bridge from `main.js`, built on the
existing `toggle_play`, `seek`, `play_next` + `next_track` commands and `player-position` events. Saving reuses
`own_lyrics`. No backend change apart from one `parse_lrc` round-trip test.

**Tech Stack:** plain ES modules, `node --test`, Rust (core) for one test.

**Spec:** `docs/superpowers/specs/2026-10-26-tap-to-sync-design.md`

## Global Constraints

- Work on branch `tap-to-sync`; commit every task; the finished branch merges into master locally.
- Copy, verbatim: `Sync…`, `Press Space as each line starts`, `Tap`, `Undo`, `Save`, `Cancel`, `The song changed`, `Back to this song`, `Couldn't play the song`, tooltip `Paste lyrics in Your own lyrics… to sync them`.
- Times shown as `m:ss.xx` (e.g. `0:42.15`); an untimed line shows `—`.
- LRC written as `[mm:ss.xx]text`: minutes zero-padded to 2 digits (more past 99), hundredths rounded.
- Re-tap/start position: 3 s before the previous line's time, 0 when there is none (`startMs()`).
- Never run `cargo fmt`. Python edits on Windows keep each file's line endings (`newline=""`); `ui/js/main.js` is LF.
- The person's player may be running: never stop `music-desktop` by name; don't rebuild `target\release` while it runs.

## Review Focus

- A tap earlier than the time of a line above it, after clicking back: later lines must lose their times and Save must stay disabled. → Task 1 test `a backwards tap clears later earlier lines`.
- Space while a button has focus (Tap, Undo, Save): one press, never a press plus a tap. → Task 3 browser check, and the key handler ignores Space when `e.target` is a button.
- Lyrics with blank verse gaps and LRC metadata (`[ar:…]`): they must not become lines to tap. → Task 1 test `fromText drops blank lines and tags, keeps times`.
- The song changes mid-sync (skip, queue end): no tap may be recorded against the other song. → Task 3: `tap()` is refused while `player.currentId() !== track.id`; browser check.
- A synced source with duplicate times or unsorted lines (from LRCLIB): `fromLyrics` keeps the DTO order, which `parse_lrc` already sorts. → Task 1 test `fromLyrics keeps synced times and order`.

---

### Task 1: `sync.js`: lines, taps, LRC

**Files:**
- Create: `desktop/ui/js/sync.js`, `desktop/ui-dev/tests/sync.test.mjs`
- Modify: `core/src/lyrics.rs` (one test)

**Interfaces:**
- Produces:
  - `export function fromText(text: string): Line[]`
  - `export function fromLyrics(dto): Line[]`. `dto` is a `LyricsDto`: synced gives `lines` with times; plain gives `text` split into untimed lines; anything else gives `[]`.
  - `export function createSync(lines: Line[])` returns `{ lines(): Line[], next(): number, tap(ms): void, undo(): void, retapFrom(index): void, complete(): boolean, startMs(): number, lrc(): string }`. `Line = { text: string, atMs: number | null }`; `next()` is `lines.length` when every line was tapped in order.
  - `export function formatStamp(ms): string` → `"0:42.15"`.

- [ ] **Step 1: Write the failing tests** in `sync.test.mjs` (`import { createSync, fromLyrics, fromText, formatStamp } from "../../ui/js/sync.js"`):

```js
test("fromText drops blank lines and tags, keeps times", () => {
  const lines = fromText("[ar:Yorushika]\n[00:05.00]One\n\n  Two  \n[01:02.50]Three\n");
  assert.deepEqual(lines, [{ text: "One", atMs: 5000 }, { text: "Two", atMs: null }, { text: "Three", atMs: 62500 }]);
});

test("fromLyrics keeps synced times and order", () => {
  const dto = { state: "synced", lines: [{ atMs: 1000, text: "a" }, { atMs: 1000, text: "b" }, { atMs: 3000, text: "" }], text: "" };
  assert.deepEqual(fromLyrics(dto), [{ text: "a", atMs: 1000 }, { text: "b", atMs: 1000 }]);
  assert.deepEqual(fromLyrics({ state: "plain", lines: [], text: "x\n\ny" }), [{ text: "x", atMs: null }, { text: "y", atMs: null }]);
  assert.deepEqual(fromLyrics({ state: "none", lines: [], text: "" }), []);
});

test("taps time the next line in order", () => {
  const s = createSync(fromText("a\nb\nc"));
  assert.equal(s.next(), 0);
  assert.equal(s.startMs(), 0);
  s.tap(1000);
  s.tap(4000);
  assert.equal(s.next(), 2);
  assert.equal(s.complete(), false);
  s.tap(9000);
  assert.equal(s.complete(), true);
  s.tap(12000); // after the last line: nothing
  assert.deepEqual(s.lines().map((l) => l.atMs), [1000, 4000, 9000]);
});

test("undo clears the line before next; at the start it does nothing", () => {
  const s = createSync(fromText("a\nb"));
  s.undo();
  assert.equal(s.next(), 0);
  s.tap(1000);
  s.undo();
  assert.equal(s.next(), 0);
  assert.equal(s.lines()[0].atMs, null);
});

test("retapFrom keeps later times until they are tapped again", () => {
  const s = createSync(fromText("[00:01.00]a\n[00:05.00]b\n[00:09.00]c"));
  assert.equal(s.next(), 0, "all timed: next is the first line");
  s.retapFrom(1);
  assert.equal(s.next(), 1);
  assert.equal(s.startMs(), 0, "3 s before 0:01 is clamped to 0");
  assert.deepEqual(s.lines().map((l) => l.atMs), [1000, 5000, 9000]);
  s.tap(6000);
  assert.deepEqual(s.lines().map((l) => l.atMs), [1000, 6000, 9000]);
  assert.equal(s.next(), 2);
  assert.equal(s.startMs(), 3000);
});

test("a backwards tap clears later earlier lines", () => {
  const s = createSync(fromText("[00:01.00]a\n[00:05.00]b\n[00:09.00]c\n[00:20.00]d"));
  s.retapFrom(1);
  s.tap(12000); // later than c's 9 s: c loses its time, d keeps 20 s
  assert.deepEqual(s.lines().map((l) => l.atMs), [1000, 12000, null, 20000]);
  assert.equal(s.complete(), false);
  assert.equal(s.next(), 2);
});

test("lrc formats minutes and hundredths", () => {
  const s = createSync([{ text: "a", atMs: 5004 }, { text: "b", atMs: 61 * 60000 }]);
  assert.equal(s.lrc(), "[00:05.00]a\n[61:00.00]b");
  assert.equal(formatStamp(42150), "0:42.15");
  assert.equal(formatStamp(5005), "0:05.01");
});

test("startMs opens a text with some times at the first untimed line", () => {
  const s = createSync(fromText("[00:10.00]a\nb\nc"));
  assert.equal(s.next(), 1);
  assert.equal(s.startMs(), 7000);
});
```

In `core/src/lyrics.rs` tests: `sync_format_round_trips` checks that `parse_lrc("[00:05.00]a\n[61:00.00]b")` equals `Synced` with `(5000, "a")` and `(3_660_000, "b")`.

- [ ] **Step 2: Run them to see them fail** — `node --test desktop/ui-dev/tests/sync.test.mjs` fails (module not found); `cargo test -p music-core sync_format` passes or fails. If it passes, `parse_lrc` already agrees; ledger that, since no core change is needed.
- [ ] **Step 3: Implement `sync.js`.**
  - **Times not going backwards:** `tap(ms)` sets `next`'s time. Then every later line whose time is earlier than `ms` loses it.
  - **Which line is next:** after a tap, `next` is simply the following line (capped at `lines.length`). Tapping goes on line by line from wherever it started, also across lines that still have a time from before (spec: "they keep their times until they are tapped again").
  - **Opening:** `createSync` puts `next` on the first untimed line, or on 0 when every line has a time.
  - **`startMs()`:** `max(0, (time of the closest timed line before next) − 3000)`, or 0.
- [ ] **Step 4: Run the tests** — `node --test "desktop/ui-dev/tests/*.test.mjs"`, `cargo test -p music-core lyrics`; all pass.
- [ ] **Step 5: Commit** `feat(desktop): sync.js: tap times for lyrics lines and write LRC`

---

### Task 2: The player bridge and a mock that plays

**Files:**
- Modify: `desktop/ui/js/main.js`, `desktop/ui-dev/mock-tauri.js`

**Interfaces:**
- Produces: `createFindLyrics(root, { onChosen, player })`. `player` is `{ positionMs(): number, playing(): boolean, currentId(): number | null, togglePlay(): Promise, seek(ms): Promise, playSong(id, ms): Promise }`.
  - `positionMs()` is the last `player-position` (or `setPlayer`) value, plus the time since it arrived while playing. That is the same value `lyrics.js` computes.
  - `playSong` is `play_next({ trackIds: [id] })` then `next_track`, then `seek`. It keeps the queue and context. A plain play of the song would replace the queue, so it is not used.
- Mock:
  - while `player.playing`, `positionMs` advances every 200 ms (capped at `durationMs`) and emits `player-position { positionMs, durationMs }`;
  - song 1's plain text becomes `"Plain words\n\nNo timing here\nThird line"`.

- [ ] **Step 1:** Add the bridge and the mock changes.
- [ ] **Step 2: Check them by hand** in the browser with the mock:
  - playing song 1 advances the player bar's time;
  - `window.__mockCalls` shows `play_next`, then `next_track`, then `seek` for a `playSong` call made from the console via a temporary `window.__player = player` (removed before commit).
- [ ] **Step 3:** Run `node --test "desktop/ui-dev/tests/*.test.mjs"` (all pass), then commit `feat(desktop): Find lyrics gets the player; the mock plays`.

Ruling for the ledger: the spec's mock line names song 3; song 1 already has plain lyrics, so use it.

---

### Task 3: The sync step in Find lyrics…

**Files:**
- Modify: `desktop/ui/index.html` (find dialog), `desktop/ui/js/findlyrics.js`, `desktop/ui/styles.css`

**Interfaces:**
- Consumes: Task 1's `createSync`, `fromLyrics`, `fromText`, `formatStamp`; Task 2's `player`.
- Markup, inside `#find-form`, hidden by default: `<div class="find-sync" id="find-sync-panel" hidden>`.
  - Inside it: `<p id="find-sync-hint">Press Space as each line starts</p>` and `<ol class="find-sync-lines" id="find-sync-lines" tabindex="0" aria-label="Lines">`.
  - Each item is `<li class="find-sync-line" data-index>` with a `.find-sync-time` and a `.find-sync-text`. The next line has `aria-current="true"`.
  - A tools row with `#find-sync-tap` (Tap), `#find-sync-undo` (Undo), `#find-sync-play` (Play/Pause, its label following `player.playing()`) and `#find-sync-position` (`1:07 / 3:58`, `formatTime` from `format.js`).
  - A `<p id="find-sync-changed" hidden>The song changed <button id="find-sync-back">Back to this song</button></p>`.
  - `#find-sync` (`Sync…`) is a `button-secondary` beside `#find-own`, and the same button moves next to `#find-open-file` in own mode.
  - In sync mode the dialog actions show only **Cancel** and **Save** (`#find-use` relabelled `Save`).

- [ ] **Step 1: Build the step:**
  - **Opening Sync…:** in results mode it uses `fromLyrics(await invoke("get_lyrics", { trackId }))`; in own mode it uses `fromText(ownText.value)`. It is disabled when that gives `[]`; in results mode the tooltip is the spec's. Opening seeks to `startMs()` and plays if paused.
  - **Keys:** while the panel is open, Space or Backspace with `e.target` not a button or textarea → `tap(player.positionMs())` / `undo()`, `preventDefault`.
  - **Clicking a line:** `retapFrom(i)`, then `seek(startMs())` and play.
  - **Song changes:** a 200 ms `requestAnimationFrame`/interval tick, only while the panel is open, re-renders the position and the next line (`scrollIntoView({ block: "nearest" })`). It shows `#find-sync-changed` and refuses taps when `player.currentId() !== track.id`. Back to this song → `playSong(track.id, startMs())`.
  - **Esc** in sync mode leaves to the previous mode and keeps the sync object. A second Esc closes the dialog through the existing modal handler. `modal()`'s document-level Esc listener runs first, so the step's Esc handler needs `{ capture: true }` and `stopImmediatePropagation()`.
  - **Save:** `invoke("own_lyrics", { trackId, text: sync.lrc() })`, then close and call `onChosen`. On error the message goes in `#find-status`, keeping the taps.
  - **Play/seek errors:** shown as `Couldn't play the song`.
  - **Styles:** `.find-sync-lines` takes the results area's 300 px height, with the next line highlighted with `--select` and times in `--muted`, tabular numbers.
- [ ] **Step 2: Run the tests** — `node --test "desktop/ui-dev/tests/*.test.mjs"` (all pass) and `cargo test -p music-desktop` (unchanged: 254 pass).
- [ ] **Step 3: Browser check** with the mock, in the Material and Vinyl looks — every bullet of spec §5 "Browser". Also check Space on a focused **Undo** button: it undoes once and records no tap.
- [ ] **Step 4: Commit** `feat(desktop): Find lyrics: Sync… by tapping as each line starts`

---

### Task 4: Review, merge, rebuild

- [ ] **Step 1:** `cargo test -p music-desktop`, `cargo test -p music-core`, `cargo clippy -p music-desktop --all-targets` (no warnings), `node --test "desktop/ui-dev/tests/*.test.mjs"` — all pass. Run them in the background, writing to a log file (two sessions dropped during foreground runs).
- [ ] **Step 2:** A fresh reviewer (most capable model) reviews the whole branch; fix Critical/Important with a failing test first.
- [ ] **Step 3:** Merge into master, run the full tests on the result, delete the branch. Rebuild `cargo build --release -p music-desktop` only if `Get-Process music-desktop` finds nothing.
