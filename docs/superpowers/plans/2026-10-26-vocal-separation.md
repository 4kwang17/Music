# Automatic timing, step 2: vocal separation — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The MMS aligner hears the vocals alone, separated by HTDemucs; the 30-song measurement is then run
again. If it passes, the rest of the timing feature (pass, Settings, Sync…, credit: Task 5 of the timing plan) is
built.

**Architecture:** There are two new modules, and the existing pipeline gains one step.

- `timing/spectrum.rs` (pure) is the STFT/iSTFT exactly as HTDemucs computes it outside its network:
  torch-compatible `stft`/`istft`, plus `_spec`/`_ispec` padding and the complex-as-channels layout.
- `timing/demucs.rs` runs `htdemucs.onnx`:
  - 44.1 kHz stereo audio, standardized;
  - 7.8 s segments overlapping by a quarter, with triangle weights;
  - the vocals stem = the waveform part + the iSTFT of the spectrogram part.

  The network sits behind a `Net` trait, so the plumbing is tested with a fake network.
- `time_lines` separates first, then mixes the vocals to mono at 16 kHz for MMS.

**Tech Stack:** Rust, `ort` (as for MMS), `rustfft` (already a dependency) and `rubato` (resampling to 44.1 kHz).

**Spec:** `docs/superpowers/specs/2026-10-26-auto-timing-design.md` (§1 model table, §3.1 step 2, §5 decision,
§7 step 1 numbers). **Timing plan:** `docs/superpowers/plans/2026-10-26-auto-timing.md` (Tasks 5–6 follow this plan).

## Global Constraints

- **Branch:** `vocal-separation` (from `auto-timing`, with master merged in). Commit each task; merge into master
  only after Task 6 of the timing plan. Never push.
- **Model:** `htdemucs.onnx`, 85 126 406 bytes, SHA-256
  `bcb958a7d78ee82a393cc7de7c97e2a48788c0366905a8094ec335101130216e`, from the pinned commit
  `c30e0817def29f3689809105a268ead3450a17d9`. Already downloaded and checked in the models folder.
- **Model I/O** (read from the file):
  - in: `mix` [1, 2, 343980] and `mag` [1, 4, 2048, 336];
  - out: `spec` [1, 4, 4, 2048, 336] and `wave` [1, 4, 2, 343980];
  - sources are drums, bass, other, **vocals (index 3)**;
  - the channel order in `mag` and `spec` is [c0 re, c0 im, c1 re, c1 im].
- **The rest of the HTDemucs wrapper:**
  - 44.1 kHz; segment 343 980 samples (7.8 s); overlap 0.25 (step 257 985);
  - nfft 4096, hop 1024, periodic Hann window;
  - `normalized=True` (÷64 forward, ×64 inverse), `center=True` with reflect padding;
  - `_spec` pad is `1536` left and `1536 + 336·1024 − 343980` right (reflect); drop the last bin; keep frames
    `2..338`;
  - `_ispec` adds a zero bin and 2 zero frames on each side, iSTFT to length `336·1024 + 3072`, then cuts
    `[1536, 1536 + 343980)`;
  - the whole song is standardized by the mono mix's mean and std, and the vocals multiplied back.
- **A song with one channel** goes to both. Other rates are resampled to 44.1 kHz with `rubato`, as for 16 kHz.
- **Unchanged:** don't touch a running player; never run `cargo fmt`; keep each file's line endings; run long
  commands in the background with logs; write nothing to the person's cache or files during the measurement.

## Review Focus

- **The last, short segment:**
  - zero-padded to 7.8 s, with weights still normalized;
  - its vocals must not ramp to silence at the song's end;
  - → Task 2 `a_fake_net_gives_the_mix_back`, on a length that isn't a whole number of steps.
- **Silent or very short songs** (under one segment): no NaN from the std, so the vocals come out silent.
  → Task 2 `silence_stays_silent`.
- **Clipping/scale:** the vocals keep the mix's level. → Task 2 checks the round trip within 1e-3.
- **Memory:** a 10-minute song.
  - Only the vocals are kept: 2 channels at 44.1 kHz, about 200 MB of f32 for 10 minutes.
  - Don't keep all four stems.
  - Song length is capped at 15 minutes (beyond that, the song is not timed).
- **CPU:**
  - The measurement reports seconds per song.
  - If separation costs more than 120 s per song on average, report it and stop.

---

### Task 1: `spectrum`: HTDemucs' STFT and iSTFT

**Files:**
- Create: `desktop/src/timing/spectrum.rs`
- Modify: `desktop/src/timing/mod.rs` (`pub mod spectrum;`)

**Interfaces:**
- Produces:
  - `pub const NFFT: usize = 4096`, `pub const HOP: usize = 1024`, `pub const BINS: usize = 2048`
  - `pub fn stft(x: &[f32]) -> Vec<Vec<Complex<f32>>>`: torch `stft(center=True, reflect, periodic Hann, normalized)`, frames × 2049 bins
  - `pub fn istft(frames: &[Vec<Complex<f32>>], length: usize) -> Vec<f32>`: torch `istft`, the same settings
  - `pub fn spec(x: &[f32]) -> Vec<Vec<Complex<f32>>>`: HTDemucs `_spec` of one channel, `ceil(len/1024)` frames × 2048 bins
  - `pub fn ispec(z: &[Vec<Complex<f32>>], length: usize) -> Vec<f32>`: HTDemucs `_ispec` of one channel

- [ ] **Step 1: Write the failing tests:**
  - `stft_and_istft_round_trip`: random noise of 20 000 samples comes back within 1e-4.
  - `spec_and_ispec_round_trip`: noise of 343 980 samples comes back within 1e-4, and `spec(..).len() == 336`
    with 2048 bins.
  - `a_sine_lands_in_its_bin_at_torch_scale`: a 1 kHz sine of amplitude 1.0 peaks at bin `1000·4096/44100 ≈ 93`,
    and an interior frame's magnitude there is `≈ 0.5 · sum(window)/64 = 16.0` (within 2 %).
- [ ] **Step 2:** `cargo test -p music-desktop timing::spectrum` fails.
- [ ] **Step 3: Implement** with `rustfft` (complex FFT of real input; the inverse via the conjugate-symmetric
  spectrum), window-square normalization in the overlap-add, as torch does.
- [ ] **Step 4:** The tests and the full suite pass.
- [ ] **Step 5: Commit** `feat(desktop): timing: HTDemucs' STFT and iSTFT`

---

### Task 2: `demucs`: the vocals of a song

**Files:**
- Create: `desktop/src/timing/demucs.rs`
- Modify: `desktop/src/timing/mod.rs`

**Interfaces:**
- Consumes: Task 1.
- Produces:
  - `pub const RATE: usize = 44_100`, `pub const SEGMENT: usize = 343_980`
  - `pub trait Net { fn run(&mut self, mix: &[f32], mag: &[f32]) -> Result<(Vec<f32>, Vec<f32>), String>; }`: flat row-major tensors with the shapes above; returns `(spec, wave)`
  - `pub struct Demucs`, which implements `Net` with `ort` (load like `Mms::load`, telemetry off)
  - `pub fn vocals(net: &mut dyn Net, left: &[f32], right: &[f32]) -> Result<(Vec<f32>, Vec<f32>), String>`: 44.1 kHz stereo in, the vocals stem out, the same length
  - `pub fn stereo_44k(path: &Path) -> Result<(Vec<f32>, Vec<f32>), String>`: decode, a mono song to both channels, resample. Refuses songs over 15 minutes.

- [ ] **Step 1: Write the failing tests** with a fake `Net` that puts `mag` in source 3's `spec` and zeros in
  `wave`, so that the vocals should equal the mix:
  - `a_fake_net_gives_the_mix_back`: noise of 900 000 samples per channel (not a whole number of segments) comes
    back within 1e-3 everywhere, ends included.
  - `the_waveform_part_adds`: a fake that also puts `mix` in source 3's `wave` gives back twice the mix.
  - `silence_stays_silent`: zeros of 100 000 samples give zeros, with no NaN.
  - `segments_overlap_by_a_quarter`: the fake records each call's mix. Over 900 000 samples there are
    `ceil((900000 − 343980) / 257985) + 1` calls, and the second call's first sample is input sample 257 985
    (standardized).
- [ ] **Step 2:** The tests fail.
- [ ] **Step 3: Implement:**
  - standardize by the mono mix;
  - per segment at offset `k·257985`, zero-padded to `SEGMENT`:
    - the channel `spec`s go into `mag` in cac order, then `net.run`;
    - vocals = `wave[3]` + `ispec` of `spec[3]`'s complex channels;
    - weighted with the triangle `1..=171990, 171990..=1` scaled to a maximum of 1;
  - accumulate the weighted sum and the weights; divide; unstandardize.
- [ ] **Step 4:** The tests and the full suite pass.
- [ ] **Step 5: Commit** `feat(desktop): timing: separate the vocals with HTDemucs`

---

### Task 3: Time against the vocals

**Files:**
- Modify:
  - `desktop/src/timing/mod.rs`: `ensure_models` also fetches `htdemucs.onnx` (pinned size and SHA-256, as the
    others), and `time_lines` takes `demucs: Option<&mut Demucs>`;
  - `desktop/src/timing/audio.rs`: a resampler shared with `audio16k`, which is no longer test-only.

**Interfaces:**
- Produces:
  - `ensure_models(dir, progress) -> Result<Models { mms, vocab, demucs }, String>`
  - `time_lines(mms, demucs, romanizer, path, lines)`. With `demucs`, it calls `stereo_44k`, then `vocals`, then
    mono, then 16 kHz, then MMS. Without it, it works as before.

- [ ] **Step 1: Write the failing tests:**
  - `models_include_htdemucs`: the pinned list has three entries, with the size and hash above;
  - `vocals_go_to_16k_mono`: a 44.1 kHz stereo pair of 1 s becomes 16 000 ± 20 samples.
- [ ] **Step 2:** The tests fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** The tests and the full suite pass; clippy is clean.
- [ ] **Step 5: Commit** `feat(desktop): timing: align against the separated vocals`

---

### Task 4: Measurement again (gate)

- [ ] **Step 1:** Rerun the step-1 harness (`scratchpad/timing/measure.rs`, sample `scratchpad/timing/sample.json`,
  the same 30 songs) with separation on. Report:
  - lines within 0.5 s and within 1 s, overall and for the songs the confidence rule keeps;
  - the same by line confidence;
  - CPU seconds per song (separation, alignment);
  - the change against step 1, per song.
- [ ] **Step 2:** Add "## 8. Measurement, step 2 (separated vocals)" to the spec, with the numbers and the
  decision. Commit it.
- [ ] **Step 3: Gate.** **Go** to Task 5 of the timing plan when at least 70 % of lines are within 0.5 s overall,
  or when the confidence rule keeps at least two thirds of the songs at ≥ 80 % within 0.5 s. Set the thresholds
  in §3.4 from this run. Otherwise, or if separation costs more than 120 s per song, **stop and report** to the
  person with the numbers.
