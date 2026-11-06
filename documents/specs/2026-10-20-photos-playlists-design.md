# Photos, playlists and library views design (sub-project C+D)

Date: 2026-10-20
Status: approved in chat; awaiting written-spec review
Builds on: `2026-10-20-library-views-and-editing-design.md` (merged to `master`)

## 1. Goal

- **Photos:** add, change or remove a photo for any album, artist, genre or playlist.
- **Playlists:** make playlists, fill them from any song list, reorder, rename and delete them, in a new
  **Playlists** tab.
- **Views:** the Artists tab shows round cards like the Albums grid, and each grouped tab (Albums,
  Artists, Genres, Playlists) can show cards or a list, chosen in a new **Settings** dialog.

Next come TIDAL downloads inside the app, then the YouTube downloader, then lyrics, each with its own spec.

### Decisions (from the user)

| Topic | Decision |
|---|---|
| Album photos | Embedded in the songs' files |
| Artist, genre and playlist photos | Image files in `music\.artwork\` |
| Playlists | `.m3u8` files in `music\My Playlists\` |
| Adding songs to a playlist | Right-click → **Add to playlist ▸** submenu |
| Who prepares photos | The Rust core (JPEG, PNG, WebP, GIF, BMP) |
| Artists tab | Round cards, like the Albums grid |
| Views | Cards or List for Albums, Artists, Genres and Playlists, chosen in a Settings dialog |

### TIDAL Downloader shares `music\`

The user's TIDAL Downloader downloads into the same folder. To keep it working:

- Album photos keep every other field and picture in the files, including its `TIDAL_GUID` and
  `TIDAL_META`. They're written through each format's own tag, like tag edits since the last fix.
- Files are changed in place, never replaced, because TIDAL Downloader tracks files by identity.
- Music Player never writes in `music\playlists\` (TIDAL Downloader's playlist downloads), never
  creates or deletes `folder.jpg`, and never touches `music\.tidal-library.json`.
- Playlists can't live in `music\Playlists`: Windows treats it as the same folder as `music\playlists`.

## 2. Core (`music-core`)

### 2.1 Preparing a photo (`core/src/artwork.rs`)

```rust
/// Open an image file, turn it upright and shrink it for storing. Returns JPEG bytes.
pub fn prepare_photo(path: &Path) -> anyhow::Result<Vec<u8>>
```

- **Formats:** JPEG, PNG, WebP, GIF (its first frame) and BMP, through the `image` crate with only
  those decoders.
- **Orientation:** the EXIF orientation is applied, so phone photos aren't sideways.
- **Size:** scaled down (never up) to fit in 1200 × 1200, keeping its proportions (Lanczos3).
- **Transparency:** composited onto white.
- **Output:** JPEG, quality 88.
- **Errors:** an unreadable, unsupported or damaged file gives `Err` whose message starts
  "Couldn't open that image: ".

### 2.2 Photo files (`core/src/artwork.rs`)

```rust
pub enum PhotoKind { Artist, Genre, Playlist }

/// The keys of the photos that exist, per kind (each in Unicode NFC).
pub struct Photos { pub artists: Vec<String>, pub genres: Vec<String>, pub playlists: Vec<String> }

pub fn photo_key(name: &str) -> String
pub fn save_photo(root: &Path, kind: PhotoKind, key: &str, jpeg: &[u8]) -> anyhow::Result<()>
pub fn read_photo(root: &Path, kind: PhotoKind, key: &str) -> Option<Vec<u8>>
pub fn remove_photo(root: &Path, kind: PhotoKind, key: &str) -> anyhow::Result<()>
pub fn rename_photo(root: &Path, kind: PhotoKind, from: &str, to: &str) -> anyhow::Result<()>
pub fn list_photos(root: &Path) -> Photos
```

- **Where:** `<root>/.artwork/artists/`, `genres/` and `playlists/`, one `<file name>.jpg` per key.
  The folders are made on the first save.
- **Key:** the name in Unicode NFC, lowercased (`icu_normalizer`, already in the dependency tree).
  So "yoshimoto ojisan" and "Yoshimoto Ojisan" share a photo, as do names whose letters are composed
  differently (macOS stores Korean decomposed). The interface computes the same key with
  `name.normalize("NFC").toLowerCase()`.
- **File name:** the key, with these percent-encoded as their UTF-8 bytes (`/` becomes `%2F`):
  - `%`, `\ / : * ? " < > |` and control characters
  - a leading `.`, and a trailing `.` or space
  - the first letter of a Windows device name (`con`, `prn`, `aux`, `nul`, `com1`–`com9`,
    `lpt1`–`lpt9`), so an artist called "Con" still gets a file

  Decoding a file's name gives its key back. A key whose file name would be longer than 200 bytes is
  refused: "That name is too long for a photo".
- **Saving** writes a temporary file in the same folder, then renames it over the old photo.
- **Removing or renaming** a photo that doesn't exist is not an error.

### 2.3 Album covers (`core/src/tags.rs`)

```rust
/// Put `jpeg` in as the file's cover, or take the cover out (`None`), keeping everything else.
/// Returns whether the file changed.
pub fn write_cover(path: &Path, jpeg: Option<&[u8]>) -> anyhow::Result<bool>
```

- **How:** through each format's own tag, like `write_tags`: FLAC and OGG pictures, ID3v2 `APIC`
  frames in MP3, AAC and WAV, MP4 `covr` atoms. A file without its main tag gets one copied from the
  tag it was shown with, as in `write_tags`.
- **The cover** means pictures of type *front cover* or *other*, because many taggers store covers as
  *other*. MP4 pictures have no type, so all of an MP4's pictures count.
- **Setting** removes the cover pictures and adds the new one as the front cover (JPEG, no
  description). Other pictures, such as a back cover or an artist picture, stay. Always returns `true`.
- **Removing** takes out the cover pictures. A file that has none isn't written, and `false` is
  returned. Afterwards a `cover.jpg` or `folder.jpg` beside the song shows, if there is one, as today.

### 2.4 Playlists (`core/src/playlists.rs`)

```rust
pub const PLAYLIST_FOLDER: &str = "My Playlists";

pub struct Playlist { pub name: String, pub entries: Vec<Entry> }

/// One song line of a playlist file.
pub struct Entry {
    /// Absolute path the line points to.
    pub path: PathBuf,
    /// The path line and the `#EXTINF` line before it, exactly as read
    /// (written back unchanged while the song isn't in the library).
    pub raw: Vec<String>,
    /// The title from `#EXTINF`, if any.
    pub title: Option<String>,
}

pub fn playlist_dir(root: &Path) -> PathBuf
pub fn list_playlists(root: &Path) -> (Vec<Playlist>, Vec<String>) // playlists A–Z; files that couldn't be read
pub fn read_playlist(path: &Path) -> anyhow::Result<Playlist>
pub fn write_playlist(root: &Path, playlist: &Playlist, library: &Library) -> anyhow::Result<()>
pub fn check_name(name: &str, taken: &[&str]) -> Result<String, String> // trimmed name, or why not

/// Finds the library song a playlist path points to.
pub struct Matcher { /* normalized path → TrackId */ }
impl Matcher {
    pub fn new(library: &Library) -> Matcher;
    pub fn find(&self, path: &Path) -> Option<TrackId>;
}
```

- **Files:**
  - Every `*.m3u8` directly in `<root>/My Playlists/`.
  - The playlist's name is the file name without `.m3u8`.
  - Playlists are sorted A–Z, ignoring case.
- **Reading:**
  - UTF-8: a leading byte-order mark is skipped and invalid bytes are replaced.
  - Blank lines and lines starting with `#` are skipped, except `#EXTINF:<seconds>,<title>`, whose
    title belongs to the next song line.
  - Every other line is a song: a path relative to the playlist's folder, or absolute, with `\` or
    `/` separators, or a `file:///` URL.
  - `..` is resolved without touching the disk.
- **Writing:**
  - The file starts with `#EXTM3U`.
  - A library song is written as `#EXTINF:<whole seconds, or -1>,<artist> - <title>` (just `<title>`
    without an artist), then its path relative to the playlist's folder with `/` separators, such as
    `../Yorushika/Elma/01 Train window.flac`.
  - A song not in the library is written back exactly as it was read.
  - UTF-8 without a byte-order mark, `\n` line endings.
  - The file is written to `<name>.m3u8.tmp`, then renamed over the old one.
  - Other `#` lines from other apps' files (such as `#PLAYLIST:`) aren't kept when Music Player
    rewrites a file.
- **Matching** compares paths ignoring case, `\` versus `/`, and Unicode composition (NFC), so
  playlists written on another computer still find the songs.
- **`check_name`** refuses, with the reason for each:
  - an empty name
  - a name over 100 characters
  - a name containing `\ / : * ? " < > |`
  - a name starting with `.`, or ending with `.` or a space
  - a Windows device name, such as `con`
  - a name already taken, in any capitalization

## 3. Desktop backend

### 3.1 State

- **Playlists:** `AppState` gains `playlists: RwLock<Vec<PlaylistState>>`. Each entry is matched to the
  current library (`Option<TrackId>`), and each playlist has its own `revision: u64`, which changes
  whenever it is saved or reloaded.
- **Reloading:** playlists are read again from disk, and matched, whenever a library is set (startup
  scan, rescan, choosing a folder). So they stay right when a scan renumbers the songs.
- **Photos:** `photo_version: AtomicU64` starts at the time the app started (in milliseconds) and goes
  up whenever any photo changes. So image addresses never repeat, not even across runs: the web view
  keeps its image cache between runs.
- **Writes one at a time:**
  - A lock (`file_writes: Mutex<()>`) makes tag edits and album photos run one after another, so two
    never write the same music file at once.
  - Playlist changes are ordered by the playlists' own lock, so they don't wait behind a long album
    photo.
- **Events:** `playlists-changed` and `photos-changed`.

### 3.2 Commands

| Command | Returns |
|---|---|
| `get_playlists()` | `PlaylistsDto` |
| `create_playlist(name, trackIds, generation)` | `PlaylistsDto` |
| `add_to_playlist(name, trackIds, generation)` | `{ added, skipped, playlists: PlaylistsDto }` |
| `remove_from_playlist(name, positions, revision)` | `PlaylistsDto` |
| `move_in_playlist(name, positions, to, revision)` | `PlaylistsDto` |
| `rename_playlist(name, newName)` | `PlaylistsDto` |
| `delete_playlist(name)` | `PlaylistsDto` |
| `pick_image()` | the chosen file's path, or `null` |
| `get_photos()` | `{ version, artists, genres, playlists }` (keys) |
| `set_photo(target, imagePath)` | `EditReport` |
| `remove_photo(target)` | `EditReport` |
| `get_settings()` | `{ views }` |
| `set_view(tab, view)` | `{ views }` |

All camelCase:
- **`PlaylistsDto`** is
  `{ playlists: [{ name, revision, entries: [{ trackId, label, durationMs }] }] }`.
  - `trackId` is `null` for a song that isn't found.
  - `label` is the `#EXTINF` title, else the file name.
  - `durationMs` is set only for songs not found, from `#EXTINF` (`null` if unknown). Found songs
    use their own length.
- **`target`** is tagged by `kind`: `{ kind: "album", trackIds, generation }`,
  `{ kind: "artist", name }`, `{ kind: "genre", name }` or `{ kind: "playlist", name }`.
- **Commands that return `PlaylistsDto`** return it so the interface can update straight away; they
  also emit `playlists-changed`.

- **Stale input is refused:**
  - an old `generation`: "The library was rescanned. Select the songs again"
  - an old `revision`: "The playlist changed. Try again"
- **Creating and adding:**
  - The name is checked with `check_name` against the existing playlists.
  - The songs are appended. A song already in the playlist (the same track id) is skipped.
  - `create_playlist` with no songs makes an empty playlist.
- **Moving:** the entries at `positions` keep their order and are inserted as one block at index `to`
  of the list without them.
- **Renaming and deleting:**
  - Renaming renames the file and its photo.
  - Deleting removes the file and its photo. The songs stay.
- **Saving a playlist:** the file is written, then that playlist is read back from disk, so the
  interface shows exactly what was saved.
- **Album photos:**
  - Like `edit_tracks`: refused while scanning, and the generation is checked.
  - `prepare_photo` runs once, then `write_cover` runs for each song through `write_track`, so the
    playing song is held and reopened in place.
  - Failures are listed with their path in the music folder. `updated` counts files that changed.
  - Then `photo_version` goes up and `photos-changed` is emitted. The library itself doesn't change.
- **Artist, genre and playlist photos:** `prepare_photo`, then `save_photo` or `remove_photo`, then
  the version goes up and the event is emitted.

### 3.3 Images

- **`artwork://localhost/<kind>/<key>`** serves a photo. `kind` is `artist`, `genre` or `playlist`,
  and `key` is percent-encoded. It returns the JPEG, or 404.
- **Caching:** `cover://` and `artwork://` keep `Cache-Control: immutable`. The interface adds
  `v=<photo version>` to both kinds of address, and the generation to cover addresses, so a changed
  photo is always fetched fresh, including the player bar's cover.

### 3.4 Settings

- `Settings` gains `views: { albums, artists, genres, playlists }`, each `"cards"` or `"list"`.
- The defaults are cards, cards, list and cards. Older settings files load with these defaults.
- `set_view` saves like the other settings and returns the new views.

## 4. Interface

### 4.1 Top bar and Settings

- **Tabs:** Songs, Albums, Artists, Genres, **Playlists**.
- **A ⚙ button** at the right end of the top bar opens **Settings**, a modal dialog like the edit
  dialog. Esc or Close closes it.
- **Library views** is its only section for now. Albums, Artists, Genres and Playlists each have a
  pair of radio buttons, **Cards** and **List**. A change applies at once.

### 4.2 Cards and lists

- **Cards** use the existing album grid:
  - **Albums:** square cover, title, artist.
  - **Artists:** a round picture with the name and "12 songs, 3 albums" centred under it.
  - **Genres:** square picture, name, "12 songs".
  - **Playlists:** square picture, name, "12 songs, 48 min".
- **List** uses rows like today's Artists and Genres rows: a small picture (round for artists, rounded
  square otherwise), the name and details. For albums the details are "Yorushika, 14 songs".
- **Pictures**, the same in cards, rows and page headers:
  - **Album:** its cover, as today.
  - **Artist:** their photo, else the cover of one of their songs (as today), else the note symbol.
  - **Genre:** its photo, else the note symbol.
  - **Playlist:** its photo; else a 2 × 2 mosaic of the covers of its first four songs from different
    albums; with songs from fewer than four albums, the first song's cover; with no songs, the note
    symbol.
- **Playlists tab:** a **New playlist** button sits above its cards or list. With no playlists, it reads
  "No playlists yet. Right-click songs and choose Add to playlist."
- **Search** filters each tab, the Playlists tab by name.

### 4.3 Menus

- **Submenus:**
  - An item with **▸** opens its list on hover, →, or Enter. ← or Esc closes it.
  - It opens to the left when there's no room on the right, and long lists scroll.
- **Song tables** (right-click):
  - Play, Play next, Add to queue
  - **Add to playlist ▸**: **New playlist…**, then the playlists A–Z
  - Edit…
  - on a playlist page, also **Remove from playlist**
- **Cards and rows** (right-click):
  - Play
  - Add to playlist ▸, with all its songs
  - **Change photo…**
  - **Remove photo**: for artists, genres and playlists, disabled when they have no photo of their own
  - for playlists, also **Rename…** and **Delete playlist…**
- **Pages:** a **⋯** button in the header offers the same photo items, and for playlists Rename… and
  Delete playlist….

### 4.4 Playlists

- **New playlist…** (from the submenu or the tab's button) opens a small dialog with Name, Create and
  Cancel.
  - The name is checked as you type. The reason shows under the field, and Create stays disabled until
    the name is fine.
  - From the submenu, the selected songs go into the new playlist.
- **Add to playlist ▸ \<name>** adds the selected songs at the end. The toast reads:
  - "Added 3 songs to Rainy days"
  - "Added 2 songs to Rainy days (1 was already in it)"
  - "Rainy days already has these songs"
- **Playlist page:**
  - The header is like other pages: picture, name, "12 songs, 48 min", Play, Shuffle and ⋯.
  - The table lists the songs in playlist order. Up next reads "Next from Rainy days".
  - **Reordering:**
    - Drag the selected rows (pointer dragging; a line shows where they'll land), or press Alt+↑/↓ to
      move the selection one place.
    - Both work only in playlist order. While the table is sorted by a column, dragging is off and
      Alt+↑/↓ does nothing. A third click on that column's header returns to playlist order, as the
      table already does.
  - **Removing:** **Remove from playlist** or the Delete key.
  - **Songs not found** show as greyed rows: the label as the title, "Not found" in the Album column,
    and the time if known. They can be selected, moved and removed, but not played; Play and Shuffle
    skip them.
- **Rename…** opens the name dialog filled in, with Save.
- **Delete playlist…** asks first: "Delete Rainy days? Its songs stay in your library." with Cancel and
  Delete.
- **Rows have their own keys:** the song table component takes rows with their own keys (the position,
  on playlist pages), so a playlist can hold the same song twice, and songs that aren't found.

### 4.5 Photos

- **Change photo…** opens the system file picker for images.
- **Dropping an image file** onto the big picture of an open page sets it too. The picture is outlined
  while a file is dragged over it.
- **Album photos** can take a while:
  - A toast stays while they're written: "Saving the photo into 14 songs…". Rescan and the folder
    button are disabled meanwhile.
  - Then the toast reads "Saved the photo in 14 songs", or a dialog lists the songs that couldn't be
    saved and why, as edits do.
  - Removing reads "Removed the photo from 14 songs", or "These songs have no photo of their own".
- **Other photos** are saved at once.
- **Updating:** every picture on screen updates on `photos-changed`.

## 5. Testing

- **Core, test-first:**
  - **`prepare_photo`:**
    - a generated 3000 × 1000 PNG becomes a 1200 × 400 JPEG
    - a small image isn't enlarged
    - an EXIF orientation of 6 turns the image upright
    - transparency becomes white
    - a file that isn't an image is an error
  - **Photo keys and file names:**
    - capitals and NFC/NFD forms share a key
    - `con`, `AC/DC`, `..` and a trailing dot are encoded
    - names round-trip through their file names
    - a too-long name is refused
  - **Photo files:** save, read, remove, rename and list in a temporary music folder.
  - **`write_cover`:**
    - on a FLAC with `TIDAL_GUID`, `TIDAL_META` and a back cover: the fields and the back cover stay
    - on a WAV with ID3v2
    - removing from a file without a cover returns `false` and leaves the file untouched
  - **Playlists:**
    - write then read round-trips Korean and Japanese names and `../` paths
    - reading copes with absolute paths, `\`, `file:///`, a byte-order mark and `#EXTINF` titles
    - matching ignores case, separators and NFC/NFD
    - songs not found are written back unchanged
    - `check_name` covers each reason
- **Backend:**
  - creating, adding (skipping duplicates), removing, moving, renaming and deleting (with the photo)
  - stale generations and revisions are refused
  - playlists are matched again after a rescan renumbers the songs
  - an album photo on the playing song keeps it playing (a ticker test, like the edit one)
  - writes run one at a time
  - settings defaults, and an old settings file
- **Interface:**
  - **Node tests:**
    - photo keys match the core's for sample names
    - the mosaic's choice of covers
    - where a drag or Alt+↑/↓ moves the songs to
  - **The mock** gains playlists, photos and settings.
  - **Playwright checks:**
    - every grouped tab in both views, and the round Artists cards
    - the submenu by mouse and by keyboard
    - the new, rename and delete dialogs
    - reordering by dragging and by keys
    - "Not found" rows
    - Change and Remove photo
    - Settings
    - no console errors
- **Real app:** run on a scratch library of copies, including a FLAC from TIDAL Downloader, an M4A and
  an MP3.
  - **Album photo:** set one on the album that's playing. Playback continues, and only the cover
    changed in the files: every other field and every audio sample is identical.
  - **Playlist:** make one, reorder it, and read the `.m3u8` back.
  - **Files in `music\` are never written by tests.**

## 6. Error handling

| Situation | Behaviour |
|---|---|
| The image can't be opened or isn't a supported format | "Couldn't open that image: …"; nothing changes |
| Some songs can't take an album photo (read-only, locked) | A dialog lists them with their folders; the others are saved |
| A photo, edit or playlist change while scanning | Album photos and edits are refused ("Wait for the scan to finish…"); playlist changes go through and are re-matched after the scan |
| Songs picked before a rescan | Refused: "The library was rescanned. Select the songs again" |
| A playlist changed since it was shown | Refused: "The playlist changed. Try again"; the page shows the current list |
| A playlist file can't be written | "Couldn't save Rainy days: \<reason>"; the page shows what's on disk |
| A playlist name is empty, taken, too long or uses characters Windows can't | The dialog says which; Create stays disabled |
| A playlist's song was moved or deleted | A greyed "Not found" row, kept in the file |
| A `.m3u8` file can't be read | It's left out, and a toast names it once |
| The playing song gets an album photo | It keeps playing, held and reopened like an edit |
| An edit and an album photo at the same time | The second waits for the first |

## 7. Out of scope

- TIDAL downloads in the app, the YouTube downloader and lyrics (next sub-projects).
- Cropping or editing photos; HEIC or AVIF images; a photo for a single song.
- Smart playlists, playlist folders, `.m3u` and `.pls` files, and showing TIDAL Downloader's playlist
  folders.
- Keeping other apps' extra `#` lines when Music Player rewrites their playlist.
- A view choice for the Songs tab, which stays a table.
