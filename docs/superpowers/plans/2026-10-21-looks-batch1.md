# Vinyl, DJ and Neon layouts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give Vinyl, DJ and Neon their own whole-window layouts and drawn art, on a few small shared hooks.

**Architecture:** Shared hooks first: numbered song rows, playing/loaded markers on `<html>`, song position on `.np`, a remaining-time readout, a spin wrapper turned by a new `spin.js`. Then each look's stylesheet rearranges `.app`'s grid (areas `top`, `library`, `panel`, `player`) at ≥ 980 px and redraws everything in CSS and inline SVG.

**Tech Stack:** Plain ES modules, CSS, Web Animations API; `node --test`; Playwright against `desktop/ui-dev/mock-tauri.js`.

**Spec:** `docs/superpowers/specs/2026-10-21-looks-batch1-design.md`

## Global Constraints

- Layouts apply only `@media (min-width: 980px)`; below that each look keeps its colors, type and row style on the shared layout.
- No image files: CSS gradients, shadows and inline SVG `data:` URLs only (the CSP allows `data:` images).
- Other looks unchanged: Dusk and Blue Archive screenshots pixel-identical before and after (baseline taken at the start of Task 1).
- `__contrast()` (`desktop/ui-dev/contrast.js`) reports no failures in light and dark for each look; text on drawn backgrounds ≥ 4.5:1.
- Reduce motion: nothing turns, pulses or flickers; positions still update.
- Every control keeps a visible focus ring; clipped shapes draw it inside (`outline-offset: -3px`).
- Spin: one turn per `--spin-period` (Vinyl and DJ: `1.8s`), ramp 800 ms; no `--spin-period` or `0s` = no spin.
- Copy, exact: DJ "CUED", "◀ DECK A", "NO TRACK"; Neon "SELECT A SONG"; selection numbers from 100.
- Don't run `cargo fmt`. Never kill `music-desktop` by name; test copies by PID with their own identifier; don't rebuild `target\release` while the user's copy runs.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` and `Claude-Session: https://claude.ai/code/session_01KebHY9Y8fBP2P45MNy3SXU`.

## Plan decisions beyond the spec

- DJ's LCD needs remaining time: `.times` gets `<span class="times-remaining" id="remaining" hidden>` that player.js fills with `-m:ss`; `hidden` unless a look shows it (spec §2.2, not in §3.2's hook list).
- The "nothing playing" texts (DJ "NO TRACK", Neon "SELECT A SONG") need a loaded marker: `<html data-loaded>` while a song is loaded (spec §4).
- Neon's start-of-song blink: main.js replays `.np-title`'s CSS animations when the song changes (`el.getAnimations()` → `cancel(); play()`), since setting text doesn't restart an animation (spec §3.3 said "re-rendered").
- `spinRate` takes `from`/`to` (not `starting`) so a pause mid-spin-up ramps down from the current rate instead of jumping (spec §3.2 signature refined).

## Review Focus

1. Pause during spin-up (or play/pause quickly): the record slows from its current speed, never jumps to full speed or stops dead. → Task 2 `spinRate` tests with `from` 0.4.
2. Switching look while playing: Vinyl → Dusk stops the spin at once; Dusk → DJ starts it. → Task 2 harness check.
3. Resizing across 980 px while playing: layout switches cleanly; DJ's fixed crates column doesn't float over the shared layout under 980. → Task 4 harness check.
4. Long titles, empty queue, nothing playing: ellipsis in DJ deck and Neon marquee, "Queue empty" / "NO TRACK" / "SELECT A SONG" show. → Tasks 4 and 5 harness checks.
5. Keyboard Tab through each new layout: every focused control shows a ring. → Tasks 3–5 harness Tab-walk (the Blue Archive check script).

---

### Task 1: Numbered song rows

**Files:**
- Modify: `desktop/ui/js/tracklist.js` (createRow, fillRow), `desktop/ui/styles.css` (`.row .no` hidden with `.cover, .go`)
- Test: `desktop/ui-dev/tests/tracklist.test.mjs`

**Interfaces:**
- Produces: `export function rowNumbers(index: number, track) -> { n: number, sel: number, no: string }` (`n` = index + 1, `sel` = index + 100, `no` = track number as text or ""); each row gets a `<span class="cell no">` (appended last) whose text is `no` and whose `data-n` / `data-sel` attributes are `n` / `sel` (on the cell, because CSS `attr()` reads only the element's own attributes).

- [ ] **Step 0: Baseline.** Harness screenshots at 1280 × 800, light: Dusk and Blue Archive (Songs, a song playing) → scratchpad `base-dusk.png`, `base-ba.png`.
- [ ] **Step 1: Failing test** in `tracklist.test.mjs`:

```js
test("rowNumbers gives the place in the list, the jukebox number and the track number", () => {
  assert.deepEqual(rowNumbers(0, { trackNo: 3 }), { n: 1, sel: 100, no: "3" });
  assert.deepEqual(rowNumbers(12, { trackNo: null }), { n: 13, sel: 112, no: "" });
});
```

- [ ] **Step 2: Run** `node --test "desktop/ui-dev/tests/*.test.mjs"` → FAIL, `rowNumbers` not exported.
- [ ] **Step 3: Implement** `rowNumbers`; `fillRow` sets the `.no` cell's text, `dataset.n` and `dataset.sel` from it.
- [ ] **Step 4: Run** → all pass (30).
- [ ] **Step 5: Commit** `feat(desktop): song rows carry their number and place`

---

### Task 2: Playing hooks and spinning

**Files:**
- Create: `desktop/ui/js/spin.js`, `desktop/ui-dev/tests/spin.test.mjs`
- Modify: `desktop/ui/index.html` (wrap `#np-cover` + its placeholder, and `#lv-cover` + its placeholder, in `<span class="np-spin">`; add the remaining-time span in `.times`), `desktop/ui/styles.css` (`.np-spin { position: absolute; inset: 0; display: grid; place-items: center; }`, `.times-remaining[hidden] { display: none }`), `desktop/ui/js/player.js` (fill `#remaining`), `desktop/ui/js/main.js`

**Interfaces:**
- Produces:
  - `export function spinRate(elapsedMs: number, rampMs: number, from: number, to: number) -> number`: smoothstep from `from` to `to` over `rampMs`, clamped.
  - `export function createSpinner(doc) -> { setPlaying(playing: boolean): void, refresh(): void }`: for each `.np-spin`, read `--spin-period` (computed, on the element); with a period > 0 and no reduced motion, keep one `el.animate([{ transform: "rotate(0deg)" }, { transform: "rotate(360deg)" }], { duration, iterations: Infinity })` and ramp its `playbackRate` with `spinRate` on each requestAnimationFrame from the current rate to 1 (playing) or 0 (paused). `refresh()` re-reads periods (look change): cancels animations where the period is gone, starts where it appeared.
  - `<html data-playing>` while playing, `<html data-loaded>` while a song is loaded (set in `renderPlayer`).
  - `--progress` (0–1) on `.np` (set in `showProgress`).
  - `#remaining` text `-m:ss` (`formatTime(duration - position)`), set wherever player.js shows the position.
  - Song change → replay `.np-title` animations.

- [ ] **Step 1: Failing tests** `spin.test.mjs`:

```js
test("spinRate eases from one speed to another and holds at the ends", () => {
  assert.equal(spinRate(0, 800, 0, 1), 0);
  assert.equal(spinRate(400, 800, 0, 1), 0.5);
  assert.equal(spinRate(200, 800, 0, 1), 0.15625);
  assert.equal(spinRate(2000, 800, 0, 1), 1);
  assert.equal(spinRate(-5, 800, 0, 1), 0);
  assert.equal(spinRate(800, 800, 1, 0), 0);
});

test("spinRate starts from the current speed when reversed mid-ramp", () => {
  assert.equal(spinRate(0, 800, 0.4, 0), 0.4);
  assert.ok(spinRate(400, 800, 0.4, 0) < 0.4);
});
```

- [ ] **Step 2: Run** → FAIL (module missing).
- [ ] **Step 3: Implement** spin.js and the hooks above. main.js: `const spinner = createSpinner(document)`; `renderPlayer` toggles the two markers and calls `spinner.setPlaying(playing)`; `setAppearance` success calls `spinner.refresh()`; a changed `current` replays the title animations.
- [ ] **Step 4: Run** → all pass (32).
- [ ] **Step 5: Harness:** Dusk and Blue Archive screenshots pixel-identical to Step 0's baseline (PIL diff `getbbox() is None`); with a test style `.np-spin { --spin-period: 1.8s }` the cover's animation `playbackRate` reaches 1 within 1 s of play and 0 within 1 s of pause; removing the style + `refresh()` cancels it; with `emulateMedia({ reducedMotion: 'reduce' })` no animation exists; `data-playing`/`data-loaded` follow play, pause and nothing-loaded; `--progress` on `.np` follows emitted positions; `#remaining` reads `-1:00` at 35 s of 95 s.
- [ ] **Step 6: Commit** `feat(desktop): playing markers, song position and spinning covers for looks`

---

### Task 3: Vinyl, the listening room

**Files:** Modify `desktop/ui/looks/vinyl.css` (rewrite; keep its header comment's intent, updated)

**Interfaces:** Consumes Task 1 (`.cell.no`), Task 2 (`--spin-period`, `.np-spin`, `--progress`, `data-playing`, `data-loaded`).

- [ ] **Step 1: Styles** (spec §2.1), layout inside `@media (min-width: 980px)`:
  - `.app`: columns `46% minmax(0, 1fr)`; rows `48px minmax(0, 1fr) auto`; areas `"top top" "panel library" "player library"`. Header as a slim shop sign (serif folder name on a painted board).
  - `.panel` holds the turntable (`.np`) and the liner notes (`.upnext`) stacked; `.np-cover` is the record: square, round, black with groove gradients, `--spin-period: 1.8s` on `.np-spin`, the cover clipped to a 36% circle in the middle as the label; tonearm `.np::after` pivot top right, `rotate(-14deg)` without `data-loaded`, else `rotate(calc(var(--progress, 0) * 24deg + 6deg))`, `transition: transform 0.6s` (none under reduce motion).
  - `.player` under the panel as a walnut plinth: square start/stop play button, volume as pitch fader, horizon as brushed metal.
  - Library: tabs as cardboard dividers above the crate (chosen pulled forward 4 px, raised); Songs rows on paper: `.no` shown, title (+ artist muted), album/genre hidden, a dotted leader to `.time`; current row underlined in red pencil (a hand-drawn SVG underline under `.title`).
  - Albums card grid as a crate: cards overlap (negative margin-top so ~60% shows), `perspective` on the grid, hover `rotateX(-14deg)` tip forward; album page's record slides out of the sleeve (animation on `.page-cover:not(.round)::after` when `#page-view` shows).
  - Liner notes: paper booklet, serif; current lyric underlined in red pencil.
  - Full lyrics view: `.lv-cover` as the record (spins), the lines on a wide paper booklet.
  - Light walnut/paper; dark espresso with the record rim picked out.
- [ ] **Step 2: Harness** 1280 × 800 light + dark: screenshots (Songs, Albums, album page, full view; playing and nothing playing); `__contrast()` empty; spin rate reaches 1 when playing; tonearm angle differs at 10% vs 80% progress; 1000 px layout on, 960 px fallback; reduce motion → no animations; Tab-walk → every focused control visible; Dusk/BA still pixel-identical.
- [ ] **Step 3: Run** `node --test "desktop/ui-dev/tests/*.test.mjs"` → pass.
- [ ] **Step 4: Commit** `feat(desktop): Vinyl becomes a listening room`

---

### Task 4: DJ, deck on top, crates below

**Files:** Modify `desktop/ui/looks/dj.css` (rewrite; keep the hot-cue variables and waveform)

**Interfaces:** Consumes Task 1 (`.cell.no[data-n]`), Task 2 (`--spin-period`, `.np-spin`, `#remaining`, `data-loaded`).

- [ ] **Step 1: Styles** (spec §2.2), layout inside `@media (min-width: 980px)`, with `--deck-h: 168px; --transport-h: 96px; --top-h: 52px` on `.app`:
  - `.app`: columns `184px minmax(0, 1fr)`; rows `var(--deck-h) var(--transport-h) var(--top-h) minmax(0, 1fr)`; areas `"panel panel" "player player" "top top" ". library"`.
  - `.panel` as the deck: grid `minmax(0, 1fr) 320px`: `.np` (Deck A: round jog wheel `.np-cover` 132 px with ring and a marker on `.np-spin::after`, `--spin-period: 1.8s`; title big, artist) and `.upnext` (Deck B: first item after the first `.un-section` large and dimmed with a "CUED" tag; rest as cue list; Lyrics tab kept).
  - `.player`: the horizon in flow at the top, full width, 34 px tall waveform; transport left, `.times` as an LCD (elapsed and `#remaining` shown, large, monospace numbers), fader right.
  - Crates column: `.tabs` fixed at `top: calc(var(--deck-h) + var(--transport-h) + var(--top-h))`, `left: 0; width: 184px; bottom: 0`, vertical, each tab with a cue-color square (`nth-child` 1–5 → `--cue-0`..`--cue-4`), chosen lit.
  - Rows: dense (`--row-height` stays 32px); the `.no` cell shown in the first column with its text hidden and `::before { content: attr(data-n) }` (zero-padded look via `font-variant-numeric: tabular-nums`); cue-color left edge from the genre's `data-cue` (`.row:has(.genre[data-cue="k"])`); the current row gets "◀ DECK A" after the time.
  - Nothing loaded (`html:not([data-loaded])`): deck shows "NO TRACK" (title kept for screen readers, visual via `::after`); empty queue → "Queue empty" (today's empty text, styled).
  - Full lyrics view: booth display: current line huge monospace, next line (`.lyric.sung + .lyric`) smaller, others dim.
  - Dark night booth, light daytime booth.
- [ ] **Step 2: Harness** as Task 3 Step 2, plus: crates column click switches tabs; a 120-character title ellipsizes in the deck; resize 1000 → 960 → 1000 while playing (no fixed column below 980, back above); empty queue shows "Queue empty"; nothing loaded shows "NO TRACK".
- [ ] **Step 3: Run** UI tests → pass.
- [ ] **Step 4: Commit** `feat(desktop): DJ becomes a deck over a crate browser`

---

### Task 5: Neon, a jukebox under a marquee

**Files:** Modify `desktop/ui/looks/neon.css` (rewrite)

**Interfaces:** Consumes Task 1 (`.cell.no[data-sel]`), Task 2 (`data-playing`, `data-loaded`, title animation replay).

- [ ] **Step 1: Styles** (spec §2.3), layout inside `@media (min-width: 980px)`:
  - `.app`: one column; rows `220px auto minmax(0, 1fr) 96px`; areas `"panel" "top" "library" "player"`.
  - `.panel` as the marquee: framed sign, grid `auto minmax(0, 1fr) 340px`: cover, title in tube letters (layered `text-shadow`, startup blink animation 0.9 s, occasional flicker on a 9 s cycle), artist; `.upnext` on the right of the sign.
  - `.topbar` centered: tabs as signs (chosen lit with glow, others `-webkit-text-stroke` dark tubes), search and status after them.
  - `.library` centered, `max-width: 860px; margin-inline: auto`; rows as jukebox title strips (`--row-height: 64px`; 56 px strip + 8 px gap; title top line; artist in a colored band across the middle; the `.no` cell as the number box on the left, text hidden, `::before { content: attr(data-sel) }`).
  - `.player` as a rounded chrome console centered (max 720 px); play button's neon ring pulses while `html[data-playing]`.
  - Nothing loaded: marquee unlit, "SELECT A SONG" in dark tubes.
  - Full lyrics view: the sung line lit with a brief flicker-on, earlier lines dark.
  - Dark: brick wall (repeating gradients), tubes lit. Light: white tile, tubes colored, no glow; contrast checked on tile.
- [ ] **Step 2: Harness** as Task 3 Step 2, plus: strip numbers 100 and 112 on rows 1 and 13; blink replays on song change (`getAnimations()` on `.np-title` restarted); reduce motion → no blink, flicker or pulse; long title ellipsizes in the marquee; nothing loaded shows "SELECT A SONG".
- [ ] **Step 3: Run** UI tests → pass.
- [ ] **Step 4: Commit** `feat(desktop): Neon becomes a jukebox under a marquee`

---

### Task 6: Real app check

- [ ] **Step 1:** `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, UI tests → all pass.
- [ ] **Step 2:** Build a test copy with identifier `com.musicplayer.desktop.check` into `target\ba-check` (as last time), launch with CDP on 9223, switch through Vinyl, DJ, Neon (`set_appearance` + reload), screenshot each over CDP with the library loaded; check nothing changed in `music/`; close by PID; remove the check identifier's folders and `target\ba-check`.
- [ ] **Step 3:** Ledger the result.
