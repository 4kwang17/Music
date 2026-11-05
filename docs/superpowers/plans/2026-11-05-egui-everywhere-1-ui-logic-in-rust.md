# egui everywhere, phase 1: the web UI's logic in Rust — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Port the pure logic in `desktop/ui/js/` (grouping, alias naming, search, sorting, tap to sync, playlist moves, pictures, genre lookups, messages) to a new `view` module in `backend/`, with every node test ported case for case, so the egui app (phase 2+) can use it.

**Architecture:** A new `backend/src/view/` module holds pure functions over the backend's own types (`TrackDto`, `PlaylistsDto`, `LyricsDto`, `Alias`, `Language`). Nothing calls it yet; the Tauri app and its JavaScript are unchanged. Text ordering matches the web UI's `Intl.Collator(undefined, { sensitivity: "base", numeric: true })` through ICU4X's collator.

**Tech Stack:** Rust 2024, `icu_collator` 2 (new), `icu_normalizer` 2 (already a dependency), existing `music-backend` types.

**Spec:** `docs/superpowers/specs/2026-11-05-egui-everywhere-design.md` (§4.3, §8 phase 1)

## Global Constraints

- The Tauri app is unchanged: no file under `desktop/` changes in this phase; `cd desktop/ui-dev/tests && node --test *.mjs` still passes 76 tests.
- `view` depends only on `std`, `serde`, `icu_collator`, `icu_normalizer` and `music-backend`/`music-core` types; no UI crate.
- Every JS test in the files listed per task becomes a Rust `#[test]`: its name in snake_case, the same inputs, the same expected values. A JS test that checks something with no Rust counterpart (DOM, `localStorage`, animation) is listed in its task as not ported, with the reason.
- Not ported at all (spec §4.3, §6.2): `spin.js`, `compat.test.mjs`, `lyrics.js` `soften` and `sheetFrames`, `tracklist.js` `rowRange`/`scrollToShow`/`keepTopRow` (scroll geometry; egui's scroll area owns it), `appearance.js` storage functions.
- "Name key" means `music_core::artwork::photo_key` (NFC, then lowercase), which `groups.js` `nameKey` already matches (its test "nameKey matches the core's photo_key").
- Comments and messages follow the repo's style: plain sentences, the same user-facing text as the JS (toasts, counts) character for character.
- Counts are formatted with `,` thousands separators ("5,031"), as `settings.js` does with `en-US` **(the spec's §4.3 port; `toLocaleString()` in `format.js` is treated as en-US)**.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Work on branch `egui-everywhere`.

## Review Focus

1. **Names typed on a Mac (NFD)** must group, search and sort like their composed form ("Beyoncé" from two files written two ways is one artist, and search "beyoncé" finds both). Test in Tasks 2 and 4.
2. **Numbers inside names sort as numbers and case doesn't matter:** "Track 2" before "Track 10", "abc" next to "ABC"; Korean and Japanese names keep a stable order. Test in Task 1.
3. **Blank tags:** `""` or `"  "` for album, artist or genre behave exactly like a missing tag (Unknown album / Unknown artist / No genre). Test in Task 2.
4. **Search on a big library stays cheap:** search text is built once per library or alias change, not per keystroke; filtering 10,000 songs takes under 10 ms in a release test. Test in Task 4.
5. **Credits with brackets:** "A (feat. B) & C" splits into "A (feat. B)" and "C". Covered by the ported `splitArtists` test in Task 2; add the exact case if the JS test lacks it.

---

## File Structure

| File | Responsibility | JS source |
|---|---|---|
| `backend/src/view/mod.rs` | module docs, re-exports | — |
| `backend/src/view/text.rs` | `name_key`, `compare_names` (the collator), `format_time`, `format_duration`, `format_count` | `groups.js` collator, `format.js` |
| `backend/src/view/groups.rs` | `Naming`, `Plain`, credits, album/artist/genre groups, `find_group`, `cue_of` | `groups.js` |
| `backend/src/view/naming.rs` | `Lang`, `AliasIndex`, shown names, merge keys, alias search words, `ShownTrack`, the alias dialog's helpers | `aliases.js` |
| `backend/src/view/songs.rs` | search text, query, filtering songs and groups, sorting, row numbers, lane length | `tracklist.js`, `main.js` (`renderBrowse` filter) |
| `backend/src/view/sync.rs` | tap to sync, LRC | `sync.js` |
| `backend/src/view/lyrics.rs` | `sung_index`, `shows_words` | `lyrics.js` |
| `backend/src/view/playlists.rs` | playlist groups, moves, messages | `playlists.js` |
| `backend/src/view/pictures.rs` | a group's picture, mosaic | `pictures.js` |
| `backend/src/view/genres.rs` | Find genres lookups and edits, messages | `genres.js` |
| `backend/src/view/messages.rs` | Edit's saved and problem messages | `editor.js` |
| `backend/src/lib.rs` | `pub mod view;` | — |
| `backend/Cargo.toml` | `icu_collator = "2"` | — |

---

### Task 1: The view module, the collator and formatting

**Files:**
- Create: `backend/src/view/mod.rs`, `backend/src/view/text.rs`
- Modify: `backend/src/lib.rs` (add `pub mod view;`), `backend/Cargo.toml` (add `icu_collator = "2"`)

**Interfaces:**
- Produces:
  - `pub fn name_key(text: &str) -> String` (calls `music_core::artwork::photo_key`)
  - `pub fn compare_names(a: &str, b: &str) -> std::cmp::Ordering`: root locale, `Strength::Primary`, numeric ordering on; one collator built once (`OnceLock`/`LazyLock`).
  - `pub fn format_time(ms: Option<u64>) -> String`, `pub fn format_duration(ms: u64) -> String`, `pub fn format_count(n: usize, one: &str, many: &str) -> String`
  - `mod.rs` re-exports every submodule as `pub mod` (added task by task).

- [ ] **Step 1: Write the failing tests** in `text.rs`:

```rust
#[test]
fn names_sort_like_the_web_ui() {
    use std::cmp::Ordering::*;
    assert_eq!(compare_names("Track 2", "Track 10"), Less);
    assert_eq!(compare_names("abc", "ABC"), Equal);
    assert_eq!(compare_names("Beyoncé", "Beyonce\u{301}"), Equal);
    assert_eq!(compare_names("Apple", "banana"), Less);
    // Hangul and kana order is stable and total.
    let mut names = vec!["요루시카", "ヨルシカ", "Yorushika", "아이유"];
    names.sort_by(|a, b| compare_names(a, b));
    let again = { let mut n = names.clone(); n.sort_by(|a, b| compare_names(a, b)); n };
    assert_eq!(names, again);
}

#[test]
fn times_and_counts_read_as_in_the_web_ui() {
    assert_eq!(format_time(None), "--:--");
    assert_eq!(format_time(Some(187_400)), "3:07");
    assert_eq!(format_time(Some(3_723_000)), "1:02:03");
    assert_eq!(format_duration(52 * 60_000), "52 min");
    assert_eq!(format_duration(72 * 60_000 + 20_000), "1 h 12 min");
    assert_eq!(format_count(1, "song", "songs"), "1 song");
    assert_eq!(format_count(5031, "song", "songs"), "5,031 songs");
}

#[test]
fn name_key_is_the_photo_key() {
    assert_eq!(name_key("Beyonce\u{301}"), "beyoncé");
    assert_eq!(name_key("ITZY"), music_core::artwork::photo_key("ITZY"));
}
```

- [ ] **Step 2: Run them:** `cargo test -p music-backend view::text` → FAIL (module missing).
- [ ] **Step 3: Implement** `text.rs` and `mod.rs`; add the dependency and `pub mod view;`.
- [ ] **Step 4: Run them:** `cargo test -p music-backend view::text` → 3 passed.
- [ ] **Step 5: Commit:** `feat(backend): a view module for the UI's logic, with the web UI's name order`

---

### Task 2: Groups (`groups.js`)

**Files:**
- Create: `backend/src/view/groups.rs`
- Test: in the same file; port `desktop/ui-dev/tests/groups.test.mjs` (10 tests). Its alias-dependent tests (“artists merge across spellings…”, “a credit naming one artist in two scripts…”, “albums merge when…”, “genres merge through the naming”, “an open page finds its group again…”) take a hand-written `Naming` in this task. If they need `aliases.js`'s `naming`, move them to Task 3 and say so in that commit.

**Interfaces:**
- Consumes: `name_key`, `compare_names` (Task 1); `crate::backend::TrackDto`; `music_core::TrackId`.
- Produces:
  - `pub const UNKNOWN_ALBUM: &str = "Unknown album"`, `UNKNOWN_ARTIST = "Unknown artist"`, `NO_GENRE = "No genre"`
  - `pub trait Naming { fn key(&self, name: &str) -> String; fn show(&self, name: &str) -> String; fn credit_key(&self, credit: &str) -> String; fn show_credit(&self, credit: &str) -> String; }` and `pub struct Plain;` (key = `name_key`, show = as is)
  - `pub fn cue_of(name: &str) -> u8` (FNV-1a over the name key's chars' code points, `% 8`, exactly as the JS)
  - `pub struct CreditPart { pub name: String, pub sep: String }`, `pub fn credit_parts(credit: &str) -> Vec<CreditPart>`, `pub fn split_artists(credit: &str) -> Vec<String>`
  - `pub fn album_key_of(t: &TrackDto, naming: &dyn Naming) -> String` (`album key + "\0" + album-artist credit key`)
  - `pub struct AlbumGroup { pub key: String, pub title: String, pub artist: String, pub names: Vec<String>, pub track_ids: Vec<TrackId>, pub cover_id: TrackId, pub duration_ms: u64 }`
  - `pub struct ArtistGroup { pub key: String, pub name: String, pub names: Vec<String>, pub track_ids: Vec<TrackId>, pub album_count: usize, pub cover_id: TrackId }`
  - `pub struct GenreGroup { pub key: String, pub name: String, pub names: Vec<String>, pub track_ids: Vec<TrackId> }`
  - `pub fn group_albums(tracks: &[TrackDto], naming: &dyn Naming) -> Vec<AlbumGroup>`, `group_artists(...) -> Vec<ArtistGroup>`, `group_genres(...) -> Vec<GenreGroup>`
  - `pub enum GroupKind { Albums, Artists, Genres, Playlists }`
  - `pub trait Grouping { fn key(&self) -> &str; fn name(&self) -> &str; fn names(&self) -> &[String]; fn track_ids(&self) -> &[TrackId]; }` for the three group types (an album's `name` is its title); `pub fn find_group<G: Grouping>(kind: GroupKind, open: &G, groups: &[G]) -> Option<usize>`

Blank means `None` or only whitespace, and names are trimmed, as JS `nonBlank`.

- [ ] **Step 1: Port the 10 tests**, plus:

```rust
#[test]
fn blank_tags_count_as_missing() {
    // tracks with album "  ", artist "", genre " " group as Unknown album / Unknown artist / No genre
    // with tracks whose tags are None: one album group, one artist group, one genre group.
}

#[test]
fn nfd_and_nfc_spellings_are_one_artist() {
    // "Beyonce\u{301}" and "Beyoncé": group_artists gives one group whose names are both spellings, in order.
}
```

Write both with real `TrackDto` values (a small `track(id, title, artist, album, genre)` helper in the test module).
- [ ] **Step 2: Run:** `cargo test -p music-backend view::groups` → FAIL.
- [ ] **Step 3: Implement** `groups.rs`: songs in an album ordered by disc (missing = 1), track (missing = 0), then `compare_names` on title; albums by artist then title with the "Unknown …" label last; artists by name with `UNKNOWN_ARTIST` last; genres by name with `NO_GENRE` last.
- [ ] **Step 4: Run:** `cargo test -p music-backend view::groups` → 12 passed.
- [ ] **Step 5: Commit:** `feat(backend): albums, artists and genres grouped as the web UI groups them`

---

### Task 3: Names through aliases (`aliases.js`)

**Files:**
- Create: `backend/src/view/naming.rs`
- Test: port `desktop/ui-dev/tests/aliases.test.mjs` (20 tests).

**Interfaces:**
- Consumes: `Naming`, `credit_parts`, `split_artists` (Task 2); `crate::aliases::Alias`; `crate::settings::Language`.
- Produces:
  - `pub enum Lang { En, Kr, Jp }`; `pub fn resolve_language(setting: Language, system: &[String]) -> Lang` (the system's languages, first first, as BCP 47 tags: "ko-KR" → Kr, "ja" → Jp, else En)
  - `pub fn script_column(name: &str) -> Lang`
  - `pub struct AliasIndex` with `pub fn new(rows: &[Alias]) -> AliasIndex`
  - `pub fn shown_name(index: &AliasIndex, text: Option<&str>, lang: Lang) -> Option<String>`, `shown_credit(..)` likewise, `merge_key(index, name: &str) -> String`, `credit_key(index, credit: &str) -> String`, `alias_words(index, texts: &[&str]) -> Vec<String>`
  - `pub struct AliasNaming<'a> { pub index: &'a AliasIndex, pub lang: Lang }` implementing `Naming`
  - `pub struct ShownTrack { pub track: TrackDto, pub title: String, pub artist: Option<String>, pub album: Option<String>, pub album_artist: Option<String>, pub genre: Option<String>, pub alias_terms: String }` (`track` keeps the tags as in the file), `pub fn shown_track(index: &AliasIndex, lang: Lang, track: &TrackDto) -> ShownTrack`
  - The dialog's helpers, same names in snake_case and same results: `dialog_problems`, `find_name`, `row_matches`, `song_alias_lines`, `apply_alias_edits`, `aliases_text`, `validate`. Their argument and result types mirror the JS objects as small structs in this file; the implementer names the fields after the JS keys.

Latin names match whole words only (no letter or digit on either side), Hangul/Hiragana/Katakana/Han names match anywhere: a regex-free check on chars is fine.

- [ ] **Step 1: Port the 20 tests.** If `validate` duplicates `crate::aliases::check`, keep both and add a test that they agree on the same rows.
- [ ] **Step 2: Run:** `cargo test -p music-backend view::naming` → FAIL.
- [ ] **Step 3: Implement** `naming.rs`.
- [ ] **Step 4: Run:** `cargo test -p music-backend view` → all view tests pass.
- [ ] **Step 5: Commit:** `feat(backend): shown names, merge keys and alias search words in Rust`

---

### Task 4: Songs: search, sort and row numbers

**Files:**
- Create: `backend/src/view/songs.rs`
- Test: port `rowNumbers` and `laneLength` from `tracklist.test.mjs` (2 of its 5; the other 3 are scroll geometry, not ported). The search and sort tests below are new: the JS has none.

**Interfaces:**
- Consumes: `ShownTrack`, `alias_words`, `AliasIndex` (Task 3); `compare_names`, `name_key` (Task 1).
- Produces:
  - `pub fn normalize_query(text: &str) -> String` (trim, NFC, lowercase)
  - `pub struct SongSearch` built by `pub fn new(tracks: &[ShownTrack]) -> SongSearch` (each song's text built once: shown title, artist, album, genre, file, the tags as in the file, `alias_terms`, joined by `\n`, then NFC lowercase); `pub fn filter(&self, query: &str) -> Vec<usize>` (indexes into `tracks`, in order; all when the query is empty)
  - `pub enum SortKey { Title, Artist, Album, Genre, Duration }`, `pub fn compare_songs(a: &ShownTrack, b: &ShownTrack, key: SortKey, ascending: bool) -> Ordering` (missing or empty values last in both directions; numbers numerically; text by `compare_names`)
  - `pub fn group_matches(index: &AliasIndex, shown: &[&str], query: &str) -> bool` (the `renderBrowse` filter: the group's shown names plus their alias words)
  - `pub struct RowNumbers { pub n: usize, pub sel: usize, pub no: String }`, `pub fn row_numbers(index: usize, track_no: Option<u32>) -> RowNumbers`, `pub fn lane_length(duration_ms: Option<u64>) -> f32`

- [ ] **Step 1: Write the tests:** the two ported, plus:

```rust
#[test]
fn search_finds_every_name_a_song_shows_or_is_tagged_with() {
    // "rain" finds a song titled "Rain"; an alias's other name finds it; its file name finds it;
    // "  RAIN " is the same query; the empty query keeps every song in order.
}

#[test]
fn a_composed_query_finds_a_decomposed_tag() { /* query "beyoncé", tag "Beyonce\u{301}" */ }

#[test]
fn missing_values_sort_last_both_ways() {
    // artists Some("b"), None, Some("a"): ascending → a, b, None; descending → b, a, None
    // durations Some(10), None, Some(2): ascending → 2, 10, None
}

#[test]
#[cfg_attr(debug_assertions, ignore = "timed in release: cargo test --release")]
fn filtering_ten_thousand_songs_is_quick() {
    // build 10,000 ShownTracks once; SongSearch::new once; then 100 filters with "song 9" average under 10 ms each
}
```

- [ ] **Step 2: Run:** `cargo test -p music-backend view::songs` → FAIL.
- [ ] **Step 3: Implement** `songs.rs`.
- [ ] **Step 4: Run:** `cargo test -p music-backend view::songs` and `cargo test --release -p music-backend view::songs` → all pass, the timed test included.
- [ ] **Step 5: Commit:** `feat(backend): song search and sorting as the web UI does them`

---

### Task 5: Lyrics and tap to sync (`lyrics.js`, `sync.js`)

**Files:**
- Create: `backend/src/view/lyrics.rs`, `backend/src/view/sync.rs`
- Test: port `sync.test.mjs` (10 tests) and `lyrics.test.mjs`'s "only synced or plain lyrics have words to show" (1 of 5; `soften` and `sheetFrames` aren't ported). `sungIndex` has no JS test: add one.

**Interfaces:**
- Consumes: `crate::api::lyrics::{LyricsDto, LineDto}`.
- Produces:
  - `pub fn sung_index(lines: &[LineDto], ms: u64) -> Option<usize>` (the last line with `at_ms <= ms`; `None` before the first; binary search)
  - `pub fn shows_words(state: &str) -> bool`
  - `pub struct SyncLine { pub text: String, pub at_ms: Option<u64> }`
  - `pub fn format_stamp(ms: u64) -> String`, `pub fn from_text(text: &str) -> Vec<SyncLine>`, `pub fn from_lyrics(dto: &LyricsDto) -> Vec<SyncLine>`
  - `pub struct Sync` with `new(lines: Vec<SyncLine>)`, `lines(&self) -> &[SyncLine]`, `next(&self) -> usize`, `tap(&mut self, ms: u64)`, `undo(&mut self)`, `retap_from(&mut self, index: usize)`, `complete(&self) -> bool`, `start_ms(&self) -> u64`, `lrc(&self) -> String`. (`fill` was removed with Time automatically; don't port it.)

- [ ] **Step 1: Port the tests** and add:

```rust
#[test]
fn sung_index_is_the_last_line_started() {
    let lines: Vec<LineDto> = [1000, 4000, 8000].iter().map(|&at_ms| LineDto { at_ms, text: String::new() }).collect();
    assert_eq!(sung_index(&lines, 0), None);
    assert_eq!(sung_index(&lines, 1000), Some(0));
    assert_eq!(sung_index(&lines, 7999), Some(1));
    assert_eq!(sung_index(&lines, 60_000), Some(2));
    assert_eq!(sung_index(&[], 5), None);
}
```

- [ ] **Step 2: Run:** `cargo test -p music-backend view::sync view::lyrics` → FAIL.
- [ ] **Step 3: Implement** both files.
- [ ] **Step 4: Run** the same → all pass.
- [ ] **Step 5: Commit:** `feat(backend): tap to sync and the sung line in Rust`

---

### Task 6: Playlists, pictures, Find genres and Edit's messages

**Files:**
- Create: `backend/src/view/playlists.rs`, `pictures.rs`, `genres.rs`, `messages.rs`
- Test: port `playlists.test.mjs` (5), `pictures.test.mjs` (7), `genres.test.mjs` (4), `editor.test.mjs` (2).

**Interfaces:**
- Consumes: `crate::playlists::{PlaylistsDto, EntryDto}`, `crate::backend::{TrackDto, EditReport}`, `crate::genres::GenreQuery`, groups (Task 2).
- Produces (same names as the JS, snake_case; result types as small structs named after the JS objects):
  - `playlists.rs`: `pub struct PlaylistRow { pub key: usize, pub track: Option<TrackDto>, pub label: String, pub duration_ms: Option<u64> }`, `pub struct PlaylistGroup { pub name: String, pub key: String, pub revision: u64, pub rows: Vec<PlaylistRow>, pub track_ids: Vec<TrackId>, pub song_count: usize, pub cover_ids: Vec<TrackId>, pub duration_ms: u64 }` (implements `Grouping`), `playlist_groups(dto: &PlaylistsDto, tracks: &HashMap<TrackId, TrackDto>) -> Vec<PlaylistGroup>`, `added_message`, `move_target`, `nudge_target`, `keeps_order`
  - `pictures.rs`: `pub struct Picture { pub round: bool, pub photo: Option<String>, pub covers: Vec<TrackId> }`, `picture_of`, `photo_names`, `mosaic_ids`, with `photos: &PhotoKeys` where `pub struct PhotoKeys { pub artists: HashSet<String>, pub genres: HashSet<String>, pub playlists: HashSet<String> }`
  - `genres.rs`: `genre_lookups`, `genre_edits`, `save_failure`
  - `messages.rs`: `saved_message(updated: usize) -> String`, `problem_lines(report: &EditReport) -> Vec<String>`

- [ ] **Step 1: Port the 18 tests.**
- [ ] **Step 2: Run:** `cargo test -p music-backend view` → the new ones FAIL.
- [ ] **Step 3: Implement** the four files.
- [ ] **Step 4: Run:** `cargo test -p music-backend view` → all pass.
- [ ] **Step 5: Commit:** `feat(backend): playlists, pictures, Find genres and Edit messages in Rust`

---

### Task 7: The looks' ids, and the phase's checks

`appearance.test.mjs` tests "the lists hold exactly the spec's ids", "Dusk is gone…", "normalizeAppearance moves Japanese Anime to Konosuba…" and "normalizeAppearance keeps known ids…" are already covered by `settings.rs` (`a_saved_dusk_opens_as_material`, `anime_is_read_as_konosuba_with_megumin`, the enum parsing tests). "the stored copy survives broken or missing storage" is `localStorage`, not ported.

**Files:**
- Modify: `backend/src/settings.rs` (tests only)

- [ ] **Step 1: Add the one missing test:**

```rust
#[test]
fn the_ids_are_the_web_uis() {
    // serde ids of every ColorMode, Accent, Look and Character, in order, equal the lists in
    // desktop/ui/js/appearance.js: COLOR_MODES, ACCENTS, LOOKS, CHARACTERS (copy them in as literals).
}
```

- [ ] **Step 2: Run:** `cargo test -p music-backend settings::tests::the_ids_are_the_web_uis` → PASS. If it fails, the enums and the JS lists differ: report it, don't change either.
- [ ] **Step 3: Run every check:**
  - `cargo test --workspace --all-targets --no-fail-fast` → only the 3 known `lyrics::sidecar` failures on Linux;
  - `cargo test --release -p music-backend view` → pass;
  - `cargo clippy --workspace --all-targets` → no new warnings (one known: `media.rs` complex type);
  - `cd desktop/ui-dev/tests && node --test *.mjs` → 76 pass;
  - `git diff main --stat -- desktop/` → empty.
- [ ] **Step 4: Commit:** `test(backend): the looks' ids match the web UI's`
- [ ] **Step 5: Merge** into `main` with `git merge --no-ff egui-everywhere` and the message `Merge branch 'egui-everywhere': phase 1, the web UI's logic in Rust`. Keep the branch for phase 2.
