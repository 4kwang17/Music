# egui everywhere, phase 4a: browsing, pages, menus, playlists and photos — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `music-app`'s Albums, Artists, Genres and Playlists tabs (cards or a list), each group's page (picture, Play, Shuffle, ⋯, its songs), the right-click menus for songs and groups (Play next, Add to queue, Add to playlist ▸, photos, playlist rename/delete), the playlist page's moves and removal, and the name and confirm dialogs. Edit… and the other dialogs come in 4c, Settings in 4b.

**Architecture:** The Songs tab's list logic moves into a reusable `SongList<R: SongRow>` (search, sort, selection, play request, playlist order), used by the Songs tab and by every page. `Model` gains the groups (phase 1's `view::groups`, `view::playlists`, `view::pictures`) built when the library, aliases, language or playlists change. Drawing in `app/src/ui/{browse,page,menu,dialogs}.rs`; backend calls that write files run on a thread and report back as toasts.

**Spec:** `docs/superpowers/specs/2026-11-05-egui-everywhere-design.md` (§5 Songs, Browse, Photos, Dialogs; §6.2)

## Global Constraints

- Text is the web UI's (main.js, browse.js, index.html): menu labels, toasts (`Playing next: …`, `addedMessage`), empty texts, dialog titles and buttons.
- Actions that finish later (after a dialog) carry the scan generation they were made in; the backend refuses a stale one (as main.js's `scan`).
- File-writing calls (`create_playlist`, `add_to_playlist`, `rename/delete_playlist`, `move_in/remove_from_playlist`, `set/remove_photo`) run off the UI thread.
- Nothing moves (§6.2); every list draws only what's in view.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Branch `egui-browse` from `main`; merge locally.

## Review Focus

1. **Groups after a rescan or an alias change**: an open page finds its group again (`find_group`) or closes; never shows another group's songs. Test in Task 3.
2. **A playlist page with songs not found**: they show greyed "Not found", can't play, and are counted. Task 2/5.
3. **Moving playlist rows** only while unsorted and unsearched (tracklist.js `canMove`); Alt+↑/↓ stops at the ends. Task 5.
4. **Thousands of artists or albums**: the card grid and the list draw only rows in view. Task 4.
5. **A name dialog**: an empty name, a name a playlist already has, characters a file can't have — the backend's `check_playlist_name` message shows and Create stays off. Task 6.

---

### Task 1: Photos as bytes

**Files:** `backend/src/api/photos.rs`.

- `pub fn photo_image(&self, kind: PhotoKind, key: &str) -> Option<Vec<u8>>` on `Backend` (a free function over `AppState` for the test): the artist/genre/playlist photo's JPEG bytes from the music folder's `.artwork`.
- [ ] Test `photo_image_gives_a_saved_photo` (save one with `music_core::artwork::save_photo` in a temp root, read it back; a missing key → `None`). FAIL → implement → PASS. Commit.

### Task 2: `SongList`, for the Songs tab and every page

**Files:** Create `app/src/songlist.rs`; Modify `app/src/model.rs`, `app/src/ui/songs.rs`, `backend/src/view/songs.rs` (`SongRow` gains `fn track_id(&self) -> Option<TrackId>`).

**Interfaces:**
- `pub struct SongList<R>` with the methods `Model` has today for the list (`set_rows(Vec<R>, keep: bool)`, `set_query`, `visible`, `rows`, `click_header`, `sort`, `click_row`, `select_all`, `move_focus`, `is_selected`, `selected_keys`, `selected_ids`, `focus`, `play_request` (only rows with a track; the start mapped into them)), keyed by row index for playlists (`PlaylistRow::key`) and track id otherwise; `movable(&self) -> bool` (a playlist, unsorted, unsearched).
- `Model` keeps its API, delegating to a `SongList<ShownTrack>`; its tests stay and pass unchanged.
- `ui::songs::show` takes `&mut SongList<R>` and greys rows without a track ("Not found" in the artist column, as tracklist.js).
- [ ] Tests (songlist.rs): `play_request_skips_songs_not_found`, `only_an_unsorted_unsearched_playlist_moves`, `selection_keys_are_playlist_positions`. FAIL → implement → PASS; Model's existing tests still pass. Commit.

### Task 3: Groups in the model

**Files:** `app/src/model.rs`.

**Interfaces:**
- `Model::set_playlists(PlaylistsDto)`, `set_photos(PhotosDto)`; `groups(&self, tab: Tab) -> GroupsView` with `pub enum GroupsView<'a> { Albums(Vec<&'a AlbumGroup>), Artists(..), Genres(..), Playlists(..) }` filtered by the search (`view::songs::group_matches`); `group_status(tab)` ("12 albums", "3 of 12 albums"); `group_empty(tab) -> String` (main.js renderBrowse's texts).
- `pub enum Page { Album(String key), Artist(..), Genre(..), Playlist(String name) }` kept in `Model`; `open_page(tab, index)`, `close_page()`, `page_list(&mut self) -> Option<&mut SongList<..>>` (the page's songs: album/artist/genre as `ShownTrack`s, a playlist as `PlaylistRow`s), `page_title()`, `page_subtitle()`, `page_meta()` ("12 songs, 52 min"; artists: "12 songs, 3 albums, 52 min"); after a rebuild the page finds its group again (`find_group`) or closes.
- [ ] Tests: `groups_follow_the_search`, `the_status_counts_groups`, `an_open_page_follows_its_group_after_a_rescan`, `a_page_whose_group_is_gone_closes`, `page_lines_read_as_in_the_web_ui`. Commit.

### Task 4: The browse tabs

**Files:** Create `app/src/ui/browse.rs`, `app/src/photos.rs` (photo textures by kind+key+version, like `covers.rs`).

- Cards (a grid of 180-point cards: picture, name, details) or a list (48-point rows: round avatar for artists, name, details), per `Settings::views`; only rows in view are drawn (`ScrollArea::show_rows` over rows of cards). Picture per `view::pictures::picture_of`: the photo, a 2×2 mosaic of four covers, one cover, or the note. Click opens the page; right-click opens the group menu (Task 6). The Playlists tab has "New playlist" above.
- [ ] Screenshot each tab in cards and list (`--shot`, with `"views"` in the test settings). Commit.

### Task 5: Pages

**Files:** Create `app/src/ui/page.rs`; Modify `app.rs`, `keys.rs`.

- Header: back (Esc), picture (the page's), title, subtitle (album: artist), meta, Play, Shuffle (`set_shuffle(true)` then play), ⋯ (the group menu). The songs below with `ui::songs::show` on the page's `SongList`.
- Keys: Esc closes the page (after clearing a search, main.js order); on a playlist page Alt+↑/↓ moves the selection (`view::playlists::nudge_target`) and Delete removes it.
- [ ] keys test `alt_arrows_and_delete_on_a_playlist_page`; FAIL → implement → PASS; screenshot an album page and a playlist page with a song not found. Commit.

### Task 6: Menus, dialogs, playlists and photos

**Files:** Create `app/src/ui/menu.rs`, `app/src/ui/dialogs.rs`; Modify `app.rs`.

- Song menu (main.js songMenu): Play, Play next, Add to queue, Add to playlist ▸ (New playlist…, then each A–Z), Edit… (toast "Coming in a later version" until 4c), on a playlist page: Remove from playlist. Toasts as main.js.
- Group menu (groupMenu): Play, Add to playlist ▸, Change photo…, Remove photo (off when no own photo; albums always on), on playlists Rename…, Delete playlist….
- Name dialog (new/rename: the backend's `check_playlist_name` message under the field, the button off while there is one), confirm dialog ("Delete {name}? Its songs stay in your library.", Delete).
- Change photo… picks an image (`rfd`), then `set_photo`; dropping an image file on a page's picture does the same (where the system gives dropped files).
- [ ] Tests (pure parts in `model.rs`/`dialogs.rs`): `queue_toasts_name_one_song_or_count_them`, `the_add_to_playlist_menu_lists_new_then_playlists_a_to_z`, `the_name_dialog_waits_for_a_good_name`. FAIL → implement → PASS. Commit.

### Task 7: Checks and merge

- [ ] Checklist `docs/superpowers/checklists/2026-11-06-egui-browse.md` (format as before).
- [ ] `cargo test --workspace --all-targets --no-fail-fast` (only the 3 known sidecar failures), clippy (only `media.rs`), node 76, `desktop/` unchanged, `app/cross-check.sh`. Final review; fix pass; merge.
