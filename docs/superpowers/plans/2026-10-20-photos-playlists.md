# Photos, Playlists and Library Views Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Photos for albums, artists, genres and playlists; `.m3u8` playlists in a new Playlists tab; round
Artists cards; a Settings dialog that picks cards or a list for each grouped tab.

**Architecture:**
- **Core:**
  - `artwork.rs` prepares photos with the `image` crate and stores artist, genre and playlist photos in
    `music\.artwork\`.
  - `tags.rs` gains `write_cover`, going through each format's own tag as `write_tags` does.
  - `playlists.rs` reads, writes, matches and checks the `.m3u8` files in `music\My Playlists\`.
- **Backend:**
  - New `photos.rs` and `playlists.rs` modules hold the commands' logic as functions of `&AppState`, so
    tests need no Tauri.
  - An `artwork://` protocol serves photos.
  - Settings gain a view per tab.
- **Interface:**
  - The pure helpers in `pictures.js` and `playlists.js` are tested with `node --test`.
  - `menu.js` gains submenus, and `tracklist.js` gains rows with their own keys and drag reordering.
  - `dialogs.js` holds the name, confirm and report dialogs; `settings.js` holds the Settings dialog.

**Tech Stack:**
- **Rust 1.99:** lofty 0.25, image 0.25 (jpeg, png, webp, gif and bmp only), icu_normalizer 2,
  percent-encoding 2, rodio 0.23.
- **Tauri 2.12:** the dialog plugin, custom protocols and the webview's drag-and-drop events.
- **Interface:** plain ES modules.
- **Dev only:** `node --test` (Node 24), and Playwright MCP with `desktop/ui-dev/mock-tauri.js`.

**Spec:** `docs/superpowers/specs/2026-10-20-photos-playlists-design.md` (builds on
`2026-10-20-library-views-and-editing-design.md`).

## Global Constraints

- **Tests never write to files under `C:\Users\PC\Desktop\MUSIC\music`.** Use temp dirs, or copies in the
  scratchpad.
- **TIDAL Downloader shares `music\`:**
  - Never write in `music\playlists\`, never create or delete `folder.jpg`, and never touch
    `music\.tidal-library.json`.
  - Change music files in place, only through each format's own tag, which keeps `TIDAL_GUID` and
    `TIDAL_META`.
- **The user may be running their own Music Player** (process `music-desktop`):
  - Check `Get-Process music-desktop` before launching a test copy.
  - Start test copies with `Start-Process -PassThru` and stop them only by that PID.
  - Don't rebuild `target\release` while their copy runs.
  - A test copy shares their settings: back up `%APPDATA%\com.musicplayer.desktop\settings.json`
    before launching and restore it afterwards.
- **New crates, all in `core`:**
  `image = { version = "0.25", default-features = false, features = ["jpeg", "png", "webp", "gif", "bmp"] }`,
  `icu_normalizer = "2"` and `percent-encoding = "2"`. They're already in the cargo cache. No npm
  packages.
- **JS tests:** `node --test "desktop/ui-dev/tests/*.test.mjs"`. The glob form is required on Node 24.
- **Copy rules:** sentence case, no all-caps labels, no middle-dot meta strings. Counts read
  "12 songs, 3 albums".
- **Exact message text:**
  - "Couldn't open that image: \<reason>"
  - "That name is too long for a photo"
  - "Wait for the scan to finish before changing photos"
  - "The library was rescanned. Select the songs again"
  - "The playlist changed. Try again"
  - "No playlist called \<name>"
  - "Couldn't save \<name>: \<reason>"
  - "Choose a music folder first"
  - "No playlists yet. Right-click songs and choose Add to playlist."
  - "Saving the photo into N songs…"
  - "Saved the photo in N songs"
  - "Removed the photo from N songs"
  - "These songs have no photo of their own"
  - "Delete \<name>? Its songs stay in your library."
  - Use the singular "1 song" wherever N is 1.
- **Lock rule:** never emit events while holding the engine lock or the playlists lock.
- **Style:** lines stay within 100 characters (the code isn't run through rustfmt). Keep each file's
  line endings.
- **Commits** end with these two lines:
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`
  `Claude-Session: https://claude.ai/code/session_019dgdAuJogUcwEm8c612rSX`
- **Branch:** work on `photos-playlists`. It is merged into `master` when done, per the user's standing
  preference.

## Review Focus

1. **An album photo on a big TIDAL album that's playing.** Many large FLACs get rewritten while one of
   them plays. Playback should continue and the interface shouldn't freeze. Every other field and
   picture should survive, and failures should be listed. Tests: Task 2 (real copies), Task 4, Task 10.
2. **Playlists whose songs change underneath them.** A rescan renumbers songs, TIDAL Downloader moves
   files, or another app edits the `.m3u8`. Entries should re-match by path; the rest should show as
   "Not found" and be written back unchanged. Tests: Task 3, Task 5.
3. **Names that are hard for the file system.** Examples: `con`, `AC/DC`, trailing dots, Korean and
   Japanese names, and a capitals-only rename ("rock" → "Rock"). Photos and playlists should keep
   working. Tests: Task 1, Task 3, Task 5.
4. **Acting on stale views.** Examples: reordering twice quickly, adding songs picked before a rescan, or
   deleting the playlist whose page is open. Stale actions should be refused with the message, the page
   should show what's on disk, and deleting the open playlist goes back to the Playlists tab.
   Tests: Task 5, Task 8, Task 9.
5. **Changing a photo twice, or after a restart.** The newest photo should show everywhere, including the
   player bar. Tests: Task 4 (`start_version`), Task 7.

---

### Task 1: Photos in core (`artwork.rs`)

**Files:**
- Create: `core/src/artwork.rs`
- Modify: `core/Cargo.toml`, `core/src/lib.rs`, `core/src/testutil.rs`

**Interfaces:**
- Produces:
  - **Photo files** (`core/src/artwork.rs`):

```rust
pub const MAX_PHOTO_SIZE: u32 = 1200;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhotoKind { Artist, Genre, Playlist } // folders .artwork/artists, genres, playlists
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Photos { pub artists: Vec<String>, pub genres: Vec<String>, pub playlists: Vec<String> } // keys, sorted
pub fn prepare_photo(path: &Path) -> anyhow::Result<Vec<u8>>
pub fn photo_key(name: &str) -> String
pub fn photo_path(root: &Path, kind: PhotoKind, key: &str) -> anyhow::Result<PathBuf>
pub fn save_photo(root: &Path, kind: PhotoKind, key: &str, jpeg: &[u8]) -> anyhow::Result<()>
pub fn read_photo(root: &Path, kind: PhotoKind, key: &str) -> Option<Vec<u8>>
pub fn remove_photo(root: &Path, kind: PhotoKind, key: &str) -> anyhow::Result<()>
pub fn rename_photo(root: &Path, kind: PhotoKind, from: &str, to: &str) -> anyhow::Result<()>
pub fn list_photos(root: &Path) -> Photos
pub(crate) fn nfc(text: &str) -> String
```
  - **Test helper:** `testutil::jpeg(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8>`, a valid
    single-colour JPEG.
  - **Exports:** `lib.rs` adds `pub mod artwork;`.

- [ ] **Step 1: Write the failing tests** in `artwork.rs`. They build their images with the `image` crate:

```rust
#[test] fn prepare_photo_shrinks_to_fit_1200() // 3000×1000 PNG → decoded output is 1200×400
#[test] fn prepare_photo_never_enlarges()      // 40×30 PNG → 40×30
#[test] fn prepare_photo_turns_exif_orientation_upright() // rotated_jpeg(30, 10) → 10×30
#[test] fn prepare_photo_puts_transparency_on_white() // 4×4 RGBA (0,0,0,0) PNG → pixel (0,0) has every channel ≥ 245
#[test] fn prepare_photo_rejects_non_images() // a text file → Err; format!("{e:#}") starts with "Couldn't open that image: "
#[test] fn photo_keys_ignore_case_and_composition() {
    assert_eq!(photo_key("Yoshimoto Ojisan"), "yoshimoto ojisan");
    assert_eq!(photo_key("\u{1107}\u{1161}\u{1103}\u{1161}"), "바다"); // decomposed (macOS) 바다
}
#[test] fn photo_file_names_are_safe_and_reversible() {
    // file stem for each key; each is then saved, and list_photos gives the key back
    for (key, stem) in [("con", "%63on"), ("con.live", "%63on.live"), ("ac/dc", "ac%2Fdc"),
                        ("..", "%2E%2E"), ("end.", "end%2E"), ("ヨルシカ", "ヨルシカ")] { … }
}
#[test] fn too_long_photo_names_are_refused() // key "a"×201 → Err "That name is too long for a photo"
#[test] fn photo_files_save_read_rename_remove_and_list() {
    // tempdir root: save Artist "yorushika", Genre "j-pop", Playlist "rainy days"
    // list_photos == Photos { artists: ["yorushika"], genres: ["j-pop"], playlists: ["rainy days"] }
    // read_photo returns the bytes; rename Playlist "rainy days" → "rainy nights" shows in the list;
    // remove Artist → artists empty; removing or renaming a missing photo is Ok
}
```

`rotated_jpeg` puts an EXIF APP1 segment with orientation 6 right after the JPEG's start marker:

```rust
fn rotated_jpeg(width: u32, height: u32) -> Vec<u8> {
    let plain = jpeg(width, height, [200, 30, 30]);
    let tiff = [b"II*\0".as_slice(), &8u32.to_le_bytes(), &1u16.to_le_bytes(),
        &0x0112u16.to_le_bytes(), &3u16.to_le_bytes(), &1u32.to_le_bytes(), &6u32.to_le_bytes(),
        &0u32.to_le_bytes()].concat();
    let body = [b"Exif\0\0".as_slice(), &tiff].concat();
    let segment = [&[0xFF, 0xE1][..], &((body.len() + 2) as u16).to_be_bytes(), &body].concat();
    [&plain[..2], &segment, &plain[2..]].concat()
}
```

- [ ] **Step 2: Run them.** `cargo test -p music-core --lib artwork`. Expected: the build fails, because the
  module doesn't exist.
- [ ] **Step 3: Implement** per spec §2.1–2.2.
  - **`prepare_photo`:**
    - Decode: `ImageReader::open` → `with_guessed_format` → `into_decoder`. Take
      `decoder.orientation()`, treating an error as no rotation. Then `DynamicImage::from_decoder` and
      `apply_orientation`.
    - Resize with `resize(1200, 1200, FilterType::Lanczos3)`, only when the image is larger.
    - Blend each RGBA pixel onto white.
    - Encode with `JpegEncoder::new_with_quality(_, 88)`.
    - Wrap every error with `.context("Couldn't open that image")`.
  - **`nfc`:** `icu_normalizer::ComposingNormalizerBorrowed::new_nfc().normalize(text)`.
  - **`photo_key`:** `nfc(name).to_lowercase()`.
  - **File stems:** percent-encode, as `%XX` of their UTF-8 bytes:
    - `% \ / : * ? " < > |` and control characters
    - a leading `.`, and a trailing `.` or space
    - the first letter when the part before the first `.` is a Windows device name (`con`, `prn`, `aux`,
      `nul`, `com1`–`com9`, `lpt1`–`lpt9`)

    Other letters stay readable.
  - **Long names:** a stem over 200 bytes is refused.
  - **Reading back:** decode with `percent_decode_str(..).decode_utf8()`. `list_photos` returns keys
    after `nfc`, sorted, and skips names that don't decode.
  - **Saving:** write `<stem>.jpg.tmp`, then rename it over the photo.
- [ ] **Step 4: Run them again.** `cargo test -p music-core`. Expected: the 9 new tests pass, along with the
  rest of the core suite.
- [ ] **Step 5: Commit.** Message: `feat(core): prepare photos and keep artist, genre and playlist photos`.

### Task 2: Album covers in the files (`write_cover`)

**Files:**
- Modify: `core/src/tags.rs`, `core/src/lib.rs`

**Interfaces:**
- Consumes: `testutil::{jpeg, solid_png, write_flac, write_wav, tag}`.
- Produces:
  - `pub fn write_cover(path: &Path, jpeg: Option<&[u8]>) -> anyhow::Result<bool>` in `tags.rs`.
  - `lib.rs` re-exports `write_cover`.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn cover_replaces_front_cover_keeping_tidal_fields_and_back_cover() {
    // FLAC: comments TITLE=A, TIDAL_GUID=g-1, TIDAL_META={"trackId":1}; pictures CoverFront
    // (solid_png red) and CoverBack (solid_png blue). write_cover(Some(&jpeg(8,8,[0,200,0]))) == Ok(true).
    // Comments unchanged; exactly one CoverFront, whose data is the new JPEG; the CoverBack data is kept;
    // find_cover(&flac).data == the new JPEG.
}
#[test] fn removing_the_cover_keeps_other_pictures() // same file → write_cover(None) == Ok(true);
    // no CoverFront/Other left, CoverBack kept, TITLE still A
#[test] fn removing_without_a_cover_changes_nothing() // FLAC without pictures → Ok(false), bytes identical
#[test] fn wav_cover_can_be_set_and_removed() // tagged WAV: set → find_cover is the JPEG, title kept;
    // remove → find_cover(&wav) == None
#[test] fn an_untyped_cover_counts_as_the_cover() // WAV whose ID3v2 picture is PictureType::Other →
    // set → find_cover is the new JPEG and no Other picture is left
```

- [ ] **Step 2: Run them.** `cargo test -p music-core --lib tags`. Expected: the build fails, because
  `write_cover` doesn't exist.
- [ ] **Step 3: Implement** per spec §2.3.
  - **Shared helper:** refactor the per-format dispatch of `write_tags` around
    `fn rewrite_file<F: AudioFile>(path: &Path, change: impl FnOnce(&mut F) -> bool) -> Result<bool>`.
    It reads `F` without properties, applies `change`, and saves only when `change` returned `true`.
    `write_tags` keeps its behaviour, including seeding a missing main tag.
  - **Cover pictures by format:**
    - **FLAC:** on the `FlacFile` *and* its Vorbis comments (both are `OggPictureStorage`), use
      `remove_picture_type` for CoverFront and Other, then `insert_picture(picture, None)`.
    - **MP3, AAC, WAV:** on the main `Id3v2Tag`, seeded as in `write_tags`, use `remove_picture_type`,
      then `insert_picture`.
    - **MP4:** on the `Ilst`, use `remove_pictures`, then `insert_picture`.
    - **OGG, Opus, Speex:** on the Vorbis comments, as for FLAC.
  - **The new picture:**
    `Picture::unchecked(jpeg.to_vec()).pic_type(PictureType::CoverFront).mime_type(MimeType::Jpeg).build()`.
  - **Removing:** count the cover pictures first, and return `false` without saving when there are none.
- [ ] **Step 4: Run them again.** `cargo test -p music-core`. Expected: everything passes.
- [ ] **Step 5: Check on real formats.** Copy a FLAC from TIDAL Downloader, an M4A and an MP3 from `music\`
  into the scratchpad. On each copy, set a cover and then remove it. Use the tagdump tool from the last
  fix pass. Expected:
  - After setting, only the cover pictures differ: every other field and picture, `TIDAL_GUID` and
    `TIDAL_META` included, is the same, and every decoded sample is identical.
  - After removing, no cover pictures are left.
- [ ] **Step 6: Commit.** Message: `feat(core): set and remove an album's cover in its files`.

### Task 3: Playlist files (`playlists.rs`)

**Files:**
- Create: `core/src/playlists.rs`
- Modify: `core/src/lib.rs`

**Interfaces:**
- Consumes: `artwork::nfc` (Task 1).
- Produces:

```rust
pub const PLAYLIST_FOLDER: &str = "My Playlists";
#[derive(Clone, Debug, PartialEq)] pub struct Playlist { pub name: String, pub entries: Vec<Entry> }
#[derive(Clone, Debug, PartialEq)]
pub struct Entry { pub path: PathBuf, pub raw: Vec<String>, pub title: Option<String>, pub duration_ms: Option<u64> }
impl Entry { pub fn for_track(track: &Track) -> Entry } // path = track.path, raw empty
pub fn playlist_dir(root: &Path) -> PathBuf                  // root/My Playlists
pub fn playlist_path(root: &Path, name: &str) -> PathBuf     // root/My Playlists/<name>.m3u8
pub fn list_playlists(root: &Path) -> (Vec<Playlist>, Vec<String>) // A–Z ignoring case; names that failed
pub fn read_playlist(path: &Path) -> anyhow::Result<Playlist>
pub fn write_playlist(root: &Path, playlist: &Playlist, library: &Library, matcher: &Matcher) -> anyhow::Result<()>
pub fn check_name(name: &str, taken: &[&str]) -> Result<String, String>
pub fn move_entries<T>(items: &mut Vec<T>, positions: &[usize], to: usize) -> Result<(), String>
pub struct Matcher { /* path key → TrackId */ }
impl Matcher { pub fn new(library: &Library) -> Matcher; pub fn find(&self, path: &Path) -> Option<TrackId> }
```

  - **`check_name`** returns the trimmed name, or one of these errors:
    - "Give the playlist a name"
    - "Use 100 characters or fewer"
    - "A name can't contain \ / : * ? \" < > |"
    - "A name can't start with a dot or end with a dot or a space"
    - "Windows doesn't allow that name"
    - "There's already a playlist called \<name>": `taken` is compared after `nfc` and lowercase
  - **`move_entries`:**
    - `positions` are sorted and de-duplicated first.
    - A position out of range, or `to > len − count`, gives `Err("The playlist changed. Try again")`.
  - **`Matcher`'s path key:** `nfc` of the path text, lowercased, with `\` turned into `/`.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn write_then_read_round_trips_names_and_relative_paths() {
    // root/Yorushika/01 비.wav (2.0 s, title "비", artist "Yorushika"); root/Animenz/a.wav (2.0 s, untagged)
    // write_playlist(root, Playlist { name: "비 오는 날", entries: [for_track(비), for_track(a)] }, …)
    // root/My Playlists/비 오는 날.m3u8 ==
    //   "#EXTM3U\n#EXTINF:2,Yorushika - 비\n../Yorushika/01 비.wav\n#EXTINF:2,a\n../Animenz/a.wav\n"
    // read_playlist gives the same two paths; list_playlists(root).0 names == ["비 오는 날"]
}
#[test] fn reads_other_apps_path_styles() {
    // byte-order mark, "#EXTM3U", "#EXTINF:215,Some Title", an absolute path (the temp dir's own),
    // "..\\Animenz\\a.wav", and a file:/// URL with %20 → three entries with the right paths;
    // the first has title "Some Title" and duration_ms 215000
}
#[test] fn matching_ignores_case_separators_and_composition() // library song Sub/바다.wav (NFC) is found
    // from root/SUB/<decomposed 바다>.WAV
#[test] fn songs_not_in_the_library_are_written_back_unchanged() // "#EXTINF:100,Gone" + "../missing/gone.mp3"
    // survive a read and write next to a library song, both lines unchanged
#[test] fn check_name_explains_each_refusal() // one case per message; "  Rainy days  " → Ok("Rainy days");
    // taken ["rainy DAYS"] refuses "Rainy days"
#[test] fn move_entries_moves_a_block() {
    // [a,b,c,d,e], positions [3,1], to 0 → [b,d,a,c,e]; to 3 → [a,c,e,b,d]; position 9 → Err; to 4 → Err
}
#[test] fn unreadable_playlists_are_listed() // a directory named "Bad.m3u8" → listed in the second Vec as "Bad"
```

- [ ] **Step 2: Run them.** `cargo test -p music-core --lib playlists`. Expected: the build fails.
- [ ] **Step 3: Implement** per spec §2.4.
  - **Reading:**
    - Skip a leading byte-order mark and decode lossily.
    - Join relative lines to the playlist's folder and normalize `.` and `..` lexically.
    - Strip `file:///` and percent-decode it.
    - `#EXTINF:<secs>,<title>` sets the next entry's `title` and `duration_ms`.
    - `raw` keeps the entry's `#EXTINF` line, if any, and its path line exactly as read.
  - **Writing**, for each entry, through `matcher.find(&entry.path)` and the library:
    - **Found:** write `#EXTINF:<duration_ms / 1000, or -1>,<artist> - <title>` (the title alone without
      an artist), then `../` plus the path relative to `root` with `/` separators.
    - **Not found, `raw` not empty:** write `raw` unchanged.
    - **Not found, `raw` empty:** write `#EXTINF:-1,<title or file name>` and the relative path.
  - **Saving:** `\n` line endings, no byte-order mark. Write to `<name>.m3u8.tmp`, then rename it into
    place. The folder is created when missing.
- [ ] **Step 4: Run them again.** `cargo test -p music-core`. Expected: everything passes.
- [ ] **Step 5: Commit.** Message: `feat(core): read, write and match .m3u8 playlists`.

### Task 4: Backend photos, view settings and the artwork protocol

**Files:**
- Create: `desktop/src/photos.rs`
- Modify:
  - `desktop/src/backend.rs`
  - `desktop/src/settings.rs`
  - `desktop/src/commands.rs`
  - `desktop/src/main.rs`
  - `desktop/tauri.conf.json`

**Interfaces:**
- Consumes:
  - Task 1 (`prepare_photo`, `photo_key`, the photo files)
  - Task 2 (`write_cover`)
  - `backend::{write_track, EditReport, path_in}`
- Produces:

```rust
// photos.rs
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PhotoTarget {
    Album { track_ids: Vec<TrackId>, generation: u64 },
    Artist { name: String },
    Genre { name: String },
    Playlist { name: String },
}
#[derive(Debug, PartialEq, Serialize)] #[serde(rename_all = "camelCase")]
pub struct PhotosDto { pub version: u64, pub artists: Vec<String>, pub genres: Vec<String>, pub playlists: Vec<String> }
pub fn change_photo(state: &AppState, target: &PhotoTarget, image: Option<&Path>) -> Result<EditReport, String> // None removes
pub fn photos_dto(state: &AppState) -> PhotosDto
pub fn artwork_response(root: Option<&Path>, request_path: &str) -> Response<Vec<u8>>
pub fn start_version() -> u64 // milliseconds since the Unix epoch
// settings.rs
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")]
pub enum View { Cards, List }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "camelCase", default)]
pub struct Views { pub albums: View, pub artists: View, pub genres: View, pub playlists: View } // cards, cards, list, cards
pub fn set_view(views: &mut Views, tab: &str, view: View) -> Result<(), String> // unknown tab → Err("Unknown tab")
```

  - **`AppState` gains:**
    - `photo_version: AtomicU64`, starting at `start_version()`
    - `file_writes: Mutex<()>`, held by `edit_library` and by album photos for the whole batch
  - **Test helper:** a shared `#[cfg(test)] pub(crate) fn test_state(library: Library, generation: u64) -> AppState`
    replaces the backend tests' `app_state`. Its `root` is the library's root.
  - **Commands:**

    | Command | Returns |
    |---|---|
    | `pick_image()` | `Option<String>`: dialog-plugin filter "Images" (jpg, jpeg, png, webp, gif, bmp) |
    | `get_photos()` | `PhotosDto` |
    | `set_photo(target, imagePath)` | `EditReport` |
    | `remove_photo(target)` | `EditReport` |
    | `get_settings()` | `{ views }` |
    | `set_view(tab, view)` | `{ views }`; marks settings dirty |

    `set_photo` and `remove_photo` emit `photos-changed` when they succeed.
  - **`artwork` protocol:** registered in `main.rs` like `cover`, serving `artwork_response`.
  - **CSP:** `img-src` gains `artwork: http://artwork.localhost`.

- [ ] **Step 1: Write the failing tests** (in `photos.rs` and `settings.rs`):

```rust
#[test] fn album_photo_goes_into_every_song_and_bumps_the_version() // 2 WAVs + a PNG file →
    // report { updated: 2, failed: [] }; find_cover of each has mime "image/jpeg"; version went up
#[test] fn album_photo_keeps_the_playing_song_playing() // engine + ticker thread (as in the edit test):
    // after change_photo the same song is current, not paused, and not back at the start
#[test] fn album_photo_from_before_a_rescan_is_refused() // generation 2 vs 3 → Err("The library was
    // rescanned. Select the songs again"); files unchanged
#[test] fn removing_an_album_photo_counts_only_changed_songs() // one song with a cover, one without →
    // updated 1
#[test] fn artist_photo_is_saved_served_and_removed() // Artist "Yorushika": photos_dto.artists ==
    // ["yorushika"]; artwork_response(root, "/artist/yorushika") → 200 image/jpeg; remove → [] and 404
#[test] fn artwork_response_only_serves_photos() // "/unknown/x", "/artist/", "/artist/..%2F..%2Fx" → 404
#[test] fn an_unreadable_image_changes_nothing() // text file → Err starting "Couldn't open that image: ";
    // version unchanged
#[test] fn music_file_writes_wait_for_each_other() // hold state.file_writes; edit_library on a thread
    // hasn't finished after 100 ms; after the guard drops it finishes Ok
#[test] fn views_default_to_cards_except_genres()
#[test] fn old_settings_files_get_default_views() // JSON without "views" → defaults
#[test] fn set_view_changes_one_tab_and_rejects_unknown_tabs()
```

- [ ] **Step 2: Run them.** `cargo test -p music-desktop --bin music-desktop`. Expected: the build fails.
- [ ] **Step 3: Implement** per spec §3.1–3.4.
  - **Album photos:**
    - Refused while scanning ("Wait for the scan to finish before changing photos").
    - The generation is checked.
    - `prepare_photo` runs once.
    - Then each song goes through `write_track(&state.engine, path, || write_cover(path, …))` while
      `file_writes` is held.
    - `updated` counts `Ok(true)`. Failures carry `path_in(root, path)`.
  - **Artist, genre and playlist photos:**
    - Without a library root they give "Choose a music folder first".
    - Otherwise `photo_key(name)`, then save or remove.
  - **After any success**, `photo_version` goes up.
  - **`artwork_response`:**
    - Percent-decode the path, strip the leading `/`, then `split_once('/')` into kind and key.
    - Only `artist`, `genre` and `playlist` are served, read with `read_photo`.
    - Headers match `cover_response`.
- [ ] **Step 4: Run them again.** `cargo test --workspace` and `cargo clippy --workspace --all-targets`.
  Expected: everything passes, with 0 warnings.
- [ ] **Step 5: Commit.** Message: `feat(desktop): photo commands, the artwork protocol and view settings`.

### Task 5: Backend playlists

**Files:**
- Create: `desktop/src/playlists.rs`
- Modify: `desktop/src/backend.rs`, `desktop/src/commands.rs`, `desktop/src/main.rs`

**Interfaces:**
- Consumes:
  - Task 3 (all of `playlists.rs`)
  - Task 1 (`photo_key`, `rename_photo`, `remove_photo`)
  - `test_state` (Task 4)
- Produces:

```rust
#[derive(Default)] pub struct Playlists { /* playlists matched to the library, unreadable names, next revision */ }
#[derive(Debug, PartialEq, Serialize)] #[serde(rename_all = "camelCase")]
pub struct PlaylistsDto { pub playlists: Vec<PlaylistDto>, pub unreadable: Vec<String> }
#[derive(Debug, PartialEq, Serialize)] #[serde(rename_all = "camelCase")]
pub struct PlaylistDto { pub name: String, pub revision: u64, pub entries: Vec<EntryDto> }
#[derive(Debug, PartialEq, Serialize)] #[serde(rename_all = "camelCase")]
pub struct EntryDto { pub track_id: Option<TrackId>, pub label: String, pub duration_ms: Option<u64> }
#[derive(Debug, PartialEq, Serialize)] #[serde(rename_all = "camelCase")]
pub struct AddReport { pub added: usize, pub skipped: usize, pub playlists: PlaylistsDto }
pub fn reload(state: &AppState)
pub fn playlists_dto(state: &AppState) -> PlaylistsDto
pub fn create(state: &AppState, name: &str, ids: &[TrackId], generation: u64) -> Result<PlaylistsDto, String>
pub fn add(state: &AppState, name: &str, ids: &[TrackId], generation: u64) -> Result<AddReport, String>
pub fn remove(state: &AppState, name: &str, positions: &[usize], revision: u64) -> Result<PlaylistsDto, String>
pub fn move_in(state: &AppState, name: &str, positions: &[usize], to: usize, revision: u64) -> Result<PlaylistsDto, String>
pub fn rename(state: &AppState, name: &str, new_name: &str) -> Result<PlaylistsDto, String>
pub fn delete(state: &AppState, name: &str) -> Result<PlaylistsDto, String>
pub fn check_name(state: &AppState, name: &str, renaming: Option<&str>) -> Result<String, String>
```

  - **`AppState` gains:** `playlists: RwLock<Playlists>`.
  - **Scans:** `start_scan` calls `reload` after the new library is set, then emits `library-changed`
    and `playlists-changed`.
  - **Commands:**

    | Command | Calls |
    |---|---|
    | `get_playlists` | `playlists_dto` |
    | `create_playlist(name, trackIds, generation)` | `create` |
    | `add_to_playlist(name, trackIds, generation)` | `add` |
    | `remove_from_playlist(name, positions, revision)` | `remove` |
    | `move_in_playlist(name, positions, to, revision)` | `move_in` |
    | `rename_playlist(name, newName)` | `rename` |
    | `delete_playlist(name)` | `delete` |
    | `check_playlist_name(name, renaming)` | `check_name` |

    The changing commands emit `playlists-changed`, and also `photos-changed` when a photo was renamed
    or removed.
  - **Errors:**
    - "No playlist called \<name>"
    - "The playlist changed. Try again"
    - "The library was rescanned. Select the songs again"
    - "Couldn't save \<name>: \<reason>"

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn create_then_add_skips_songs_already_there() // create "Rainy days" with [0];
    // add [0, 1] → AddReport { added: 1, skipped: 1, .. }; the file lists both songs
#[test] fn remove_and_move_need_the_current_revision() // a stale revision → Err("The playlist changed.
    // Try again"); the current one works; the dto shows the new order
#[test] fn rename_moves_the_file_and_its_photo() // photo saved for "rainy days"; rename → "Sunny days":
    // old file gone, new file there, photos_dto playlists == ["sunny days"]
#[test] fn renaming_only_the_capitals_works() // "rock" → "Rock": the file is now "Rock.m3u8"
#[test] fn delete_removes_the_file_and_photo_but_not_the_songs()
#[test] fn adding_songs_from_before_a_rescan_is_refused()
#[test] fn playlists_follow_their_songs_when_a_rescan_renumbers_them() // playlist holds b.wav (id 0);
    // a.wav is added to the folder and the library rescanned (b is now id 1); after reload the entry's
    // track_id is 1
#[test] fn songs_not_found_stay_in_the_list() // file lines "#EXTINF:100,Gone" + "../gone.mp3" →
    // EntryDto { track_id: None, label: "Gone", duration_ms: Some(100000) }
#[test] fn unreadable_playlists_are_reported() // directory "Bad.m3u8" → dto.unreadable == ["Bad"]
```

- [ ] **Step 2: Run them.** `cargo test -p music-desktop --bin music-desktop playlists`. Expected: the build
  fails.
- [ ] **Step 3: Implement** per spec §3.1–3.2.
  - **Revisions:** every save or reload gives the playlist the next number from a counter in `Playlists`.
  - **Saving:** after writing a playlist, read it back and match it again, so the state shows exactly
    what's on disk.
  - **The playlists lock** is held only around state changes, never while emitting.
- [ ] **Step 4: Run them again.** `cargo test --workspace` and clippy. Expected: everything passes, with 0
  warnings.
- [ ] **Step 5: Commit.** Message: `feat(desktop): playlist commands`.

### Task 6: Settings, card and list views, round Artists cards

**Files:**
- Create:
  - `desktop/ui/js/settings.js`
  - `desktop/ui/js/pictures.js`
  - `desktop/ui-dev/tests/pictures.test.mjs`
- Modify:
  - `desktop/ui/index.html`, `desktop/ui/styles.css`
  - `desktop/ui/js/api.js`, `browse.js`, `groups.js`, `main.js`, `player.js`
  - `desktop/ui-dev/mock-tauri.js`

**Interfaces:**
- Consumes: `get_settings`, `set_view`, `get_photos` and `photos-changed` (Task 4).
- Produces:
  - **`api.js`:**
    - `setPhotoVersion(version)` and `photoVersion()`
    - `coverUrl(trackId, generation)`, which now ends in `?g=<generation>&v=<version>`
    - `artworkUrl(kind, key)`: `kind` is "artist", "genre" or "playlist";
      `convertFileSrc(kind + "/" + key, "artwork")` + `?v=<version>`
  - **`groups.js`:** `export const nameKey = (text) => text.normalize("NFC").toLowerCase()`, replacing the
    private `keyOf`.
  - **`pictures.js`:**
    - `pictureOf(kind, group, photos)` returns `{ round, photo, covers }`. `photos` holds sets of keys.
      - albums: `{ false, null, [coverId] }`
      - artists: `{ true, key or null, [coverId] }`
      - genres: `{ false, key or null, [] }`
      - playlists: `{ false, key or null, group.coverIds }`
    - `mosaicIds(tracks)`: the first song of each different album (album plus album artist, else
      artist), in order. That's four ids when there are four albums, the first song's id alone with
      fewer, and `[]` with no songs.
  - **`browse.js`:**
    - `createBrowser(root, { onOpen })` gains
      `show(kind, groups, { generation, view, photos, empty })` and an exported
      `picture(className, pic, generation)` element builder. It shows the photo, a 2 × 2 mosaic, one
      cover, or the note symbol.
    - Cards are `.card` (albums also `.album-card[data-key]`; artists `.card.round[data-name]`). Rows
      are `.group-row`, with `data-name`, or `data-key` for albums.
  - **`settings.js`:** `createSettings(root, { onChange })` returns `{ open(views) }`. Its DOM:
    - `#settings-button` (⚙, at the end of the top bar)
    - `#settings-dialog`
    - `input[name=view-albums|view-artists|view-genres|view-playlists][value=cards|list]`
    - `#settings-close`
  - **Page header:** `.page-cover` is rebuilt with `picture()`.
  - **Player bar:** its cover key includes `photoVersion()`.
  - **Mock:**
    - `get_settings` and `set_view` keep their state in memory.
    - `get_photos` returns `?artistPhoto=<name>` as one artist photo.
    - `convertFileSrc(_, "artwork")` returns a coloured SVG data URL.

- [ ] **Step 1: Write the failing node tests** (`pictures.test.mjs`):

```js
test("nameKey matches the core's photo_key", () => { // the same examples as the Rust test
  assert.equal(nameKey("Yoshimoto Ojisan"), "yoshimoto ojisan");
  assert.equal(nameKey("\u{1107}\u{1161}\u{1103}\u{1161}"), "바다");
});
test("artists use their photo, else a song's cover", …) // with key "ada lin" in photos.artists →
  // { round: true, photo: "ada lin", covers: [7] }; without → photo null
test("genres use their photo, else nothing", …)        // covers []
test("playlists use their photo, else their mosaic", …)
test("mosaicIds takes the first song of four different albums", …) // 5 songs over 4 albums → 4 ids;
  // 3 songs over 2 albums → [first id]; [] → []
```

- [ ] **Step 2: Run them.** `node --test "desktop/ui-dev/tests/*.test.mjs"`. Expected: FAIL, because
  `pictures.js` is missing.
- [ ] **Step 3: Implement** per spec §4.1–4.2.
  - Albums, Artists and Genres render with their saved view. Playlists comes in Task 8.
  - The Settings dialog makes `#app` inert while open, like the edit dialog, and closes on Esc and Close.
  - Choosing a view calls `set_view` and re-renders at once.
- [ ] **Step 4: Run them again.** The same node command. Expected: PASS.
- [ ] **Step 5: Verify with the mock**, in a fresh context. Expected:
  - (a) The defaults show: Albums as square `.album-card`s, Artists as round cards
    (`border-radius: 50%` on the picture), and Genres as `.group-row`s.
  - (b) Settings → Artists "List" switches to rows at once and sends
    `set_view { tab: "artists", view: "list" }`. Albums "List" shows rows whose details read
    "\<artist>, N songs".
  - (c) With `?artistPhoto=Ada Lin`, her card's image is the artwork data URL; other artists show song
    covers.
  - (d) Esc closes Settings, and Tab stays inside it.
  - (e) No console errors.
  - Take light and dark screenshots of the Artists cards and of Settings.
- [ ] **Step 6: Commit.** Message: `feat(desktop): settings with card or list views and round artist cards`.

### Task 7: Changing and removing photos

**Files:**
- Create: `desktop/ui/js/dialogs.js`
- Modify:
  - `desktop/ui/js/main.js`, `desktop/ui/js/browse.js`
  - `desktop/ui/index.html`, `desktop/ui/styles.css`
  - `desktop/ui-dev/mock-tauri.js`

**Interfaces:**
- Consumes:
  - `pick_image`, `set_photo`, `remove_photo` and `photos-changed` (Task 4)
  - `pictureOf` and `picture` (Task 6)
  - `problemLines` (`editor.js`)
- Produces:
  - **`browse.js`:** `createBrowser(root, { onOpen, onMenu })`. `onMenu(index, x, y)` fires on
    right-clicking a card or row.
  - **`dialogs.js`:** `createReportDialog(root)` returns `{ open(title, lines) }`. Its DOM:
    `#report-dialog`, `#report-title`, `#report-list` and `#report-close`.
  - **`main.js`:**
    - `toast(message, { persist: true })` returns a `close()` function.
    - The card/row menu offers Play, Change photo… and Remove photo. Remove photo is disabled when
      `pictureOf(..).photo` is null, except for albums.
    - The page's `#detail-more` (⋯) button offers the same photo items.
  - **Drop:** `window.__TAURI__.webview.getCurrentWebview().onDragDropEvent(handler)`.
    - Positions are physical pixels, so divide by `devicePixelRatio`.
    - `.page-cover.drop-target` shows while a file is over it.
    - A drop on it sets the open page's photo from `paths[0]`.
  - **Mock:**
    - `pick_image` returns `"C:\\Pictures\\photo.jpg"`, or `null` with `?pickCancel`.
    - `set_photo` and `remove_photo` honour `?photoDelay=<ms>` and `?photoFails=<n>` (for albums).
    - Version bumps emit `photos-changed`.
    - `window.__mockDrop(payload)` calls the drop handlers.

- [ ] **Step 1: Implement** per spec §4.3 (photo items) and §4.5.
  - **Album photos:**
    - A persistent toast reads "Saving the photo into N songs…" while Rescan and the folder button are
      disabled.
    - Then the toast reads "Saved the photo in N songs".
    - On failures, the report dialog shows "Some songs couldn't be saved" with
      `problemLines(report)`.
    - Removing reads "Removed the photo from N songs", or "These songs have no photo of their own" when
      `updated` is 0.
  - **`photos-changed`:** call `get_photos`, then `setPhotoVersion`, then re-render the tab, the page
    and the player bar.
- [ ] **Step 2: Verify with the mock**, in a fresh context. Expected:
  - (a) Right-click an artist → Change photo… sends `set_photo` with
    `{ kind: "artist", name }`. The card and its page header then show the artwork image.
  - (b) Remove photo brings back the song cover. On an artist without a photo, Remove photo is disabled.
  - (c) Change the photo of an album page with `?photoDelay=1500`:
    - the persistent toast and the disabled Rescan show meanwhile
    - then "Saved the photo in N songs" shows, N being the album's song count
    - the player bar's cover URL has a new `v`
  - (d) With `?photoFails=2`, the report dialog lists 2 files with their folders.
  - (e) `__mockDrop` over `.page-cover` outlines it on "over" and sets the photo on "drop". A drop
    elsewhere is ignored.
  - (f) With `?pickCancel`, nothing is sent.
  - (g) No console errors.
- [ ] **Step 3: Commit.** Message: `feat(desktop): change and remove photos, or drop one on a page`.

### Task 8: Playlists tab and pages

**Files:**
- Create: `desktop/ui/js/playlists.js`, `desktop/ui-dev/tests/playlists.test.mjs`
- Modify:
  - `desktop/ui/js/menu.js`, `tracklist.js`, `dialogs.js`, `browse.js`, `main.js`
  - `desktop/ui/index.html`, `desktop/ui/styles.css`
  - `desktop/ui-dev/mock-tauri.js`

**Interfaces:**
- Consumes:
  - the playlist commands and `playlists-changed` (Task 5)
  - `mosaicIds` and `pictureOf` (Task 6)
  - the photo actions and dialogs (Task 7)
- Produces:
  - **`menu.js` submenus:** an item `{ label, items: [...] }` gets `aria-haspopup="menu"` and a ▸.
    - It opens on hover, → or Enter. ← or Esc closes it.
    - It opens to the left when the right has no room, and scrolls when taller than the window.
  - **`tracklist.js` rows:**
    - A row may carry `key` (unique; it defaults to `id`) and `id: null` for a song not found.
    - A missing row has class `.missing` and "Not found" in the Album cell.
    - `selectedIds()` and `visibleIds()` return only rows that have an id.
    - The new `selectedKeys()` returns the selected rows' keys in view order.
    - `setSelection(keys)` selects by key.
    - `onPlay(ids, index)` gets the index within `visibleIds()`.
    - Double-click and Enter on a missing row do nothing.
  - **`playlists.js`:**
    - `playlistGroups(dto, tracksById)` returns
      `[{ name, key, revision, rows, trackIds, coverIds, durationMs }]`. `rows[i].key` is the position
      `i`.
    - `addedMessage(name, { added, skipped })` returns the toast text.
  - **`dialogs.js`:**
    - `createNameDialog(root, { check })` returns
      `{ open({ title, action, value }) → Promise<string | null> }`. Its DOM: `#name-dialog`,
      `#name-input`, `#name-problem`, `#name-save` and `#name-cancel`. `check` is called through
      `check_playlist_name`, debounced 150 ms.
    - `createConfirmDialog(root)` returns `{ open({ text, action }) → Promise<boolean> }`. Its DOM:
      `#confirm-dialog`, `#confirm-text`, `#confirm-ok` and `#confirm-cancel`.
  - **Markup:** `[role=tab][data-tab=playlists]`, `#new-playlist`, and `.playlist-card[data-name]` or
    rows.
  - **Mock:**
    - "Morning run" holds 5 songs; "Rainy days" holds 3 songs and 1 entry that isn't found.
    - Every playlist command works in memory, with revisions, duplicate skipping and name checks, and
      emits `playlists-changed`.

- [ ] **Step 1: Write the failing node tests** (`playlists.test.mjs`):

```js
test("playlistGroups keeps order, marks songs not found and adds up the length", …)
  // rows keys 0..n-1; the missing entry's row has id null and title "Gone"; trackIds skip it;
  // durationMs sums the found songs plus the missing entry's durationMs
test("addedMessage covers added, partly skipped and all skipped", () => {
  assert.equal(addedMessage("Rainy days", { added: 3, skipped: 0 }), "Added 3 songs to Rainy days");
  assert.equal(addedMessage("Rainy days", { added: 1, skipped: 0 }), "Added 1 song to Rainy days");
  assert.equal(addedMessage("Rainy days", { added: 2, skipped: 1 }),
    "Added 2 songs to Rainy days (1 was already in it)");
  assert.equal(addedMessage("Rainy days", { added: 1, skipped: 2 }),
    "Added 1 song to Rainy days (2 were already in it)");
  assert.equal(addedMessage("Rainy days", { added: 0, skipped: 3 }), "Rainy days already has these songs");
  assert.equal(addedMessage("Rainy days", { added: 0, skipped: 1 }), "Rainy days already has this song");
});
```

- [ ] **Step 2: Run them.** `node --test "desktop/ui-dev/tests/*.test.mjs"`. Expected: FAIL, because
  `playlists.js` is missing.
- [ ] **Step 3: Implement** per spec §4.2–4.4.
  - **Menus:**
    - Song menu: "Add to playlist ▸" holds "New playlist…", then the playlists A–Z. On playlist pages it
      also offers "Remove from playlist".
    - Card and row menus: "Add to playlist ▸" adds all of the group's songs. Playlists also get
      Rename… and Delete playlist…, in their ⋯ page menu too.
  - **The Playlists tab:** with no playlists it shows the exact empty text, and search filters the
    playlists by name.
  - **The Delete key** removes the selected songs on a playlist page.
  - **Play and Shuffle** use `trackIds`. Up next reads "Next from \<name>".
  - **Deleting the open playlist** goes back to the Playlists tab.
  - **Unreadable files:** each `unreadable` name is shown once as "Couldn't read the playlist \<name>".
- [ ] **Step 4: Run them again.** The same node command. Expected: PASS.
- [ ] **Step 5: Verify with the mock**, in a fresh context. Expected:
  - (a) The Playlists tab shows 2 cards; "Morning run" shows a 2 × 2 mosaic.
  - (b) Select 3 songs → Add to playlist ▸ → Rainy days sends `add_to_playlist` with those ids and the
    generation. The toast reads "Added 3 songs to Rainy days".
  - (c) Adding them again reads "Rainy days already has these songs".
  - (d) The submenu by keyboard: → opens it, ↓↓ moves, Enter picks, ← closes.
  - (e) New playlist…:
    - "con" shows "Windows doesn't allow that name" and Create is disabled
    - "Morning run" shows "There's already a playlist called Morning run"
    - a fresh name creates the playlist with the selected songs
  - (f) The Rainy days page shows a greyed "Gone" row with "Not found". Double-clicking it does
    nothing, and Play skips it.
  - (g) Delete removes the selected rows, sending `remove_from_playlist` with their positions and the
    revision.
  - (h) Rename… to "Sunny days" retitles the page.
  - (i) Delete playlist… shows "Delete Sunny days? Its songs stay in your library." Confirming goes back
    to the tab.
  - (j) Settings → Playlists "List" shows rows.
  - (k) No console errors.
  - Take light and dark screenshots of the tab and a page.
- [ ] **Step 6: Commit.** Message: `feat(desktop): playlists tab, pages and the Add to playlist submenu`.

### Task 9: Reordering playlists

**Files:**
- Modify:
  - `desktop/ui/js/tracklist.js`, `playlists.js`, `main.js`
  - `desktop/ui/styles.css`
  - `desktop/ui-dev/tests/playlists.test.mjs`
  - `desktop/ui-dev/mock-tauri.js`

**Interfaces:**
- Consumes: `move_in_playlist` (Task 5), and `selectedKeys` and row keys (Task 8).
- Produces:
  - **`tracklist.js`:** a new option `onMove(keys, gap)`.
    - Pointer-dragging the selected rows is on only when the option is given, the view isn't sorted and
      there's no search.
    - A `.drop-line` marks the gap, which is an index from 0 to the row count.
    - Dragging near the top or bottom edge scrolls.
    - A press that moves less than 4 px is still a click.
  - **`playlists.js`:**
    - `moveTarget(positions, gap)` returns `to` for `move_in_playlist`: the gap minus the moved
      positions before it.
    - `nudgeTarget(positions, delta, count)` returns `min(positions) + delta`, or `null` when that's
      below 0 or above `count − positions.length`.
  - **`main.js`:** Alt+↑/↓ on a playlist page calls `move_in_playlist` with `nudgeTarget`. While the view
    is sorted or searched, it does nothing.

- [ ] **Step 1: Write the failing node tests:**

```js
test("moveTarget turns a drop gap into the index in the list without the moved songs", () => {
  assert.equal(moveTarget([1, 3], 0), 0);
  assert.equal(moveTarget([1, 3], 2), 1);
  assert.equal(moveTarget([1, 3], 5), 3);
});
test("nudgeTarget moves the selection one place and stops at the ends", () => {
  assert.equal(nudgeTarget([2], -1, 5), 1);
  assert.equal(nudgeTarget([0], -1, 5), null);
  assert.equal(nudgeTarget([1, 2], 1, 5), 2);
  assert.equal(nudgeTarget([3, 4], 1, 5), null);
});
```

- [ ] **Step 2: Run them.** `node --test "desktop/ui-dev/tests/*.test.mjs"`. Expected: FAIL, because the
  exports are missing.
- [ ] **Step 3: Implement.** After a move, the moved songs stay selected at their new positions.
- [ ] **Step 4: Run them again.** The same node command. Expected: PASS.
- [ ] **Step 5: Verify with the mock**, on the Morning run page. Expected:
  - (a) Select rows 1–2 and drag them below the last row. A `.drop-line` shows while dragging.
    `move_in_playlist` is sent with `{ positions: [1, 2], to: 3, revision }`. The rows show in their new
    order, still selected.
  - (b) Alt+↓ on row 0 sends `to: 1`. Alt+↑ on row 0 sends nothing.
  - (c) While sorted by Title, dragging and Alt+↑/↓ do nothing. The same holds with a search typed.
  - (d) With the mock's `?moveStale`, the toast reads "The playlist changed. Try again" and the page
    shows the mock's list.
  - (e) A plain click still selects one row.
  - (f) No console errors.
- [ ] **Step 6: Commit.** Message: `feat(desktop): reorder playlists by dragging or with Alt+arrow keys`.

### Task 10: Real-app check, README and final checks

**Files:**
- Modify: `README.md`

- [ ] **Step 1: Update the README** with:
  - **photos:** where each kind is kept, and that album photos go into the files
  - **playlists:** `music\My Playlists\`, the files open in other players, and "Not found" entries
  - **Settings views**
  - **keys on playlist pages:** Alt+↑/↓ and Delete
- [ ] **Step 2: Verify in the real app** (debug build) on a scratch library of copies, following Global
  Constraints for launching and the settings backup:
  - **The library:** a FLAC from TIDAL Downloader, an M4A, and an MP3 album of at least 2 copies.
  - **Album photo:** set one on the album that's playing. Expected:
    - playback continues
    - the player bar shows the new cover
    - tagdump shows only the cover pictures changed, with `TIDAL_GUID`/`TIDAL_META`, every other field
      and every decoded sample identical
  - **Artist photo:** it shows on the round card and the page. The file is in
    `<scratch>\.artwork\artists\`.
  - **Playlist:** make one from 3 songs, drag one to the end, then rename it. Expected: the `.m3u8` reads
    back with `#EXTM3U`, relative `../` paths and the new order.
  - **Not found:** rename one copied file and rescan. Expected: its row is "Not found", and the file
    still holds its lines.
  - **Images:** no console errors about the content security policy for `artwork:`.
  - Close the test copy by its PID and restore the settings file.
- [ ] **Step 3: Run the final checks:**
  - `cargo test --workspace`
  - `cargo clippy --workspace --all-targets`, with 0 warnings
  - `node --test "desktop/ui-dev/tests/*.test.mjs"`

  Rebuild `target\release` only if the user's player isn't running.
- [ ] **Step 4: Commit.** Message: `docs: photos, playlists and views in the README`.
