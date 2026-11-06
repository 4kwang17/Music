# Match videos Implementation Plan

> **Removed** 2026-10-26 (Match videos), then every video feature on 2026-11-05. Kept as a record.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Settings → Match videos… gives a YouTube download's video to the song the person already owns
(found by name ranking + audio fingerprint comparison), with a sync offset, and sends the duplicate YouTube
audio to the Recycle Bin.

**Architecture:** A pure chroma fingerprint + piece-wise comparison in `core/src/fingerprint.rs`; the
desktop's `videomatch.rs` ranks candidates by name, caches fingerprints, keeps `video-links.json`, and
applies matches; links are applied to the library after every scan and carry an offset that `video.js`
adds to the song position. The dialog drives the matching one video at a time, like Find genres.

**Tech Stack:** Rust (rodio/symphonia decoders via `opus::open_source`, `rustfft`, `trash`, `sha2`,
serde_json), Tauri 2 commands, plain ES modules, `node --test`, mock-tauri.js for browser checks.

**Spec:** `documents/specs/2026-10-22-video-match-design.md`

## Global Constraints

- Nothing is written into the person's album folders; no song file is changed. The video stays in `music/YouTube/<channel>/`.
- Keep TIDAL Downloader's files intact (`TIDAL_GUID`/`TIDAL_META` tags, `music/playlists/`, `folder.jpg`, `.tidal-library.json`).
- The YouTube audio goes to the **Recycle Bin** (`trash` crate), never a plain delete.
- Never stop the person's running `music-desktop` by name; test copies are started with `-PassThru` and stopped by PID; don't rebuild `target\release` while theirs runs.
- Fingerprint: 11 025 Hz mono, frame every 0.1 s (hop 1 102), 4 096-sample Hann window, bins 55 Hz–5 kHz → 12 chroma, L2-normalized, `u8`.
- Compare: 10 s pieces (100 frames), up to 30; offsets −30 s … +90 s; same recording = ≥ 60 % of pieces scoring ≥ 0.85 within ±2 frames of their median offset; other version = median piece score ≥ 0.60 (starting values, tuned in Task 8).
- Candidate length window: song length ∈ [video length − 90 s, video length + 15 s]; a song without a length is a candidate.
- `offsetMs` = video time at the song's start (video time = song time + offset).
- Copy (exact): "Match videos", "Match videos…", "N YouTube videos could belong to songs you already have." (1: "1 YouTube video could belong to a song you already have."), "All YouTube videos are matched.", "Same recording", "Same song, other version", "the video may be out of sync", "No match found", "Choose song…", "Waiting…", "Match (n)", "Unmatch", "The YouTube copy of each matched song's audio goes to the Recycle Bin.", "The library changed; run Match videos again", "Couldn't save the match".

**Changes from the spec, decided while planning** (tell the person at the handoff):

1. The dialog asks for one suggestion at a time (`new_video_match_run` + `suggest_video_match(video, run)`), the Find genres pattern already in the app, instead of a backend run sending events. Same behaviour on screen.
2. YouTube downloads have their thumbnail **embedded** in the `.opus` (checked: an mjpeg stream), not a `.jpg` beside it. At match time the cover is saved to the cache beside the kept fingerprint and served as `artwork://localhost/video-thumb/<key>`.
3. If the YouTube copy is playing when matched, playback moves to the person's song at (position − offset), playing or paused as it was, instead of stopping (Engine::refresh_library would otherwise stop when the playing file disappears).

## Review Focus

1. The YouTube copy is playing (or queued in Up next) when Match runs → music carries on from the person's song; queue entries point at it.
2. The library is rescanned or the folder changed while the dialog is open → stale ids are refused with "The library changed; run Match videos again", nothing is deleted.
3. Two rows suggest the same song → only the first ticked one is matched; the second fails with "That song already has a video".
4. `video-links.json` is damaged or points at files that are gone → no links, the file is left as is until the next save, nothing is deleted, the app starts.
5. A song with a link is edited (tags rewritten) or the scan cache reuses its meta → the link and offset still apply (links key on path, applied after every scan).

---

### Task 1: Fingerprint and compare (core)

**Files:**
- Create: `core/src/fingerprint.rs`
- Modify: `core/src/lib.rs` (add `pub mod fingerprint;`), `core/Cargo.toml` (add `rustfft = "6"`)

**Interfaces:**
- Produces:
  - `pub const FRAME_MS: i64 = 100;`
  - `pub struct Fingerprint { pub frames: Vec<[u8; 12]> }` with `pub fn duration_ms(&self) -> u64`, `pub fn to_bytes(&self) -> Vec<u8>`, `pub fn from_bytes(bytes: &[u8]) -> Option<Fingerprint>`
  - `pub fn from_samples(mono_11k: &[f32]) -> Fingerprint` (all-zero frame when RMS of the window < 1e-3)
  - `pub fn from_file(path: &Path) -> Result<Fingerprint, String>` (decode with `crate::opus::open_source`, average channels to mono, resample to 11 025 Hz by averaging/linear interpolation)
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Verdict { Same { offset_ms: i64 }, Other { score: u16 }, None }` (`score` = median piece score × 1000, for picking the best other version)
  - `pub fn compare(video: &Fingerprint, song: &Fingerprint) -> Verdict`

- [ ] **Step 1: Write the failing tests** (in the module's `#[cfg(test)]`). A test helper `chords(seed: u64, count: usize, stretch: f32) -> Vec<f32>` renders, at 11 025 Hz, `count` chords from a deterministic LCG: each chord 3 random pitches (MIDI 48–84, sine sum), lasting 0.4–1.2 s × `stretch`.

```rust
#[test] fn the_same_audio_with_a_3_s_intro_is_the_same_recording_3_s_later() {
    let song = chords(1, 200, 1.0);
    let mut video = chords(99, 4, 1.0)[..3 * 11025].to_vec(); // 3 s intro
    video.extend_from_slice(&song);
    match compare(&from_samples(&video), &from_samples(&song)) {
        Verdict::Same { offset_ms } => assert!((offset_ms - 3000).abs() <= 100, "{offset_ms}"),
        v => panic!("{v:?}"),
    }
}
#[test] fn trimmed_at_both_ends_is_the_same_recording() { /* video = song[5 s .. len-5 s] → Same, offset −5000 ±100 */ }
#[test] fn a_different_chord_sequence_is_no_match() { /* seeds 1 vs 2 → Verdict::None */ }
#[test] fn six_percent_slower_is_another_version() { /* chords(1,200,1.06) vs chords(1,200,1.0) → Verdict::Other{..} */ }
#[test] fn silence_is_no_match() { /* vec![0.0; 60 * 11025] vs a song → Verdict::None */ }
#[test] fn bytes_round_trip() { /* from_bytes(fp.to_bytes()) == Some(fp); from_bytes(b"junk") == None */ }
#[test] fn a_wav_file_is_fingerprinted_at_ten_frames_a_second() {
    // testutil::write_wav(&path, 4.0, 440.0) (feature test-util in dev builds) → frames.len() in 38..=41,
    // and the A pitch class (index 9, C = 0) is the strongest in a middle frame.
}
```

- [ ] **Step 2: Run** `cargo test -p music-core fingerprint` — expected: compile errors (module missing).

- [ ] **Step 3: Implement** the interfaces above. Chroma: pitch class of FFT bin `k` = `round(12·log2(f/440) + 69) mod 12` for 55 Hz ≤ f ≤ 5 000 Hz, adding magnitude². Compare, per piece of 100 frames (skip pieces with > 50 % silent frames): for each offset `o` in −300..=900 frames where the piece fits inside the song, score = mean over non-silent frames of `dot(v, s) / (|v||s|)` (u8 vectors as f32; silent song frames score 0). Keep the best (score, offset) per piece. Then apply the Global Constraints rule. No pieces → `None`. Use a precomputed normalised `f32` copy of both sequences so the inner loop is a 12-wide dot product.

- [ ] **Step 4: Run** `cargo test -p music-core fingerprint` — expected: all pass. If the tempo test lands on `Same` or `None`, adjust only the 0.85/0.60 thresholds within ±0.1 and note it in a comment; Task 8 tunes them on real audio.

- [ ] **Step 5: Commit** `feat(core): audio fingerprints that tell a recording from another version`

### Task 2: Offsets on tracks, and a refresh that moves songs (core)

**Files:**
- Modify: `core/src/library.rs` (Track gains `pub video_offset_ms: i64`, 0 from `scan`), `core/src/engine.rs`, the other `Track { … }` literals (`core/src/playlists.rs` tests, `desktop/src/video.rs` tests, `tui/src/app.rs`)

**Interfaces:**
- Produces: `Engine::refresh_library_moving(&mut self, library: Arc<Library>, moved: &HashMap<PathBuf, (PathBuf, i64)>)` — `moved`: old path → (new path, offset ms). `refresh_library(library)` becomes `refresh_library_moving(library, &HashMap::new())`.

- [ ] **Step 1: Write failing engine tests** (beside the existing refresh tests, with `testutil::virtual_output`):
  - `a_moved_song_keeps_playing_from_its_new_file_at_position_minus_offset`: library [a.wav, b.wav (10 s)], play a at 6 s; new library where a's path is gone and `moved = {a → (b, 2000)}` → `current()` is b's new id, `position()` ≈ 4 s (±0.3), still playing; paused before → still paused.
  - `queued_copies_of_a_moved_song_point_at_its_new_file`: a queued in Up next while c plays → after the refresh Up next holds b's id.
  - `an_offset_larger_than_the_position_starts_the_new_file_at_zero`.
- [ ] **Step 2: Run** `cargo test -p music-core refresh` — expected: FAIL (method missing).
- [ ] **Step 3: Implement**: the id map looks up `t.path`, else `moved[t.path].0`, in the new library. If the current song was moved, remap, then reopen the current id at `max(0, position − offset)` with its paused state (reuse the private `reopen`). Otherwise behaviour is unchanged.
- [ ] **Step 4: Run** `cargo test -p music-core` and `cargo build -p music-tui` — expected: pass / builds.
- [ ] **Step 5: Commit** `feat(core): a refresh can move songs to another file; tracks carry a video offset`

### Task 3: Names: clean-up, hints and ranking (desktop)

**Files:**
- Create: `desktop/src/videomatch/mod.rs` (module doc + `pub mod names; pub mod links; pub mod run;`), `desktop/src/videomatch/names.rs`
- Modify: `desktop/src/main.rs` (`mod videomatch;`)

**Interfaces:**
- Produces:
  - `pub fn clean_title(raw: &str) -> (String, Option<String>)` → (clean title, artist hint from an `Artist - ` prefix); input is the track title without ` [<id>]`.
  - `pub fn channel_hint(folder_name: &str) -> String` (drops a trailing ` - Topic`, then a trailing ` Official`; NFKC + lower case)
  - `pub fn similarity(a: &str, b: &str) -> f64` (0–1: max of word-overlap Jaccard and character-bigram Dice; strings with CJK compare by characters)
  - `pub struct Candidate { pub id: TrackId, pub score: f64 }`
  - `pub fn candidates(library: &Library, video: &VideoInfo, taken: &HashSet<PathBuf>) -> Vec<Candidate>` sorted by score, best first, where `pub struct VideoInfo { pub title: String, pub channel: String, pub duration_ms: Option<u64> }`; excludes YouTube downloads (`jobs::youtube_id(path).is_some()`), tracks with `video.is_some()`, paths in `taken`, and lengths outside the window.
  - Score = `3·similarity(title, track title) + max(similarity(hint, artist|album artist)) + closeness` (closeness 1 at equal length → 0 at the window edge; 0.5 when either length is unknown).

- [ ] **Step 1: Write failing tests:**

```rust
assert_eq!(clean_title("ヨルシカ - 忘れてください（OFFICIAL VIDEO）"), ("忘れてください".into(), Some("ヨルシカ".into())));
assert_eq!(clean_title("Yorushika - Haru (MV)").0, "haru");
assert_eq!(clean_title("【MV】Seishun Complex").0, "seishun complex");
assert_eq!(clean_title("Song (feat. Miku) [4K]").0, "song feat miku");
assert_eq!(clean_title("Plain").1, None);
assert_eq!(channel_hint("Yorushika - Topic"), "yorushika");
```
  - `the_live_mp3_ranks_first_for_the_real_video`: library with `Yorushika - LIVE/忘れてください.mp3` (title 忘れてください, artist Yorushika, 224 000 ms), `Yorushika/설국.m4a` (230 000 ms), `Other/Haru.flac` (227 000 ms), video {title "ヨルシカ - 忘れてください（OFFICIAL VIDEO）", channel "ヨルシカ n-buna Official", 227 060 ms} → first candidate is the live mp3; all three are candidates.
  - `the_length_window_and_exclusions`: lengths video−91 s and video+16 s excluded, video−90 s and video+15 s included, unknown length included; a YouTube download and a track with a video are excluded.
  (Build test libraries with `Library { root, tracks: vec![Track { … }] }` literals; no files needed.)
- [ ] **Step 2: Run** `cargo test -p music-desktop videomatch::names` — expected: FAIL.
- [ ] **Step 3: Implement** (NFKC via `icu_normalizer` already in core: re-export or add `icu_normalizer = "2"` to desktop; noise words exactly as the spec §4.1 lists).
- [ ] **Step 4: Run** the same command — expected: PASS.
- [ ] **Step 5: Commit** `feat(desktop): rank which songs a YouTube video could belong to`

### Task 4: The link file, applied after each scan (desktop)

**Files:**
- Create: `desktop/src/videomatch/links.rs`
- Modify: `desktop/src/backend.rs` (`Paths` gains `video_links_file: config_dir.join("video-links.json")` and `fingerprints_dir: cache_dir.join("fingerprints")`; `scan_after_writes` applies links; `TrackDto` gains `video_offset_ms: i64`; `youtube_id` falls back to the video's id), `desktop/src/youtube/jobs.rs` (`youtube_id` accepts a `<stem>.video.<ext>` path), `test_state`

**Interfaces:**
- Produces:
  - `#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)] #[serde(rename_all = "camelCase")] pub struct Link { pub song: PathBuf, pub video: PathBuf, pub offset_ms: i64 }`
  - `pub fn load(file: &Path) -> Vec<Link>` (missing/damaged → empty, file untouched)
  - `pub fn save(file: &Path, links: &[Link]) -> std::io::Result<()>` — drops links whose song or video doesn't exist, writes `{ "version": 1, "links": [...] }` via `.tmp` + rename
  - `pub fn apply(library: &mut Library, links: &[Link])` — for each link whose song is in the library (same path-key rule as `playlists::Matcher`: case, `\`/`/`, NFC) and whose video file exists: `track.video = Some(video)`, `track.video_offset_ms = offset_ms`.

- [ ] **Step 1: Write failing tests:** round trip; a link to a missing song or video is ignored by `apply` and dropped by `save`; `load` of `"{oops"` is empty and the file still reads `"{oops"` afterwards; `apply` matches a path differing in case and slashes; `TrackDto` of a linked song has `videoOffsetMs` 3100 and `hasVideo` true and `youtubeId` = the video's id; `youtube_id("x/Haru [aaaaaaaaaaa].video.mp4") == Some("aaaaaaaaaaa")`; in backend tests, `scan_after_writes` on a temp folder with a link file applies it, and `edit_library` on a linked song keeps its `video` and `video_offset_ms` (Review Focus 5).
- [ ] **Step 2: Run** `cargo test -p music-desktop links` and `cargo test -p music-desktop track_dto` — expected: FAIL.
- [ ] **Step 3: Implement**; `scan_after_writes` does `let mut library = music_core::scan(...); videomatch::links::apply(&mut library, &links::load(&state.paths.video_links_file)); library`.
- [ ] **Step 4: Run** `cargo test -p music-desktop` — expected: PASS.
- [ ] **Step 5: Commit** `feat(desktop): video-links.json gives a song a video and its offset`

### Task 5: Suggesting a match: cache, kept fingerprints, runs (desktop)

**Files:**
- Create: `desktop/src/videomatch/run.rs`
- Modify: `desktop/src/backend.rs` (`AppState` gains `video_match: Arc<VideoMatcher>`), `desktop/src/photos.rs` (`artwork_response_for` serves `/video-thumb/<key>` from `VideoMatcher::thumb`)

**Interfaces:**
- Consumes: Task 1 `fingerprint::{from_file, compare, Fingerprint, Verdict}`; Task 3 `candidates`, `VideoInfo`; Task 4 `Link`, `load`.
- Produces:
  - `pub struct VideoMatcher { dir: PathBuf /* fingerprints_dir */, run: AtomicU64 }`, `new(dir) -> VideoMatcher`, `new_run(&self) -> u64`
  - `pub fn fingerprint(&self, path: &Path) -> Result<Fingerprint, String>` — cache file `dir/<sha256(path) hex>.fp` = mtime ms (u64 LE) + size (u64 LE) + `to_bytes`; recomputed when stale or unreadable
  - `pub fn kept_key(video: &Path) -> String` (sha256 hex of the video path); kept files `dir/kept/<key>.fp` and `dir/kept/<key>.jpg`
  - `#[derive(Serialize)] #[serde(rename_all = "camelCase")] pub struct VideoDto { pub video: String, pub title: String, pub track_id: Option<TrackId>, pub thumb: Option<String> /* kept key */, pub duration_ms: Option<u64> }`
  - `pub fn videos(&self, library: &Library, links: &[Link]) -> Vec<VideoDto>` — spec §4 *Videos* (YouTube tracks with a sidecar video, plus `*.video.webm|mp4` under `<root>/YouTube/` with no audio beside, no link, and a kept fingerprint); deletes kept files whose video no longer exists
  - `#[derive(Serialize)] #[serde(rename_all = "camelCase")] pub struct Suggestion { pub song_id: Option<TrackId>, pub verdict: &'static str /* "same" | "other" | "none" */, pub offset_ms: Option<i64> }`
  - `pub fn suggest(&self, library: &Library, links: &[Link], video: &Path, run: u64) -> Result<Suggestion, String>` — candidates in order (taken = linked songs); compare each; stop at the first `Same`; else best `Other` by score; returns `Err("stopped")` as soon as `run` is no longer current (checked before each candidate)
  - `pub fn compare_one(&self, library: &Library, video: &Path, song: TrackId) -> Result<Suggestion, String>`
  - `pub fn keep(&self, video: &Path, audio: &Path) -> Result<(), String>` (copy the audio's cached fingerprint and its `find_cover` image to `kept/`), `pub fn unkeep(&self, video: &Path)`, `pub fn thumb(&self, key: &str) -> Option<(Vec<u8>, String)>`
  - The video's fingerprint is its YouTube audio's (track path) or, for an unmatched video, the kept one.

- [ ] **Step 1: Write failing tests** (temp dirs; WAVs from a `chords`-style helper written with `testutil::write_pcm_wav`, plus `write_wav` tones): `suggest` finds the same-recording song among three and returns `offsetMs` ≈ 3000; a run superseded by `new_run` returns `Err("stopped")`; after `fingerprint`, the cache file exists and decodes to the same frames, and rewriting the source with other audio (new mtime/size) gives new frames; `videos` lists an orphan video only when it has a kept fingerprint, and removes kept files of a vanished video; `thumb` of an unknown key is None.
- [ ] **Step 2: Run** `cargo test -p music-desktop videomatch::run` — expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p music-desktop` — expected: PASS.
- [ ] **Step 5: Commit** `feat(desktop): suggest the song a video belongs to, by its sound`

### Task 6: Applying and undoing matches, and the commands (desktop)

**Files:**
- Modify: `desktop/src/videomatch/run.rs` (or `apply.rs` if run.rs passes ~400 lines), `desktop/src/playlists.rs`, `desktop/src/backend.rs` (`AppState.pending_moves: Mutex<HashMap<PathBuf, (PathBuf, i64)>>`, consumed by the next `ScanOrigin::Refresh` via `refresh_library_moving`), `desktop/src/commands.rs`, `desktop/src/main.rs` (register commands), `desktop/Cargo.toml` (`trash = "5"`)

**Interfaces:**
- Consumes: Tasks 2, 4, 5.
- Produces:
  - `pub fn replace_song(state: &AppState, from: &Path, to: &Path) -> Result<usize, String>` in `desktop/src/playlists.rs` (rewrites only playlists that hold `from`; returns how many)
  - `pub struct MatchRow { pub video: String, pub song_id: TrackId, pub offset_ms: i64 }` (Deserialize, camelCase); `pub struct MatchReport { pub matched: usize, pub failed: Vec<MatchFailure> }`, `pub struct MatchFailure { pub title: String, pub reason: String }` (Serialize, camelCase)
  - `pub fn apply(state: &AppState, rows: &[MatchRow], generation: u64, recycle: &dyn Fn(&Path) -> Result<(), String>) -> MatchReport` — per row, spec §5 order: check generation/paths ("The library changed; run Match videos again"), song already linked or taken earlier in this call ("That song already has a video"), `keep`, `recycle(audio)` (on error: `unkeep`, failure), `replace_song`, push link + `links::save` (error → "Couldn't save the match"), record `pending_moves[audio] = (song path, offset)`. Orphan videos (no audio) skip keep/recycle/playlists.
  - `pub fn unmatch(state: &AppState, song: TrackId) -> Result<(), String>`
  - Commands: `video_match_summary() -> { videos: Vec<VideoDto>, links: Vec<{ songId, video, title, thumb }> }`, `new_video_match_run() -> u64`, `suggest_video_match(video: String, run: u64) -> Result<Suggestion, String>` (spawn_blocking), `compare_video(video: String, song_id: TrackId) -> Result<Suggestion, String>`, `apply_video_matches(rows: Vec<MatchRow>, generation: u64) -> MatchReport` (then `start_scan(Refresh)` if any matched), `unmatch_video(song_id: TrackId) -> Result<(), String>` (then `start_scan(Refresh)`).
  - `recycle` in production = `trash::delete`.

- [ ] **Step 1: Write failing tests** (`test_state` + temp library with a YouTube `.opus`-named WAV copy is fine since only paths matter here — use a `.wav` YouTube file `YouTube/Chan/Song [aaaaaaaaaaa].wav` with `Song [aaaaaaaaaaa].video.webm`):
  - `a_match_recycles_the_audio_swaps_playlists_and_saves_the_link` (recycle fake records paths; a playlist with the YouTube copy now holds the song; links file has the link; `pending_moves` has the audio).
  - `a_recycle_failure_changes_nothing` (fake returns Err("in use") → report failure with that reason; no link, playlist unchanged, no kept files).
  - `two_rows_for_one_song_match_only_the_first`.
  - `a_stale_generation_is_refused`.
  - `unmatch_removes_the_link_and_the_video_is_listed_again` (after a match with the fake recycle moving the file away, `videos()` lists the orphan).
- [ ] **Step 2: Run** `cargo test -p music-desktop videomatch` — expected: FAIL.
- [ ] **Step 3: Implement** and register the six commands in `main.rs`.
- [ ] **Step 4: Run** `cargo test --workspace` and `cargo clippy --workspace --all-targets` — expected: PASS, no new warnings.
- [ ] **Step 5: Commit** `feat(desktop): match a video to a song; its YouTube audio goes to the Recycle Bin`

### Task 7: The window: offset sync, Settings row, Match videos dialog

**Files:**
- Create: `desktop/ui/js/videomatch.js` (dialog), `desktop/ui/js/videomatches.js` (pure helpers), `desktop/ui-dev/tests/videomatch.test.mjs`
- Modify: `desktop/ui/js/video.js`, `desktop/ui-dev/tests/video.test.mjs`, `desktop/ui/index.html`, `desktop/ui/styles.css`, `desktop/ui/js/settings.js`, `desktop/ui/js/main.js`, `desktop/ui-dev/mock-tauri.js`

**Interfaces:**
- Consumes: the Task 6 commands; `TrackDto.videoOffsetMs`; `artworkUrl("video-thumb", key)`, `coverUrl(id, generation)`.
- Produces:
  - `seekTarget(videoTime, positionMs, seeking, offsetMs = 0, durationS = Infinity)` → target = clamp((positionMs + offsetMs)/1000, 0, durationS); `show(track, …)` passes `track.videoOffsetMs ?? 0`.
  - `videomatches.js`: `summaryText(unmatched, links) -> string|null` (null hides the row), `offsetText(ms) -> string` ("video starts 3.1 s earlier" for +3100, "video starts 1.2 s later" for −1200, "in sync" under 100), `verdictText(verdict) -> string`, `tickedByDefault(suggestion) -> boolean` (only "same"), `matchRows(rows) -> MatchRow[]` (ticked rows with a song, first per song).
  - `createMatchVideos(root, { summary, newRun, suggest, compare, apply, unmatch, pickSong, tracksById, generation })` with `open()`, `isOpen()`.

- [ ] **Step 1: Write failing node tests:** `seekTarget(0, 10000, false, 3100)` = 13.1; `seekTarget(5, 1000, false, -3000)` = 0 when the video isn't at 0 and null when it is; past the end clamps to `durationS`; existing `seekTarget` tests unchanged. `summaryText(3, [])` = "3 YouTube videos could belong to songs you already have.", `summaryText(1, [])` = the singular copy, `summaryText(0, [link])` = "All YouTube videos are matched.", `summaryText(0, [])` = null. `offsetText` cases above. `tickedByDefault({verdict:"other"})` false. `matchRows` drops a second row for the same song and rows without a song.
- [ ] **Step 2: Run** `node --test "desktop/ui-dev/tests/*.test.mjs"` — expected: the new tests FAIL, the rest pass.
- [ ] **Step 3: Implement**: helpers; video.js offset (paused at frame 0 while target < 0); the Settings row under Show videos (`#match-videos-row`, text from `summaryText`, button `#match-videos` "Match videos…", refreshed on open and on `library-changed`); the dialog markup modelled on `#find-genres-dialog` (`#match-videos-dialog`, status, rows list, "Matched" list, note, Cancel / Match (n)); Choose song… reuses a search box over `state.library.tracks` filtered as in Task 3 (no YouTube downloads, no `hasVideo`); after Match, show the report in the status line and re-read the summary. Mock: two videos (one "same" after 300 ms, one "other"), one orphan, one link; `apply_video_matches` fails for a title containing "Busy" with "in use".
- [ ] **Step 4: Run** the node tests — expected: PASS. Then open `desktop/ui/index.html?mock` in Playwright, open Settings → Match videos…, tick/untick, Choose song…, Match, Unmatch; check the row texts, the button count, and keyboard focus (Esc closes; Tab order). Take one screenshot in Material Grey and one in Blue Archive.
- [ ] **Step 5: Commit** `feat(desktop): Settings → Match videos…`

### Task 8: Real audio: tune the thresholds, check end to end

**Files:**
- Modify: `core/src/fingerprint.rs` (thresholds + comment), `README.md` (one paragraph under the YouTube section)

- [ ] **Step 1:** Copy the Yorushika `.opus` and `Yorushika - LIVE/忘れてください.mp3` into the scratchpad; run a throwaway example (`cargo run -p music-core --example` is not needed: a `#[ignore]` test reading two paths from env vars `VM_VIDEO`/`VM_SONG`, printing per-piece scores and offsets). Expected: `Other` (live vs studio). Record median score and piece offsets.
- [ ] **Step 2: Ask the person** for one official audio / MV of a song they own as TIDAL FLAC (suggest one) and download it from the YouTube tab only after they agree. Run the same test against their FLAC copy (both copied to the scratchpad). Expected: `Same` with a plausible offset; check by ear/eye in the test copy that the video is in sync.
- [ ] **Step 3:** If either pair lands wrong, adjust the thresholds so both are right with margin and the Task 1 tests still pass; write the tuned values and the pairs they were tuned on in the comment above the constants.
- [ ] **Step 4:** `cargo test --workspace`, `node --test "desktop/ui-dev/tests/*.test.mjs"`, `cargo build -p music-desktop` (debug, not `target\release` while theirs runs) — expected: all pass. Start the debug build with `Start-Process -PassThru` only if their player isn't running (else ask). **Don't press Match on their real songs**: verify the dialog lists the Yorushika video with "Same song, other version", then stop that PID.
- [ ] **Step 5: Commit** `feat: Match videos thresholds tuned on real audio; README`
