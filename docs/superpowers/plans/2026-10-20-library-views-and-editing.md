# Library Views and Song Editing Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add Songs/Albums/Artists/Genres tabs, a Genre column, multi-select, and editing of title/artist/album/genre written into the music files.

**Architecture:**
- **Core:** music-core gains `genre`, a `write_tags` module, and two engine methods: `swap_library` updates metadata without stopping playback, and `reload_current` reopens the playing file after its tags are rewritten.
- **Backend:** an `edit_tracks` command built on a testable `apply_edits`.
- **Interface:** grouping is pure JS (`groups.js`, tested with Node's built-in runner). The tabs, browse pages and edit dialog reuse the existing virtualized track table.

**Tech Stack:** Rust 1.99, lofty 0.25 (read and write), rodio 0.23, Tauri 2.12, plain ES modules, `node --test` (Node 24, dev only), Playwright MCP with `desktop/ui-dev/mock-tauri.js`.

**Spec:** `docs/superpowers/specs/2026-10-20-library-views-and-editing-design.md` (and the base spec `2026-10-20-desktop-app-design.md`).

## Global Constraints

- **Tests never write to files under `C:\Users\PC\Desktop\MUSIC\music`.** Edit tests use temp dirs or the scratch test library.
- The user may be running their own Music Player (process `music-desktop`):
  - Check with `Get-Process music-desktop` before launching a test copy.
  - Start test copies with `Start-Process -PassThru` and stop them only by that PID.
  - Don't rebuild `target\release` while their copy runs.
- No npm packages. JS tests run with `node --test "desktop/ui-dev/tests/*.test.mjs"`; that glob form is required, because a bare directory fails on Node 24.
- **Interface copy rules:** sentence case, no all-caps labels, no middle-dot meta strings. Counts read "12 songs, 3 albums". Unknown values are "Unknown album", "Unknown artist" and "No genre".
- **Exact message text:**
  - "Wait for the scan to finish before editing"
  - "Saved N songs" (singular "Saved 1 song")
  - "Saved N songs, M failed: <file>: <error>"
  - "Several values"
- Lock rule from the base spec: never emit events while holding the engine lock.
- Every commit message ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Work on branch `library-views`, which is merged to `master` when done, per the user's standing preference.

## Review Focus

1. **Editing the song that's playing** (the file is rewritten while being decoded). Playback should continue at the same position, in the same paused/playing state. Tests: Task 3, Task 8.
2. **Partial failures in a batch edit** (a read-only file, or one deleted since the scan). The others should save, each failure should be listed, and the library and ids should stay consistent. Tests: Task 4.
3. **Credits and names that differ only in case or script** ("yoshimoto ojisan" vs "Yoshimoto Ojisan", brackets containing commas, Japanese/Korean names). Case variants should merge under the first spelling, and bracketed groups shouldn't split. Tests: Task 5.
4. **Big edits** (hundreds of songs selected with Ctrl+A). The dialog should show "Saving…" with its buttons disabled until the backend replies, and Rescan should be disabled meanwhile, so nothing looks frozen or races. Tests: Task 8.
5. **Selection surviving a library reload** (edits trigger `library-changed`). The edited songs should stay selected and the scroll position kept. Tests: Task 8.

---

### Task 1: Genre in core

**Files:**
- Modify: `core/src/library.rs`, `core/src/cache.rs`, `core/src/testutil.rs`

**Interfaces:**
- Produces:
  - `TrackMeta { …, pub genre: Option<String> }`
  - `testutil::TestTags { …, pub genre: Option<&'static str> }`, which `tag()` writes with `set_genre`
  - cache `VERSION = 2`

- [ ] **Step 1: Write the failing tests:**

```rust
// library.rs
#[test] fn reads_genre_and_treats_blank_as_none() {
    // a.wav {title "A", genre "Piano"}; b.wav {title "B", genre "  "}; c.wav untagged
    let lib = scan(root, None, |_, _| {});
    let genre = |title: &str| lib.tracks.iter().find(|t| t.meta.title == title).unwrap().meta.genre.clone();
    assert_eq!((genre("A"), genre("B"), genre("c")), (Some("Piano".into()), None, None));
}
// cache.rs
#[test] fn version_1_cache_is_ignored() {
    // scan with cache; tamper titles to "FROM CACHE"; set json["version"] = 1; scan again
    assert_eq!(scan(&root, Some(&cache), |_, _| {}).tracks[0].meta.title, "Tagged");
}
```

- [ ] **Step 2: Run** `cargo test -p music-core --lib`. Expected: the new tests fail (compile error on `genre`, then an assertion failure).
- [ ] **Step 3: Implement.** `read_meta` sets `genre = non_blank(tag.genre().as_deref())`; set `VERSION = 2`; add `genre` to `TestTags` and `tag()`.
- [ ] **Step 4: Run** `cargo test --workspace`. Expected: all pass (the TUI test builds `TrackMeta` with `..Default::default()`).
- [ ] **Step 5: Commit.** Message: `feat(core): read genre tags; bump tag cache to version 2`.

### Task 2: Writing tags

**Files:**
- Create: `core/src/tags.rs`
- Modify: `core/src/lib.rs` (`pub mod tags; pub use tags::{TagEdit, write_tags};`)

**Interfaces:**
- Produces:
  - `#[derive(Clone, Debug, Default, PartialEq, Deserialize)] #[serde(rename_all = "camelCase")] pub struct TagEdit { pub title, artist, album, genre: Option<String> }`
  - `pub fn write_tags(path: &Path, edit: &TagEdit) -> anyhow::Result<TrackMeta>`

- [ ] **Step 1: Write the failing tests** (temp-dir WAVs via `testutil`):

```rust
#[test] fn sets_changed_fields_and_keeps_the_rest() {
    // wav {title "A", artist "B", album "C", track 3, pictures [(CoverFront, solid_png(4,[1,2,3]))]}
    let meta = write_tags(&wav, &TagEdit { artist: Some("New".into()), genre: Some("Rock".into()), ..Default::default() }).unwrap();
    assert_eq!((meta.title.as_str(), meta.artist.as_deref(), meta.album.as_deref(), meta.genre.as_deref(), meta.track_no),
               ("A", Some("New"), Some("C"), Some("Rock"), Some(3)));
    assert_eq!(find_cover(&wav).unwrap().data, solid_png(4, [1, 2, 3]));
}
#[test] fn blank_removes_and_values_are_trimmed() {
    let meta = write_tags(&wav, &TagEdit { album: Some("  ".into()), genre: Some(" Rock ".into()), ..Default::default() }).unwrap();
    assert_eq!((meta.album, meta.genre.as_deref()), (None, Some("Rock")));
}
#[test] fn untagged_file_gets_a_tag() { /* plain wav */ assert_eq!(write_tags(&wav, &TagEdit { title: Some("Hello".into()), ..Default::default() }).unwrap().title, "Hello"); assert_eq!(read_meta(&wav).title, "Hello"); }
#[test] fn unicode_values_round_trip() { let m = write_tags(&wav, &TagEdit { artist: Some("ヨルシカ".into()), genre: Some("발라드".into()), ..Default::default() }).unwrap(); assert_eq!((m.artist.as_deref(), m.genre.as_deref()), (Some("ヨルシカ"), Some("발라드"))); }
#[test] fn read_only_file_is_an_error_and_unchanged() {
    // tagged wav {title "A"}; set read-only via fs::set_permissions
    assert!(write_tags(&wav, &TagEdit { title: Some("B".into()), ..Default::default() }).is_err());
    assert_eq!(read_meta(&wav).title, "A");
    // restore write permission so the temp dir can be deleted
}
```

- [ ] **Step 2: Run** `cargo test -p music-core --lib tags`. Expected: compile failure, then the `todo!()` panics.
- [ ] **Step 3: Implement `write_tags`.**
  - Read the file with `lofty::read_from_path`.
  - If `primary_tag_mut()` is `None`, call `insert_tag(Tag::new(file.primary_tag_type()))`.
  - Apply each `Some` field: a trimmed blank calls `remove_*`, anything else calls `set_*` with the trimmed text.
  - Save with `file.save_to_path(path, WriteOptions::default())`, then return `read_meta(path)`.
  - Error messages read like "Couldn't save tags: <lofty error>".
- [ ] **Step 4: Run** `cargo test -p music-core --lib`. Expected: all pass.
- [ ] **Step 5: Commit.** Message: `feat(core): write title, artist, album and genre tags`.

### Task 3: Engine `swap_library` and `reload_current`

**Files:**
- Modify: `core/src/engine.rs`

**Interfaces:**
- Produces:
  - `pub fn swap_library(&mut self, library: Arc<Library>)`: no stop; the caller keeps ids identical
  - `pub fn reload_current(&mut self)`: reopens `current` at the same position and keeps the paused state; does nothing without a current track; on a load error behaves like a failed `load` (error set, then `next()`)

- [ ] **Step 1: Write the failing tests** (`virtual_output`, 30 s WAVs):

```rust
#[test] fn swap_library_keeps_playback() {
    e.play_context(vec![0, 1], 0); wait(&mut e, |e| e.position() > Duration::from_secs(2));
    let before = e.position();
    let mut edited = (**e.library()).clone(); edited.tracks[0].meta.title = "Renamed".into();
    e.swap_library(Arc::new(edited));
    let s = e.state();
    assert_eq!((s.current, s.playing), (Some(0), true));
    assert!(e.position() >= before);
    assert_eq!(e.library().tracks[0].meta.title, "Renamed");
}
#[test] fn reload_current_keeps_position_and_pause() {
    e.play_context(vec![0], 0); wait(&mut e, |e| e.position() > Duration::from_secs(4));
    e.toggle_play(); let before = e.position();
    e.reload_current();
    assert_eq!(e.current(), Some(0)); assert!(e.is_paused());
    assert!(e.position() + Duration::from_millis(500) >= before && e.position() <= before + Duration::from_secs(1));
}
#[test] fn reload_current_without_a_track_does_nothing() { e.reload_current(); assert_eq!(e.current(), None); }
```

- [ ] **Step 2: Run** `cargo test -p music-core --lib engine`. Expected: compile failure on the missing methods.
- [ ] **Step 3: Implement.**
  - `swap_library` assigns the new library and adds a `debug_assert_eq!` on the track count.
  - `reload_current`:
    - Capture `position()` and `is_paused()`, then `load(id)`.
    - On `Err`, set the error and call `next()`, the same path `start` uses.
    - On success, `seek(position)`, then `pause()` if it was paused.
- [ ] **Step 4: Run** `cargo test -p music-core --lib`. Expected: all pass.
- [ ] **Step 5: Commit.** Message: `feat(core): swap library metadata and reload the playing track without stopping`.

### Task 4: Backend `apply_edits` and `edit_tracks`

**Files:**
- Modify: `desktop/src/backend.rs`, `desktop/src/commands.rs`, `desktop/src/main.rs`

**Interfaces:**
- Consumes: `TagEdit`, `write_tags` (Task 2); `swap_library`, `reload_current` (Task 3); `TrackMeta::genre` (Task 1).
- Produces:
  - `TrackDto.genre`
  - `#[derive(Debug, Default, PartialEq, Serialize)] #[serde(rename_all = "camelCase")] pub struct EditReport { pub updated: usize, pub failed: Vec<EditFailure> }`
  - `EditFailure { pub file: String, pub error: String }`
  - `pub fn apply_edits(library: &Library, ids: &[TrackId], edit: &TagEdit) -> (Library, EditReport)`
  - command `edit_tracks(track_ids: Vec<TrackId>, edit: TagEdit) -> Result<EditReport, String>`, registered in `main.rs`

- [ ] **Step 1: Write the failing tests** in `backend.rs`:

```rust
#[test] fn track_dto_includes_genre() { /* wav tagged genre "Piano" */ assert_eq!(serde_json::to_value(TrackDto::from(&lib.tracks[0])).unwrap()["genre"], "Piano"); }
#[test] fn apply_edits_updates_only_the_given_ids() {
    // a.wav, b.wav, c.wav (untagged)
    let (edited, report) = apply_edits(&lib, &[0, 2], &TagEdit { genre: Some("Rock".into()), ..Default::default() });
    assert_eq!(report, EditReport { updated: 2, failed: vec![] });
    assert_eq!(edited.tracks.iter().map(|t| t.meta.genre.clone()).collect::<Vec<_>>(), [Some("Rock".into()), None, Some("Rock".into())]);
    assert!(edited.tracks.iter().zip(&lib.tracks).all(|(a, b)| a.id == b.id && a.path == b.path));
    assert_eq!(read_meta(&lib.tracks[2].path).genre.as_deref(), Some("Rock"));
}
#[test] fn apply_edits_reports_failures_and_keeps_going() {
    // a.wav read-only, b.wav writable
    let (edited, report) = apply_edits(&lib, &[0, 1, 99], &TagEdit { genre: Some("Rock".into()), ..Default::default() });
    assert_eq!(report.updated, 1);
    assert_eq!(report.failed.iter().map(|f| f.file.as_str()).collect::<Vec<_>>(), ["a.wav", "track 99"]);
    assert_eq!(edited.tracks[0].meta.genre, None);
}
```

- [ ] **Step 2: Run** `cargo test -p music-desktop`. Expected: compile failure.
- [ ] **Step 3: Implement** `apply_edits` and the DTO field. Then `edit_tracks`:
  - If `scanning` is set, return `Err("Wait for the scan to finish before editing")`.
  - Clone `loaded_library`, run `apply_edits`, and store the result in `state.library`.
  - Call `engine.swap_library`. If the engine's `current()` is among the ids, also call `reload_current`.
  - Release the lock, emit `library-changed`, call `emit_state`, and return the report.
- [ ] **Step 4: Run** `cargo test -p music-desktop` and `cargo clippy --workspace --all-targets`. Expected: all pass, 0 warnings.
- [ ] **Step 5: Commit.** Message: `feat(desktop): edit_tracks command writes tags and updates the library in place`.

### Task 5: Grouping rules (`groups.js`)

**Files:**
- Create: `desktop/ui/js/groups.js`, `desktop/ui-dev/tests/groups.test.mjs`

**Interfaces:**
- Produces:
  - `UNKNOWN_ALBUM`, `UNKNOWN_ARTIST`, `NO_GENRE`
  - `splitArtists(credit) → string[]`
  - `groupAlbums(tracks) → { key, title, artist, trackIds, coverId, durationMs }[]`
  - `groupArtists(tracks) → { name, trackIds, albumCount, coverId }[]`
  - `groupGenres(tracks) → { name, trackIds }[]`
- Tracks are `TrackDto`s (`id, title, artist, album, albumArtist, trackNo, discNo, durationMs, genre, file, folder`).
- Grouping keys are NFC-normalized and lowercased; groups are displayed with their first-seen spelling.

- [ ] **Step 1: Write the failing tests** (`node:test`, `node:assert/strict`, literal expectations):

```js
test("splitArtists", () => {
  const cases = [
    ["Tak, Hatsune Miku", ["Tak", "Hatsune Miku"]], ["Disclosure & Pa Salieu", ["Disclosure", "Pa Salieu"]],
    ["A feat. B", ["A", "B"]], ["A ft. B", ["A", "B"]], ["A Featuring B", ["A", "B"]],
    ["ONIMAI SISTERS(Kohno Marika,Ishihara Kaori)", ["ONIMAI SISTERS(Kohno Marika,Ishihara Kaori)"]],
    ["yoshimoto ojisan, Ui, Tamaki", ["yoshimoto ojisan", "Ui", "Tamaki"]], ["Tak, tak", ["Tak"]],
    ["K/DA", ["K/DA"]], ["  ", []], [null, []],
  ];
  for (const [input, want] of cases) assert.deepEqual(splitArtists(input), want, String(input));
});
test("groupAlbums groups, orders and falls back", () => { /* fixture: Night Drive (albumArtist "The Night Shift", tracks 2,1 and disc 2 track 1), untagged-album songs by Animenz and by Ada Lin, one song with albumArtist "Various" + artist "X" */ });
test("groupArtists splits credits, merges case variants, counts albums", () => { /* "Tak, Hatsune Miku" listed under both; "yoshimoto ojisan" + "Yoshimoto Ojisan" → one entry named "yoshimoto ojisan"; albumCount; Unknown artist last */ });
test("groupGenres sorts with No genre last and merges case", () => { /* "Rock", "rock", null, "Piano" → [Piano(1), Rock(2), No genre(1)] */ });
```

  Every fixture expectation is a literal: names, `trackIds` arrays, `coverId`, `durationMs` (nulls count as 0) and `albumCount`.
- [ ] **Step 2: Run** `node --test "desktop/ui-dev/tests/*.test.mjs"`. Expected: fail, because the module is missing.
- [ ] **Step 3: Implement `groups.js`.**
  - Splitting scans the string with a bracket depth counter, and splits on the separators only at depth 0. The `feat.`/`ft.`/`featuring` separators are matched case-insensitively, with spaces around them.
  - Sorting uses `Intl.Collator(undefined, { sensitivity: "base", numeric: true })`.
- [ ] **Step 4: Run** the same command. Expected: all pass.
- [ ] **Step 5: Commit.** Message: `feat(desktop): album, artist and genre grouping rules with node tests`.

### Task 6: Songs table: Genre column and multi-select

**Files:**
- Modify: `desktop/ui/js/tracklist.js`, `desktop/ui/index.html`, `desktop/ui/styles.css`, `desktop/ui/js/main.js`, `desktop/ui-dev/mock-tauri.js`

**Interfaces:**
- Produces tracklist API additions:
  - `selectedIds() → number[]` in view order
  - `selectAll()`
  - `extendSelection(delta)`
  - `setSelection(ids)` (used after reloads)
  - `selectedTrack()` stays (the focused song)
  - `onMenu(track, index, x, y)` is called after the selection is settled
- New sort key `"genre"`; the search index includes genre.
- The mock gains:
  - `genre`: Piano for every 9th song, Rock for every 9th+1, `null` otherwise
  - artist "Tak, Hatsune Miku" for every 23rd song

- [ ] **Step 1: Implement.**
  - **Columns:** add Genre to `--cols` and the header (`data-sort="genre"`).
  - **Selection:** a `Set` of ids, an anchor index and a focus index.
    - Click selects one; Ctrl/⌘-click toggles; Shift-click selects anchor→index.
    - Ctrl/⌘+A selects all (handled in `main.js` when not typing); Shift+↑/↓ extends.
  - **Row classes:** `.selected` for every selected row; `aria-selected`.
  - **Menu:** Play next and Add to queue use `selectedIds()`.
- [ ] **Step 2: Verify with the mock** (fresh browser context, `?tracks=10000`). Expected:
  - (a) The Genre header sorts, so the first row's genre is "Piano" after one click.
  - (b) Ctrl-clicking rows 1, 3 and 5 gives 3 `.row.selected`.
  - (c) Shift-clicking row 2 then row 6 gives 5.
  - (d) Ctrl+A gives `selectedIds().length` = the count label; check via a right-click → Add to queue sending 10,000 ids.
  - (e) Right-click on a selected row → Add to queue sends exactly the 3 ids in view order.
  - (f) Searching "Piano" matches the genre and updates the count.
  - (g) No console errors.
  - Take screenshots in light and dark.
- [ ] **Step 3: Commit.** Message: `feat(desktop): genre column and multi-select in the track table`.

### Task 7: Tabs, browse views and group pages

**Files:**
- Create: `desktop/ui/js/browse.js`
- Modify: `desktop/ui/index.html`, `desktop/ui/styles.css`, `desktop/ui/js/main.js`

**Interfaces:**
- Consumes: `groups.js` (Task 5), `createTrackList` (Task 6), `coverUrl`.
- Produces these DOM hooks, used by the checks:
  - `[role=tab][data-tab=songs|albums|artists|genres]`
  - `.album-card[data-key]`, `.group-row[data-name]`
  - `#detail-back`, `#detail-title`, `#detail-subtitle`, `#detail-play`, `#detail-shuffle`
  - a second track table under `#detail`
- `browse.js` exports `createBrowser(root, { onOpen })`, which returns `{ show(kind, groups, query, generation) }`. The page logic lives in `main.js`.

- [ ] **Step 1: Implement per spec §4.1–4.3.**
  - Tab state is saved in `localStorage` (try/catch).
  - Search routes to the visible view.
  - Esc goes back from a page.
  - Play calls `play_context(group.trackIds, 0)` with the label "Next from <name>".
  - Shuffle calls `set_shuffle({ on: true })`, then `play_context` from a random index.
  - The group pages' table supports the same selection and menu.
- [ ] **Step 2: Verify with the mock.** Expected:
  - (a) Switching to Albums and reloading keeps Albums selected.
  - (b) The `.album-card` count equals `groupAlbums(mock tracks).length`, computed in the page via `import("./js/groups.js")`.
  - (c) Opening the first card puts its title in `#detail-title`, and Play sends `trackIds` equal to that group's ids with `startIndex: 0`; Up next reads "Next from <title>".
  - (d) The Artists tab shows a "Hatsune Miku" row containing a song credited "Tak, Hatsune Miku".
  - (e) The Genres tab's last row is "No genre".
  - (f) Searching filters cards and rows, and Esc on a page returns to the grid.
  - (g) No console errors.
  - Take light and dark screenshots of the grid and a page.
- [ ] **Step 3: Commit.** Message: `feat(desktop): albums, artists and genres tabs with group pages`.

### Task 8: Edit dialog, real-app check and README

**Files:**
- Create: `desktop/ui/js/editor.js`
- Modify: `desktop/ui/index.html`, `desktop/ui/styles.css`, `desktop/ui/js/main.js`, `desktop/ui-dev/mock-tauri.js`, `README.md`

**Interfaces:**
- Consumes: `edit_tracks` (Task 4), the selection API (Task 6).
- Produces:
  - `createEditor(root, { run, suggestions })`, returning `{ open(tracks) }`
  - DOM: `#edit-dialog`, `#edit-title`, `#edit-artist`, `#edit-album`, `#edit-genre`, `#edit-save`, `#edit-cancel`
  - The mock's `edit_tracks` updates its tracks, waits `?editDelay=` ms (default 0), emits `library-changed` and returns a report.

- [ ] **Step 1: Implement per spec §4.4–4.5 and Review Focus 4–5.**
  - **The menu** gains "Edit…", or "Edit N songs…" for several. It's disabled while scanning.
  - **The dialog:**
    - Title is disabled for several songs; mixed fields show "Several values".
    - It sends only changed fields: for one song, clearing a field sends `""`.
    - While saving, the buttons are disabled and Save reads "Saving…"; Rescan and the folder button are disabled too.
    - The result toast uses the exact texts.
  - **After `library-changed`,** the previous selection is restored with `setSelection` and the scroll position is kept.
  - **README:** document the tabs, selection and editing.
- [ ] **Step 2: Verify with the mock.** Expected:
  - (a) Ctrl-clicking 3 songs → "Edit 3 songs…" opens the dialog with Title disabled; a field with differing values has the placeholder "Several values".
  - (b) Typing Genre "Rock" and saving sends `edit_tracks` with `{ trackIds: [the 3 ids], edit: { genre: "Rock" } }` and nothing else.
  - (c) A single-song edit that clears Album sends `{ edit: { album: "" } }`.
  - (d) With `?editDelay=1500`, "Saving…" is visible, Save and Rescan are disabled, and then the toast reads "Saved 3 songs".
  - (e) After saving, the same 3 rows are still `.selected`.
  - (f) No console errors.
- [ ] **Step 3: Verify in the real app on the scratch library only.**
  - Regenerate the scratch library with `make_test_library`, and apply Global Constraints for launching.
  - Play "Midnight Run". Select it plus three others via Ctrl-click (through CDP), open Edit, set Genre "Synthwave" and save.
  - Then edit Midnight Run's title to "Midnight Run (edit)".
  - Expected:
    - playback continues: same track, position not reset to 0:00
    - `get_library` shows the new genre ×4 and the new title
    - `read_meta` on the files (tagdump) shows the same values
    - Rescan shows the same values
  - Close the test copy by its PID.
- [ ] **Step 4: Final checks.**
  - `cargo test --workspace`, `cargo clippy --workspace --all-targets` (0 warnings) and `node --test "desktop/ui-dev/tests/*.test.mjs"`: all pass.
  - Rebuild `target\release` only if the user's player isn't running.
- [ ] **Step 5: Commit.** Message: `feat(desktop): edit song details for one or many songs`.
