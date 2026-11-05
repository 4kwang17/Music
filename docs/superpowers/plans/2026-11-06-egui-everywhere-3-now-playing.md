# egui everywhere, phase 3: now playing, the lyrics view and the Glass look — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `music-app` gets the now-playing panel (cover, names, Up next, Lyrics), the full-window lyrics view, and the Glass look in light and dark, all still (spec §6.2).

**Architecture:** Pure view models (`app/src/nowplaying.rs`: Up next sections, lyrics state and the sung line's next change) with tests; thin drawing in `app/src/ui/{panel,upnext,lyrics,view}.rs`. A look now has a *shape* as well as tokens: `theme::Shape::{Standard, Floating}` decides the window's layout (Glass floats its windows on wide windows). The blurred cover from phase 2's `frost.rs` becomes the Glass backdrop and the lyrics view's background; `MUSIC_FROST` goes.

**Tech Stack:** as phase 2 (eframe/egui 0.37, `music-backend`).

**Spec:** `docs/superpowers/specs/2026-11-05-egui-everywhere-design.md` (§5 Window, Lyrics; §6; §6.2; §8 phase 3)

## Global Constraints

- Nothing moves on its own (§6.2): the view opens and closes at once; the sung line is marked at once and the list jumps to it; no drifting backdrop. The window wakes for a new lyric line with one `request_repaint_after` per line, never a timer loop.
- Text is the web UI's, character for character (lyrics.js `MESSAGES`, upnext.js, index.html labels).
- The backend's blocking calls (`get_lyrics`, queue jumps) run off the UI thread (phase 2's `Worker`, or a thread for lyrics).
- The panel shows at window widths ≥ 980 points (styles.css `@media (max-width: 980px)`), and is 320 points wide (Glass: 340).
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Branch `egui-now-playing` from `main`; merge locally when done.

## Review Focus

1. **Songs without lyrics, while lyrics load, and lookups off**: the panel and view say the web UI's words and never show an older song's lyrics for the new one (a slow lookup arriving late). Test in Task 2.
2. **A long Up next (a 10,000-song context)**: the list draws only what's in view. Task 3.
3. **Idle while playing with synced lyrics**: one redraw per position event and per line, not more. Measured in Task 7.
4. **Glass over any cover**: text stays readable (the veil); with no cover the gradient shows. Screenshots in Task 6.
5. **A narrow window**: the panel hides, Glass keeps the standard layout frosted. Screenshot in Task 6.

---

### Task 1: Icons for the panel, the view and Glass's tabs

**Files:** Modify `app/src/ui/icons.rs`.

- Add `Note`, `Expand`, `Collapse`, `Close`, `More`, `TabSongs`, `TabAlbums`, `TabArtists`, `TabGenres`, `TabPlaylists` from index.html's sprite and glass.css's tab icons (24-unit grid), to `Icon::ALL`; `every_icon_stays_inside_its_box` covers them.
- [ ] Extend the test's list → FAIL (variants missing) → implement → PASS. Commit `feat(app): icons for now playing, the lyrics view and Glass's tabs`.

### Task 2: The lyrics state

**Files:** Create `app/src/nowplaying.rs`.

**Interfaces:**
- `pub enum LyricsShown { Nothing, Loading(TrackId), Ready(LyricsDto) }` with `pub fn message(&self) -> Option<&'static str>` (lyrics.js MESSAGES for nothing/loading/none/unreachable/off/instrumental; `None` when there are words), `pub fn credit(&self) -> Option<&'static str>` ("Lyrics: LRCLIB", "Lyrics: NetEase", "Timed on this PC").
- `pub struct LyricsLoader` — `request(&mut self, track: Option<TrackId>, backend: &Arc<Backend>, ctx)`: shows `Loading`, asks `get_lyrics` on a thread (an error is `state: "unreachable"`), and `take(&mut self) -> bool` applies an answer only if it's for the song asked last.
- `pub fn next_line_at(lines: &[LineDto], ms: u64) -> Option<u64>` (the next line's start after `ms`).
- `pub struct Follow { paused_until: Option<Instant> }` with `scrolled(now)` (pauses 5 s) and `follows(now) -> bool` (lyrics.js FOLLOW_PAUSE_MS).
- [ ] Tests: `messages_are_the_web_uis`, `an_answer_for_an_older_song_is_dropped` (request 1, request 2, deliver 1 → still Loading(2)), `the_next_line_wakes_the_window`, `a_hand_scroll_pauses_following_for_five_seconds`. FAIL → implement → PASS. Commit.

### Task 3: Up next

**Files:** Modify `app/src/nowplaying.rs`; Create `app/src/ui/upnext.rs`.

**Interfaces:**
- `pub enum UpNextRow { Section { label: String, clear: bool }, Queue { index: usize, id: TrackId }, Context { order_index: usize, id: TrackId }, Empty(&'static str) }`; `pub fn up_next_rows(state: Option<&PlayerState>, context_label: &str) -> Vec<UpNextRow>` (upnext.js: "Queue" with Clear, then the context label, then "Right-click a song and choose Play next or Add to queue to line it up here." when both are empty).
- `pub fn context_label(query: &str) -> String` ("Next from Library" / `Next from “query”`); the app keeps it when playback starts from the list (main.js `playFrom`).
- UI: rows as in upnext.js (title, artist or "Unknown artist", × on queue rows; double-click jumps through the `Worker`), drawn with `ScrollArea::show_rows` (only rows in view).
- [ ] Tests: `up_next_lists_the_queue_then_the_context`, `an_empty_up_next_says_how_to_fill_it`, `the_context_label_names_the_search`. Commit.

### Task 4: The now-playing panel

**Files:** Create `app/src/ui/panel.rs`, `app/src/ui/lyrics.rs`; Modify `app/src/app.rs`, `backend/src/settings.rs`.

- Right panel (320 points; ≥ 980-point windows only): the cover (square, `radius_large`, the note icon when none; a click opens the view), the title ("Nothing playing" when nothing is), artist, album; tabs Up next / Lyrics (pills; the chosen one kept as `Settings::panel_tab: PanelTab { UpNext, Lyrics }`, default Up next, `#[serde(default)]`); the Lyrics tab: tools (expand → view), the lines (synced: each line clickable to seek, the sung one in `text` and bold, the others `muted`; the list scrolls to the sung line unless `Follow` is paused; plain: the text and "Not synced"; else the message with Find lyrics… / Retry / Settings buttons as lyrics.js: Find lyrics… and Settings say "Coming in a later version" in a toast until phase 4), the credit line.
- [ ] Settings test `the_panel_tab_round_trips_and_old_files_open`. FAIL → implement → PASS. Screenshot with `--play` (`--shot`); check the Up next and Lyrics tabs (a test lyrics file: write `music/…/Song.lrc` beside a test song in the scratch library). Commit.

### Task 5: The full lyrics view

**Files:** Create `app/src/ui/view.rs`; Modify `app/src/app.rs`, `app/src/keys.rs`.

- L (no modifier, not typing) opens/closes, Esc closes (keys.rs: `Action::LyricsView`; Esc closes the view before clearing search, main.js order); the panel's cover and expand button open it; the view's cover and × close it. Covers the library area and panel (the player bar stays); background: the frosted cover (`frost.rs`, still) under a `bg` veil at 55%, else the look's `bg`; left: the cover (up to 360 points) and names; right: a glass pane (`surface` at 60%, `radius_large`) with lines at 30 points (record font), the sung one in `text`, others at 40% of `text`; plain text and messages as the panel.
- [ ] keys test `l_toggles_the_lyrics_view_and_esc_closes_it_first`. FAIL → implement → PASS; screenshot open and closed. Commit.

### Task 6: The Glass look

**Files:** Modify `app/src/theme.rs`, `app/src/app.rs`, `app/src/ui/{topbar,player}.rs`.

**Interfaces:**
- `Tokens` gains `pub shape: Shape` (`Standard`, `Floating`) and `pub glass: Option<Glass>` with `pub struct Glass { pub pane: Color32, pub edge: Color32, pub veil: Color32, pub gradient: [Color32; 3] }` (glass.css `--glass`, `--glass-edge`, `--veil`, `--glass-gradient`), plus Glass's own colours and radii (10/14/8; `look-accent` #4a55c8 / #a8b1ff).
- Drawing: the gradient fills the window; over it the playing cover blurred (frost.rs) under the veil. Floating (window ≥ 981 points wide): a 76-point vertical tab pill on the left (icons with 10.5-point labels), the library window and the panel (340) as rounded 28-point glass panes with an edge stroke, 18-point gaps and 22-point padding, the player as a centred pill (≤ 760 points) under them. Narrower: the standard layout with frosted panes.
- `MUSIC_FROST` and its code paths go (Glass replaces it).
- [ ] Theme tests: `glass_tokens_match_the_css` (light/dark bg, glass, veil, accent, radii), `glass_floats_and_material_doesnt`. FAIL → implement → PASS; screenshots light and dark, wide and narrow, with and without a cover. Commit.

### Task 7: Measuring, the checklist, the phase's checks

- [ ] `MUSIC_PERF=1 --play --seconds 20` on the 11,000-song scratch library with the Glass look and the lyrics tab open: frame goals hold (when the window is in front); a run without the overlay, playing a song with synced lyrics, untouched: second-half redraws ≈ position events (5/s) plus one per line; paused: < 1.
- [ ] Checklist `docs/superpowers/checklists/2026-11-06-egui-now-playing.md` (format as phase 2's): panel and tabs, lyrics states, synced following and click-to-seek, the view (L, Esc, cover), Up next jumps and Clear, Glass light/dark wide/narrow, Korean/Japanese lyrics.
- [ ] `cargo test --workspace --all-targets --no-fail-fast` (only the 3 known sidecar failures), clippy (only `media.rs`), node 76, `desktop/` unchanged, cross checks for Windows and macOS (Zig, as phase 2). Commit; final review; merge.
