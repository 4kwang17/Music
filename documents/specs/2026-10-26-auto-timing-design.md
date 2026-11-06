# Automatic lyrics timing: design

> **Removed** 2026-11-05: the app became a lightweight music player (no lyric timing on the PC; tap to sync stays). Kept as a record.

Status: the person approved all three parts ahead ("all approved"). The decisions below are the executor's
recommendations, from research on 2026-10-26.

Part 3 of 3 of "plain lyrics that follow the song":

1. Tap to sync (done).
2. NetEase (done).
3. **Automatic timing on this PC** (this spec).

## 1. Goal

Turn plain lyrics into synced ones without the person tapping, entirely on the PC, using the known text and
the song's audio. Targets:

- songs with plain lyrics that LRCLIB and NetEase have no synced version of;
- lyrics the person pasted;
- the Sync… step, where it is a starting point the person can correct by re-tapping.

### Research summary

The approach is **CTC forced alignment**:

- A speech model trained on 1,100+ languages (MMS, wav2vec2) gives every 20 ms frame of audio a probability for
  each letter.
- The lyrics are romanized into letters.
- A Viterbi path through the frames places every letter, and so every line, in time.

Placing known text is far more robust on singing than recognizing it (as Whisper does).

A free, non-commercial desktop app, PotLyrics, ships this pipeline as ONNX files, pinned at Hugging Face
`Mes51/potlyrics-align` commit `c30e0817def29f3689809105a268ead3450a17d9`:

| File | Size (bytes) | SHA-256 | License |
|---|---|---|---|
| `mms.onnx` (MMS_FA, int8, no final log-softmax) | 356 188 094 | `63937a0b…a2421` (full value in §3.2) | CC-BY-NC 4.0 |
| `mms_vocab.json` (blank `-`, 26 letters, `'`, `*`) | 179 | `237adeef…d1fa` | CC-BY-NC 4.0 |
| `htdemucs.onnx` (vocal separation, inner network, int8) | 85 126 406 | `bcb958a7…216e` | MIT |

PotLyrics measures, with separation: median error 67 ms per character, and 82 % of characters within 200 ms, on
one J-pop song. It takes about 100–130 s per 4-minute song on 8 CPU threads. Separating the vocals first is
strongly helpful in published comparisons, but it is the costliest and most intricate stage. It is therefore
built second, and only if the measurements in §5 call for it.

**The library is its own test set.** 307 songs already have synced lyrics from LRCLIB or NetEase. Removing their
times, timing them automatically and comparing gives the real accuracy on this person's music (Japanese,
Korean, English, Vocaloid).

## 2. What the person sees

### 2.1 Settings → Lyrics

A switch: **Time plain lyrics on this PC**, off by default.

- Help text: "Times lyrics that have no timing by listening to the song, on this PC. Needs a one-time download of
  about 360 MB. Uses the MMS speech model (Meta, CC-BY-NC 4.0: personal use only)."
- Turning it on downloads the models (the same flow and progress line as the character-pictures model), then
  works through the songs whose lyrics are plain, one at a time, in the background.
- A progress line under it: "Timed 12 of 41 songs" / "Timed all songs" / "Couldn't download the timing models".

### 2.2 In the lyrics tab

A song timed this way shows synced, with the credit "Timed on this PC". A song whose timing wasn't confident
enough (§3.4) stays plain.

### 2.3 Find lyrics… → Sync…

A **Time automatically** button beside Tap and Undo. It times the step's lines now (with the models downloaded
first if needed) and fills in every line's time. The person can then re-tap any line and Save, as today. While
it runs, the button says "Timing…" and taps are disabled. When it isn't confident, it says "Couldn't time these
lyrics confidently" and leaves the taps as they were.

## 3. How it works

### 3.1 Pipeline

1. **Audio:** decode the song (`core`'s decoder), mix to mono, and resample to 16 kHz with a proper resampler
   (`rubato`, pure Rust).
2. **(Step 2 only) Vocals:** HTDemucs on 44.1 kHz stereo, with the STFT/iSTFT in Rust (`rustfft`); the vocals
   stem, then mono at 16 kHz.
3. **Text into tokens:** each line is normalized and romanized into the MMS alphabet (a–z and `'`):
   - **English and other Latin script:** lower case; accents removed (NFKD); digits spelled out digit by digit;
     anything outside the alphabet dropped.
   - **Korean:** each Hangul syllable split into its jamo, then romanized by Revised Romanization (a table).
   - **Japanese:** `lindera` with its embedded IPADIC dictionary for readings (kanji to katakana), then kana to
     Hepburn romaji (a table). A word without a reading is romanized per kana, or dropped if it has none.
   - A line with no tokens left (`♪`, `(…)` only) gets no time of its own: it takes the time of the line after it.
4. **Emissions:** `mms.onnx` on the 16 kHz audio, in 30 s windows overlapping by 2 s, each window normalized to
   zero mean and unit variance. For each 20 ms frame:
   - the logits get a `*` column of 0;
   - then a log-softmax is applied.

   Overlapping frames take the window whose centre is nearer.
5. **Alignment:** a Viterbi forced alignment over all frames and all tokens of the song: blank between letters,
   and a `*` (any sound) token between lines and at both ends, so music between lines is absorbed. Backpointers
   take 1 byte per cell. A line's time is the first frame of its first letter × 20 ms.
6. **Confidence:** for each line, the mean log-probability of its letters on the path. A song's result is kept only
   when (§3.4 thresholds):
   - at least 85 % of its timed lines are above the line threshold;
   - and no more than 10 % of the lines are squeezed below 0.3 s each.

### 3.2 Models

All files are downloaded with `model::ensure_model` into the cache folder's `models/` (as the cutout model).
URL: `https://huggingface.co/Mes51/potlyrics-align/resolve/c30e0817def29f3689809105a268ead3450a17d9/<file>`.

| File | Size | SHA-256 |
|---|---|---|
| `mms.onnx` | 356188094 | `63937a0ba6b7bd1e3145b4b13696491a08855ec8f67b61465a22a8866aaa2421` |
| `mms_vocab.json` | 179 | `237adeefdbf28ffa58e144642b9393cc6db4bb770839a46611b852e19c43d1fa` |
| `htdemucs.onnx` (step 2) | 85126406 | `bcb958a7d78ee82a393cc7de7c97e2a48788c0366905a8094ec335101130216e` |

The app reads `mms_vocab.json`'s `labels` instead of hard-coding the order.

### 3.3 Where results go

- Stored in the lyrics cache as synced, with the new source `Source::Timed`. They are not pinned, so a later
  NetEase or LRCLIB synced result doesn't replace them either: synced entries aren't re-checked, as now.
- The timing pass takes songs whose cached lyrics are plain, from any source (LRCLIB, NetEase, File, or Own
  plain), one at a time, in library order, only while the switch is on. Each song is timed once; a song that
  failed the confidence check is not tried again until its lyrics change.
- An entry records that it was tried: `timing: Option<TimingTry>`, `{ ok: bool, at_ms }`, with serde default
  `None`.
- Own plain lyrics stay pinned and become pinned synced lyrics. File lyrics are never written back to the file.

### 3.4 Thresholds and measurement

The thresholds (line confidence, the share of confident lines, the squeeze rule) are set from the measurement
run in §5, not guessed. Starting values: line threshold −1.5 nats per letter, 85 %, 10 %.

### 3.5 Units

| Unit | File | Purpose |
|---|---|---|
| `romanize` | `desktop/src/timing/romanize.rs` | Pure: a line → MMS tokens, for each script (§3.1 step 3) |
| `align` | `desktop/src/timing/align.rs` | Pure: log-probabilities [frames × labels] and the token lines → each line's first frame and confidence (Viterbi with `*` and blank) |
| `emissions` | `desktop/src/timing/mms.rs` | `ort` session for `mms.onnx`: 16 kHz samples → log-probabilities (windows, `*` column, log-softmax) |
| `audio` | `desktop/src/timing/audio.rs` | Decode → mono → 16 kHz (`rubato`) |
| `timer` | `desktop/src/timing/mod.rs` | Glue: models, a background worker (one song at a time), the confidence rule, results into the cache |
| Commands | `commands.rs` | `set_lyrics_timing(on)`, `time_lyrics(track_id, lines)` (Sync…), events `timing-progress`, `timing-model` |
| UI | `settings.js`, `findlyrics.js`, `lyrics.js`, `index.html` | §2 |

## 4. Errors

| Situation | Result |
|---|---|
| The download fails | "Couldn't download the timing models" under the switch; retried when the switch is turned on again |
| The audio can't be decoded | That song is marked tried and not ok |
| Timing takes longer than 5 minutes for a song | Stopped; tried, not ok |
| The switch is turned off mid-song | The current song finishes or is abandoned; no new songs |
| Running out of memory | Not expected with 30 s windows: at most about 12k frames × about 3k tokens of 1-byte backpointers (about 36 MB) |

## 5. Testing and measurement

- **Unit tests:**
  - `romanize` examples: `雪国` → `yukiguni`; `고래야` → `goraeya`; `Love is War!` → `loveiswar`; `♪` → none;
    `10 years` → `onezeroyears`;
  - `align` on synthetic log-probabilities whose best path is known (two lines with music between them);
  - window stitching on synthetic emissions;
  - the confidence rule.
- **Measurement run** (by hand, with nothing written to the person's cache):
  - **Sample:** 30 songs with synced lyrics from LRCLIB or NetEase: 10 Japanese, 10 Korean, 10 English. A third
    are Vocaloid.
  - **Method:** time them from their text alone.
  - **Report:**
    - per song: the share of lines within 0.5 s and within 1 s, the median error, the time taken, and whether
      the confidence rule would keep it;
    - overall, the same.
  - **Decision:** if fewer than 70 % of lines land within 0.5 s overall on the mix, build step 2 (HTDemucs) and
    measure again. The thresholds in §3.4 are set from this run so that kept songs are at least 80 % within 0.5 s.
- **UI:** the switch, download progress, Time automatically in Sync…, and the credit, with the mock.

## 6. Risks

- **Lyrics that don't match what's sung:** a chorus written once, ad-libs left out. The `*` tokens absorb some of
  this; the confidence rule refuses the rest.
- **Vocaloid voices:** untested in the literature; the measurement run includes them.
- **Wrong kanji readings:** the alignment tolerates a few wrong letters.
- **License:** the MMS weights are CC-BY-NC 4.0: fine for this personal player, said in the switch's help text.
- **CPU time:** about 1–2 minutes per song in the background. The worker runs at a low priority, one song at a
  time.
- **Binary size:** the embedded IPADIC dictionary adds tens of MB to the app. Measured in the plan; if it is too
  much, Japanese falls back to per-kana romanization (kanji dropped).

## 7. Measurement, 2026-10-26 (step 1: the full mix, no separation)

Sample: 30 songs that already had synced lyrics (10 Japanese, 3 of them Vocaloid; 10 Korean; 10 in Latin script),
1,373 lines. CPU time was 16–49 s per song, about 34 s on average, with half the cores.

| | Within 0.5 s | Within 1 s |
|---|---|---|
| All lines | 59 % | 73 % |
| All lines, shifted −250 ms | 62 % | — |
| Songs with a mean line confidence ≥ −2.4 (15 of 30), shifted −250 ms | 81 % | 91 % |

What the numbers say:

- **By line confidence,** the share within 0.5 s is:

  | Line confidence | Within 0.5 s |
  |---|---|
  | ≥ −1.5 | 80–90 % |
  | −3 to −1.5 | 63–75 % |
  | below −3 | 38 % |

  So the confidence separates good timing from bad.
- **Most misses are songs that sound unlike their text:**
  - an electronic track with processed vocals (`The Thrill`, 0 %);
  - dense mixes;
  - two references that are themselves wrong: `Yu, Sansan`'s lyrics are a translation (36 s off), and `Uchu Yuei` is off by 10 s throughout.
- **Errors lean late,** with a median of about +250 ms (lines are written slightly before the voice starts), but a fixed
  shift barely helps.

Decision under §5: below 70 % overall, so step 1 alone is not enough to time the whole library. Two ways on:

- **Step 2 (recommended):** HTDemucs vocal separation before MMS (`htdemucs.onnx`, 85 MB, MIT). It is the stage the
  published comparisons and PotLyrics credit for most of the accuracy. Expect about +40–70 s of CPU per song. Then
  measure again on the same 30 songs.
- **Ship step 1 gated:** keep only songs with a mean confidence ≥ −2.4 and shift −250 ms. That times about half the
  songs at 81 % within 0.5 s; the rest stay plain.

## 8. Measurement, 2026-10-26 (step 2: separated vocals)

The same 30 songs and 1,373 lines, with HTDemucs separating the vocals first. CPU time was about 63 s per song
on average (99 s at most), against 34 s for the mix alone, with half the cores.

| | Mix (step 1) | Separated vocals (step 2) |
|---|---|---|
| All lines within 0.5 s | 59 % | 63 % |
| All lines within 1 s | 73 % | 76 % |
| All lines, shifted −250 ms, within 0.5 s | 62 % | 66 % |
| Songs with a mean confidence ≥ −2.4, shifted −250 ms | 15 of 30, 81 % | 14 of 30, 81 % (92 % within 1 s) |
| Lines with a confidence ≥ −1.5 | 219, 83 % | 405, 81 % |

What changed:

- **Biggest gains:**
  - `Uchu Yuei` went from 15 % to 100 %. Its reference is right after all; the mix had misled the aligner.
  - `물 만난 물고기` went from 49 % to 77 %, `Snake` from 84 % to 97 %, `Unknown Planet` from 81 % to 96 % and
    `Loyal` from 34 % to 52 %.
- **No change:** `The Thrill` (0 %) and `Yu, Sansan` (its reference is a translation) stay at nothing.
- **Gated songs:** the share of the songs the rule keeps barely moves. Separation mostly helps songs the rule
  already refused or already kept.
- **Song rules:** no song-level rule (mean, median or share of confident lines) keeps two thirds of the songs at
  80 % within 0.5 s. At 20 songs kept, it is 76–77 %.

Decision under the step-2 plan's gate: **not met** (63 % overall < 70 %; no rule keeps 20 songs at ≥ 80 %).
Stopped and reported to the person.
