# Recognizing songs without lyrics (Shazam): design

> **Removed** 2026-11-05: the app became a lightweight music player (no Shazam). Kept as a record.

Status: agreed in conversation on 2026-10-26 ("approved"; the repo is private, so the GPL-3.0 note below is
acceptable); this spec awaits review.

## 1. Goal

Find lyrics for songs whose names don't say what they are, by recognizing the audio. On 2026-10-26, 82 library
songs had no lyrics:

- **54 video rips**, mostly MMD dance videos and PVs titled after the video. Many use known K-pop or J-pop songs,
  for example `【MMD/ぶいすぽ】ITZY | LOCO`, `【Blue Archive MMD】… 【Queencard】` and `MMD ロシデレ | LE SSERAFIM |
  Smart`.
- **28 others**: translated titles, live versions, and songs that aren't on LRCLIB or NetEase.

Shazam recognizes a few seconds of audio anywhere in a song, also when the song is cut or sped up. It reports where
in the original the snippet is. It has no public API: the app uses the endpoint that the open-source SongRec
(GPL-3.0) uses, with the same audio fingerprint ("signature") computed on the PC. Only the fingerprint is sent,
never the audio.

## 2. What the person sees

- **Settings → Lyrics:** a switch **Recognize songs without lyrics (Shazam)**, on by default (the person asked for
  the feature). Help text: "A fingerprint of a few seconds of each song without lyrics is sent to Shazam to learn
  its name; the audio stays on this PC." It is disabled while "Look up lyrics online" is off.
- **In the background:** each song still without lyrics after the lookups is recognized once. It then gets lyrics
  under its recognized name when LRCLIB or NetEase has them.
- **The lyrics tab:** for such a song, the credit gains the match, for example "Lyrics: NetEase · recognized as LOCO
  — ITZY", so a wrong match is visible.
- **Find lyrics…:** the recognized name is the first "Also try" button.
- **Never changed:** tags and file names.

## 3. How it works

### 3.1 Recognizing a song

1. **Audio:** decode the song, mix it to mono, and resample it to 16 kHz. This reuses `timing::audio::samples_16k`,
   which is moved from the unmerged `auto-timing` branch into `desktop/src/audio16k.rs` together with its `rubato`
   dependency.
2. **Snippets:** 3 of 10 s each, centred at 25 %, 50 % and 75 % of the song. A song under 20 s gets one, from its
   middle.
3. **Fingerprint:** Shazam's signature of each snippet, `recognize/signature.rs`, following SongRec's
   `signature_generator`:
   - an FFT of 2048 samples every 128 samples, with a Hanning window;
   - spectral peaks found in 4 frequency bands;
   - the peaks encoded in Shazam's binary format: header, CRC32, then base64 in a `data:audio/vnd.shazam.sig;base64,`
     URI.
4. **Request:** `POST https://amp.shazam.com/discovery/v5/en/US/android/-/tag/<uuid>/<uuid>`, with SongRec's JSON
   body (the signature URI, its length in ms, a timestamp and the time zone) and a mobile user agent. At most
   **3 requests per song**, at least 2 s apart, one song at a time. The answer's `track.title`, `track.subtitle` (the
   artist) and `matches[0].offset` (the snippet's position in the original, in seconds) are kept.
5. **The song's name:** the title and artist that at least 2 of the snippets agree on, or the only one recognized.
   When the snippets disagree, the song counts as not recognized.

### 3.2 Lyrics under the recognized name

The lookup (`find`, as for any song) runs with the recognized title and artist in place of the tags. LRCLIB goes
first, then NetEase. The rules and request budgets are the existing ones. The song's own length is used only when
the times line up (below); otherwise the length check is off, since rips are often cut.

**Fitting synced lyrics to the file.** Each recognized snippet gives a pair (time in the file, time in the
original). With 2 or 3 pairs:

- Fit `original = a × file + b` by least squares.
- **When every pair is within 0.5 s of the line and `a` is between 0.85 and 1.15** (speed changes up to 15 %):
  convert each lyric time with `file = (original − b) / a`. Drop lines that fall before 0 or after the song's end.
  The lyrics are stored as synced.
- **Otherwise** (one pair, pairs that don't fit, or a cut or remix): store them as plain.

### 3.3 When and how often

- **Which songs:** the recognition pass takes songs whose cache entry is "none", unpinned, with no `recognized`
  marker. It runs only while both switches are on.
- **The marker:** `recognized: Option<Recognition { title, artist, at_ms, pairs }>` on the cache entry, with serde
  default `None`. "Not recognized" is stored too (`title: None`), so nothing is sent again for 30 days.
- **After recognizing:** the song's lyrics come from the lookup above, and the credit shows the recognized name.
- Settings shows progress: "Recognized 31 of 54 songs".

### 3.4 Units

| Unit | File | Purpose |
|---|---|---|
| `audio16k` | `desktop/src/audio16k.rs` | Moved from the timing branch: decode, mono, 16 kHz |
| `signature` | `desktop/src/recognize/signature.rs` | Pure: samples → Shazam signature bytes and URI |
| `shazam` | `desktop/src/recognize/shazam.rs` | Client: one request per snippet; pacing; busy/blocked treated as "not recognized" |
| `fit` | `desktop/src/recognize/fit.rs` | Pure: pairs → `Option<(a, b)>`; lyrics mapped or plain |
| The recognition pass | `desktop/src/recognize/mod.rs` | One song at a time; marker; `find` with the recognized names |
| Cache | `cache.rs` | `Entry.recognized` |
| Setting, UI | `settings.rs`, `commands.rs`, `settings.js`, `lyrics.js`, `findlyrics.js` | §2 |

## 4. Errors

| Situation | Result |
|---|---|
| Shazam unreachable, blocked or answering in a new shape | That song isn't marked; the pass pauses 10 minutes, doubling up to 6 hours. LRCLIB and NetEase are unaffected |
| No match for any snippet | "Not recognized", retried after 30 days |
| A recognized song with no lyrics anywhere | Stays without lyrics; the recognized name shows in Find lyrics… |

## 5. Testing

- **`signature`:**
  - a synthetic tone (a 1 kHz sine for 10 s) produces a deterministic signature: its header fields (sample rate,
    peak counts), a valid CRC32, and the base64 URI prefix;
  - silence gives no peaks.
- **`shazam`** (fake server): the request body's shape, and the answer parsed into title, artist and offset; no match
  and HTTP 429 are handled.
- **`fit`:**
  - three pairs on a line with `a = 1.1` map the times;
  - a pair off the line, or one pair alone, gives plain;
  - lines outside the file are dropped.
- **The pass:** with a fake recognizer, songs are marked, recognized names are used for `find`, and "not
  recognized" is not retried within 30 days.
- **Live check before the rest is built:** recognize 10 of the person's video rips and 5 normal songs with known
  names. Report the recognized names, the pairs, and whether the fit holds. If fewer than half the rips are
  recognized, stop and report.

## 6. Risks

- **Unofficial API:** Shazam may change or block it at any time. Then the pass finds nothing and backs off; nothing
  else is affected.
- **Licence:** the signature follows SongRec (GPL-3.0). That is acceptable for this private, personal app; it
  would matter if the app were ever published.
- **Wrong matches:** a snippet recognized as another song (covers, remixes). The 2-of-3 agreement and the visible
  credit limit and expose them; Find lyrics… corrects them.
