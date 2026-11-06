# Find genres: design

Status: agreed in conversation on 2026-10-21 ("approved").

## 1. Goal

Fill in the genre of songs that have none, so the Genres tab is useful. Of 345 songs, 255 have no genre
(nearly all TIDAL Downloader FLACs); the rest are "Piano" (58) and "Live" (32). The 255 songs make 72
albums (album + album artist), plus a few songs without an album.

Choices the user made:

| Question | Answer |
|---|---|
| Where | **Settings → Advanced**, a new section |
| How it runs | A button that looks genres up and shows them for **review** before anything is written |
| Which songs | Only songs **without a genre**; existing genres are never looked up or changed |
| Where found genres go | **Into the song files** (the genre tag), the same way editing a song's genre does today |
| Approach | iTunes Search first (US store, then Japan store), Deezer as the fallback |

What a trial run against the library found (72 albums): iTunes US matched 44, iTunes Japan 50 (it has
Yorushika, which the US store lacks), Deezer 66. iTunes genres are specific (Anime, J-Pop, K-Pop,
Electronic, Rock, Alternative, Dance); Deezer's are coarse (about half "Asian Music" or "Films/Games").
iTunes allows about 20 requests a minute and answers 429, then 403 for a while, when asked faster.

## 2. What the person sees

### 2.1 Settings → Advanced

A new last section, **Advanced**, with one row:

- **Find genres…** button, and beside it "N songs have no genre" (or "Every song has a genre", with the
  button disabled). Also disabled while the library is scanning or songs are being saved.
- Help text: "Album and artist names are sent to Apple (iTunes Search) and Deezer to look genres up."

### 2.2 The Find genres dialog

**Find genres…** closes Settings and opens a dialog listing one row per lookup (§3.2), in library order
(album artist, then album):

- A tick box, the album name (or the song title for a song without an album), the artist, and the number
  of songs ("12 songs").
- An editable **genre** field, filled in with the suggestion as it arrives.
- Under it, small and muted, where the suggestion came from and what it matched, e.g.
  "iTunes: 結束バンド TOUR “We will B”" or "Deezer: Magic Lantern", so a wrong match is easy to spot.
- While a row waits: "Looking up…". When nothing was found: "Not found" (tick box off, field empty).
  When the services couldn't be reached: "Couldn't look this up" (tick box off, field empty).
- Rows with a suggestion start ticked. Typing in an empty field ticks the row; clearing the field unticks it.

A status line above the list says "Looking up 12 of 72…" while lookups run, then "Found genres for 66 of
72". Lookups run one at a time in list order.

Buttons: **Cancel** (stops lookups, writes nothing) and **Save genres to N songs** (N counts the ticked
rows' songs; disabled when 0). Saving stops any remaining lookups, writes, closes the dialog and shows a
toast "Saved genres to N songs", or the existing report dialog when some files failed. Esc acts as Cancel.
Keyboard: Tab moves through tick boxes and fields; Space toggles a tick box.

## 3. How it works

### 3.1 Units

| Unit | Does |
|---|---|
| `desktop/src/genres.rs` | The lookup: queries iTunes and Deezer, picks the best match, paces requests, backs off from Apple. Pure parsing and matching functions, plus a `GenreFinder` holding the HTTP agent, a `Clock` and the pacing state |
| `commands.rs` `find_genre` | Looks up one album (or song) and returns `{ genre, source, matched }` or `null`; an error string when no service could be reached |
| `ui/js/genres.js` | Pure functions: which lookups to make from the library, and which edits to save from the rows (tested with `node --test`) |
| `ui/js/findgenres.js` | The dialog: runs lookups one by one, renders rows, saves |
| `settings.js`, `index.html`, `styles.css` | The Advanced section and the dialog's markup and styles |

The finder lives in `AppState` so pacing and Apple's back-off hold across calls. `find_genre` runs its
blocking HTTP work off the main thread, the same way `get_lyrics` does. The UI stops a run simply by not
asking for the next lookup; there is no run state in the backend.

### 3.2 What is looked up

From the loaded library, songs whose genre is empty (after trimming) are grouped:

- Songs with an album: by album + album artist (the app's existing `albumKeyOf`). The query is the album
  artist (else the first song's artist) and the album name.
- Songs without an album: each on its own, queried by artist and title.

A query sent to `find_genre` is `{ artist, artists, album, title }`: `artist` is the credit as tagged (used
in search terms), `artists` the same credit split by the app's `splitArtists` (used to score matches), and
exactly one of `album` / `title`. With no artist, search terms hold only the album or title, and the Deezer
query leaves out its `artist:` part.

### 3.3 Finding one genre

For a query, try in order, stopping at the first that gives a genre:

1. **iTunes US**: `https://itunes.apple.com/search?term=<artist> <album>&entity=album&limit=10&country=US`
   (for a song: `term=<artist> <title>&entity=song`).
2. **iTunes Japan**: the same with `country=JP&lang=en_us` (English genre names).
3. **Deezer**: `https://api.deezer.com/search/album?q=artist:"<artist>" album:"<album>"` (for a song:
   `search/track?q=artist:"<artist>" track:"<title>"`), then `https://api.deezer.com/album/<id>` for the
   best match's genres; the first genre is used.

The genre is iTunes's `primaryGenreName` or Deezer's first genre name, as given (trimmed). An empty or
missing genre counts as no result and the next source is tried.

**Picking the best result** among a source's results: names are compared after lowercasing, removing a
trailing " - Single" / " - EP" and "(feat. …)" / "feat. …" parts, then keeping only letters and digits
(any script). A result scores 2 if its album (or song) name equals the query's, 1 more if its artist
equals or contains any of the query's `artists`. The highest score wins; ties go
to the service's order. When nothing scores (often a Japanese name against a romanized tag, which the trial
showed is usually still the right album), the service's first result is used. The source line in the
dialog always shows the matched name, so the person can judge.

**Pacing**: iTunes requests are at least 3 seconds apart (20 a minute). Deezer requests are at least 0.2
seconds apart. A 403 or 429 from iTunes pauses iTunes for 60 seconds; meanwhile lookups go straight to
Deezer. A network error or other error status from one source moves on to the next source.

**Result**: a genre with its source ("iTunes" or "Deezer") and matched name; or none when every source
asked answered without a genre; or an error when no source could be reached, or when iTunes found nothing
and Deezer couldn't be reached ("Couldn't reach Deezer": the album may well be on Deezer).

**Stopping**: each opening of the dialog starts a run (`new_genre_run`); every `find_genre` call carries its
run, and a lookup whose run is over asks no further store. Closing the dialog starts a new run too. Waiting
for a store's turn doesn't hold the pacing lock, so a new run's lookup isn't stuck behind an old one's wait.

### 3.4 Saving

The ticked rows are grouped by genre (trimmed, as typed). For each genre, one `edit_tracks` call with
`TagEdit { genre: Some(genre), ..None }`, the rows' track ids, and the library generation from when the
dialog opened. This is the existing editing path: only the genre field changes; every other field and tag,
including the TIDAL Downloader's `TIDAL_GUID` / `TIDAL_META`, covers and lyrics, is kept, and the playing
song is rewritten safely. The library reloads after the saves (`library-changed`).

## 4. Errors

| Case | Behavior |
|---|---|
| No network | Each row shows "Couldn't look this up"; the status line says "Couldn't reach Apple or Deezer" when every row so far failed |
| iTunes rate-limits | Paused 60 s, Deezer used meanwhile (§3.3); no message |
| Library rescanned while the dialog is open | Saving is refused by `edit_tracks` (generation); a toast says "The library changed. Open Find genres again." |
| Some files fail to save | The existing report dialog lists them; the rest are saved |
| Dialog closed mid-lookup | The answer to the lookup in flight is ignored |

## 5. Testing

- **Rust (`genres.rs`)**: parsing saved iTunes and Deezer responses (fixtures from the trial); name
  normalization; best-match scoring, including the "no score, take the first" case; the source order
  (US → JP → Deezer) and fallback on empty genres, errors and 403/429, with a scripted fetcher and a fake
  clock; iTunes pacing (3 s) and the 60 s pause.
- **Node (`ui-dev/tests/genres.test.mjs`)**: grouping songs without a genre into lookups (album + album
  artist, songs without an album, songs with a genre left out); turning rows into edits grouped by genre
  (unticked and empty rows left out).
- **Manual**: the mock page (`mock-tauri.js` gains a `find_genre` stub) for the dialog; then the real app
  against `music/`, checking that tags other than the genre are unchanged in a TIDAL FLAC.

## 6. Risks

- iTunes Search is unofficial for this use and rate-limited; the pacing keeps a full first run at roughly
  4–6 minutes for 72 albums. Later runs only see songs still without a genre.
- Loose matches (no name match) can pick a sibling release with a different genre; the review step and the
  matched name in each row are the safeguard.
