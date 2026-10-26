# Lyrics matching: design

Status: proposal agreed in conversation on 2026-10-26 ("approved"); this spec awaits review.

## 1. Goal

Find lyrics for songs whose tags don't match LRCLIB's names, and stop calling songs without vocals
"No lyrics found". Today 238 of 531 songs have no lyrics. The lookup (`lyrics::find`) tries the title and
artist only as tagged: `/api/get`, `/api/search`, then `/api/search` with one trailing suffix cut.

What the misses are (from the lyrics cache on 2026-10-26):

| Songs | Kind | Example |
|---|---|---|
| 59 | No vocals | Animenz `… [Piano]`, `… (Instrumental)` |
| 53 | Several artists in one tag | `Aqu3ra, Hatsune Miku` |
| 42 | Translated or romanized names, or not on LRCLIB | `Earth Sci.`, AKMU's 항해 |
| 28 | Live versions | `Distortion!! -We will B- Live version` |
| 28 | Video rips | MMD, PV |
| 17 | Numbered Korean titles | `10. 설국` (Yorushika) |
| 11 | YouTube files not scanned yet | |

Checked by hand against lrclib.net (2026-10-26):

| Query | Result |
|---|---|
| `Transparent Palette` / `Aqu3ra, Hatsune Miku` | nothing; with artist `Aqu3ra`: found, 180 s (the song's length) |
| `Snow Country` / `Yorushika` | nothing; `雪国` / `ヨルシカ` (both already in `aliases.json`): synced, 288 s (the song's length) |
| `Distortion!! -We will B- Live version` / `kessoku band` | nothing; `Distortion!!`: synced, one entry at 217 s (the live track's length) |
| `UIKOUSEN` / `Shigure Ui` | nothing (LRCLIB says "Ui Shigure"); free text `q=Shigure Ui UIKOUSEN`: found |
| `q=Aqu3ra Tokenai Natsu`, `q=Aqu3ra Six Feet Under` | synced, at the songs' lengths |
| `MTMTM (feat. Hatsune Miku)` / `Tak, Hatsune Miku` | synced today; cached as none on 2026-10-21 and not re-checked for 30 days |
| `고래` / `AKMU`, `악동뮤지션`, `q=AKMU 고래` | nothing: not on LRCLIB |

Expected outcome: lyrics for roughly 60–100 more songs (estimated from the sample, not measured), and the 59
songs without vocals shown as "Instrumental".

## 2. What the person sees

### 2.1 Lyrics tab and full view

No new states. More songs show lyrics. A song without vocals shows "Instrumental" (the existing state).
Lyrics taken from a version of a different length show as plain text with the existing "Not synced" note.

### 2.2 Find lyrics…

- **Also try** (new): a row of buttons under the fields, one per other way of naming the song (§3.2's
  queries, without the one already in the fields), written `title — artist`, e.g. `雪国 — ヨルシカ`,
  `Distortion!! — kessoku band`. Clicking one fills the fields and searches. The row is hidden when there
  are none.
- **Search** keeps searching by title and artist. When that finds nothing it also searches the free text
  `artist title` and shows those results instead (still sorted closest length first).
- **Your own lyrics…** (new, beside **No lyrics for this song**): switches the dialog's body to a text box
  ("Paste lyrics, or open a .lrc file") with **Open .lrc file…**. Text with LRC time stamps is kept as synced
  lyrics, other text as plain. **Use these** keeps them for the song, pinned like a chosen result; **Back to
  results** returns. Open .lrc file… picks a `.lrc` or `.txt` file and puts its text in the box (UTF-8, with or
  without a byte-order mark, or UTF-16 with one; any other file: "Couldn't read that file as text").
  Empty text keeps **Use these** disabled.

Lyrics added this way show no source credit.

### 2.3 Settings → Lyrics

A **Look again for songs without lyrics** button under the progress line, disabled while lookups are off.
Pressing it makes every unpinned "none" song be looked up again in the background, and says so beside the
button: "Looking again for 179 songs", or "No songs without lyrics". The progress line counts them as
unchecked until done.

## 3. How it works

### 3.1 Units

| Unit | File | Purpose |
|---|---|---|
| Text helpers `nfkc_lower`, `words_only`, `similarity` | `desktop/src/textmatch.rs` (new; moved out of `videomatch/names.rs`, which then uses them) | Comparing names written differently |
| `Names` | `desktop/src/lyrics/names.rs` (new) | Pure. A song's ways of being named: `clean_title`, `credited_artists`, `is_instrumental`, `queries` (§3.2) and `name_match` (§3.3) |
| `AliasBook` | `desktop/src/aliases.rs` | The aliases as the backend looks names up: a whole name (NFC, lower case, trimmed) → its row's names by language. Built from `aliases.json` at start and after every save |
| `find` | `desktop/src/lyrics/lrclib.rs` | The new lookup ladder (§3.2) and pick (§3.3); takes the `AliasBook` |
| `Entry.finder` | `desktop/src/lyrics/cache.rs` | Which version of the lookup produced an entry (§3.4) |
| Pass | `desktop/src/lyrics/pass.rs` | Holds the shared `AliasBook`; `look_again(paths)` |
| Commands | `desktop/src/commands.rs` | `lyrics_queries(track_id)`, `search_lyrics` free-text fallback, `own_lyrics(track_id, text)`, `pick_lyrics_file()`, `look_again_lyrics()`; `save_aliases` refreshes the `AliasBook` and re-checks (§3.4) |
| UI | `desktop/ui/js/findlyrics.js`, `settings.js`, `index.html`, `styles.css` | §2.2 and §2.3 |

`Lrclib::search` takes a `Query`: `Fields { title, artist: Option }` (`track_name`, `artist_name`) or
`Text(String)` (`q`).

### 3.2 Finding a song's lyrics

In order. Steps 1–3 send nothing. Each later step is one request (≥ 1 s apart, as today). A step whose query
was already sent for this song in this lookup is skipped. So a song costs at most **5 requests** the first
time and at most **3** when it's checked again (below). Most songs stop after 1–2. Requests are kept low on
purpose (LRCLIB is free and community-run): no step retries with more variants than these.

**Checked again:** when the song's current cache entry is "none" for the same file (the after-update,
alias-change, Look again and 30-day re-checks of §3.4), steps 4 and 5 are skipped, since they were sent for
these exact tags before.

1. **Lyrics in the file**: as today.
2. **No vocals** by title: `Instrumental`, source none, no request. The title, compared in lower case, has
   one of these as whole words: `instrumental`, `inst.`, `off vocal`, `karaoke`, `piano medley`,
   `soundtrack medley`. Or a bracketed part (`()`, `[]`, `【】`) holds `inst` or `piano`.
   Example: `Unravel - Tokyo Ghoul OP [Piano]` is instrumental; `Hikaru Nara` is not.
3. **Names** (pure, from the tags and the `AliasBook`):
   - *cleaned title*: the title with these cut, again and again until none applies, never down to nothing:
     a leading track number (1–3 digits, then `.` or `-`, then a space: `10. `, `03 - `); a trailing bracketed
     part (`()`, `[]`, `【】`, `（）`); a trailing ` -X- …` part (space, dash, text, dash); a trailing ` - …` part;
     a trailing ` feat. …` or ` ft. …` outside brackets. Examples: `10. 설국` → `설국`;
     `Distortion!! -We will B- Live version` → `Distortion!!`; `MTMTM (feat. Hatsune Miku)` → `MTMTM`;
     `Himegoto*CriSisters (TV Size Ver.)` → `Himegoto*CriSisters`; `逆さ月 (Reverse Moon)` → `逆さ月`;
     `Stay Alive - Rie Takahashi, Heart's Cry (Re:ZERO ENDING)` → `Stay Alive`.
   - *credited artists*: the artist tag split like the UI's `splitArtists` (`, `, ` & `, ` feat. `,
     ` ft. `, ` featuring `, not inside brackets). A name with a bracketed part also counts as its two halves:
     `AKMU (악동뮤지션)` → `AKMU`, `악동뮤지션`. The *first artist* is the first credited artist without its
     bracketed part.
   - *aliases*: for the cleaned title and the first artist, the other names in their alias row (whole-name
     match, as the UI shows names).
4. **`/api/get`** with the tags as written (album, length): as today, when the song has a length. Its
   answer is LRCLIB's own exact match, so it's used without §3.3's name check.
5. **Search, as tagged**: title and artist as written (as today).
6. **Search, cleaned**: cleaned title, first artist.
7. **Search, aliased** (one query): the first language of `jp`, `kr`, `en` in which the cleaned title has an
   alias, preferring one where the first artist also has one; else, when only the first artist has aliases,
   its first in that order. The title in that language (else the cleaned title) and the artist in that
   language (else the first artist). `10. 설국` / `Yorushika` → `雪国` / `ヨルシカ`.
8. **Free text**: `q` = `first artist` + space + `cleaned title`.

The ladder stops at the first step whose results hold a *good* pick (§3.3). Otherwise, after the last step,
the best *off-length* pick seen is used, with its lyrics as plain text. Nothing: `None`.

`lyrics_queries(track_id)` returns steps 5–8's queries as `{ title, artist }` (step 8 as the cleaned title and
the first artist). Find lyrics… shows them under **Also try**.

### 3.3 Picking a result

For each result, compared after `nfkc_lower` and `words_only` and with `similarity`:

- *title match*: the best similarity between the result's title (and its cleaned title) and the song's
  title, cleaned title and title aliases;
- *artist match*: the best similarity between any of the result's credited artists and any of the song's
  credited artists, the first artist and its aliases;
- *length gap*: as today (unknown song length: 0; unknown result length: infinite).

A result without lyrics never counts. Otherwise:

- **Good**: length gap ≤ 3 s and (title match ≥ 0.5 or artist match ≥ 0.5).
- **Off-length**: not good, title match ≥ 0.8 and artist match ≥ 0.5.

Among good picks: synced first, then the smallest length gap (as today). Among off-length picks: the smallest
gap. An off-length pick's lyrics are stored as `Plain` (synced lines joined, time stamps dropped), source
`Lrclib(id)`.

The name check also applies to step 5, which today has none. Lyrics already found are never re-checked
(§3.4), so found songs are not affected.

### 3.4 Looking again

- **After this update.** `Entry` gains `finder: u32` (serde default 0, so existing entries read as 0).
  `FINDER_VERSION = 2` is written with every automatic result. A "none" entry, not pinned, with
  `finder < FINDER_VERSION` needs a check, so all 238 are looked up once more in the background. Found,
  instrumental and pinned entries are not.
- **After an alias change.** `save_aliases` compares the old and new rows. Every name in a row that was
  added, removed or changed is a *touched name*. Unpinned "none" songs whose cleaned title or any credited
  artist, or title as tagged, is a touched name (whole-name, NFC lower case) are put back for a check,
  prioritized.
- **Look again** (Settings): every unpinned "none" song, in library order.
- "Put back for a check" sets the entry's `checked_at_ms` to 0 (kept otherwise; it still shows "No lyrics
  found" until the new answer). The pass's pending count and progress include them, and the pass wakes.
- The 30-day re-check of "none" stays.

### 3.5 Commands

| Command | Does |
|---|---|
| `get_lyrics(track_id)` | As today, with the `AliasBook` passed to `find` |
| `lyrics_queries(track_id) -> Vec<{ title, artist }>` | §3.2's queries for the song |
| `search_lyrics(title, artist, duration_ms)` | As today. When the result is empty and `artist` isn't empty, also `q = artist + " " + title` |
| `own_lyrics(track_id, text) -> LyricsDto` | `parse_lrc(text)`; `None` (blank text) is refused ("Add some lyrics first"). Stored pinned with `Source::Own`; emits `lyrics-changed` |
| `pick_lyrics_file() -> Option<String>` | A file picker (`.lrc`, `.txt`), parented to the window; the file's text decoded as §2.2 says, or that error |
| `look_again_lyrics() -> usize` | §3.4's Look again; returns how many songs |

`LyricsDto.source` gains `"own"`; the UI shows no credit for it. `Source` gains `Own` (serialized as
`"Own"`; caches written before this read as before).

## 4. Errors

| Situation | Result |
|---|---|
| A request in the ladder fails (network, 5xx after the retry) | The whole lookup fails as today: the song stays unchecked, the pass backs off; nothing from earlier steps is stored |
| LRCLIB answers busy often | Unchanged: one retry after 2 s, then back-off |
| `aliases.json` missing or damaged | `AliasBook` is empty; step 7 sends nothing |
| `.lrc` file unreadable or not text | "Couldn't read that file as text" in the dialog; the box keeps its text |
| `own_lyrics` with blank text | Refused; **Use these** is disabled for blank text anyway |

## 5. Testing

- **`lyrics/names.rs` (unit):** cleaned titles for every example in §3.2 plus `Uni` (unchanged),
  `Love is War` (unchanged), `【MMD】『Rollin'』by …【2160P】60fps` (unchanged: it doesn't end in a bracket); credited artists for
  `Aqu3ra, Hatsune Miku`, `Tak feat. Ui & Miku`, `AKMU (악동뮤지션)`, `ONIMAI SISTERS(Kohno Marika,Ishihara
  Kaori)` (one artist, comma inside brackets); `is_instrumental` true for the Animenz titles, `… (Instrumental)`,
  `… (Off Vocal)`, false for `Hikaru Nara`, `Piano Man`, `Instrumentalist`; `queries` for `10. 설국` /
  `Yorushika` with the Yorushika and Snow Country alias rows gives §3.2's order and no duplicates;
  `name_match` for `UIKOUSEN`/`Ui Shigure` vs `UIKOUSEN`/`Shigure Ui` (≥ 0.8 / ≥ 0.5) and `恋は戦争 (Love is
  War)` vs `Love is War`.
- **`find` (fake server, as the existing tests):** a miss as tagged then a hit with the first artist; a hit
  through an alias (Japanese query strings round-trip); a hit only by free text; an off-length name match
  stored as `Plain`; a good pick beats an earlier off-length one; a same-length result with an unrelated name
  is refused in steps 5–8; instrumental by title sends no request; no more than 7 requests; identical queries
  sent once; an error midway fails the lookup.
- **Cache:** an old cache (no `finder`) reads; a v0 "none" needs a check, a v0 found entry doesn't; a pinned
  "none" never does.
- **Pass:** `look_again` puts back only unpinned "none" songs and the progress counts them; an alias change
  re-checks songs with a touched title or artist and not others.
- **Commands:** `own_lyrics` with LRC text stores synced and pinned; blank refused; `.lrc` decoding (UTF-8,
  UTF-8 BOM, UTF-16 LE BOM, invalid bytes).
- **UI (browser, with `ui-dev/mock-tauri.js`, as the project checks its dialogs):** Also try buttons fill and
  search; the row hides with no queries; Your own lyrics… / Back to results; Use these disabled for blank text; Settings
  button disabled while lookups are off.
- Every automated test uses the local fake server: no test sends a request to lrclib.net.
- **By hand at the end:** a sample of 30 of the 238 "none" songs (across §1's kinds), looked up with the new
  `find` against lrclib.net: at most 90 requests, ≥ 1 s apart. Report how many found lyrics, how many are
  instrumental, and every match, to spot wrong songs. The full re-check is left to the app's own background
  pass, so no song is looked up twice.

## 6. Risks

- **Wrong lyrics.** Looser queries could pick a different song. The name check (§3.3) and the length window
  limit this; the by-hand check measures it. A wrong pick can be replaced with Find lyrics….
- **More requests.** Up to 5 per song instead of 3 the first time, only for songs not found early; re-checks
  send at most 3. The 238 re-checks send at most about 540 requests (59 instrumental titles send none), over
  about 10 minutes in the background at one a second, once.
- **Instrumental by title.** A song with vocals whose title says `[Piano]` (a piano-and-vocals arrangement)
  would show "Instrumental". Find lyrics… can override.
