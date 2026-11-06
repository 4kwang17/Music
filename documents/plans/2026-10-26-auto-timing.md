# Automatic lyrics timing Implementation Plan

> **Removed** 2026-11-05: the app became a lightweight music player (no lyric timing on the PC; tap to sync stays). Kept as a record.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Time plain lyrics on the PC by CTC forced alignment with the MMS model: a background pass behind a
Settings switch, and "Time automatically" in Sync…. Measured on the library's own synced songs before it's
switched on for anyone.

**Architecture:** A new `desktop/src/timing/` module:

- pure `romanize` (text → MMS letters);
- pure `align` (Viterbi over log-probabilities, with blank and `*`);
- `audio` (decode → 16 kHz mono);
- `mms` (an `ort` session in 30 s windows);
- `mod` (models, worker, confidence rule, cache writes).

Step 1 times the full mix. Step 2 (HTDemucs vocal separation) gets its own spec section and plan only if
Task 4's measurement says so.

**Tech Stack:** Rust (`ort` 2.0.0-rc.15, `lindera` 6.2 with `embed-ipadic`, `rubato` 5), plain ES modules.

**Spec:** `documents/specs/2026-10-26-auto-timing-design.md`

## Global Constraints

- Branch `auto-timing`; commit every task; merge into master locally when done.
- Models pinned to `Mes51/potlyrics-align` commit `c30e0817def29f3689809105a268ead3450a17d9`, with the spec §3.2 sizes and SHA-256, through `model::ensure_model` into the app's cache `models/` folder.
- MMS input: 16 kHz mono f32, per-window zero mean and unit variance. Output logits `[1, frames, 28]`, with 20 ms frames. Append a `*` column of 0, then log-softmax. Labels come from `mms_vocab.json` (blank = index 0).
- Windows of 30 s overlapping by 2 s; a frame takes the window whose centre is nearer.
- Copy, verbatim: `Time plain lyrics on this PC`; help `Times lyrics that have no timing by listening to the song, on this PC. Needs a one-time download of about 360 MB. Uses the MMS speech model (Meta, CC-BY-NC 4.0: personal use only).`; `Timed N of M songs`, `Timed all songs`, `Couldn't download the timing models`; credit `Timed on this PC`; button `Time automatically`, `Timing…`, `Couldn't time these lyrics confidently`.
- No automated test downloads a model or contacts the network. The model-dependent code is tested on synthetic arrays; the real model runs only in the by-hand measurement.
- Never run `cargo fmt`. Python edits keep line endings. Run long cargo commands in the background, writing to log files.
- Don't touch the person's lyrics cache during measurement (read it only).

## Review Focus

- A line that is only `♪` or `(…)`, or a line in a script with no romanization: it must not break the alignment, and it takes the next line's time. → Task 2 test `untokened_lines_take_the_next_time`.
- Lyrics whose text continues after the singing ends (a long outro, or lines that aren't sung): the trailing `*` absorbs the rest; no line may be forced past the end of the audio. → Task 2 test `extra_text_is_squeezed_not_out_of_range`, and the confidence rule refuses it (Task 3).
- A song shorter than one window (under 30 s) or with silence at the start. → Task 3 test `stitch_one_short_window`.
- Repeated identical lines (choruses): they must get increasing times in order. → Task 2 test `repeated_lines_increase`.
- Timing running while the person plays music: the worker runs one song at a time at a lower thread priority, and `ort` gets at most half the cores. → Task 5 code review item; the measurement records the time per song.

---

### Task 1: `romanize`: lyrics lines into MMS letters

**Files:**
- Create: `desktop/src/timing/mod.rs` (module skeleton), `desktop/src/timing/romanize.rs`
- Modify: `desktop/Cargo.toml` (`lindera = { version = "6.2", default-features = false, features = ["embed-ipadic"] }`), `desktop/src/main.rs` (`mod timing;`)

**Interfaces:**
- Produces:
  - `pub fn romanize(line: &str) -> String`: lower-case letters a–z and `'` only.
  - `pub struct Romanizer` (it holds the lindera tokenizer, built once): `Romanizer::new() -> Result<Romanizer, String>`, `fn romanize(&self, line: &str) -> String`.
  - The free function uses a lazily built global `Romanizer`.
  - Scripts:
    - Hangul syllables use Revised Romanization of each jamo, with no assimilation rules.
    - Kana and kanji runs go through lindera's IPADIC reading (the katakana field), then Hepburn romaji, following these rules:
      - small ゃゅょ combine (`kya`);
      - っ doubles the next consonant;
      - ー repeats the previous vowel;
      - ん is `n`;
      - a token without a reading is romanized from its kana, and kanji with no reading are dropped.
    - Latin text: NFKD, diacritics removed, lower case, digits spelled out per digit (`0` → `zero`).
    - Everything else is dropped.

- [ ] **Step 1: Write the failing tests** in `romanize.rs`:

```rust
#[test]
fn scripts_romanize() {
    let r = Romanizer::new().unwrap();
    assert_eq!(r.romanize("雪国"), "yukiguni");
    assert_eq!(r.romanize("고래야"), "goraeya");
    assert_eq!(r.romanize("Love is War!"), "loveiswar");
    assert_eq!(r.romanize("♪"), "");
    assert_eq!(r.romanize("(…)"), "");
    assert_eq!(r.romanize("10 years"), "onezeroyears");
    assert_eq!(r.romanize("Café"), "cafe");
    assert_eq!(r.romanize("きゃっと"), "kyatto");
    assert_eq!(r.romanize("ラーメン"), "raamen");
    assert_eq!(r.romanize("夜に駆ける"), "yorunikakeru");
    assert_eq!(r.romanize("사랑해 I love you"), "saranghaeiloveyou");
}
```

- [ ] **Step 2:** `cargo test -p music-desktop timing::romanize` (background, log) — fails to compile.
- [ ] **Step 3: Implement.** Check the lindera 6.2 API against its docs (`load_dictionary("embedded://ipadic")`, `Segmenter::new(Mode::Normal, …)`, `Tokenizer::new(…)`, `token.details()`, where IPADIC's reading is detail index 7). Record the release binary size before and after, in the ledger.
- [ ] **Step 4:** Run the tests — all pass; run `cargo test -p music-desktop` — all pass.
- [ ] **Step 5: Commit** `feat(desktop): timing: romanize lyrics lines for the MMS aligner`

---

### Task 2: `align`: forced alignment over log-probabilities

**Files:**
- Create: `desktop/src/timing/align.rs`

**Interfaces:**
- Produces:
  - `pub struct Emissions { pub frames: usize, pub labels: usize, pub logp: Vec<f32> }` (row-major `[frames][labels]`), with `blank: usize` and `star: usize` given by the caller.
  - `pub struct LineTime { pub frame: Option<usize>, pub confidence: f32 }`.
  - `pub fn align(e: &Emissions, blank: usize, star: usize, lines: &[Vec<usize>]) -> Vec<LineTime>`. `lines` are each line's label indices; an empty line gets `frame: None`, and the caller gives it the next line's time.
  - The sequence is `* line1 * line2 * … *`, with CTC blanks between all tokens, a repeated label needing a blank between, and `*` allowed to repeat.
  - Backpointers are 1 byte per state per frame (moves 0, 1, 2).
  - A line's frame is the first frame of its first letter on the best path. Its confidence is the mean log-probability over its letters' frames on the path.
  - When there are more letters than frames (2 states per frame are needed), every line gets `None`.

- [ ] **Step 1: Write the failing tests**, on synthetic emissions built by a helper `peaks(frames, labels, &[(frame, label)])`: every frame is near-certain blank (log ≈ 0, others −10), except the given (frame, label) peaks, and `*` at −2 everywhere.
  - `two_lines_with_music_between`: labels `a`=1, `b`=2, `c`=3; line 1 = `[1, 2]` with peaks at frames 10 and 12; line 2 = `[3]` with a peak at 50 → frames `Some(10)` and `Some(50)`, and both confidences > −1.
  - `untokened_lines_take_the_next_time`: lines `[[1], [], [3]]` → the middle line is `None`. A caller helper `fill_untimed(&mut [LineTime])` then gives it 50.
  - `repeated_lines_increase`: lines `[[1], [1], [1]]` with peaks at 5, 20 and 40 → 5, 20, 40.
  - `extra_text_is_squeezed_not_out_of_range`: lines `[[1], [2], [3]]` with a peak only for 1, over 30 frames. Every frame is `< 30`, and the confidence of lines 2 and 3 is < −5.
  - `too_many_letters_for_the_frames`: 3 frames, line `[1, 2, 3, 1, 2]` → `None`.
- [ ] **Step 2:** Run — fails to compile.
- [ ] **Step 3: Implement.** Do the DP in log space with f32. Keep the previous and current score rows only; backpointers go in a `Vec<u8>` of `frames × states`.
- [ ] **Step 4:** Tests pass; full suite passes.
- [ ] **Step 5: Commit** `feat(desktop): timing: CTC forced alignment of lyrics lines`

---

### Task 3: Audio, MMS emissions, models, the confidence rule

**Files:**
- Create: `desktop/src/timing/audio.rs`, `desktop/src/timing/mms.rs`
- Modify: `desktop/src/timing/mod.rs`, `desktop/Cargo.toml` (`rubato = "5"`), `desktop/src/model.rs` if `ensure_model` needs a file name parameter (today it writes a fixed `isnetis.onnx`; add `ensure_file(dir, file_name, url, size, sha, progress)` and make `ensure_model` call it)

**Interfaces:**
- Produces:
  - `audio::samples_16k(path: &Path) -> Result<Vec<f32>, String>`: `core::opus::open_source`, mixed to mono, resampled with rubato's `SincFixedIn`, or passed through when it is already 16 kHz.
  - `mms::Mms::load(model: &Path, vocab: &Path, threads: usize) -> Result<Mms, String>`; `fn emissions(&self, samples: &[f32]) -> Result<Emissions, String>`; `fn label(&self, ch: char) -> Option<usize>`; `blank()`, `star()`.
  - `fn stitch(windows: Vec<(usize /*first frame*/, Emissions)>, total_frames: usize) -> Emissions`, which is pure and tested.
  - `timing::confident(times: &[LineTime], lines: &[Vec<usize>], line_threshold: f32, share: f32, squeeze_share: f32) -> bool`. It needs at least `share` of the timed lines above `line_threshold`, and no more than `squeeze_share` of the lines shorter than 15 frames (0.3 s) before the next line.
  - `timing::Models::ensure(dir, progress) -> Result<(PathBuf, PathBuf), String>`, for `mms.onnx` and `mms_vocab.json`.
  - `timing::time_lines(mms, romanizer, path, lines: &[String]) -> Result<(Vec<Option<u64>> /*ms*/, Vec<f32>), String>`.

- [ ] **Step 1: Write the failing tests:**
  - `stitch_two_windows_takes_the_nearer_centre`, using synthetic windows that hold distinct constant values;
  - `stitch_one_short_window`;
  - `confidence_rule` (accepts a good set; refuses low confidence; refuses squeezed lines);
  - `log_softmax_with_star`: a logits row `[0, 0]` plus a star column of 0 gives three values of `ln(1/3)`.
- [ ] **Step 2:** Run — fails.
- [ ] **Step 3: Implement.**
  - `ort`: build the session with `with_intra_threads(threads)`, where `threads = max(1, available_parallelism / 2)`. Read the input name from `session.inputs`.
  - Windows are 480 000 samples, each starting 448 000 samples after the previous one.
  - A window's frames start at its `start_sample / 320`.
- [ ] **Step 4:** Tests pass; full suite passes; clippy is clean.
- [ ] **Step 5: Commit** `feat(desktop): timing: audio, MMS emissions, the confidence rule`

---

### Task 4: Measurement on the library (decides step 2 and the thresholds)

- [ ] **Step 1:** Download the two MMS files into `%LOCALAPPDATA%\com.musicplayer.desktop\models\` through `Models::ensure`, from a temporary ignored test. They are pinned and verified, and the switch will reuse them later.
- [ ] **Step 2:** Choose 30 songs from the person's lyrics cache (read only) whose entries are synced from LRCLIB or NetEase:
  - 10 whose lyrics have kana or kanji, 10 with Hangul, 10 in Latin script;
  - about a third Vocaloid: the artist has Hatsune Miku, 初音, Kasane Teto, 重音, GUMI, Una, 音街, Kaai Yuki, 歌愛, or Aqu3ra.
  Write them to the scratchpad as `{ path, lines: [{ text, at_ms }] }`.
- [ ] **Step 3:** A temporary ignored test (never committed) times each song from its line texts and records, per song:
  - the share of lines within 0.5 s and within 1 s of `at_ms`;
  - the median absolute error;
  - the seconds taken;
  - each line's confidence next to its error.
- [ ] **Step 4: Decide and ledger the decision:**
  - (a) Take the line-confidence threshold and shares that keep ≥ 80 % of lines within 0.5 s among the kept songs, maximizing the songs kept.
  - (b) If the overall share within 0.5 s is < 70 %, stop the plan after Task 5's cleanup and write the step-2 (HTDemucs) spec as the next part, reporting the numbers to the person.
  - (c) Otherwise, continue to Task 5 with the thresholds from (a).

---

### Task 5: The timing pass, Settings, Sync…, credit (only if Task 4 says go)

**Files:**
- Modify: `desktop/src/lyrics/lrclib.rs` (`Source::Timed`), `desktop/src/lyrics/cache.rs` (`timing: Option<TimingTry>`), `desktop/src/timing/mod.rs` (`Timer` worker), `desktop/src/settings.rs` (`lyrics_timing`, default false), `desktop/src/commands.rs`, `desktop/src/main.rs`, `desktop/src/backend.rs`, `desktop/ui/index.html`, `desktop/ui/js/settings.js`, `desktop/ui/js/main.js`, `desktop/ui/js/findlyrics.js`, `desktop/ui/js/lyrics.js`, `desktop/ui-dev/mock-tauri.js`

**Interfaces:**
- Produces:
  - `Source::Timed` (DTO `"timed"`, credit `Timed on this PC`).
  - `Entry.timing: Option<TimingTry { ok: bool, at_ms: u64 }>` (serde default).
  - `LyricsCache::needs_timing(path, stamp) -> bool`: plain lyrics, unpinned or Own, with no `timing`.
  - `Timer::start(cache, models_dir, on_progress, on_timed)` runs a worker thread: one song at a time, in library order, while enabled.
    - On success the entry becomes synced, `Source::Timed`, and keeps its `pinned`.
    - On failure the entry stays plain with `timing: Some { ok: false }`.
  - Commands:
    - `set_lyrics_timing(on)` downloads first, with events `timing-model { state, progress }`, then enables;
    - `time_lyrics(track_id, lines: Vec<String>) -> Result<Vec<Option<u64>>, String>` for Sync…; it is refused below confidence with `Couldn't time these lyrics confidently`.
  - Event `timing-progress { timed, total }`.
- [ ] **Step 1: Write the failing tests:**
  - cache: `needs_timing` for plain LRCLIB, NetEase, File and Own entries; not for synced, none or pinned non-own entries; not after a try;
  - the worker, with a fake timer function (inject a `Box<dyn Fn(&Path, &[String]) -> Result<Option<Vec<u64>>, String>>`): it stores synced `Timed` on success, a try on refusal, and does nothing while disabled.
- [ ] **Step 2:** Run — fails.
- [ ] **Step 3: Implement** the backend, then the UI:
  - the switch row under the NetEase switch;
  - the progress line, and the model download line (reuse the cutout model's progress text style);
  - Time automatically in the sync step's tools, which fills the step's line times from `time_lyrics`, then `renderSyncLines()`;
  - the credit.
  - Mock:
    - `time_lyrics` returns times 4 s apart;
    - `?timingFails` refuses;
    - `set_lyrics_timing` emits two `timing-model` progress events, then `ready`.
- [ ] **Step 4:** Tests pass, node tests pass, clippy is clean.
- [ ] **Step 5: Browser check** with the mock:
  - the switch, and its progress;
  - Time automatically fills the times, then re-tap works;
  - `?timingFails` shows the message;
  - the credit.
- [ ] **Step 6: Commit** `feat(desktop): time plain lyrics on this PC`

---

### Task 6: Review, real run, merge

- [ ] **Step 1:** Full tests and clippy (background, logs).
- [ ] **Step 2:** A fresh reviewer (most capable model) reviews the whole branch; fix Critical/Important test-first.
- [ ] **Step 3: Real run** over the 17 plain songs, into a copy of the cache, through a temporary ignored test. Report each song's result and confidence. Install the copy only if the real cache hasn't changed and the player is closed, keeping a backup.
- [ ] **Step 4:** Merge, run the full tests on master, rebuild the release build if the player is closed.
