# Recognizing songs without lyrics (Shazam) Implementation Plan

> **Removed** 2026-11-05: the app became a lightweight music player (no Shazam). Kept as a record.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Songs still without lyrics are recognized from a few seconds of their audio. Their lyrics are then looked up
under the recognized name, and synced lyrics are fitted to the file's timing.

**Architecture:** A new module `desktop/src/recognize/`:

- `signature.rs` (pure): a port of SongRec's Shazam fingerprint.
- `shazam.rs`: the HTTP client.
- `fit.rs` (pure): fits the original's times to the file's.
- `mod.rs`: a background `Recognizer` worker. It runs only while the lyrics pass is idle, and uses the existing
  `Finder` with the recognized names.

The audio comes from `desktop/src/audio16k.rs`, moved from the unmerged `auto-timing` branch. The cache entry gains
a `recognized` marker.

**Tech Stack:** Rust; `rubato` 5 (resampling), `rustfft` 6, `crc32fast` 1, `base64` 0.22, `uuid` 1 (v4). All except
rubato are already in `Cargo.lock`; rubato is pinned on the `auto-timing` branch. `ureq` 3 is used for HTTP.

**Spec:** `documents/specs/2026-10-26-shazam-recognition-design.md`

## Global Constraints

- Branch `shazam` from master; commit each task; merge into master locally. Never push.
- **Requests:** at most 3 Shazam requests per song, at least 2 s apart, one song at a time.
- **Errors:** after a network or HTTP error, or an answer in a shape the app doesn't know, pause 10 min, doubling up
  to 6 h. A song that isn't recognized is retried after 30 days.
- **Snippets:** 3 snippets of 10 s, centred at 25 %, 50 % and 75 %; a song under 20 s gets one, from its middle. The
  name is the one at least 2 snippets agree on, or the only one recognized.
- **Fit:** every pair within 0.5 s of the line, and `a` in [0.85, 1.15].
- **Ruling (refines spec §3.2):** lookups under a recognized name always run without the length check
  (`duration_ms: None`). Shazam's match already pins the version, and the offsets do the timing.
- Never write audio files or tags; never run `cargo fmt`; keep line endings; run long cargo commands in the background
  with logs; don't touch a running player.

## Review Focus

- **A rip with intros or skits** (snippets recognized as two different songs): not recognized, and nothing is stored
  as that song. → Task 3 `disagreeing_snippets_are_not_recognized`.
- **Shazam answering 429, or HTML instead of JSON:** the pass backs off, and the song isn't marked "not recognized".
  → Task 3 `busy_is_not_a_no_match` and Task 5 `an_error_pauses_and_marks_nothing`.
- **A later regular lookup under the tag names** (30-day recheck, Look again): it must not wipe recognized lyrics or
  the marker. → Task 5 `a_recheck_keeps_recognized_lyrics`.
- **The person's own or pinned lyrics:** never recognized or replaced. → Task 5 `pinned_songs_are_skipped`.
- **Very short or silent files:** no snippet with no peaks is sent. → Task 2 `silence_has_no_peaks`, Task 3
  `nothing_is_sent_without_peaks`.

---

### Task 1: Audio at 16 kHz and snippets

**Files:**
- Create: `desktop/src/audio16k.rs` (from `git show auto-timing:desktop/src/timing/audio.rs`, with its test)
- Modify: `desktop/Cargo.toml` (`rubato = "5"`), `desktop/src/main.rs` (`mod audio16k;`)

**Interfaces:**
- Produces:
  - `audio16k::RATE: usize = 16_000`
  - `audio16k::samples_16k(path: &Path) -> Result<Vec<f32>, String>`
  - `audio16k::snippets(len: usize) -> Vec<(usize, usize)>`: sample ranges `(start, end)` per the constraints,
    clamped to the song.

- [ ] **Step 1: Write the failing tests:** the moved `a_44k_song_becomes_16k_mono`, and:
  - `snippets_at_quarters`: `snippets(16_000 * 200)` gives three ranges of 160 000 samples, centred at 50 s, 100 s
    and 150 s;
  - `a_short_song_has_one`: `snippets(16_000 * 15)` gives its middle 10 s, `[(40_000, 200_000)]`, and
    `snippets(16_000 * 8)` the whole song, `[(0, 128_000)]`;
  - `edges_are_clamped`: `snippets(16_000 * 25)` gives three ranges of 160 000, the first starting at 0.
- [ ] **Step 2:** `cargo test -p music-desktop audio16k` fails.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Tests pass; the full suite passes.
- [ ] **Step 5: Commit** `feat(desktop): songs as 16 kHz mono, and snippets of them`

---

### Task 2: The Shazam signature

**Files:**
- Create: `desktop/src/recognize/mod.rs` (`pub mod signature;` for now), `desktop/src/recognize/signature.rs`
- Modify: `desktop/Cargo.toml` (`rustfft = "6"`, `crc32fast = "1"`, `base64 = "0.22"`), `desktop/src/main.rs`
  (`mod recognize;`)

**Interfaces:**
- Produces:
  - `pub struct Peak { pub pass: u32, pub magnitude: u16, pub bin: u16 }`
  - `pub fn peaks(samples: &[f32]) -> [Vec<Peak>; 4]`: per band; samples are 16 kHz in [-1, 1], scaled by 32 767 to
    i16 range.
  - `pub fn encode(peaks: &[Vec<Peak>; 4], samples: usize) -> Vec<u8>`
  - `pub fn uri(bytes: &[u8]) -> String`: `"data:audio/vnd.shazam.sig;base64," + base64(bytes)`.

**The algorithm (SongRec `algorithm.rs`; not determined by the tests):**

- **Per chunk:** for each 128-sample chunk (`chunks_exact`), write the chunk into a 2048-sample ring.
- **FFT:** take the ring from its write position, times the Hann window `w[i] = 0.5 − 0.5·cos(2π(i+1)/2049)`. Run a
  real FFT of 2048 and keep the 1025 bins `max((re²+im²)/2¹⁷, 1e-10)`. Push the result into a ring of 256 FFT
  outputs.
- **Spreading:**
  - copy the latest output;
  - for `i in 0..=1022`, set `s[i] = max(s[i], s[i+1], s[i+2])`;
  - for each of the spread outputs at −1, −3 and −6 (ring of 256), and each `i in 0..=1024`, set
    `f[i] = max(f[i], s[i])`;
  - push `s` into the spread ring.

  Index rings by `(pos − k).rem_euclid(256)`.
- **Peaks**, once the spread ring has had at least 46 writes:
  - Let `a` be the FFT output at −46 and `b` the spread output at −49.
  - For `bin in 10..=1014`, a peak needs all of:
    - `a[bin] ≥ 1/64` and `a[bin] ≥ b[bin−1]`;
    - `a[bin] >` the max of `b[bin+o]` for `o` in `[-10,-7,-4,-3,1,2,5,8]`;
    - `a[bin] >` the max of that and of `spread[(pos+o) % 256][bin−1]` for `o` in
      `[-53,-45,165,172,179,186,193,200,214,221,228,235,242,249]`.
  - For a peak:
    - `mag(x) = ln(max(1/64, x))·1477.3 + 6144`;
    - `v1 = 2·mag(a[bin]) − mag(a[bin−1]) − mag(a[bin+1])`;
    - `v2 = (mag(a[bin+1]) − mag(a[bin−1]))·32/v1`;
    - `corrected = bin·64 + v2`;
    - `hz = corrected·(16000/2/1024/64)`.
  - The band is chosen by `hz`: 250–520 → 0, 520–1450 → 1, 1450–3500 → 2, 3500–5500 → 3; anything else is dropped.
  - Store `Peak { pass: spread_writes − 46, magnitude: mag(a[bin]) as u16, bin: corrected as u16 }`.
- **Encoding** (SongRec `signature_format.rs`, little-endian):
  - A 48-byte header:
    - `0xcafe2580`, crc32, size_minus_header, `0x94119c00`;
    - 3×0;
    - `3 << 27` (16 kHz);
    - 2×0;
    - `samples + 3840`;
    - `(15 << 19) + 0x40000`.
  - Then `0x40000000` and size_minus_header.
  - Then, per non-empty band in order:
    - `0x60030040 + band`, the byte length, the bytes, and zero padding to 4.
    - The bytes, per peak: if `pass − last ≥ 255`, write `0xff` and `pass` as u32, and set `last = pass`. Then write
      the u8 `pass − last`, the u16 magnitude and the u16 bin, and set `last = pass`.
  - `size_minus_header = total − 48`, and `crc32 = crc32fast(bytes[8..])`.

- [ ] **Step 1: Write the failing tests:**
  - `a_tone_peaks_in_its_band`: a 1 kHz sine at amplitude 0.5 for 10 s gives peaks only in band 1, all with
    `bin·16000/2/1024/64` within 20 Hz of 1000.
  - `silence_has_no_peaks`: 10 s of zeros gives four empty bands.
  - `the_header_is_shazams`: `encode` of the tone's peaks has `u32[0] == 0xcafe2580`,
    `u32[1] == crc32fast::hash(&bytes[8..])`, `u32[2] == len − 48`, `u32[7] == 3 << 27`, `u32[10] == 160_000 + 3840`,
    `u32[12] == 0x40000000`, `u32[13] == len − 48`, and `u32[14] == 0x60030041`, with `len % 4 == 0`.
  - `long_gaps_are_marked`: peaks at pass 0 and pass 300 in band 0 encode as
    `[0, m, m, b, b, 0xff, 300u32 LE, 0, m, m, b, b]`, plus padding.
  - `uri_prefix`.
- [ ] **Step 2:** The tests fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** The tests and the full suite pass.
- [ ] **Step 5: Commit** `feat(desktop): Shazam's audio signature`

---

### Task 3: The Shazam client, and the live check (gate)

**Files:**
- Create: `desktop/src/recognize/shazam.rs`
- Modify: `desktop/Cargo.toml` (`uuid = { version = "1", features = ["v4"] }`), `desktop/src/recognize/mod.rs`

**Interfaces:**
- Produces:
  - `pub struct Hit { pub title: String, pub artist: String, pub offset_s: f64 }`
  - `pub enum Heard { Hit(Hit), NoMatch }`
  - `pub struct Shazam { base: String, clock: Arc<dyn Clock> }` with:
    - `Shazam::new(base_url, clock)`, where base is `https://amp.shazam.com`;
    - `fn identify(&self, samples: &[f32]) -> Result<Heard, LookupError>`. It sends nothing and returns `NoMatch`
      when there are no peaks. It waits so that requests are at least 2 s apart (`clock.sleep`).
  - `pub fn recognize(shazam: &Shazam, samples: &[f32]) -> Result<Option<(Hit, Vec<(f64, f64)>)>, LookupError>`: the
    snippets go out in order, and their pairs are `(file_s, original_s)`, with `file_s` the snippet's start. Two
    agreeing hits (title and artist equal, ignoring case and spaces) decide; a disagreement gives `None`. Errors
    return at once.
- **The request:**
  - `POST {base}/discovery/v5/en/US/android/-/tag/{UUID upper}/{uuid lower}?sync=true&webv3=true&sampling=true&connected=&shazamapiversion=v3&sharehub=true&video=v3`;
  - headers: `User-Agent: Dalvik/2.1.0 (Linux; U; Android 5.0.2; VS980 4G Build/LRX22G)` and
    `Content-Language: en_US`;
  - JSON: `{"geolocation":{"altitude":300,"latitude":45,"longitude":2},"signature":{"samplems":<ms>,"timestamp":<now ms>,"uri":<uri>},"timestamp":<now ms>,"timezone":"Europe/Paris"}`.
- **The answer:** `matches[0].offset` (seconds) and `track.title` / `track.subtitle`. An empty `matches` is `NoMatch`.
  HTTP errors, 429 and bad JSON are `LookupError`.

- [ ] **Step 1: Write the failing tests** (the fake server from `lyrics::test_support`):
  - `a_hit_is_read`: the body has `signature.uri` starting with the prefix, and `samplems` is 10 000. The answer
    `{"matches":[{"offset":61.2}],"track":{"title":"LOCO","subtitle":"ITZY"}}` gives a `Hit`.
  - `no_matches_is_no_match`.
  - `busy_is_not_a_no_match`: 429 gives `Err`.
  - `nothing_is_sent_without_peaks`: silence gives `NoMatch`, and the server sees no request.
  - `two_agreeing_snippets_decide`: three answers (A, A, B) give A with 3 pairs; the pairs come from the A answers
    only (2 pairs).
  - `disagreeing_snippets_are_not_recognized`: A, B, C gives `None`.
- [ ] **Step 2:** The tests fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** The tests and the full suite pass.
- [ ] **Step 5: Live check (gate),** an `#[ignore]` test `live_shazam_check`. It reads the paths from
  `scratchpad/live-songs.txt`:
  - 10 cached-"none" songs under `music/youtube` or with `【` in the name;
  - 5 songs with synced LRCLIB lyrics.

  It prints each song's hit and its pairs, and whether `fit::fit` holds (once Task 4 exists, or a local least-squares
  check). This makes about 45 requests. **If fewer than 5 of the 10 rips are recognized, stop and report to the person
  before Task 4.**
- [ ] **Step 6: Commit** `feat(desktop): ask Shazam what a song is`

---

### Task 4: Fitting the original's times to the file

**Files:**
- Create: `desktop/src/recognize/fit.rs`

**Interfaces:**
- Produces:
  - `pub fn fit(pairs: &[(f64, f64)]) -> Option<(f64, f64)>`: `original = a·file + b` by least squares. It needs ≥2
    pairs, all within 0.5 s, and `a` in [0.85, 1.15].
  - `pub fn to_file(lyrics: Lyrics, fit: Option<(f64, f64)>, length_ms: Option<u64>) -> Lyrics`:
    - synced with a fit: map with `file = (orig − b)/a`, dropping lines before 0 or after `length_ms`;
    - synced without a fit: plain (the lines' text);
    - otherwise unchanged.

- [ ] **Step 1: Write the failing tests:**
  - `a_sped_up_rip`: pairs `(10, 11)`, `(50, 55)` and `(90, 99)` give `a = 1.1`, `b = 0`. A line at 22 s maps to
    20 000 ms.
  - `one_pair_is_not_enough`.
  - `a_pair_off_the_line`: `(10, 10)`, `(50, 50)` and `(90, 120)` give `None`.
  - `lines_outside_the_file_are_dropped`.
  - `no_fit_gives_plain`.
- [ ] **Step 2:** The tests fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** The tests pass.
- [ ] **Step 5: Commit** `feat(desktop): fit recognized lyrics to the file's timing`

---

### Task 5: The marker and the recognition worker

**Files:**
- Modify: `desktop/src/lyrics/cache.rs`, `desktop/src/recognize/mod.rs`, `desktop/src/lyrics/mod.rs` (Lyricist gains
  `recognizer`), `desktop/src/backend.rs` (`recognizer.set_library(infos)` after the pass's)

**Interfaces:**
- Produces:
  - `#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] pub struct Recognition { pub title: Option<String>, pub artist: Option<String>, pub at_ms: u64, pub fitted: bool }`
  - `Entry.recognized: Option<Recognition>`, with `#[serde(default)]`.
  - `LyricsCache` methods:
    - `fn to_recognize(&self, path, stamp, now) -> bool`: true when the entry is `Lyrics::None`, unpinned, and the
      stamp is unchanged, and either it has no marker or it has a marker with `title: None` from more than 30 days
      ago;
    - `fn record_recognized(&mut self, path, lyrics, source, rec: Recognition, now)`: records like `record`
      (pinned = false) and keeps the marker.
  - `record` keeps an existing `recognized` when the file's stamp is unchanged. `needs_check` returns false for an
    entry whose `recognized.title` is `Some` and whose lyrics aren't `None`, while the file is unchanged, as for
    pinned entries.
  - `pub struct Recognizer`:
    - `start(cache, finder: Arc<dyn Finder>, recognize: Arc<dyn Fn(&Path) -> Result<Option<(Hit, Vec<(f64, f64)>)>, LookupError> + Send + Sync>, pass_idle: Arc<dyn Fn() -> bool + Send + Sync>, in_flight: Arc<InFlight>, clock, on_progress: Box<dyn Fn(usize, usize) + Send>)`;
    - `set_library(Vec<TrackInfo>)`, `set_enabled(bool)`, `progress() -> (recognized, tried)`.
  - **The worker:**
    - it waits while disabled or while `!pass_idle()`, re-checking every 30 s and on any wake;
    - per song where `to_recognize` holds (with `in_flight.begin`), it calls `recognize`;
    - **a hit:** it builds a `TrackInfo { title: hit.title, artist: Some(hit.artist), album: None, duration_ms: None, path }`, calls `finder.find(.., Tried::Fresh)`, runs `fit::to_file` with the song's own length, and calls `record_recognized` with `fitted` set. It saves the cache and calls `on_found`;
    - **no hit:** it stores a marker with `title: None`;
    - **an `Err`:** it marks nothing and pauses 10 min, doubling up to 6 h, resetting on success.
  - Lyricist builds the real `recognize` from `audio16k::samples_16k` and `shazam::recognize`, and
    `pass_idle = progress.checked == progress.total`.

- [ ] **Step 1: Write the failing tests** (fake recognizer and finder, a test clock):
  - `a_recognized_song_gets_lyrics_under_its_name`: the finder sees title "LOCO" and artist "ITZY". The entry is
    synced (fitted), and the marker reads "LOCO".
  - `not_recognized_waits_30_days`: there is no second call at +29 days, and there is one at +31 days.
  - `pinned_songs_are_skipped` and `songs_with_lyrics_are_skipped`.
  - `an_error_pauses_and_marks_nothing`: an `Err` leaves no marker, and there is no call within the next 10 min.
  - `it_waits_for_the_lyrics_pass`: with `pass_idle = false`, no call is made.
  - `a_recheck_keeps_recognized_lyrics`: after `record_recognized`, `needs_check` is false. A later
    `record(None, …)` at the same stamp keeps the marker.
  - `the_marker_round_trips` and `an_old_cache_loads_without_it`.
- [ ] **Step 2:** The tests fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Tests and full suite pass; clippy is clean.
- [ ] **Step 5: Commit** `feat(desktop): recognize songs without lyrics in the background`

---

### Task 6: The switch, the credit and Find lyrics…

**Files:**
- Modify:
  - `desktop/src/settings.rs`: `lyrics_recognize`, `or_true`;
  - `desktop/src/commands.rs`:
    - the `set_lyrics_recognize` command;
    - `SettingsDto.lyrics_recognize` and `lyrics_recognized: (usize, usize)`;
    - `LyricsDto.recognized: Option<String>`, as `"LOCO — ITZY"`;
    - `lyrics_queries`, whose first query is the recognized name;
  - `desktop/src/main.rs` (register the command), `desktop/src/backend.rs` (applied at startup);
  - `desktop/ui/index.html`, `desktop/ui/js/settings.js`, `desktop/ui/js/lyrics.js`, `desktop/ui/ui-dev/mock-tauri.js`.

**Interfaces:**
- Consumes: the `Recognizer` API from Task 5.
- **Copy:**
  - switch: "Recognize songs without lyrics (Shazam)";
  - help: "A fingerprint of a few seconds of each song without lyrics is sent to Shazam to learn its name; the audio
    stays on this PC.";
  - progress: "Recognized {n} of {m} songs";
  - credit suffix: " · recognized as {name}".

  The switch is disabled while "Look up lyrics online" is off.

- [ ] **Step 1: Write the failing tests:**
  - settings round trip, with the default on;
  - `lyrics_dto` carries the recognized name;
  - `lyrics_queries` lists the recognized name first.
- [ ] **Step 2:** The tests fail.
- [ ] **Step 3:** Implement. Then check the UI in the mock (Playwright): the switch, its disabled state, and the
  credit.
- [ ] **Step 4:** The tests and the full suite pass.
- [ ] **Step 5: Commit** `feat(desktop): the Shazam switch, credit and query`

---

### Task 7: Review, merge, real run

- [ ] **Step 1:** The full tests and clippy are green.
- [ ] **Step 2:** A fresh reviewer (most capable model) reviews the branch; fix Critical and Important findings
  test-first.
- [ ] **Step 3:** Merge into master; run the full tests on the result; delete the branch.
- [ ] **Step 4: Real run,** with the player closed:
  - Back up the cache to `lyrics-cache.before-shazam.json` and snapshot the audio stamps.
  - Run the worker over the library (an ignored harness), at most 3 requests per song.
  - Report:
    - songs recognized, and how many of them got synced, plain or no lyrics;
    - 10 sample matches, to check by ear-free sense (title against file name);
    - that no audio file changed.
- [ ] **Step 5:** Rebuild the release build.
