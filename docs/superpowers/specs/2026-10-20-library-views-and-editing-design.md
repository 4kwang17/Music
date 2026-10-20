# Library views and song editing design (sub-project A)

Date: 2026-10-20
Status: approved in chat; awaiting written-spec review
Builds on: `2026-10-20-desktop-app-design.md` (the desktop app as merged to `master`)

## 1. Goal

Make the library easier to browse and fix:

- tabs for **Songs** (today's list, the default), **Albums**, **Artists** and **Genres**
- a **Genre** column
- selecting several songs at once
- editing a song's **title, artist, album and genre**, written into the music files

A YouTube downloader tab is **sub-project B**, with its own spec, after this one is merged.

### Decisions (from the user)

| Topic | Decision |
|---|---|
| Where edits go | Into the files' tags, so every player sees them |
| Editing several songs | Yes: select several and set artist, album or genre for all |
| Multi-artist credits | Split into each artist ("Tak, Hatsune Miku" → Tak and Hatsune Miku) |
| Order | This sub-project first; YouTube downloader second |

## 2. Core (`music-core`)

### 2.1 Genre

- `TrackMeta` gains `pub genre: Option<String>`, read from the tag's genre (lofty `Accessor::genre`).
  Blank values count as `None`, like the other fields.
- The scan cache `VERSION` goes from 1 to 2. Older cache files are ignored, so the first scan after
  the update re-reads every file once and picks up genres.

### 2.2 Writing tags (`core/src/tags.rs`)

```rust
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagEdit {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
}

pub fn write_tags(path: &Path, edit: &TagEdit) -> anyhow::Result<TrackMeta>
```

- **Each field:** `None` leaves it unchanged. `Some(text)` sets the trimmed text. `Some` of a blank
  string removes the field.
- **Writing:**
  - The file is read with lofty and its primary tag type is used.
  - A file with no tag of that type gets a new, empty one first.
  - The fields are applied through `Accessor` (`set_title`/`remove_title` and so on).
  - The file is saved in place with `WriteOptions::default()`.
- **Kept:** everything else in the tag, including track numbers and pictures.
- **Returns** the file's metadata re-read with `read_meta`.
- **Errors** (unreadable, unsupported or read-only file) are returned as `Err` with a readable
  message.

### 2.3 Engine

- `Engine::swap_library(&mut self, library: Arc<Library>)` replaces the library **without stopping
  playback**. The caller guarantees the same tracks with the same ids, which holds for metadata edits.
- `Engine::reload_current(&mut self)` reopens the current track at the same position and keeps the
  paused or playing state. It's used after the playing file's tags were rewritten, since that can
  move the audio data inside the file. With nothing playing it does nothing.

## 3. Desktop backend

- `TrackDto` gains `genre`.
- **`edit_tracks(trackIds, edit: TagEdit) -> Result<EditReport, String>`**
  (`EditReport { updated: usize, failed: Vec<EditFailure { file: String, error: String }> }`, camelCase):
  - While a scan is running it returns `Err("Wait for the scan to finish before editing")`.
  - The work is a testable helper,
    `apply_edits(library: &Library, ids: &[TrackId], edit: &TagEdit) -> (Library, EditReport)`.
    It calls `write_tags` for each id, puts the re-read metadata into a copy of the library (same
    order, same ids), and lists every failure, including ids that aren't in the library.
  - The command then swaps the copy into `AppState.library` and the engine (`swap_library`).
    The library generation is unchanged, because covers aren't edited.
  - If the playing track was edited, it calls `reload_current`.
  - It emits `library-changed` and the player state, and returns the report.

## 4. Interface

### 4.1 Tabs and pages

- A tab bar sits in the top bar between the folder button and search: **Songs · Albums · Artists ·
  Genres** (`role="tablist"`). The last tab is remembered in `localStorage`; read failures are ignored.
- **Search applies to what the current tab shows:** songs, album cards, artists, genres, or the songs
  on an open page.
- **Clicking an album, artist or genre opens its page inside the tab:**
  - a back button (Esc also goes back)
  - the cover
  - the name, in the record serif
  - for albums, the artist
  - "14 songs, 52 min"
  - **Play** and **Shuffle** buttons
  - the group's songs, in the same table component as the Songs tab
- **Playing from a page** continues through that group. The Up next label reads "Next from Night Drive".
  Shuffle turns shuffle on and plays the group from a random song.

### 4.2 Grouping (`js/groups.js`, pure functions)

- **`splitArtists(credit) → string[]`:**
  - Splits on `", "`, `" & "`, `" feat. "`, `" ft. "` and `" featuring "`, case-insensitively.
  - Separators inside `()`, `[]` or `{}` are ignored, so "ONIMAI SISTERS(Kohno Marika,…)" stays one artist.
  - Parts are trimmed and duplicates dropped. A blank or `null` credit gives `[]`.
- **`groupAlbums(tracks)`:**
  - The key is album plus (album artist, else artist).
  - Each album: `{ key, title, artist, trackIds, coverId, durationMs }`.
  - `title` falls back to "Unknown album" and `artist` to "Unknown artist".
  - Songs are ordered by disc, track, then title. `coverId` is the first song.
  - Albums are sorted by artist, then title, case-insensitively, with "Unknown" entries last.
- **`groupArtists(tracks)`:**
  - Every name from `splitArtists(artist ?? albumArtist)`; songs with none go under "Unknown artist".
  - Each artist: `{ name, trackIds, albumCount, coverId }`.
  - Sorted by name, with "Unknown artist" last.
- **`groupGenres(tracks)`:** `{ name, trackIds }` per genre, sorted, with a "No genre" entry last.
- **Known limitation:** an artist whose name contains a comma (such as "Tyler, The Creator") is split too.

### 4.3 Views

- **Albums:**
  - A responsive cover grid (`repeat(auto-fill, minmax(168px, 1fr))`).
  - Each card shows the cover (loaded lazily), the album title on up to two lines, and the artist.
- **Artists:** rows with a round cover, the name and "12 songs, 3 albums".
- **Genres:** rows with the name and "12 songs".
- No middle-dot meta strings, as in the existing UI.

### 4.4 Songs table

- **Columns:** Title, Artist, Album, Genre, Time. Genre is sortable and searchable.
- **Selection:**
  - A click selects one song.
  - Ctrl/⌘-click toggles a song.
  - Shift-click selects a range from the last clicked song.
  - Ctrl/⌘+A selects every song in view.
  - Shift+↑/↓ extends the selection.
  - Enter and double-click play the focused song.
- **The right-click menu acts on the selection** (right-clicking outside it selects that song first):
  - **Play**
  - **Play next**
  - **Add to queue**
  - **Edit…**, shown as "Edit 32 songs…" for several, and disabled while scanning

### 4.5 Edit dialog

- **Modal:** `role="dialog"`. The first field gets focus, Esc or Cancel closes it, and Enter saves.
- **Fields:** Title, Artist, Album and Genre, each with a `<datalist>` of existing values.
- **Several songs:** Title is disabled. Fields where the songs differ are empty with the placeholder
  "Several values". Only fields you fill in are sent.
- **One song:** every field you changed is sent, and a field you cleared removes that tag.
- **Result message:** "Saved 32 songs", or "Saved 31 songs, 1 failed: <file>: <error>". The table and
  pages update from `library-changed`.

## 5. Testing

- **Core, test-first:**
  - genre is read
  - cache version 1 is ignored
  - `write_tags`: set, keep, remove; pictures and track numbers preserved; Korean values; a file
    with no tag; a read-only file returns `Err`
  - `swap_library` keeps playback going
  - `reload_current` keeps the track, position and paused state
- **Backend:** `apply_edits` updates the edited songs, leaves others alone, keeps ids, and reports
  failures (unknown id, read-only file).
- **Grouping:** `node --test desktop/ui-dev/tests` (built into Node; dev only). Covers the splitting
  cases above, album grouping and order, artist counts, and the "No genre" bucket.
- **Interface:** the mock gains genres, multi-artist credits and `edit_tracks`. Playwright checks:
  - tabs switch and the last tab is remembered
  - the album grid and album page; Play continues through the album
  - a split artist appears under both names
  - the Genres tab, including "No genre"
  - Ctrl, Shift and Ctrl+A selection
  - "Edit 3 songs…" sends only the changed fields; Title is disabled; "Several values" shows
  - search works per tab; Esc goes back
  - no console errors
- **Real app:** run only on the scratch test library.
  - Edit four genres and one title, including the playing song.
  - The files are rewritten, playback continues, and a rescan shows the new values.
  - **Files in `music\` are never edited by tests.**

## 6. Error handling

| Situation | Behaviour |
|---|---|
| A file can't be written (read-only, locked, unsupported) | That song is skipped and listed in the result message; the others are saved |
| Editing during a scan | Edit… is disabled; the backend also refuses |
| The playing song is edited | It reopens at the same position |
| Unknown or missing values | Shown as "Unknown album" / "Unknown artist" / "No genre" |

## 7. Out of scope

- The YouTube downloader (sub-project B).
- Editing covers, track numbers or years.
- Renaming or moving files to match tags.
- Undo, other than editing again.
- Re-sorting the Songs tab right after an edit (it happens on the next rescan).
