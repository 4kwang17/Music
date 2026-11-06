# Music Player Desktop App Implementation Plan

> **Superseded** 2026-11-06: the Tauri app was replaced by the egui app (`specs/2026-11-05-egui-everywhere-design.md`) and deleted. Kept as a record.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship a Tauri 2 desktop music player for Windows and macOS. It shares a new `music-core` crate with the existing terminal player.

**Architecture:** The project becomes a Cargo workspace with three crates:
- `core`: library scan, tags, cache, cover art, play queue, audio engine
- `tui`: the existing ratatui app, ported onto core
- `desktop`: the Tauri app. Its Rust backend holds `Mutex<Option<Engine>>`, a 200 ms ticker thread, commands/events and a `cover` URI scheme. The UI is plain HTML/CSS/JS.

**Tech Stack:** Rust 1.99 (edition 2024), rodio 0.23, lofty 0.25, walkdir 2.5, serde/serde_json 1, ratatui 0.30, tauri 2.12, tauri-build 2.7, tauri-plugin-dialog 2.8, tauri-plugin-single-instance 2.5, tauri-plugin-window-state 2.5, souvlaki 0.8, Tauri CLI 2.12, tempfile 3 (dev).

**Spec:** `documents/specs/2026-10-20-desktop-app-design.md`. Read it before starting any task. Section references below (§) point into it.

## Global Constraints

- Tauri **2.x stable only** (`tauri = "2.12"`). Never 3.0 alphas.
- Workspace: `resolver = "3"`, edition 2024. `default-members = ["core", "tui"]`, so a plain `cargo build`/`cargo test` at the root skips the heavy desktop crate.
- Crate names: `music-core` (dir `core/`), `music-player` (dir `tui/`, binary name unchanged), `music-desktop` (dir `desktop/`).
- Product name `Music Player`, identifier `com.musicplayer.desktop`, version `0.1.0`.
- Audio extensions: mp3, flac, wav, ogg, oga, m4a, mp4, aac (case-insensitive).
- Desktop files: `<app config dir>/settings.json`, `<app cache dir>/library-cache.json`, `<app cache dir>/now-playing.<ext>`.
- JSON over IPC is camelCase. `Repeat` serializes as `"off" | "all" | "one"`.
- Constants:
  - `RESTART_THRESHOLD = 3 s`
  - `MAX_VOLUME = 1.5` (engine clamp; the desktop slider range is 0.0–1.0)
  - `UP_NEXT_LIMIT = 50`
  - ticker period 200 ms
  - `library-scan` events throttled to at most 10 per second
- Event names: `library-scan`, `library-changed`, `player-state`, `player-position`, `player-error`.
- UI: no npm packages, no bundler. ES modules under `desktop/ui/`. `withGlobalTauri: true`.
- CSP, exactly: `default-src 'self'; img-src 'self' data: cover: http://cover.localhost; style-src 'self' 'unsafe-inline'`.
- Window: 1180×760 by default, 820×520 minimum, titled `Music Player`.
- Lock rule: never emit events or call into souvlaki while holding the engine `Mutex`.
- Every commit message ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Work on branch `desktop-app`.

## Review Focus

1. **Non-ASCII paths and tags** (Korean folder and file names, Korean tag text). The app should list, sort, search and play them, and show covers. On macOS the OS cover URL must be percent-encoded. Tests: Task 3, Task 5, Task 6, Task 11.
2. **Large libraries (10,000+ tracks).** Scrolling stays smooth and only visible rows are in the DOM. Tests: Task 9 (virtual list check with 10k mock tracks).
3. **The library folder disappears** (saved folder deleted, or a file deleted after the scan). The app should start with "Choose your music folder", and a missing file is skipped with a toast. Tests: Task 3, Task 6, Task 8.
4. **Unknown duration or a failing seek** (raw AAC, odd MP3s). The time shows `--:--`, the seek bar is disabled, and nothing panics. Tests: Task 6, Task 10.
5. **Rapid repeated input** (spamming Next, dragging the seek or volume slider, media keys while scanning). There should be no deadlock or panic, and dragging the seek bar sends one seek on release. Tests: Task 6, Task 10.

---

### Task 1: Workspace and TUI move

**Files:**
- Modify: `Cargo.toml` (becomes the workspace root)
- Create: `tui/Cargo.toml`
- Move: `src/*` → `tui/src/*` (`git mv src tui/src`)

**Interfaces:**
- Produces: workspace with `members = ["tui"]` (Task 2 adds `core`, Task 8 adds `desktop`). The binary is still `target/{debug,release}/music-player(.exe)`.

- [ ] **Step 1: Restructure.** `git mv src tui/src`. Turn the root `Cargo.toml` into a `[workspace]` with `resolver = "3"`, `members = ["tui"]` and `default-members = ["tui"]`, plus `[workspace.package] version = "0.1.0", edition = "2024"`. Put the current `[dependencies]` into `tui/Cargo.toml` (package `music-player`, with `version.workspace`/`edition.workspace`). Keep the root `Cargo.lock`.
- [ ] **Step 2: Verify.** Run `cargo build` and `cargo clippy`. Expected: both finish with 0 warnings. Then run `target/debug/music-player.exe <empty dir>`. Expected: `Error: no audio files (mp3/flac/wav/ogg/m4a) found in …` and exit code 1, exactly as before.
- [ ] **Step 3: Commit.** Message: `refactor: move terminal player into tui/ workspace member`.

### Task 2: `music-core` crate and `PlayQueue`

**Files:**
- Create: `core/Cargo.toml`, `core/src/lib.rs`, `core/src/queue.rs`
- Modify: `Cargo.toml` (members and default-members gain `"core"`)

**Interfaces:**
- Produces (in `music_core::queue`, re-exported from the crate root):
  - `pub type TrackId = u32;` (defined in `lib.rs`)
  - `#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")] pub enum Repeat { #[default] Off, All, One }`, with `pub fn cycle(self) -> Repeat` (Off→All→One→Off) and `pub fn label(self) -> &'static str` (`"off"|"all"|"one"`)
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Jump { Queue(usize), Context(usize) }`
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)] #[serde(rename_all = "camelCase")] pub struct UpNext { pub track: TrackId, pub order_index: usize }`
  - `pub struct PlayQueue` with:
    - `new(seed: u64) -> Self`
    - accessors `current() -> Option<TrackId>`, `is_from_queue() -> bool`, `shuffle() -> bool`, `repeat() -> Repeat`, `queue() -> Vec<TrackId>`, `context_len() -> usize`
    - `set_context(&mut self, ids: Vec<TrackId>, start: usize) -> Option<TrackId>`
    - `next(&mut self) -> Option<TrackId>`, `advance(&mut self) -> Option<TrackId>`, `previous(&mut self) -> Option<TrackId>`
    - `set_shuffle(&mut self, on: bool)`, `set_repeat(&mut self, r: Repeat)`
    - `play_next(&mut self, ids: &[TrackId])`, `add_to_queue(&mut self, ids: &[TrackId])`, `remove_from_queue(&mut self, index: usize) -> Option<TrackId>`, `clear_queue(&mut self)`
    - `jump(&mut self, to: Jump) -> Option<TrackId>`
    - `upcoming(&self, limit: usize) -> Vec<UpNext>` (context entries only; the user queue is read with `queue()`)
    - `stop(&mut self)`, `clear(&mut self)`
- `core/Cargo.toml` dependencies: `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`, `anyhow = "1"`. Later tasks add more.

- [ ] **Step 1: Write the failing tests** in `core/src/queue.rs` (`#[cfg(test)] mod tests`, `fn q() -> PlayQueue { PlayQueue::new(42) }`):

```rust
#[test] fn set_context_plays_start_track() {
    let mut p = q();
    assert_eq!(p.set_context(vec![10, 11, 12], 1), Some(11));
    assert_eq!(p.current(), Some(11));
    assert_eq!(q().set_context(vec![1, 2], 5), None);
    assert_eq!(q().set_context(vec![], 0), None);
}
#[test] fn next_walks_in_order_stops_then_restarts() {
    let mut p = q(); p.set_context(vec![0, 1, 2], 0);
    assert_eq!((p.next(), p.next(), p.next()), (Some(1), Some(2), None));
    assert_eq!(p.current(), None);
    assert_eq!(p.next(), Some(0));
}
#[test] fn repeat_all_wraps() { let mut p = q(); p.set_repeat(Repeat::All); p.set_context(vec![0, 1, 2], 2); assert_eq!(p.next(), Some(0)); }
#[test] fn repeat_one_advance_replays_but_next_moves_and_wraps() {
    let mut p = q(); p.set_repeat(Repeat::One); p.set_context(vec![0, 1, 2], 1);
    assert_eq!(p.advance(), Some(1));
    assert_eq!(p.next(), Some(2));
    assert_eq!(p.next(), Some(0));
}
#[test] fn advance_is_next_without_repeat_one() { let mut p = q(); p.set_context(vec![0, 1], 0); assert_eq!(p.advance(), Some(1)); }
#[test] fn queue_plays_before_context_and_context_resumes() {
    let mut p = q(); p.set_context(vec![0, 1, 2, 3], 0);
    p.add_to_queue(&[7, 8]); p.play_next(&[9]);
    assert_eq!(p.queue(), vec![9, 7, 8]);
    assert_eq!(p.next(), Some(9)); assert!(p.is_from_queue());
    assert_eq!((p.next(), p.next()), (Some(7), Some(8)));
    assert_eq!(p.next(), Some(1)); assert!(!p.is_from_queue());
}
#[test] fn play_next_keeps_given_order() { let mut p = q(); p.add_to_queue(&[7]); p.play_next(&[5, 6]); assert_eq!(p.queue(), vec![5, 6, 7]); }
#[test] fn set_context_keeps_user_queue() { let mut p = q(); p.add_to_queue(&[9]); p.set_context(vec![0, 1], 0); assert_eq!(p.queue(), vec![9]); }
#[test] fn previous_steps_back_restarts_at_start_and_leaves_queue() {
    let mut p = q(); p.set_context(vec![0, 1, 2], 1);
    assert_eq!(p.previous(), Some(0));
    assert_eq!(p.previous(), Some(0)); // pos 0, repeat off → restart
    let mut p = q(); p.set_context(vec![0, 1, 2], 1); p.add_to_queue(&[9]);
    assert_eq!(p.next(), Some(9));
    assert_eq!(p.previous(), Some(1));
}
#[test] fn previous_at_start_with_repeat_all_wraps() { let mut p = q(); p.set_repeat(Repeat::All); p.set_context(vec![0, 1, 2], 0); assert_eq!(p.previous(), Some(2)); }
#[test] fn shuffle_starts_with_current_and_covers_all_once() {
    let mut p = q(); p.set_shuffle(true);
    assert_eq!(p.set_context((0..20).collect(), 5), Some(5));
    let mut seen = vec![5];
    while let Some(t) = p.next() { seen.push(t); }
    seen.sort(); assert_eq!(seen, (0..20).collect::<Vec<_>>());
}
#[test] fn toggling_shuffle_keeps_current() {
    let mut p = q(); p.set_context((0..10).collect(), 3); p.next(); // current 4
    p.set_shuffle(true);
    assert_eq!(p.current(), Some(4));
    let up: Vec<_> = p.upcoming(100).iter().map(|u| u.track).collect();
    assert_eq!(up.len(), 9); assert!(!up.contains(&4));
    p.set_shuffle(false);
    assert_eq!(p.upcoming(100).iter().map(|u| u.track).collect::<Vec<_>>(), vec![5, 6, 7, 8, 9]);
}
#[test] fn reshuffle_on_wrap_never_repeats_last_track_first() {
    for seed in 0..50 {
        let mut p = PlayQueue::new(seed); p.set_shuffle(true); p.set_repeat(Repeat::All);
        p.set_context((0..5).collect(), 0);
        for _ in 0..4 { p.next(); }
        let last = p.current();
        assert_ne!(p.next(), last, "seed {seed}");
    }
}
#[test] fn upcoming_has_order_indices_limit_and_wrap() {
    let mut p = q(); p.set_context(vec![10, 11, 12, 13], 1);
    assert_eq!(p.upcoming(10), vec![UpNext { track: 12, order_index: 2 }, UpNext { track: 13, order_index: 3 }]);
    assert_eq!(p.upcoming(1).len(), 1);
    let mut p = q(); p.set_repeat(Repeat::All); p.set_context(vec![10, 11, 12], 1);
    assert_eq!(p.upcoming(10).iter().map(|u| u.track).collect::<Vec<_>>(), vec![12, 10]);
}
#[test] fn jumps() {
    let mut p = q(); p.set_context(vec![10, 11, 12, 13, 14], 0); p.add_to_queue(&[7, 8, 9]);
    assert_eq!(p.jump(Jump::Queue(1)), Some(8)); assert_eq!(p.queue(), vec![9]); assert!(p.is_from_queue());
    assert_eq!(p.jump(Jump::Context(3)), Some(13)); p.clear_queue(); assert_eq!(p.next(), Some(14));
    assert_eq!(p.jump(Jump::Queue(3)), None); assert_eq!(p.jump(Jump::Context(99)), None);
    assert_eq!(p.current(), Some(14));
}
#[test] fn remove_and_clear_queue() {
    let mut p = q(); p.add_to_queue(&[7, 8, 9]);
    assert_eq!(p.remove_from_queue(1), Some(8)); assert_eq!(p.queue(), vec![7, 9]);
    assert_eq!(p.remove_from_queue(5), None);
    p.clear_queue(); assert!(p.queue().is_empty());
}
#[test] fn stop_clears_current_only_and_clear_resets_all() {
    let mut p = q(); p.set_context(vec![0, 1, 2], 1); p.add_to_queue(&[9]);
    p.stop(); assert_eq!(p.current(), None); assert_eq!(p.queue(), vec![9]);
    p.clear_queue(); assert_eq!(p.next(), Some(2));
    p.add_to_queue(&[9]); p.clear();
    assert_eq!((p.current(), p.queue().len(), p.context_len(), p.next()), (None, 0, 0, None));
}
```

- [ ] **Step 2: Run** `cargo test -p music-core`. Expected: compile errors (types don't exist yet).
- [ ] **Step 3: Implement `PlayQueue` in `core/src/queue.rs`** following spec §3.4.
  - Fields: `context: Vec<TrackId>`, `order: Vec<usize>`, `pos: Option<usize>` (index into `order`), `queue: VecDeque<TrackId>`, `current: Option<TrackId>`, `from_queue: bool`, `shuffle`, `repeat`, `rng: u64`.
  - RNG: xorshift64 (`x ^= x << 13; x ^= x >> 7; x ^= x << 17`), seeded with `seed | 1`, and a Fisher–Yates helper.
  - Wrap when shuffle is on: rebuild the order as a full shuffle. If `order[0]` equals the last played track and `len > 1`, swap `order[0]` with `order[1 + rng % (len-1)]`.
  - Wrap entries in `upcoming` (Repeat All, no shuffle) run from order index 0 up to, but not including, `pos`.
- [ ] **Step 4: Run** `cargo test -p music-core`. Expected: all 17 tests pass.
- [ ] **Step 5: Commit.** Message: `feat(core): add PlayQueue with context, shuffle, repeat and user queue`.

### Task 3: Library scan with tags

**Files:**
- Create: `core/src/library.rs`, `core/src/testutil.rs`, `core/examples/make_test_library.rs`
- Modify: `core/Cargo.toml`, `core/src/lib.rs`

**Interfaces:**
- Consumes: `TrackId` (Task 2).
- Produces:
  - `#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)] pub struct TrackMeta { pub title: String, pub artist: Option<String>, pub album: Option<String>, pub album_artist: Option<String>, pub track_no: Option<u32>, pub disc_no: Option<u32>, pub duration_ms: Option<u64> }`
  - `#[derive(Clone, Debug)] pub struct Track { pub id: TrackId, pub path: PathBuf, pub folder: String, pub meta: TrackMeta }`
  - `#[derive(Clone, Debug, Default)] pub struct Library { pub root: PathBuf, pub tracks: Vec<Track> }` with `pub fn get(&self, id: TrackId) -> Option<&Track>`
  - `pub fn scan(root: &Path, cache: Option<&Path>, progress: impl FnMut(usize, usize)) -> Library`. The `cache` argument is accepted and ignored until Task 4.
  - `pub fn read_meta(path: &Path) -> TrackMeta`
  - `pub mod testutil` behind `#[cfg(any(test, feature = "test-util"))]`:
    - `write_wav(path: &Path, secs: f32, freq_hz: f32)`: 44.1 kHz mono 16-bit sine; creates parent dirs
    - `#[derive(Default)] pub struct TestTags { pub title, artist, album, album_artist: Option<&'static str>, pub track, disc: Option<u32>, pub pictures: Vec<(lofty::picture::PictureType, Vec<u8>)> }`
    - `tag(path: &Path, tags: &TestTags)`: ID3v2 via lofty `Tag::new(TagType::Id3v2)` + `save_to_path`
    - `solid_png(size: u32, rgb: [u8; 3]) -> Vec<u8>`: valid PNG using stored deflate blocks, CRC32 and Adler-32, no extra crates
- `core/Cargo.toml`:
  - add `lofty = "0.25"`, `walkdir = "2.5"`
  - `[features] test-util = []`
  - `[dev-dependencies] tempfile = "3"`
  - `[[example]] name = "make_test_library" required-features = ["test-util"]`

- [ ] **Step 1: Write the failing tests** in `library.rs` (use `tempfile::tempdir()` and the `testutil` helpers):

```rust
#[test] fn reads_tags_and_falls_back_to_file_stem() {
    // a/one.wav tagged {title "Song One", artist "Artist A", album "Album X", track 1}; b/plain.wav untagged (1.0 s)
    let lib = scan(root, None, |_, _| {});
    let one = lib.tracks.iter().find(|t| t.meta.title == "Song One").unwrap();
    assert_eq!((one.meta.artist.as_deref(), one.folder.as_str()), (Some("Artist A"), "a"));
    let plain = lib.tracks.iter().find(|t| t.meta.title == "plain").unwrap();
    assert_eq!(plain.meta.artist, None);
    assert!((950..=1050).contains(&plain.meta.duration_ms.unwrap()));
}
#[test] fn sorts_artist_album_disc_track_untagged_last() {
    // Z/1.wav {artist "Zed", album "B", track 1}; A/2.wav {artist "abba", album "A", track 2};
    // A/1.wav {artist "Abba", album "A", track 1}; C/3.wav {artist "Zed feat. X", album_artist "abba", album "A", disc 2, track 1};
    // 000.wav untagged
    let titles: Vec<_> = scan(root, None, |_, _| {}).tracks.iter().map(|t| t.meta.title.clone()).collect();
    assert_eq!(titles, ["1-A", "2-A", "3-C", "1-Z", "000"]); // give each tagged file its title "<n>-<dir>"
}
#[test] fn ignores_non_audio_and_accepts_uppercase_ext() { /* cover.jpg, notes.txt, LOUD.WAV */ assert_eq!(scan(root, None, |_, _| {}).tracks.len(), 1); }
#[test] fn ids_match_positions_and_progress_reaches_total() {
    let mut last = (0, 0);
    let lib = scan(root, None, |d, t| last = (d, t)); // 3 files
    assert!(lib.tracks.iter().enumerate().all(|(i, t)| t.id as usize == i));
    assert_eq!(last, (3, 3));
}
#[test] fn missing_root_gives_empty_library() { assert!(scan(Path::new("Z:/definitely/missing"), None, |_, _| {}).tracks.is_empty()); }
#[test] fn unicode_paths_and_tags() {
    // 가수/노래 1.wav tagged {title "사랑해"}; 한글 파일.wav untagged
    let lib = scan(root, None, |_, _| {});
    assert!(lib.tracks.iter().any(|t| t.meta.title == "사랑해" && t.folder == "가수"));
    assert!(lib.tracks.iter().any(|t| t.meta.title == "한글 파일"));
}
#[test] fn unreadable_file_listed_with_stem() {
    // broken.mp3 = b"not audio"
    let t = &scan(root, None, |_, _| {}).tracks[0];
    assert_eq!((t.meta.title.as_str(), t.meta.duration_ms), ("broken", None));
}
```

- [ ] **Step 2: Run** `cargo test -p music-core library`. Expected: compile failure.
- [ ] **Step 3: Implement `scan`, `read_meta` and the sort** in `library.rs`, plus the `testutil` helpers.
  - Scanning uses walkdir with `follow_links(true)`, collecting paths before parsing.
  - `read_meta`: `lofty::read_from_path`, then `primary_tag().or(first_tag())`; the album artist comes from `ItemKey::AlbumArtist`. Blank strings count as `None`.
  - Sort key: `(no_artist && no_album, lowercase(album_artist.or(artist)), lowercase(album), disc.unwrap_or(0), track.unwrap_or(0), path)`. Assign ids after sorting.
  - Re-export `Library, Track, TrackMeta, scan` from `lib.rs`.
- [ ] **Step 4: Write `core/examples/make_test_library.rs`** (`cargo run -p music-core --example make_test_library --features test-util -- <dir>`). It creates:
  - `Night Drive/` (4 tracks, embedded front cover `solid_png(256, [64, 96, 200])`)
  - `Field Notes/` (4 tracks, `cover.png` in the folder)
  - `노을/` (3 tracks with Korean titles and artist `하늘`, no cover)
  - `broken.mp3` (garbage bytes)

  Every track is 6 s long. Each tagged track gets title, artist, album and track number. The program prints the created path.
- [ ] **Step 5: Run** `cargo test -p music-core` (all pass). Then run the example into the scratchpad. Expected: it prints the directory; 12 files are created.
- [ ] **Step 6: Commit.** Message: `feat(core): scan library with lofty tags and tag-based sort`.

### Task 4: Scan cache

**Files:**
- Create: `core/src/cache.rs`
- Modify: `core/src/library.rs` (`scan` uses the cache)

**Interfaces:**
- Consumes: `TrackMeta`, `read_meta`, `scan` (Task 3).
- Produces: `scan(root, Some(cache_path), …)` reads and writes `{ "version": 1, "root": "<root>", "entries": [{ "path", "mtimeMs", "size", "meta" }] }`. Everything else stays `pub(crate)`.

- [ ] **Step 1: Write the failing tests** in `cache.rs` (helper `tamper(cache, title)` rewrites every `meta.title` in the JSON):

```rust
#[test] fn second_scan_reuses_cache() { scan(root, Some(&cache), |_, _| {}); tamper(&cache, "FROM CACHE"); assert_eq!(scan(root, Some(&cache), |_, _| {}).tracks[0].meta.title, "FROM CACHE"); }
#[test] fn changed_file_is_reread() { /* scan, tamper, rewrite the wav with a different length (same tags) */ assert_eq!(rescan_title, "Tagged"); }
#[test] fn deleted_files_are_pruned() { /* 2 files, scan, delete one, scan */ assert_eq!(cache_entry_count(&cache), 1); }
#[test] fn corrupt_cache_is_ignored_and_rewritten() { fs::write(&cache, "not json").unwrap(); assert_eq!(scan(root, Some(&cache), |_, _| {}).tracks.len(), 1); assert!(serde_json::from_str::<serde_json::Value>(&fs::read_to_string(&cache).unwrap()).is_ok()); }
#[test] fn cache_for_other_root_is_ignored() { /* scan root A with cache, tamper, edit the JSON "root" to "elsewhere", scan again */ assert_eq!(title, "Tagged"); }
```

- [ ] **Step 2: Run** `cargo test -p music-core cache`. Expected: FAIL (cache not used).
- [ ] **Step 3: Implement `cache.rs`** with `load(path, root) -> HashMap<PathBuf, Entry>` (empty on any error, wrong version or different root) and `save(path, root, entries) -> io::Result<()>` (writes `<file>.tmp`, then renames). Wire it into `scan`: reuse an entry when mtime (ms since the epoch) and size match. A failed save is ignored.
- [ ] **Step 4: Run** `cargo test -p music-core`. Expected: all pass.
- [ ] **Step 5: Commit.** Message: `feat(core): cache scanned tags by path, mtime and size`.

### Task 5: Cover art lookup

**Files:**
- Create: `core/src/cover.rs`
- Modify: `core/src/lib.rs`

**Interfaces:**
- Produces: `#[derive(Clone, Debug, PartialEq)] pub struct Cover { pub data: Vec<u8>, pub mime: String }` and `pub fn find_cover(track: &Path) -> Option<Cover>`, re-exported from the root.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn embedded_front_cover_beats_folder_image() { /* wav with CoverFront PNG + cover.jpg beside it */ let c = find_cover(&wav).unwrap(); assert_eq!((c.mime.as_str(), c.data), ("image/png", png)); }
#[test] fn front_cover_preferred_over_other_pictures() { /* pictures [(Other, jpeg_bytes), (CoverFront, png)] */ assert_eq!(find_cover(&wav).unwrap().data, png); }
#[test] fn folder_image_case_insensitive() { /* untagged wav + "Folder.JPG" */ assert_eq!(find_cover(&wav).unwrap().mime, "image/jpeg"); }
#[test] fn none_when_no_cover() { assert_eq!(find_cover(&wav), None); }
#[test] fn cover_in_unicode_folder() { /* 앨범/곡.wav + 앨범/cover.png */ assert_eq!(find_cover(&wav).unwrap().mime, "image/png"); }
```

- [ ] **Step 2: Run** `cargo test -p music-core cover`. Expected: compile failure.
- [ ] **Step 3: Implement** the lookup order of spec §3.3.
  - The MIME type comes from lofty `MimeType::as_str()`. If it is missing, sniff the bytes: `\x89PNG` → `image/png`, `\xFF\xD8` → `image/jpeg`.
  - Folder image names are `cover|folder|front|album` with `.jpg|.jpeg|.png`, compared case-insensitively.
- [ ] **Step 4: Run** `cargo test -p music-core`. Expected: all pass.
- [ ] **Step 5: Commit.** Message: `feat(core): find embedded or folder cover art`.

### Task 6: Audio output and engine

**Files:**
- Create: `core/src/output.rs`, `core/src/engine.rs`
- Modify: `core/Cargo.toml` (add `rodio = "0.23"`), `core/src/lib.rs`, `core/src/testutil.rs` (add `virtual_output()`)

**Interfaces:**
- Consumes: `PlayQueue`, `Jump`, `Repeat`, `UpNext` (Task 2); `Library`, `Track` (Task 3).
- Produces:
  - `pub struct AudioOutput`, with `pub fn open_default() -> anyhow::Result<AudioOutput>` (dedicated thread owns `MixerDeviceSink` with `log_on_drop(false)`, sends back `Mixer`, blocks until the `AudioOutput` is dropped) and `pub fn from_mixer(mixer: rodio::mixer::Mixer) -> AudioOutput`. The mixer must be consumed continuously, because `Player::clear()` blocks until the audio thread drains it.
  - `testutil::virtual_output() -> AudioOutput`: `rodio::mixer::mixer(2 ch, 44100)`, with its source drained on a thread in 8192-sample chunks plus a 1 ms sleep, which is faster than realtime.
  - `pub const RESTART_THRESHOLD: Duration`, `MAX_VOLUME: f32`, `UP_NEXT_LIMIT: usize` (values in Global Constraints).
  - `#[derive(Clone, Debug, PartialEq, Serialize)] #[serde(rename_all = "camelCase")] pub struct PlayerState { pub current: Option<TrackId>, pub playing: bool, pub position_ms: u64, pub duration_ms: Option<u64>, pub volume: f32, pub shuffle: bool, pub repeat: Repeat, pub queue: Vec<TrackId>, pub up_next: Vec<UpNext> }`
  - `pub struct Engine` (must be `Send`), with:
    - `new(library: Arc<Library>, output: AudioOutput) -> Engine` (volume 0.7)
    - accessors `library() -> &Arc<Library>`, `current() -> Option<TrackId>`, `is_paused() -> bool`, `position() -> Duration`, `duration() -> Option<Duration>`, `volume() -> f32`, `shuffle() -> bool`, `repeat() -> Repeat`
    - `set_library(Arc<Library>)`
    - `play_context(Vec<TrackId>, usize)`
    - `toggle_play() -> bool` (false when nothing is loaded)
    - `next()`, `previous()`, `stop()`
    - `seek(Duration)`, `seek_by(i64)`
    - `set_volume(f32)`, `set_shuffle(bool)`, `set_repeat(Repeat)`
    - `play_next(&[TrackId])`, `add_to_queue(&[TrackId])`, `remove_from_queue(usize)`, `clear_queue()`, `jump(Jump)`
    - `tick() -> bool`, `state() -> PlayerState`, `take_error() -> Option<String>`

- [ ] **Step 1: Write the failing tests** in `engine.rs`.
  - `lib(dir, files)` scans the generated WAVs.
  - `wait(e: &mut Engine, cond: impl Fn(&Engine) -> bool)` calls `e.tick()`, checks `cond` every 5 ms and panics after 3 s.
  - Timing assertions compare against values captured in the test, never wall-clock audio time, because `virtual_output` plays about 80× faster than realtime.

```rust
#[test] fn engine_is_send() { fn s<T: Send>() {} s::<Engine>(); }
#[test] fn play_context_starts_track() { e.play_context(vec![0, 1, 2], 0); let s = e.state(); assert_eq!((s.current, s.playing), (Some(0), true)); assert!((450..=550).contains(&s.duration_ms.unwrap())); }
#[test] fn tick_advances_at_track_end() { e.play_context(vec![0, 1], 0); wait(&mut e, |e| e.current() == Some(1)); }
#[test] fn unplayable_skipped_with_error_once() { /* ctx [broken.mp3, ok.wav] */ assert_eq!(e.current(), Some(ok)); assert!(e.take_error().unwrap().contains("broken")); assert_eq!(e.take_error(), None); }
#[test] fn all_unplayable_stops() { /* ctx [broken1, broken2] */ assert_eq!(e.current(), None); assert!(e.take_error().is_some()); }
#[test] fn file_deleted_after_scan_is_skipped() { /* scan 2 wavs, delete the first, play ctx [0, 1] */ assert_eq!(e.current(), Some(1)); }
#[test] fn unicode_path_plays() { /* 음악/곡.wav */ e.play_context(vec![0], 0); assert_eq!(e.state().playing, true); }
#[test] fn previous_restarts_after_threshold() { /* 30 s wav */ wait(&mut e, |e| e.position() > Duration::from_secs(4)); let before = e.position(); e.previous(); assert_eq!(e.current(), Some(0)); assert!(e.position() < before); }
#[test] fn seek_is_clamped_and_safe() { /* 30 s wav */ e.seek_by(-10); assert!(e.position() < Duration::from_secs(5)); e.seek_by(10_000); assert!(e.position() <= e.duration().unwrap()); }
#[test] fn volume_clamped() { e.set_volume(2.0); assert_eq!(e.volume(), MAX_VOLUME); e.set_volume(-1.0); assert_eq!(e.volume(), 0.0); }
#[test] fn set_library_stops_and_clears_queue() { e.play_context(vec![0], 0); e.add_to_queue(&[1]); e.set_library(other); let s = e.state(); assert_eq!((s.current, s.queue.len()), (None, 0)); }
#[test] fn rapid_commands_keep_state_consistent() {
    // 300 iterations cycling next / previous / toggle_play / seek_by(±7) / add_to_queue(&[i % n]) / jump(Jump::Queue(0)) / tick
    let s = e.state();
    assert!(s.current.map_or(true, |c| (c as usize) < n));
    assert!(!s.playing || s.current.is_some());
}
#[test] #[ignore = "needs an audio device"] fn plays_on_default_device() { /* AudioOutput::open_default(), 2 s wav, sleep 400 ms */ assert!(e.position() > Duration::from_millis(150)); }
```

- [ ] **Step 2: Run** `cargo test -p music-core engine`. Expected: compile failure.
- [ ] **Step 3: Implement `output.rs` and `engine.rs`** per spec §3.5.
  - `load(id)` opens the file, runs `Decoder::try_from`, then `player.clear()`, `append()`, `play()`. Duration is `total_duration()`, else `meta.duration_ms`.
  - On failure: set `error = format!("Couldn't play {}: {e}", file_name)` and call `queue.next()`. Repeat this up to `context_len + queue.len()` times, then `stop()`.
  - `seek_by` clamps to `[0, duration - 500 ms]` when the duration is known. A failing `try_seek` sets `error` to `Seek failed: …` and does not panic.
  - `previous()` restarts via `seek(0)` when `position > RESTART_THRESHOLD`.
- [ ] **Step 4: Run** `cargo test -p music-core` (all pass, 1 ignored). Then run `cargo test -p music-core -- --ignored`. Expected: `plays_on_default_device` passes on this machine.
- [ ] **Step 5: Commit.** Message: `feat(core): add audio engine with device thread, skip-on-error and state snapshots`.

### Task 7: Port the TUI onto music-core

**Files:**
- Modify: `tui/Cargo.toml` (deps: `music-core = { path = "../core" }`, `ratatui`, `anyhow`; drop `walkdir`, `rodio`), `tui/src/app.rs`, `tui/src/ui.rs`, `tui/src/main.rs`
- Delete: `tui/src/library.rs`

**Interfaces:**
- Consumes: `scan`, `Library`, `Track`, `Engine`, `AudioOutput::open_default`, `Repeat` (Tasks 3–6).
- Produces:
  - `App { engine: Engine, visible: Vec<TrackId>, list_state, search, searching, status, should_quit }`. It keeps every method `main.rs` already calls (`tick`, `play_selected`, `toggle_pause`, `stop`, `next`, `previous`, `seek_by`, `change_volume`, `toggle_shuffle`, `cycle_repeat`, `move_selection`, `select_first`, `select_last`, `jump_to_current`, `push_search`, `pop_search`, `clear_search`).
  - `pub fn matches(track: &Track, needle_lower: &str) -> bool`

- [ ] **Step 1: Write the failing test** in `tui/src/app.rs`:

```rust
#[test] fn matches_title_artist_album_folder() {
    let t = Track { id: 0, path: "x/노래.mp3".into(), folder: "Disc 1".into(), meta: TrackMeta { title: "Yesterday".into(), artist: Some("The Beatles".into()), album: Some("Help!".into()), ..Default::default() } };
    for n in ["yester", "beatles", "help", "disc 1", ""] { assert!(matches(&t, n), "{n}"); }
    assert!(!matches(&t, "stones"));
}
```

- [ ] **Step 2: Run** `cargo test -p music-player`. Expected: compile failure.
- [ ] **Step 3: Rewrite `app.rs` and `ui.rs`.**
  - `App::new(library)` builds `Engine::new(Arc::new(library), AudioOutput::open_default()?)`.
  - Enter calls `play_context(visible.clone(), selected)`. Space with nothing loaded plays the selected track, as today.
  - The status line shows `take_error()`.
  - List rows show `title`, then a dimmed `artist · album` (skipping missing parts).
  - `main.rs` calls `music_core::scan(&root, None, |_, _| {})` and keeps the existing usage and error messages.
- [ ] **Step 4: Verify.**
  - `cargo test -p music-player` and `cargo clippy --workspace`: pass, 0 warnings.
  - Empty dir and `nope` error paths: same messages as before.
- [ ] **Step 5: Commit.** Message: `refactor(tui): run terminal player on music-core engine`.

### Task 8: Desktop crate scaffold, settings and backend

**Files:**
- Create:
  - `desktop/Cargo.toml`, `desktop/build.rs`, `desktop/tauri.conf.json`, `desktop/capabilities/default.json`
  - `desktop/icons/icon.svg` (plus generated icons)
  - `desktop/src/main.rs`, `desktop/src/settings.rs`, `desktop/src/backend.rs`, `desktop/src/commands.rs`
  - `desktop/ui/index.html` (temporary debug page)
- Modify: `Cargo.toml` (members gain `"desktop"`; default-members unchanged), `.gitignore` (add `/desktop/gen/`)

**Interfaces:**
- Consumes: everything public in `music-core`.
- Produces:
  - `settings.rs`:
    - `#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "camelCase", default)] pub struct Settings { pub library_dir: Option<PathBuf>, pub volume: f32, pub shuffle: bool, pub repeat: Repeat }` (defaults: None, 0.7, false, Off)
    - `pub fn load(path: &Path) -> Settings`
    - `pub fn save(path: &Path, s: &Settings) -> io::Result<()>` (tmp file, then rename)
    - `pub fn resolve_library_dir(cli: Option<PathBuf>, saved: Option<PathBuf>, music_dir: Option<PathBuf>) -> Option<PathBuf>` (the first one that `is_dir()`)
  - `backend.rs`:
    - `pub struct AppState` (fields per spec §5.1, plus the paths `settings_file`, `cache_file`, `cache_dir`, and `audio_error: Option<String>`)
    - `#[derive(Serialize)] #[serde(rename_all = "camelCase")] pub struct TrackDto { id, title, artist, album, album_artist, track_no, disc_no, duration_ms, file, folder }` with `impl From<&Track>`
    - `LibraryDto { root: Option<String>, root_name: Option<String>, scanning: bool, generation: u64, audio_error: Option<String>, tracks: Vec<TrackDto> }`
    - `pub fn start_scan(app: &AppHandle, root: PathBuf)`, `pub fn start_ticker(app: AppHandle)`, `pub fn emit_state(app: &AppHandle)`
    - `pub fn with_engine<T>(app: &AppHandle, f: impl FnOnce(&mut Engine) -> T) -> Result<T, String>`: locks, runs, unlocks, then calls `emit_state`
    - `pub fn cover_response(library: &Library, request_path: &str) -> http::Response<Vec<u8>>`
  - Commands with the exact names and arguments of spec §5.1. Event payloads: `ScanProgress { done, total }`, `Position { position_ms, duration_ms }`, `PlayerError { message }` (camelCase).
- Dependencies:
  - `tauri = "2.12"`, `tauri-plugin-dialog = "2.8"`, `tauri-plugin-single-instance = "2.5"`, `tauri-plugin-window-state = "2.5"`
  - `serde`, `serde_json`, `music-core`
  - build: `tauri-build = "2.7"`
  - dev: `tempfile`, `music-core` with `features = ["test-util"]`

- [ ] **Step 1: Install the CLI.** Run `cargo install tauri-cli --version "^2.12" --locked`. Expected: `cargo tauri --version` prints `tauri-cli 2.12.x`.
- [ ] **Step 2: Write the failing tests:**

```rust
// settings.rs
#[test] fn missing_or_corrupt_gives_defaults() { assert_eq!(load(&dir.join("nope.json")), Settings::default()); fs::write(&f, "{oops").unwrap(); assert_eq!(load(&f), Settings::default()); }
#[test] fn save_load_roundtrip() { let s = Settings { library_dir: Some(dir.clone()), volume: 0.3, shuffle: true, repeat: Repeat::One }; save(&f, &s).unwrap(); assert_eq!(load(&f), s); assert!(fs::read_to_string(&f).unwrap().contains("\"libraryDir\"")); }
#[test] fn resolve_priority_and_skips_missing() {
    let (a, b, c) = (mkdir("a"), mkdir("b"), mkdir("c")); let gone = dir.join("gone");
    assert_eq!(resolve_library_dir(Some(a.clone()), Some(b.clone()), Some(c.clone())), Some(a));
    assert_eq!(resolve_library_dir(Some(gone.clone()), Some(b.clone()), Some(c.clone())), Some(b));
    assert_eq!(resolve_library_dir(None, Some(gone.clone()), Some(c.clone())), Some(c));
    assert_eq!(resolve_library_dir(None, Some(gone), None), None);
}
// backend.rs
#[test] fn track_dto_is_camel_case_with_file_name() { let v = serde_json::to_value(TrackDto::from(&track)).unwrap(); assert_eq!(v["file"], "one.wav"); assert!(v.get("durationMs").is_some() && v.get("albumArtist").is_some()); }
#[test] fn cover_response_codes() {
    assert_eq!(cover_response(&lib, "/999").status(), 404);
    assert_eq!(cover_response(&lib, "/abc").status(), 404);
    let r = cover_response(&lib, "/0");
    assert_eq!((r.status().as_u16(), r.headers()["content-type"].to_str().unwrap()), (200, "image/png"));
}
```

- [ ] **Step 3: Run** `cargo test -p music-desktop`. Expected: compile failure.
- [ ] **Step 4: Implement the scaffold and backend.**
  - **`tauri.conf.json`:** `productName`, `version`, `identifier`; `build.frontendDist = "ui"`; `app.withGlobalTauri = true`; one window (`label "main"`, size and minimum size from Global Constraints); `app.security.csp` set to the exact string. The bundle section waits for Task 12.
  - **Capability:** `default.json` → `{ "identifier": "default", "windows": ["main"], "permissions": ["core:default"] }`.
  - **`main.rs`:**
    - `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`
    - plugin order: single-instance first (unminimize + focus `main`), then dialog, then window-state
    - `register_asynchronous_uri_scheme_protocol("cover", …)` spawns a thread that calls `cover_response` under a library read lock
    - `setup`:
      - resolve the paths with `app.path()`
      - load the settings
      - `resolve_library_dir(std::env::args().nth(1).map(Into::into), settings.library_dir, app.path().audio_dir().ok())`
      - `AudioOutput::open_default()`: on error, store `audio_error` and leave `engine` as `None`
      - apply volume, shuffle and repeat
      - start the ticker and the scan
  - **Scan thread:**
    - bump `scan_generation` and set `scanning`
    - emit throttled `library-scan` events
    - on finish, if the generation is still current: replace the library, call `engine.set_library`, save `library_dir`, then emit `library-changed` and the state
  - **Ticker:** as spec §5.1. It saves dirty settings at most once per second.
  - **Commands:** go through `with_engine` and mark the settings dirty for volume, shuffle and repeat. `choose_folder` is `async` and uses `app.dialog().file().blocking_pick_folder()`.
  - **Icon:** write `icons/icon.svg`: a 1024×1024 rounded square (radius 224) with an accent gradient and a white eighth-note glyph. Run `cargo tauri icon icons/icon.svg` in `desktop/` and delete the generated `android/` and `ios/` folders.
  - **Debug page:** `ui/index.html` shows `get_library` (track count, root) and `get_state` as JSON, refreshed on `library-changed` and `player-state`.
- [ ] **Step 5: Verify.**
  - `cargo test -p music-desktop`: pass.
  - `cargo build -p music-desktop`: 0 warnings.
  - Run `target/debug/music-desktop.exe <test library from Task 3>`. Capture the window with `desktop/ui-dev/screenshot.ps1`: a PowerShell `CopyFromScreen` helper that takes `-Process music-desktop -Out <png>` (create it in this step). Expected: the window titled "Music Player" shows `12 tracks` and a state JSON with `"current":null`.
  - Run with a nonexistent CLI dir and no saved settings. Expected: `root: null` and no crash.
- [ ] **Step 6: Commit.** Message: `feat(desktop): Tauri backend with settings, scan, ticker, commands and cover protocol`.

### Task 9: Desktop UI, part 1: shell, library table, search, sort, context menu

**Files:**
- Create: `desktop/ui/index.html` (replaces the debug page), `desktop/ui/styles.css`, `desktop/ui/js/api.js`, `desktop/ui/js/format.js`, `desktop/ui/js/tracklist.js`, `desktop/ui/js/menu.js`, `desktop/ui/js/main.js`, `desktop/ui-dev/mock-tauri.js`

**Interfaces:**
- Consumes: the commands and events from Task 8. `LibraryDto` and `TrackDto` field names as defined there.
- Produces (JS):
  - `api.js`: `invoke(cmd, args)`, `listen(event, handler) → Promise<unlisten>`, `coverUrl(id, generation)` (`convertFileSrc(String(id), "cover") + "?g=" + generation`)
  - `format.js`: `formatTime(ms)` → `"m:ss"`, or `"h:mm:ss"` from 1 h; `null`/`undefined` → `"--:--"`
  - `tracklist.js`: `ROW_HEIGHT = 32`; `createTrackList(root, { onPlay(ids, startIndex), onMenu(track, x, y) })` → `{ setTracks, setQuery, sortBy(key), setCurrent(id), visibleIds(), selectedTrack(), moveSelection(delta), playSelected(), count() }`
    - sort keys: `"title" | "artist" | "album" | "duration" | null` (library order); `localeCompare(…, undefined, { sensitivity: "base", numeric: true })`
    - the query matches `title`, `artist`, `album` and `file`, case-insensitively
    - every rendered row element carries a `data-row` attribute
  - `menu.js`: `showMenu(x, y, items: { label, action }[])`, `hideMenu()`
  - `main.js`: `toast(message)`, `state` store, bootstrapping
  - `mock-tauri.js`:
    - defines `window.__TAURI__ = { core: { invoke, convertFileSrc }, event: { listen } }`
    - generates `?tracks=N` fake tracks (default 200). Every 7th title is `사랑 노래 <n>` and every 11th has `durationMs: null`.
    - records every invoke in `window.__mockCalls`
    - `window.__mockEmit(event, payload)` simulates the backend

- [ ] **Step 1: Pick the visual direction.** Use the frontend-design skill. The palette, type and spacing go into CSS custom properties on `:root`, overridden in `@media (prefers-color-scheme: dark)`. Use system UI fonts only, since nothing may be fetched.
- [ ] **Step 2: Implement the shell and library** per spec §5.3:
  - **Header:** folder button (calls `choose_folder`), Rescan, search, count and scan progress, plus the "Choose your music folder" empty state when `root` is null.
  - **Table:** virtualized, single selection, double-click/Enter plays, sortable headers with an arrow indicator.
  - **Context menu:** Play, Play next, Add to queue. Suppress the native `contextmenu` everywhere except in inputs.
  - **Keyboard:** ↑/↓, Enter, Ctrl/⌘+F, Esc.
  - **Toasts:** shown for `player-error` and command errors.
  - Reserve the right panel and the bottom bar regions for Task 10.
- [ ] **Step 3: Verify with the mock.**
  - Serve the UI with `python -m http.server 5173 --directory desktop/ui` (background).
  - In Playwright, run `page.addInitScript({ path: "<abs>/desktop/ui-dev/mock-tauri.js" })`, then `goto("http://localhost:5173/?tracks=10000")`.
  - Expected:
    - (a) No console errors.
    - (b) `document.querySelectorAll("[data-row]").length <= 60`.
    - (c) After scrolling the table to the bottom, the last row shows the last track's title.
    - (d) Clicking the Title header twice reverses the first row.
    - (e) Typing `사랑` filters the list and the count label updates.
    - (f) Double-clicking the 3rd visible row records `play_context` with `trackIds` equal to `visibleIds()` and `startIndex` 2.
    - (g) Right-click → "Play next" records `play_next` with `[id]`.
  - Take screenshots in both light and dark (`emulateMedia({ colorScheme })`).
- [ ] **Step 4: Verify in the real app.** Run `target/debug/music-desktop.exe <test library>` and take a screenshot. Expected: 11 tagged rows plus `broken`, with Korean titles rendered.
- [ ] **Step 5: Commit.** Message: `feat(desktop): library table with virtual scrolling, search, sort and context menu`.

### Task 10: Desktop UI, part 2: player bar, now playing, up next, shortcuts

**Files:**
- Create: `desktop/ui/js/player.js`, `desktop/ui/js/upnext.js`
- Modify: `desktop/ui/index.html`, `desktop/ui/styles.css`, `desktop/ui/js/main.js`, `desktop/ui-dev/mock-tauri.js` (stateful `play_context`, `toggle_play`, queue commands; emits `player-state`)

**Interfaces:**
- Consumes: `PlayerState` JSON (Task 6 field names, camelCase), `api.js` and `format.js` (Task 9).
- Produces:
  - `player.js`: `createPlayer(root) → { render(state, track, generation), renderPosition(positionMs, durationMs) }`. It owns the player bar and the now-playing panel.
  - `upnext.js`: `createUpNext(root, { onJumpQueue(i), onJumpContext(orderIndex), onRemove(i), onClear() }) → { render(state, tracksById) }`

- [ ] **Step 1: Implement** per spec §5.3:
  - **Player bar:**
    - small cover, title and artist
    - ⏮ ⏯ ⏭
    - seek bar: `input type=range`; while dragging, update only the label; call `seek(positionMs)` once on `change`. Disable it when `durationMs` is null.
    - elapsed and total time
    - shuffle and repeat toggles (repeat cycles off→all→one with distinct icons)
    - volume slider 0–1 calling `set_volume` on `input`; clicking the speaker mutes and restores
  - **Now-playing panel:** large cover (`coverUrl`); on image error, fall back to a placeholder glyph.
  - **Up next:** a "Queue" section with ✕ per row and a Clear button, then "Next from Library"/"Next from Search". Double-clicking a row jumps.
  - **Shortcuts:** Space, ←/→ (seek ±5 s), Ctrl/⌘+←/→. None of them fire while the search input has focus.
  - **No audio:** show a banner when `audioError` is set.
- [ ] **Step 2: Verify with the mock.**
  - (a) Double-clicking a track renders its title in the bar and the panel.
  - (b) `__mockEmit("player-position", { positionMs: 61000, durationMs: 245000 })` shows `1:01` and `4:05`.
  - (c) A track with `durationMs: null` shows `--:--` and a disabled seek input.
  - (d) 10 `input` events then 1 `change` on the seek bar record exactly one `seek`.
  - (e) Shuffle and repeat clicks record `set_shuffle {on:true}` and `set_repeat {mode:"all"}`.
  - (f) Queue ✕ records `remove_from_queue {index}`.
  - (g) Space while the search box has focus types a space and records no `toggle_play`.
  - (h) No console errors.
  - Take light and dark screenshots.
- [ ] **Step 3: Verify in the real app** with the test library.
  - Double-click the first track. After 2 s, a screenshot shows the cover from `Night Drive`, the progress moving, and the elapsed time > 0:01.
  - Minimize the window for 8 s, then restore it. Expected: track 2 is playing, because auto-advance runs on the ticker.
  - Play `broken.mp3`. Expected: the toast "Couldn't play broken.mp3…" and the next track starts.
- [ ] **Step 4: Commit.** Message: `feat(desktop): player bar, now playing panel, up next queue and shortcuts`.

### Task 11: OS media controls

**Files:**
- Create: `desktop/src/media.rs`, `desktop/ui-dev/media-key.ps1` (sends `VK_MEDIA_PLAY_PAUSE` = 0xB3 via `keybd_event`)
- Modify: `desktop/Cargo.toml` (add `souvlaki = "0.8"`), `desktop/src/main.rs`, `desktop/src/backend.rs` (`emit_state` calls `media::update`)

**Interfaces:**
- Consumes: `AppState`, `with_engine`, `PlayerState`, `find_cover`.
- Produces:
  - `pub fn init(app: &AppHandle) -> Option<MediaControls>`, called in `setup` on the main thread. Windows takes the HWND from `get_webview_window("main").hwnd()`. Store the controls in managed `Arc<Mutex<Option<MediaControls>>>`.
  - `pub fn update(app: &AppHandle, state: &PlayerState)`: on track change, set metadata and write the cover to `now-playing.<png|jpg>`. On play, pause, stop or seek, call `set_playback`. Updates are routed via `run_on_main_thread`.
  - `pub fn cover_file_url(path: &Path) -> String` and `pub fn encode_file_url(path: &str) -> String`. On Windows the URL is `"file://" + raw path`. Elsewhere it is `"file://" + percent-encoded path`, keeping `A-Za-z0-9-._~/` and encoding UTF-8 bytes as `%XX`.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn encodes_unicode_and_spaces() { assert_eq!(encode_file_url("/Users/음악/My Covers/now-playing.png"), "file:///Users/%EC%9D%8C%EC%95%85/My%20Covers/now-playing.png"); }
#[cfg(windows)] #[test] fn windows_url_is_raw_path() { assert_eq!(cover_file_url(Path::new(r"C:\Users\PC\now-playing.png")), r"file://C:\Users\PC\now-playing.png"); }
```

- [ ] **Step 2: Run** `cargo test -p music-desktop media`. Expected: compile failure.
- [ ] **Step 3: Implement `media.rs`.**
  - The event handler maps Play, Pause, Toggle, Next, Previous and Stop to the engine operations.
  - `SetPosition(p)` maps to `seek(p.0)`. `Seek(dir)` maps to ±10 s and `SeekBy(dir, d)` to ±d.
  - Every operation goes through `with_engine`, so the state is emitted afterwards.
  - A failed init only logs to stderr.
- [ ] **Step 4: Verify.**
  - `cargo test -p music-desktop`: pass.
  - Run the app and play a track, then run `powershell -File desktop/ui-dev/media-key.ps1`. Expected: a screenshot within 1 s shows the paused state. Run it again: playback resumes.
  - The Windows media flyout (volume keys or Win+A) shows the title and the cover.
- [ ] **Step 5: Commit.** Message: `feat(desktop): integrate OS media controls via souvlaki`.

### Task 12: Packaging and README

**Files:**
- Modify: `desktop/tauri.conf.json` (`bundle` section)
- Create: `README.md`

**Interfaces:**
- Consumes: the generated icons (Task 8).
- Produces:
  - `bundle`: `active: true`; `targets: ["nsis", "msi", "app", "dmg"]`; `icon: ["icons/32x32.png", "icons/128x128.png", "icons/128x128@2x.png", "icons/icon.icns", "icons/icon.ico"]`; `category: "Music"`; `shortDescription: "A local music player"`; `macOS: { signingIdentity: "-", minimumSystemVersion: "11.0" }`; `windows: { nsis: { installMode: "currentUser" } }`.
  - The README covers the items in spec §5.4: features, the TUI and desktop commands, the Windows build, the macOS universal build (exact commands), where the installers land, and the "for friends" notes.

- [ ] **Step 1: Add the bundle config and write `README.md`.**
- [ ] **Step 2: Build.** Run `cargo tauri build` in `desktop/`. Expected: `target/release/bundle/nsis/Music Player_0.1.0_x64-setup.exe` and `target/release/bundle/msi/Music Player_0.1.0_x64_en-US.msi` exist.
- [ ] **Step 3: Smoke-test the release exe.** Run `target/release/music-desktop.exe <test library>` and take a screenshot. Expected: no console window, the UI matches the Task 10 screenshots, and playback works. Do not run the installers on this machine.
- [ ] **Step 4: Final checks.** `cargo test --workspace` (all pass) and `cargo clippy --workspace` (0 warnings). `git status` is clean apart from the intended changes.
- [ ] **Step 5: Commit.** Message: `build(desktop): bundle NSIS/MSI and DMG targets; add README`.
