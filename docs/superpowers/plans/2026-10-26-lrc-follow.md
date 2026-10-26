# .lrc files follow renamed songs Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:**

- The app's `.lrc` files carry the song's length.
- A song renamed or moved outside the app gets its `.lrc` and cache entry back at the next sweep.
- Songs that share a name in a folder each get their own `.lrc`.

**Architecture:** All of it is in `desktop/src/lyrics/sidecar.rs`:

- A `Header` (title, artist, length) is rendered and read.
- A pure `shared_names` decides the `.lrc` path of same-stem songs. A process-wide map makes `path_for` follow it.
- `follow` matches leftovers (the app's `.lrc` files with no song) to songs by header, and moves the file and the
  cache entry (`LyricsCache::move_entry`).
- The sweep runs `shared_names`, then `follow`, then its walk, and now knows the library root.

**Tech Stack:** Rust (std fs).

**Spec:** `docs/superpowers/specs/2026-10-26-lrc-follow-design.md` (extends `docs/superpowers/specs/2026-10-26-lrc-files-design.md`)

## Global Constraints

- Branch `lrc-follow` from master; commit every task; merge into master locally.
- Never write audio files. Only rename the app's own `.lrc` files, and never onto an existing file.
- Length tag `[length:mm:ss]`, rounded to the second, after `[ar:]`; left out when the length is unknown. Match tolerance: 2 s.
- Extension rank for shared stems: `flac, wav, aiff, m4a, alac, mp3, aac, ogg, opus, webm`, then others alphabetically, ties by full file name; stems compared case-insensitively.
- Never run `cargo fmt`; keep line endings; run long cargo commands in the background, writing to logs; don't touch the player while it runs.

## Review Focus

- A leftover matching a song that already has someone else's `.lrc`: never overwritten. → Task 3 test `a_target_with_a_file_is_left_alone`.
- Two leftovers both matching one song, such as two old copies of a renamed duplicate: neither moves. → Task 3 test `a_song_two_leftovers_match_takes_neither`.
- Case-only renames on Windows (`song.flac` → `Song.flac`): the `.lrc` follows, and nothing is matched twice. → Task 3 test `a_case_only_rename_follows`.
- A leftover inside a folder that can't be read, or a huge folder tree: the walk skips unreadable folders and visits only `.lrc` files. → Task 3, `read_dir` errors are ignored (code review item).
- The cache entry moving while the pass is looking the old path up: `move_entry` happens under the cache lock and only when the target has no entry. → Task 3 code review item.

---

### Task 1: The length tag and `Header`

**Files:**
- Modify: `desktop/src/lyrics/sidecar.rs`, and the callers of `render` / `save` (`desktop/src/lyrics/find.rs` tests, `desktop/src/videomatch/apply.rs` test)

**Interfaces:**
- Produces:
  - `#[derive(Clone, Debug, Default, PartialEq)] pub struct Header { pub title: Option<String>, pub artist: Option<String>, pub length_s: Option<u64> }`, with `Header::of(title: &str, artist: Option<&str>, duration_ms: Option<u64>) -> Header` (blank values become `None`, and the length is rounded to the second).
  - `render(lyrics: &Lyrics, header: &Header) -> Option<String>`: `[ti:]`, `[ar:]`, `[length:mm:ss]`, then `[re:Music Player]`.
  - `save(song: &Path, lyrics: &Lyrics, header: &Header) -> io::Result<Saved>`.
  - `read_header(text: &str) -> Header`, which reads the first 10 lines.
  - `names_match(text, title, artist)` stays, and now uses `read_header`.
  - `Sidecars.names: Mutex<HashMap<PathBuf, Header>>`; `set_names` builds them with `Header::of`.

- [ ] **Step 1: Write the failing tests** (update the existing `render` and `save` tests to `&Header`):
  - `render_has_the_length`: `Header::of("451", Some("Yorushika"), Some(226_400))` renders `"[ti:451]\n[ar:Yorushika]\n[length:03:46]\n[re:Music Player]\n…"`, and `parse_lrc` of it equals the lyrics.
  - `read_header_back`: the same text gives back the same `Header`. A file without `[length:]` gives `length_s: None`.
  - `no_length_no_line`: `Header::of("T", None, None)` renders no `[length:` line.
- [ ] **Step 2:** `cargo test -p music-desktop lyrics::sidecar` (background, log) — fails to compile.
- [ ] **Step 3: Implement**, and update the callers.
- [ ] **Step 4:** `cargo test -p music-desktop` — all pass.
- [ ] **Step 5: Commit** `feat(desktop): .lrc files carry the song's length`

---

### Task 2: Songs that share a name

**Files:**
- Modify: `desktop/src/lyrics/sidecar.rs`

**Interfaces:**
- Produces:
  - `pub fn shared_names(songs: &[PathBuf]) -> HashMap<PathBuf, PathBuf>`: for songs whose folder and lower-cased stem are shared, every song except the first by rank maps to `Stem.<ext>.lrc`.
  - `pub fn set_shared_names(map: HashMap<PathBuf, PathBuf>)`, which writes a `static SHARED: RwLock<…>` (`LazyLock`).
  - `path_for(song)` looks in `SHARED` first.

- [ ] **Step 1: Write the failing tests:**
  - `same_stem_songs_get_their_own_lrc`: `[d/Song.flac, d/Song.mp3]` → only `d/Song.mp3` mapped, to `d/Song.mp3.lrc`.
  - `stems_compare_ignoring_case`: `[d/song.FLAC, d/Song.mp3]` → `Song.mp3` mapped.
  - `three_and_unique`: `[d/a.opus, d/a.mp3, d/a.wav, d/b.flac]` → `a.wav` keeps `a.lrc`; `a.mp3` → `a.mp3.lrc`, `a.opus` → `a.opus.lrc`; `b` not mapped.
  - `path_for_follows_the_map`: after `set_shared_names`, `path_for(d/Song.mp3)` gives `d/Song.mp3.lrc`; reset with an empty map at the end. The map is process-wide, so this test must use paths no other test uses.
- [ ] **Step 2:** Run — fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Tests pass; full suite passes.
- [ ] **Step 5: Commit** `feat(desktop): songs sharing a name get their own .lrc`

---

### Task 3: Following renames, and the sweep

**Files:**
- Modify: `desktop/src/lyrics/sidecar.rs` (`follow`, `SidecarSweep::set_library(root, songs)`), `desktop/src/lyrics/cache.rs` (`move_entry`), `desktop/src/backend.rs` (passes `library.root`)

**Interfaces:**
- Produces:
  - `pub struct Followed { pub moved: usize, pub left: usize }`.
  - `pub fn follow(root: &Path, songs: &[(PathBuf, Header)], cache: &Mutex<LyricsCache>) -> Followed`, implementing spec §3.3. The candidates are songs with nothing at `path_for`. Compare names with `names_match`, then the length (±2 s when both are known).
  - `LyricsCache::move_entry(&mut self, from: &Path, to: &Path) -> bool`: moves an entry when `to` has none; the caller saves.
  - `SidecarSweep::set_library(&self, root: PathBuf, songs: Vec<PathBuf>)`. The worker:
    1. calls `set_shared_names(shared_names(&songs))`;
    2. calls `follow` with the names from `Sidecars` (failed renames count as `failed`);
    3. saves the cache when anything moved;
    4. then walks as now.

- [ ] **Step 1: Write the failing tests** (tempdir library folders, with the cache recorded with sidecars disabled):
  - `a_rename_moves_the_lrc_and_the_entry`: record synced for `d/Old.flac`, save its `.lrc` with `Header::of("T", Some("A"), Some(200_000))`, then rename `d/Old.flac` → `d/New.flac`. `follow(d, [(New, header T/A/200 s)], cache)` gives `moved: 1`. `d/New.lrc` exists and is the app's, and `d/Old.lrc` is gone. The cache entry is at `New`, and `needs_check(New, stamp, now)` is false.
  - `a_move_to_another_folder`: `d/x/Old.flac` → `d/y/Old.flac`.
  - `a_song_two_leftovers_match_takes_neither` and `two_candidates_leave_it_alone`.
  - `a_length_5_s_off_isnt_matched`.
  - `others_leftovers_arent_touched`: an untagged `d/Old.lrc` stays.
  - `a_target_with_a_file_is_left_alone`: `d/New.lrc` already exists (someone else's) → not moved.
  - `a_case_only_rename_follows`: `d/song.flac` → `d/Song.flac` with `d/song.lrc`. Afterwards the `.lrc` is at `path_for(d/Song.flac)` and `moved` is 0 or 1. On Windows the old `.lrc` path already matches without regard to case, so make sure nothing is lost or duplicated: exactly one `.lrc` file exists in `d`.
  - `losing_one_of_a_pair_moves_its_lrc_to_the_plain_name`: `Song.flac` and `Song.mp3`, with the mp3's at `Song.mp3.lrc`. Delete `Song.flac` and its `Song.lrc`, then recompute `shared_names` → `Song.mp3.lrc` becomes a leftover and moves to `Song.lrc`.
  - `the_sweep_adds_the_length_once`: an existing app file without `[length:]` is rewritten with it, and the second walk reports it `Unchanged`.
- [ ] **Step 2:** Run — fails.
- [ ] **Step 3: Implement.** The walk is recursive `read_dir` with errors skipped, considering only `*.lrc`. It renames with `fs::rename`, only when `!target.exists()`.
- [ ] **Step 4:** Tests pass; full suite passes; clippy is clean.
- [ ] **Step 5: Commit** `feat(desktop): .lrc files and cached lyrics follow renamed and moved songs`

---

### Task 4: Review, real check, merge

- [ ] **Step 1:** Full tests and clippy — green.
- [ ] **Step 2:** A fresh reviewer (most capable model) reviews the whole branch; fix Critical/Important test-first.
- [ ] **Step 3:** Merge into master; run the full tests on the result; delete the branch.
- [ ] **Step 4: Real check**, with the player closed:
  - Snapshot the audio stamps.
  - Run the sweep on the real library (a temporary ignored test; it writes `.lrc` files and saves the cache, keeping a backup of the cache first). That adds `[length:]` to the 386 files.
  - Rename one song with a synced `.lrc` in Explorer (by `fs::rename` from the harness) and run the sweep again. Check that the `.lrc` followed, the cache entry moved, and no lookup was needed.
  - Rename it back, run again, and check that it follows back.
  - Check that no audio file's time or size changed, apart from the renamed one's name.
- [ ] **Step 5:** Rebuild the release build.
