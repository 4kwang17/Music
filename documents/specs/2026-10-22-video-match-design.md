# Match videos: a YouTube download's video on the song you already have: design

> **Removed** 2026-10-26 (Match videos), then every video feature on 2026-11-05. Kept as a record.

Status: agreed in conversation on 2026-10-22 (three sections, each "approved"). Choices made: videos come
from **YouTube tab downloads only**; after a match the **YouTube audio goes** (it's a duplicate) "but the
track should match well"; matching is **two steps, names then sound**; a **different recording** of the
same song may take the video, but is never ticked for the person.

## 1. Goal

Today a song gets a video only when it's downloaded from the YouTube tab: `<stem>.opus` (or `.m4a`) with
`<stem>.video.webm|mp4` beside it. When the person already owns that song (TIDAL FLAC, an mp3, …) they
end up with two copies, and only the YouTube one has the video.

**Match videos…** in Settings finds, for each YouTube download with a video, the song in the library it
belongs to, shows the suggestions for review, and on **Match** gives the video to that song and removes
the YouTube copy of the audio.

The real case that shaped the design (checked 2026-10-22):

| | YouTube download | The person's copy |
|---|---|---|
| File | `music/YouTube/ヨルシカ n-buna Official/ヨルシカ - 忘れてください（OFFICIAL VIDEO） [J_DE2d1F9wU].opus` + `.video.mp4` | `music/Yorushika - LIVE/忘れてください.mp3` |
| Tags | none (title comes from the file name) | title 忘れてください, artist Yorushika, album ヨルシカ - LIVE 2024「前世」 |
| Length | 227.06 s | 224.00 s |
| Recording | studio, music video | live |

Names don't line up (ヨルシカ vs Yorushika; many of the person's Yorushika songs have Korean titles), and a
correct song can still be a different recording whose video won't be in sync.

## 2. What the person sees

### 2.1 Settings

In **Appearance**, under *Show videos*, a row that appears only while at least one YouTube download with a
video exists (or a link exists):

```
Match videos                                              [Match videos…]
3 YouTube videos could belong to songs you already have.
```

With none left to match but links present: "All YouTube videos are matched." (the button still opens the
dialog, for Unmatch).

### 2.2 The Match videos dialog

Modelled on Find genres: it starts comparing as it opens, works in the background, and can be closed at
any time (closing stops the run; nothing is saved).

```
Match videos
Comparing 2 of 3…                                                     ▓▓▓▓▓▓░░░
☑ [thumb] Yorushika - Haru (MV)            → Haru · Yorushika · Plagiarism · 4:24
          ✅ Same recording · video starts 3.1 s earlier          [Choose song…]
☐ [thumb] ヨルシカ - 忘れてください（OFFICIAL VIDEO） → 忘れてください · Yorushika · LIVE 2024 · 3:44
          ⚠ Same song, other version · the video may be out of sync [Choose song…]
☐ [thumb] Kessoku Band - Seishun Complex   → No match found       [Choose song…]
── Matched ───────────────────────────────────────────────────────────────
  [thumb] Guitar, Loneliness and Blue Planet → kessoku band · 3:48       [Unmatch]
The YouTube copy of each matched song's audio goes to the Recycle Bin.
                                                      [Cancel]  [Match (1)]
```

- One row per unmatched video (§4): its thumbnail (the `.jpg` beside it, if any) and title → the suggested song (title, artist, album, length) and a verdict:
  - **Same recording**: ticked; shows the offset ("video starts 3.1 s earlier" / "later" / "in sync"
    under 0.1 s).
  - **Same song, other version**: not ticked; "the video may be out of sync".
  - **No match found**: not ticked and can't be ticked until a song is chosen.
- **Choose song…** opens a picker (search box over the library the window already has; YouTube
  downloads and songs that already have a video aren't offered). Choosing compares that pair at once and
  updates the row's verdict and offset; the row is ticked only if the verdict is *same recording*, but
  the person may tick any row that has a song.
- While a row is still waiting to be compared it shows "Waiting…" and can't be ticked.
- **Match (n)** counts ticked rows; it's disabled at 0. After it runs the dialog shows the report
  ("2 matched", plus each failure and its reason) and the rows that remain.
- **Matched** lists the existing links; **Unmatch** removes one at once.

## 3. Where a match lives

`video-links.json` in the app's config folder (beside `settings.json`):

```json
{ "version": 1, "links": [
  { "song": "C:\\…\\music\\Yorushika - LIVE\\忘れてください.mp3",
    "video": "C:\\…\\music\\YouTube\\ヨルシカ n-buna Official\\ヨルシカ - 忘れてください（OFFICIAL VIDEO） [J_DE2d1F9wU].video.mp4",
    "offsetMs": 3100 } ] }
```

- Absolute paths. Written atomically (`.tmp` then rename), like `jobs.json`.
- The video file **stays where it is** in `music/YouTube/<channel>/`. Nothing is written into the person's
  album folders: the TIDAL Downloader manages those and treats `.mp4` as audio, so a video placed there
  could be moved as a "stray" file. No song file is changed.
- After every scan the links set `track.video` (and the offset) for their songs. A link whose song or
  video no longer exists is ignored, and dropped the next time the file is saved. A file that can't be
  read or parsed counts as no links (and is left as it is until the next save); nothing is ever deleted
  because of it.
- Once its audio is gone, a matched video has no song beside it, so the scan sees it as neither a song nor
  a song's video; only its link shows it.
- `offsetMs` = the video's time at the song's start: video time = song time + offset. Positive when the
  video has an intro the song doesn't.
- The YouTube tab counts a matched video's id (`[<id>]` in the video's file name) as **In library**, so it
  doesn't offer to download it again.

## 4. How a match is found

Runs only from the dialog, on a background thread, one video at a time. A new run stops the previous one
(the Find genres run pattern).

**Videos**, identified by the video file's path (not a track id, since an unmatched video may have no
audio left):

- library tracks with a YouTube id and a video beside them (`track.video` from the sidecar, not a link);
- and **unmatched videos**: `*.video.webm|mp4` files under `music/YouTube/` with no audio beside them and
  no link, whose audio fingerprint was kept when they were matched (§5). Their title comes from the
  file name; their length from the kept fingerprint. Without a kept fingerprint they aren't listed.

**Candidates for a video**: library tracks that aren't YouTube downloads, don't already have a video
(sidecar or link), and whose length fits: song length ∈ [video length − 90 s, video length + 15 s]
(music videos often add an intro or outro). Lengths come from the tags (`duration_ms`); a song without a
length is a candidate.

### 4.1 Step 1: names and length rank the candidates

No decoding. The YouTube title is the track's title (file stem without ` [<id>]` when untagged), cleaned:

1. Unicode NFKC (full-width `（）` become `()`), lower case.
2. Split off an `Artist - ` / `Artist – ` prefix (the naming.rs rule) as an extra artist hint; the channel
   (folder name, without ` - Topic` / ` Official`) is another.
3. Drop bracketed parts — `()`, `[]`, `【】`, `「」` — whose text contains a noise word: *official, video,
   mv, m/v, pv, music video, lyric, lyrics, audio, visualizer, 4k, hd, hq, full, ver.* Other bracketed
   parts (e.g. "(feat. …)") stay.
4. Remove punctuation; collapse spaces.

Score per candidate = title similarity (word overlap and character-bigram Dice, the higher; CJK compared
by characters) × 3 + artist similarity (best of the hints against artist / album artist) + length
closeness (1 at equal length, 0 at the edge of the window). **The score only orders the comparisons in
step 2; it never decides a match.**

### 4.2 Step 2: the sound decides

**Fingerprint** (`core/src/fingerprint.rs`, pure functions):

- Decode with the player's own decoders (`opus::open_source`, so Opus, FLAC, MP3, AAC/M4A, WAV, Vorbis),
  mix to mono, resample to 11 025 Hz (averaging).
- Every 0.1 s (hop 1 102 samples), a 4 096-sample Hann window → FFT (`rustfft`, pure Rust, MIT/Apache) →
  energy of bins 55 Hz–5 kHz folded into 12 pitch classes (chroma), L2-normalized, stored as `u8`
  (0–255). Frames quieter than a fixed floor are all-zero ("silent").
- About 30 KB for a four-minute song.

**Cache**: `fingerprints/` in the app's cache folder, one file per song named by a SHA-256 of its path,
holding its modification time, size and frames; reused while they match. A cache file that can't be read
is recomputed. Each song is decoded once; the first run pays for it (roughly 0.5–1 s per song, only for
songs inside a video's length window).

**Compare** (video audio V against song S):

- Cut V into 10-second pieces (100 frames), back to back, up to 30; skip pieces that are mostly silent.
- For each piece find the offset (in frames, video time − song time, from −30 s to +90 s, limited to where
  the piece overlaps S) with the highest mean cosine similarity of its frames against S's frames; record
  that score and offset.
- **Same recording**: at least 60 % of the pieces score ≥ 0.85 and lie within ±2 frames (±0.2 s) of their
  median offset. `offsetMs` = that median × 100.
- **Other version**: otherwise, if the median piece score ≥ 0.60.
- **No match**: otherwise.
- These thresholds are starting values, to be tuned during implementation on real audio (§7); the tuned
  values go in the code with a comment saying what they were tuned on.

**Order**: candidates are compared highest name score first. Comparing stops at the first *same
recording*. Otherwise the suggestion is the *other version* with the best median score, else *no match*.
If there are no candidates at all, the row is *no match* without decoding anything.

Choosing a song by hand (`compare_video`) runs the same comparison for that one pair.

## 5. Applying a match

`apply_video_matches` takes the ticked rows (video track, song track, offset) and, for each, in this
order:

1. If the YouTube copy is the song playing, release its file through the engine's existing rewrite path
   (`rewrite_current`), so the music carries on.
2. Keep the YouTube audio's fingerprint: copy its cache file to `fingerprints/kept/` named by a SHA-256
   of the **video's** path (so an unmatched video can be compared again).
3. Send the YouTube audio file to the **Recycle Bin** (`trash` crate; on macOS the Trash). If it can't be
   moved (in use, permissions), **this row stops**: no link, no playlist change, the kept fingerprint is
   removed again, and the reason goes in the report. The thumbnail `.jpg` stays beside the video (the
   dialog shows it).
4. In **My Playlists** `.m3u8` files, lines pointing at the YouTube copy point at the person's song
   instead (through core/src/playlists.rs, writing only the playlists that change).
5. Add the link and save `video-links.json`. If saving fails, the row reports "Couldn't save the match"
   (the audio is already in the Recycle Bin and can be restored from there).

After all rows: one library refresh that doesn't stop playback (the same one downloads use), then the
report: `{ matched, failed: [{ title, reason }] }`.

**Unmatch** (`unmatch_video(song)`): removes the link, saves, refreshes the library. The video file stays
and, with its kept fingerprint, is listed again as an unmatched video; the audio is in the Recycle Bin.
A kept fingerprint is deleted when its video file no longer exists (checked at each run).

## 6. The player: videos with an offset

- `TrackDto` gains `videoOffsetMs` (0 for a sidecar video).
- `video.js`: the video follows **song position + offset**. `seekTarget(videoTime, positionMs, seeking,
  offsetMs = 0)`. When that time is before 0 the video waits on its first frame (paused at 0); past the
  video's end it rests on its last frame.
- Serving the video (`artwork://localhost/video/<track id>`) is unchanged: it already uses `track.video`.

## 7. Commands, code and tests

**Commands** (`commands.rs`):

| Command | Does |
|---|---|
| `video_match_summary()` | `{ unmatched, links: [{ songId, videoTitle, thumbnail }] }` for the Settings row and the Matched list |
| `start_video_match()` | starts a run; returns its id; emits `video-match` events `{ run, progress: {done,total} }` and `{ run, row: {video (path), title, thumbnail, song?, verdict, offsetMs?} }` |
| `compare_video(video, song)` | `{ verdict, offsetMs? }` for one chosen pair (video path, song id) |
| `apply_video_matches(rows)` | rows `{ video (path), song (id), offsetMs }`; the report of §5 |
| `unmatch_video(song)` | removes the link |

Song ids in these calls are checked against the current library generation, and video paths must be
under the library's `YouTube/` folder; anything else is an error ("The library changed; run Match videos
again").

**Code**:

- `core/src/fingerprint.rs`: decode → chroma frames; `compare(video, song) -> Verdict` (pure).
- `desktop/src/videomatch.rs`: videos and candidates, name cleanup and ranking, the fingerprint cache,
  runs, `video-links.json`, applying and unmatching.
- `desktop/src/backend.rs`: apply links after each scan; `TrackDto.video_offset_ms`.
- UI: `desktop/ui/js/videomatch.js` (the dialog), a row in `index.html` / `settings.js`, the offset in
  `video.js`, In library in `youtube.js`, mock commands in `ui-dev/mock-tauri.js`.

**Tests**:

- `fingerprint.rs`, on generated audio (testutil WAVs): a chord sequence against itself shifted by 3 s →
  same recording, offset 3.0 s ± 0.1; the same trimmed at both ends → same recording; a different
  sequence → no match; the same sequence at a 6 % slower tempo → other version; silence → no match.
- Name cleanup on real titles: `ヨルシカ - 忘れてください（OFFICIAL VIDEO）` → title "忘れてください", artist hint
  "ヨルシカ"; `Yorushika - Haru (MV)`; `【MV】…`; "(feat. X)" kept.
- Ranking: the right song is first for the real Yorushika case; length window edges.
- Links: round trip; missing song or video ignored and dropped on save; damaged file = no links and left
  untouched.
- Applying: the order of §5; a Recycle Bin failure leaves the audio, playlists and links untouched; the
  playlist line swap; the kept fingerprint; Unmatch, after which the video is listed again.
- UI tests with the mock: rows and verdicts, ticks, Choose song…, Match report, Unmatch, Settings row
  text, `seekTarget` with an offset (before 0, normal, past the end).
- **Real check**, on copies of the files in a temporary folder, never the person's own: the Yorushika MV
  audio vs the live mp3 must come out *other version*. For a *same recording* check, one official audio or
  MV of a song the person already owns is downloaded from the YouTube tab, **only after asking them**, and
  the thresholds are tuned on these pairs. The person's own YouTube audio is removed only if they run
  Match themselves.

## 8. Not included

- Videos from anywhere other than the YouTube tab (local video files).
- Matching automatically after each download (Settings only).
- Measuring the offset more finely than 0.1 s, or correcting tempo drift for other versions.
- Restoring audio from the Recycle Bin from inside the app.
