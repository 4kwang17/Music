# egui everywhere, phase 4c: the remaining dialogs — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `music-app` gets the last dialogs of spec §5: Edit (one and several songs, with the aliases of one song's names, and its problems), the report dialog, Find lyrics (results, preview, Also try, your own lyrics, Open .lrc file…, Sync… with tap, undo and retap), Find genres and Edit aliases. Every "Coming in a later version" goes.

**Architecture:** Each dialog's state and texts are pure structs with tests, beside the backend's ported logic (`music_backend::view::{naming, genres, sync, messages}`): `app/src/edit.rs`, `app/src/findlyrics.rs`, `app/src/findgenres.rs`, `app/src/aliasedit.rs`. Drawing is in `app/src/ui/{edit, findlyrics, findgenres, aliases, report}.rs` as modals like the name dialog. Backend calls run on threads (`Jobs::run_free`); the answers come back through `Done` with the ticket they were asked with, and a stale ticket is dropped (findlyrics.js `searching`/`opened`, findgenres.js `run`).

**Spec:** `docs/superpowers/specs/2026-11-05-egui-everywhere-design.md` (§5 Dialogs)

## Global Constraints

- Text is the web UI's character for character (index.html, editor.js, findlyrics.js, findgenres.js, aliasdialog.js, dialogs.js, main.js).
- Nothing moves. The one thing that ticks is Sync's position line, every 100 ms while the sync step is shown and the song plays (findlyrics.js `SYNC_TICK_MS`); nothing else wakes the window.
- Keys: the app's shortcuts don't act behind a dialog (`keys_free` already false while one is open); Esc closes, except in the sync step where Esc leaves the step.
- A `<datalist>` becomes a short list of matching names under the focused field (up to 8, by `name_key` containment), clicked to fill.
- Writes of music files (Edit, Find genres' save, album photos) count as writing: the folder button is off while any runs (main.js `setWriting`), and Find genres refuses to open ("Wait for the songs to be saved, then find genres").
- Commits end with the session's attribution lines. Branch `egui-dialogs` from `main`; merge locally.

## Review Focus

1. **Stale answers**: a search, preview, Also try, song lines or genre lookup answering after the dialog was reopened or searched again is dropped.
2. **Edit's saves**: only changed fields are written; several songs' blank field means "leave as is"; the aliases first, a refused alias writes nothing; a problem keeps the dialog open with Close.
3. **Sync**: taps count only while the dialog's song plays; Space/Backspace don't tap from a focused button or field; Esc leaves the step and the taps stay until the dialog closes.
4. **Find genres**: answers from an earlier run are dropped; closing starts a new backend run so lookups on their way stop.

---

### Task 1: Edit's state, and the report dialog

**Files:** Create `app/src/edit.rs`, `app/src/ui/edit.rs`, `app/src/ui/report.rs`; Modify `app/src/app.rs`, `app/src/jobs.rs`, `app/src/ui/topbar.rs`, `app/src/main.rs`.

- `EditForm::open(tracks: &[TrackDto], aliases: &[Alias]) -> Option<EditForm>`: heading ("Edit song" / "Edit 3 songs"), per field the shared value or `None` ("Several values" placeholder), title off for several, alias lines (`song_alias_lines`, one song only), `changes() -> TagEdit`, `aliases_changed()`, `alias_problems()` (`apply_alias_edits`), `can_save()`, `saving`, `problem: Option<Vec<String>>` (Cancel → Close).
- `suggestions(names, typed) -> Vec<&str>`.
- Save: aliases first (`save_aliases`, failure "Couldn't save the aliases" or the error), only aliases → "Saved the aliases"; then `edit_tracks(ids, edit, generation)`; failures → `problem_lines` in the dialog; success → toast `saved_message`. Rescanned since the menu → toast "The library was rescanned. Select the songs again". Edit… is off while scanning (menu).
- `Report { title, lines }` dialog: album photo failures ("Some songs couldn't be saved"), and Find genres' later.
- A writes counter: folder button off while > 0.
- [ ] Tests `edit_form_matches_editor_js` (one song: only changed fields, cleared field written as ""; several: blank leaves, title off, "Several values"; heading), `edit_aliases_block_save_on_a_problem`, `suggestions_match_by_name_key`. FAIL → implement → PASS. Screenshots (`--dialog edit`). Commit.

### Task 2: Find lyrics' state

**Files:** Create `app/src/findlyrics.rs`.

- `FindLyrics { track, title, artist, mode: Results | Own | Sync{from_own}, results, selected, status, also, song_lines, own_text, sync: Option<(String, Sync)>, search_ticket, opened_ticket }`; `can_use()`, `sync_enabled()` and its hint `NOTHING_TO_SYNC`, `meta(hit)` ("Album · 3:41 · NetEase"), `show(found)` ("No matches"), `search_failed(error)` ("Lyrics lookup is off" / UNREACHABLE), `open_sync()` (keeps taps while the source is the same), `leave_sync()`.
- [ ] Tests `find_lyrics_matches_findlyrics_js` (use enabled per mode, stale tickets dropped, sync kept for the same text and made anew for other text, status texts, the result's meta line). Commit.

### Task 3: Find lyrics' dialog

**Files:** Create `app/src/ui/findlyrics.rs`; Modify `app/src/app.rs`, `app/src/jobs.rs`.

- Opened from the lyrics' Find lyrics… link and ⋯ (playing song, by its tags). Search on open and on Enter/Search; `lyrics_queries` and `get_lyrics` for Also try and Sync's lines; NetEase previews fetched on select; ↑/↓ and Enter in the results, double-click uses; No lyrics for this song; Your own lyrics… / Back to results; Open .lrc file… (rfd + `lyrics::decode_text`, "Couldn't read that file as text"); Use these / Save.
- Sync step: hint or "The song changed" with Back to this song; the lines with times, the next one marked and kept in view; Tap, Undo, Play/Pause, the position "0:42 / 3:41"; click a line to retap from it; Space taps, Backspace undoes, Esc leaves the step. Plays from `start_ms` (play the song, or seek and play).
- The chosen lyrics show in the pane when they're the playing song's.
- [ ] Screenshots (`--dialog lyrics`, results; own; sync). Commit.

### Task 4: Find genres

**Files:** Create `app/src/findgenres.rs`, `app/src/ui/findgenres.rs`; Modify `app/src/app.rs`.

- `FindGenres { rows: [{lookup, ticked, genre, source}], run, status }`: `answer(i, run, Result<Option<GenreFound>>)` (typed text stays; "Couldn't look this up", "Not found", "Apple Music: Album"), statuses ("Looking up 2 of 5…", UNREACHABLE when every one failed so far, "Found genres for 3 of 5"), `save_label()` ("Save genres to 4 songs"), `edits()` (`genre_edits`).
- One lookup thread per run, in order, each answer sent through the notifier with its run; closing bumps the run and calls `new_genre_run`.
- Save: one `edit_tracks` per genre with the scan it opened on; an error → `save_failure`; failures → report "Couldn't save every genre"; else "Saved genres to 4 songs". Opened from Settings (closing Settings), refused while scanning/writing.
- [ ] Tests `find_genres_matches_findgenres_js`. Screenshot. Commit.

### Task 5: Edit aliases

**Files:** Create `app/src/aliasedit.rs`, `app/src/ui/aliases.rs`; Modify `app/src/app.rs`.

- `AliasEditor { rows: [{alias, fresh}], search, problems }`: `check()` (`dialog_problems`), `visible()` (`row_matches`), `add()` (on top, search cleared), `remove(i)`, `values()` (blank rows dropped), `open(rows, focus_name)` (`find_name` or a new row with it in its `script_column`).
- Save → `save_aliases`; failure shows the error ("Couldn't save the aliases") in the status and Save comes back; success applies the names. Suggestions: the library's names as tagged.
- [ ] Tests `alias_editor_matches_aliasdialog_js`. Screenshot. Commit.

### Task 6: Checks and merge

- [ ] Checklist `docs/superpowers/checklists/2026-11-06-egui-dialogs.md`; workspace tests (only the 3 sidecar failures), clippy (only media.rs), node 76, `desktop/` unchanged, `app/cross-check.sh`. Final review; fix pass; merge.
