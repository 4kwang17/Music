# egui everywhere, phase 4b: Settings — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `music-app` gets the Settings dialog with every section of the web UI's (index.html #settings-dialog, settings.js): Appearance (color mode, accent swatches, look tiles with a small drawing of each look, Konosuba's character), Language & aliases, Sound (lossless, where available), Lyrics (online, NetEase, .lrc files with their counts, progress, Look again), Library views, Advanced (Find genres). Choices apply as they're made and are saved. Edit aliases… and Find genres… open dialogs that come in 4c (until then a toast).

**Architecture:** Pure parts in `app/src/prefs.rs` (the dialog's state from `SettingsDto`, its texts, the previews' and swatches' colours) with tests; drawing in `app/src/ui/settings.rs` (a modal, scrolling when the window is short); the app applies each choice at once (theme, names, views, lyrics) and saves it on a thread (`Jobs::run_free`), a failure toasts the web UI's message and puts the choice back where main.js does.

**Spec:** `docs/superpowers/specs/2026-11-05-egui-everywhere-design.md` (§5 Dialogs; §6)

## Global Constraints

- Text is the web UI's character for character (index.html, settings.js, aliases.js `aliasesText`, main.js toasts). "Match Windows" on Windows, "Match system" elsewhere (settings.js shows "Match system" on a Mac; Linux had no Tauri build).
- The looks other than Material and Glass are drawn in phase 5; choosing one now saves it and the window keeps Material's tokens (as today), the tile shows that look's own colours.
- Nothing moves; the window wakes for lyrics progress and `.lrc` counts only while Settings is open.
- Settings written by the egui app still open in the Tauri app (no new fields).
- Commits end with the session's attribution lines. Branch `egui-settings` from `main`; merge locally.

## Review Focus

1. **A failed save** puts the shown choice back (language, appearance) or keeps it with a toast (switches), as main.js.
2. **Lyrics progress while open**: counts update while Settings is open, and the window stays quiet when it's closed. Test in Task 2.
3. **Keys**: the app's shortcuts don't act behind the dialog; Esc closes it.
4. **Look tiles** match previews.css in light and dark.

---

### Task 1: The settings' state and texts

**Files:** Create `app/src/prefs.rs`; Modify `backend/src/api/settings.rs` (`save_appearance(Appearance)` typed, `set_appearance` calls it).

- `pub struct Prefs` (from `SettingsDto` + aliases count + songs without a genre + busy): fields as settings.js `open`'s arguments; `lyrics_progress_text`, `lyrics_files_text`, `look_again_text(Option<usize>)`, `genres_text(missing)`, `aliases_text(count)`, `match_system_label()`; `ACCENTS`/`LOOKS`/`CHARACTERS` names (appearance.js).
- [ ] Tests: `texts_match_settings_js` (progress "Lyrics checked for 812 of 5,031 songs" / "all songs" / empty at 0; files "Saved lyrics for 386 songs · Couldn't save 3", "Saved lyrics for 1 song", empty; look again "No songs without lyrics" / "Looking again for 3 songs"; genres "Every song has a genre" / "1 song has no genre" / "12 songs have no genre"; aliases both), `names_match_appearance_js`. FAIL → implement → PASS. Commit.

### Task 2: Progress wakes the window only while Settings is open

**Files:** `app/src/events.rs`.

- `ChannelEvents` gains a shared `settings_open: AtomicBool`; `LyricsProgress`/`LyricsFiles` wake when it's set.
- [ ] Test `progress_wakes_the_window_only_while_settings_is_open`. Commit.

### Task 3: Swatches and look tiles

**Files:** `app/src/theme.rs` (or `prefs.rs`).

- `pub fn swatch(accent, dark) -> Color32` (previews.css swatches; "own" is the look's accent and on-accent halves); `pub struct Preview { bg: Vec<Color32> (a gradient's stops), surface, line, text, muted, accent, radius, play_radius: Option<f32>, horizon: Horizon }`, `pub fn preview(look, dark) -> Preview` per previews.css; a painter `ui::settings::paint_preview`.
- [ ] Test `previews_match_the_css` (a few looks' colours, light and dark; Studio's meters, DJ's dashed horizon, Konosuba's three colours). Commit.

### Task 4: The dialog

**Files:** Create `app/src/ui/settings.rs`; Modify `app/src/app.rs`, `app/src/ui/topbar.rs`, `app/src/keys.rs`.

- The gear in the top bar and the lyrics' Settings link open it; Close, Esc and a click outside close it. Sections as index.html, in its order; Sound only when `lossless_available`; Character only for Konosuba; NetEase and Look again off while online lookups are off; Find genres off with no songs missing one or while busy.
- Each choice applies at once: appearance (theme now, `save_appearance` on a thread; failure → "Couldn't save the appearance"), language (names now; failure → "Couldn't save the Language setting" and back), views (the tab now; saved), lossless ("Couldn't save the Lossless setting"), lyrics switches ("Couldn't save the Lyrics setting"; turning online on asks for the playing song's lyrics again), Look again (shows the count; failure "Couldn't look again"); Edit aliases… / Find genres… close it and toast "Coming in a later version".
- [ ] Screenshots light and dark (`--settings` dev flag), Konosuba chosen (character row), and a short window (scrolls). Commit.

### Task 5: Checks and merge

- [ ] Checklist `docs/superpowers/checklists/2026-11-06-egui-settings.md`; workspace tests (only the 3 sidecar failures), clippy (only media.rs), node 76, `desktop/` unchanged, `app/cross-check.sh`. Final review; fix pass; merge.
