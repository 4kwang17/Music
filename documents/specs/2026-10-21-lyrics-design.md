# Lyrics: design

Status: agreed in conversation on 2026-10-21 (Sections 1 and 2: "Looks right").

## 1. Goal

Show each song's lyrics, synced to the music when timing is available, without the person having to look
them up. Almost none of the library has lyrics today: of 317 songs, the 244 TIDAL Downloader FLACs have no
lyrics tags, one MP3 has some, and there are no `.lrc` files. So lyrics come mostly from **LRCLIB**
(lrclib.net), a free, community-run lyrics database with time-synced lyrics and a public API without keys.

Choices the user made:

| Question | Answer |
|---|---|
| Where | Both: a **Lyrics** tab in the now-playing panel, and a full-window view |
| Where found lyrics are kept | The app's own cache; music files and the TIDAL Downloader folder are never touched |
| When to look up | The whole library in the background (the playing and next song first) |
| Missing or wrong lyrics | **Find lyrics…**: search LRCLIB and pick, or choose "No lyrics for this song" |
| Approach | A: the Rust backend does lookups, the background pass and the cache; the UI only asks for a song's lyrics |

## 2. What the person sees

### 2.1 The panel tab

The now-playing panel's "Up next" heading becomes two tabs, **Up next** and **Lyrics** (a `role="tablist"`;
the choice is remembered in the window's storage). The Lyrics tab shows the current song's lyrics:

| State | Shown |
|---|---|
| Synced | Every line; the sung line in the accent color and slightly larger, kept vertically centered as the song plays (smooth scroll; instant with reduced motion). Clicking a line seeks there. Scrolling by hand (wheel, touch, keyboard) pauses following for 5 seconds |
| Plain (no timing) | The text, with a small "Not synced" note |
| Instrumental | "Instrumental" |
| Looking up | "Looking for lyrics…" |
| None found | "No lyrics found" and a **Find lyrics…** button |
| Couldn't reach LRCLIB (and nothing cached) | "Couldn't reach the lyrics service" and **Retry** |
| Lookups off (and nothing cached) | "Lyrics lookup is off" and a **Settings** link |
| Nothing playing | "Lyrics appear here when a song plays" |

Under lyrics from LRCLIB: a small muted "Lyrics: LRCLIB" credit. A **⋯** menu in the tab holds
**Find lyrics…** for every state, and an **⤢** button opens the full-window view.

### 2.2 The full-window view

**⤢** or the **L** key (when no text field has focus) opens a view over the whole window: the song's title
and artist at the top, the lyrics large (26 px, the look's record font) and centered, the sung line in the
accent color, the others in the muted color. Same states, clicking and scrolling as the tab. **Esc**, **L**
or a **✕** button closes it; focus returns where it was. The player bar stays visible and working below it.
The view follows the look's colors and fonts; nothing in it changes size of the player bar or rows.

### 2.3 Find lyrics…

A dialog with **Title** and **Artist** fields (prefilled from the song) and **Search**. Results list title,
artist, album, length (m:ss) and a "Synced" mark; results within 3 seconds of the song's length come first.
Selecting a result shows its first lines in a preview. **Use these** stores that choice for the song; **No
lyrics for this song** stores an empty choice; **Cancel** closes. A stored choice is *pinned*: automatic
lookups never replace it, also after the song's tags are edited. Choosing again replaces it. Keyboard: Enter
in a field searches; ↑/↓ move through results; Enter on a result uses it.

### 2.4 Settings

A **Lyrics** section below Sound:

- **Look up lyrics online**: a switch, on by default. Help text: "Song titles, artists, albums and lengths are
  sent to lrclib.net, a free lyrics database." Off stops every lookup, also Find lyrics… (which then says
  "Lyrics lookup is off"); lyrics already found keep showing.
- A progress line while checking: "Lyrics checked for 812 of 5,031 songs"; when done, "Lyrics checked for all
  songs".

Saved in `settings.json` as `"lyricsOnline": true|false`; missing or unreadable means `true`.

## 3. How it works

### 3.1 Units

| Unit | File | Purpose |
|---|---|---|
| `Lyrics` = `Synced(Vec<LyricLine { at_ms: u64, text: String }>)` / `Plain(String)` / `Instrumental` / `None`; `parse_lrc(&str) -> Lyrics`; `read_embedded(path) -> Option<Lyrics>` | `core/src/lyrics.rs` | Pure. LRC: `[mm:ss]`, `[mm:ss.xx]`, `[mm:ss.xxx]`; several timestamps on one line; `[offset:±ms]` (positive = earlier); metadata tags (`[ar:]`, `[ti:]`…) ignored; lines sorted by time; a text with no timestamps is `Plain`; blank-only is `None`. Embedded: lofty's `Lyrics`/`UnsyncedLyrics` item (ID3 `USLT`, Vorbis `LYRICS`/`UNSYNCEDLYRICS`), Vorbis `SYNCEDLYRICS` (LRC text), and ID3 `SYLT` |
| `Lrclib` client | `desktop/src/lyrics_service.rs` | `ureq` 3 (rustls) with User-Agent `Music Player/<version> (personal music player)`, base URL injectable for tests. `get(title, artist, album, duration_s) -> Result<Option<Found>, LookupError>` (`/api/get`); `search(title, artist) -> Result<Vec<Found>, LookupError>` (`/api/search`); `Found { id, title, artist, album, duration_s, synced: Option<String>, plain: Option<String>, instrumental }` |
| `find(track) -> Result<Lyrics, LookupError>` | same | The lookup order of §3.2 |
| `LyricsCache` | same | `lyrics-cache.json` in the cache folder: path → `{ mtime_ms, size, result, source: "file" \| "lrclib:<id>", pinned, checked_at }`; written atomically like the tag cache |
| `LyricsPass` | same | The background pass of §3.3 |
| Commands | `desktop/src/commands.rs` | `get_lyrics(track_id) -> LyricsDto` (cached, else looked up now); `search_lyrics(title, artist) -> Vec<FoundDto>`; `choose_lyrics(track_id, lrclib_id: Option<u64>) -> LyricsDto`; `set_lyrics_online(on)` (saved at once). Event `lyrics-progress { checked, total }` (at most every 500 ms) and `lyrics-changed { trackId }` when a song's lyrics arrive |
| UI | `desktop/ui/js/lyrics.js` (+ `index.html`, `styles.css`, `main.js`, `settings.js`) | The tab, the full view, Find lyrics…, Settings section |

`LyricsDto`: `{ state: "synced" | "plain" | "instrumental" | "none" | "unreachable" | "off", lines:
[{ atMs, text }], text, source: "file" | "lrclib" | null }`.

### 3.2 Finding a song's lyrics

1. **Lyrics in the file** (`read_embedded`), if any: used as they are, source "file".
2. **`/api/get`** with the title, artist (the song's artist tag as written), album and duration rounded to whole
   seconds. LRCLIB matches the duration within ±2 s.
3. If not found: **`/api/search`** with title and artist; keep results within 3 s of the song's length; prefer
   synced, then the closest length.
4. If still nothing: the same search with the title cleaned of a trailing bracketed or dashed suffix such as
   " (feat. …)", " [Remastered 2011]", " - Live".
5. Nothing: `None`. A result marked instrumental: `Instrumental`. Synced text: `parse_lrc`; else plain text.

A song without a duration skips step 2 and accepts any length in step 3.

### 3.3 The background pass

- One request at a time, at least 1 second apart (`get` and `search` each count).
- Order: the playing song, then the next 10 in Up next, then the rest of the library in library order.
- What needs checking: songs not in the cache, songs whose file time or size changed (unless pinned), and
  "none" results older than 30 days. Found lyrics and pinned choices are never re-checked automatically.
- A network or server error: the song stays unchecked and the pass waits 30 s, doubling up to 10 minutes,
  before trying again. A 404 from `/api/get` is not an error (it means "try search").
- Runs only while **Look up lyrics online** is on; picks up added or changed songs after every scan. The cache
  is saved after every 20 results and when the pass idles.

### 3.4 Sync

The UI tracks the position from `player-position` (every 200 ms) and moves on smoothly between updates with
`requestAnimationFrame` while playing (no interpolation while paused), so a line changes within a frame of its
time. The sung line is the last one whose time is ≤ the position. Seeking (click, arrows, slider) updates at
once.

## 4. Errors

| Situation | Result |
|---|---|
| LRCLIB unreachable or 5xx | That song shows "Couldn't reach the lyrics service" (with Retry) unless something is cached; the pass backs off (§3.3) |
| A malformed LRC | Lines that parse are kept; if none do, the text is shown plain |
| Cache unreadable | Starts empty; cache unwritable: kept in memory, tried again at the next save |
| `set_lyrics_online` can't save | The switch still applies; toast "Couldn't save the Lyrics setting" |
| Find lyrics… search fails | "Couldn't reach the lyrics service" in the dialog, with Search still available |

## 5. Testing

- **LRC (`lyrics.rs`):** `[00:12.34]` → 12 340 ms; `[01:02]` and `[01:02.345]`; one line with two stamps
  becomes two entries; `[offset:+500]` moves every line 500 ms earlier; metadata tags dropped; unsorted input
  sorted; no stamps → `Plain`; empty → `None`.
- **Embedded:** a generated FLAC with `LYRICS` and one with `SYNCEDLYRICS`, an MP3 with `USLT`, read as
  `Plain` / `Synced`; a file without lyrics → `None`.
- **Client and `find`** against a local fake HTTP server (a `std::net::TcpListener` in the test): `get` hit;
  `get` 404 then `search` with the duration filter and synced preference; the cleaned-title retry; nothing →
  `None`; instrumental; a 500 → `LookupError`; the User-Agent header is sent; query strings are UTF-8
  (Korean and Japanese titles round-trip).
- **Cache and pass:** a changed file is re-checked; a pinned choice survives a tag edit and a pass; "none"
  re-checked only after 30 days (clock injected); the pass orders playing/next first, keeps ≥ 1 s between
  requests (clock injected) and backs off 30 s → 60 s on errors; it stops when lookups are turned off.
- **Settings:** `lyricsOnline` round-trips; a bad value reads as `true` with other settings kept.
- **UI (mock):** the tab and full view in each state of §2.1; the sung line follows the position and
  clicking seeks; scrolling pauses following; Find lyrics… by keyboard; Korean and Japanese lines; the
  Settings switch and progress line; sizes (rows 32, player 80, header 56) unchanged in all ten looks.
- **By hand at the end:** one real lookup from lrclib.net for a song in the library.

## 6. Risks

- LRCLIB is community-run: coverage of niche songs varies (a test lookup for one library song found
  nothing), and timing quality varies; Find lyrics… is the remedy.
- The first pass over a large library takes a while (one lookup a second: about 1.5 hours for 5,000 songs).
- New dependency: `ureq = "3"` (MIT/Apache-2.0) with rustls.
