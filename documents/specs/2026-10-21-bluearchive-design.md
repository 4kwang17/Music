# Blue Archive look, game style: design

Status: agreed in conversation on 2026-10-21 ("approved").

## 1. Goal

Make the Blue Archive look feel more like the game's lobby and menus, and let the person put their own
lobby picture (a character, usually) into it.

The user asked for "actual in game sprite and layout". The app is shared with friends through its
installer, so it never contains the game's art, logos or characters: those belong to Nexon/Yostar. What
the user chose instead:

| Question | Answer |
|---|---|
| Direction | **A + B**: A, a game-style layout drawn from scratch (CSS and inline SVG only); B, a slot where the person picks their own lobby image, kept on their PC only |
| Where the lobby image shows | **Both**: the main window's backdrop, and beside the lyrics in the full lyrics view |
| Which looks | **Blue Archive only**; the other nine looks don't change |
| Approach | Restyle in `looks/bluearchive.css`, plus the few markup hooks it needs (not a separate "lobby" home screen) |
| The game's Tasks screen (follow-up, after the user pointed at bluearchive.wiki/wiki/Tasks) | **Lists as task cards**: the library views move to a left column of slanted category tabs, and song rows become task cards |

## 2. What the person sees

Everything in this section applies only while the look is Blue Archive, in both light and dark mode.

### 2.1 The layout (A)

- **Header as the lobby bar.** The folder name sits on a slanted white plate with a blue notch at its left
  end. The library status (`#library-status`, e.g. "345 songs") becomes a slanted stat chip with a
  music-note icon, like the game's currency chips. The diagonal stripes stay. (No halo at the bar's
  right end: removed at the user's request on 2026-10-21.)
- **Sky with clouds.** The window's sky gradient gets drawn clouds (inline SVG in the stylesheet as `data:`
  URLs, which the CSP allows; no image files). Panels (the library, the right panel, dialogs) are white
  and slightly see-through so the sky and the lobby image (§2.2) show behind them. A small blue triangle
  marks the top-left corner of each panel.
- **View tabs as the Tasks screen's category column.** The library tabs (Songs, Albums, Artists, Genres,
  Playlists) leave the header and stand as a column of slanted tabs down the left of the library, like
  the categories on the game's Tasks screen; the chosen one is blue with white text and the halo. Moved
  with CSS only: the tabs stay in the header's markup and keep their order. Up/Down arrows move between
  them as well as Left/Right (in every look). Under 860 px wide the tabs go back to the header row.
- **Song rows as task cards.** In the Songs view and on album, artist, genre and playlist pages, each song
  is a white card 64 px tall with a small gap between cards, like a row on the Tasks screen:
  - left: the title (bold), and under it the artist and album, muted;
  - the genre as a small slanted tag;
  - right: the album cover (40 px, the "reward" icon; a music-note tile when there's none), the length,
    and a slanted yellow ▶ button, like the game's Claim button. Clicking ▶ plays that song, the same as
    double-clicking the row. It's a mouse shortcut only: it isn't focusable and screen readers skip it,
    since Enter on a row already plays it.
  - The playing song's card has a blue edge and a blue progress gauge along its bottom that follows the
    song's position. Selected and focused cards keep the selection color and focus ring.
  - A song whose file is missing is a grey card.
  - The column header (Title, Artist, …) stays above the cards as a slim strip of slanted sort chips,
    still sorting as today.
- **Title strips.** Dialog titles and the right panel's tabs (Up next, Lyrics) sit in the game's title
  strip: a blue band, white text, and a yellow slash at the left end.
- **Player bar as the bottom menu.** The player is a white deck split into slanted segments (the track,
  the controls, the volume). Play/pause keeps the yellow halo.
- **Lyrics as MomoTalk chat.** In the Lyrics tab and in the full lyrics view, each synced line is a chat
  bubble: lines already sung are grey "received" bubbles on the left, the line being sung is a blue "sent"
  bubble on the right, and lines still to come are faded received bubbles. Plain (unsynced) lyrics and
  messages stay as they are. Done in CSS from the classes lyrics.js already sets (`.lyric`, `.lyric.sung`);
  earlier lines are matched with `:has(~ .lyric.sung)`.
- **The full lyrics view** gets a pink MomoTalk-style strip at the top of the lyrics column, with the
  song's title and artist.
- Everything already in the look stays: slanted buttons and tabs, the playing title on yellow, green checks
  in Settings. The halo over the playing cover was removed at the user's request on 2026-10-21.
- The look's colors still pass the app's contrast checks (`desktop/ui-dev/contrast.js`). Text on the
  see-through panels keeps at least 4.5:1 against the panel as composited over the sky.

### 2.2 The lobby image (B)

**Settings → Appearance.** Under the Look tiles, a **Lobby image** row, shown only while the look is Blue
Archive:

- With no image: **Choose image…**. With one: a small preview, **Change…** and **Remove**.
- Help text: "Kept on this PC only. Transparent PNGs look best."
- Choose opens the existing image picker (jpg, jpeg, png, webp, gif, bmp). Picking a file the app can't
  read shows the error in a toast and changes nothing.

**Main window.** With the tab column (windows 860 px and wider), the image stands in front, in the column
under the tabs, filling the space from just below the last tab down to the player (the user's choice on
2026-10-21, after the first version, behind the right panel, was nearly invisible). In narrower windows it
stands at the bottom right behind the panels, at up to 85% of the window's height (never wider than 45% of
the window). It isn't clickable and screen readers skip it. Without an image, the window looks as in §2.1.

**Full lyrics view.** The image stands in the left column in place of the big cover, its bottom on the
column's bottom. The cover becomes a small thumbnail beside the song's name; opening from the playing
cover morphs into that thumbnail, and clicking the thumbnail closes the view, as clicking the big cover
does today. Without an image, the view is as today.

**Where it's kept.** `lobby.png` in the app's config folder (`%APPDATA%\com.musicplayer.desktop\`, next to
`settings.json`). Never in `music/`, never in the installer, never sent anywhere. Switching to another
look keeps the file; it shows again when the look is Blue Archive again.

## 3. How it works

### 3.1 Saving the image

- New in `core/src/artwork.rs`: `prepare_lobby(path) -> Result<Vec<u8>>`. It decodes the image (first
  frame of a GIF), shrinks it to fit 2048 × 2048 when larger (Lanczos3, keeping the aspect ratio), and
  encodes PNG **keeping transparency**. Unlike `prepare_photo`, nothing is flattened onto white.
- `Paths` (desktop `backend.rs`) gets `lobby_file: app_config_dir/lobby.png`.
- Commands:
  - `set_lobby_image(path)`: prepare, then write `lobby.png` (written to a temporary file in the same
    folder, then renamed over the old one, so a failed write keeps the old image). Bumps `photo_version`
    and returns the new version.
  - `remove_lobby_image()`: deletes `lobby.png` if it's there (no error when it isn't), bumps
    `photo_version`, returns it.
- The settings the window loads (`SettingsDto`) gain `lobby: bool`, whether `lobby.png` exists, so the
  window knows at start whether to show it.

### 3.2 Serving it

`artwork://localhost/lobby?v=<photo version>` serves `lobby.png` as `image/png`, or 404 when there is no
file. It's handled in `artwork_response_for` before the music-folder kinds, reading from
`paths.lobby_file`, so it works even when no music folder is open. The version in the address makes a new
image show straight away despite the long cache lifetime.

### 3.3 In the window

- `appearance.js` (or the module that applies the look) sets `--lobby: url("artwork://…/lobby?v=…")` and a
  `has-lobby` class on `<html>` when the look is Blue Archive and an image exists; otherwise it removes
  both. Settings changes (choose, remove, switching looks) update them at once.
- The main-window image is a `::before` layer on the app container in `bluearchive.css`
  (`background: var(--lobby) no-repeat right bottom / contain`), under the panels, with
  `pointer-events: none`.
- The full view's image is a new empty element `.lv-lobby` in `.lv-side`, hidden unless `.has-lobby`, so
  the cover markup and the open/close morph in lyrics.js stay the same. Its `aria-hidden="true"`.
- Settings' Lobby image row lives in `index.html` beside the look tiles and is shown or hidden by
  `settings.js` when the chosen look changes.
- The mock harness (`desktop/ui-dev/mock-tauri.js`) gets `set_lobby_image` / `remove_lobby_image` stubs
  and serves a sample transparent PNG for the lobby address, so the look can be checked in a browser.

### 3.4 Task cards in the song list

- `tracklist.js` today lays rows out with a fixed `ROW_HEIGHT = 32`. It reads the row height from the
  look instead: a `--row-height` CSS variable on the list (32px unless a look sets it; Blue Archive sets
  72px: a 64 px card and an 8 px gap), read when the list is created, when the window resizes and when the look changes.
  Scrolling, keyboard paging, scroll-into-view, drag-to-reorder and the drop line all use that value.
- Each row gets two more cells: `cover` and `go` (the ▶). Both are `display: none` in every other look.
  The cover cell's image is only set when the look shows covers (a `--row-covers: 1` variable), so other
  looks make no extra cover requests. The cover is a CSS background, so a song without a cover shows the
  placeholder tile instead of a broken image.
- The ▶ cell's click plays that row's song through the same path as double-click.
- `tracklist` gets `setProgress(fraction)`. The player calls it whenever it updates the position (as often
  as the player bar updates, not every animation frame). It sets `--progress` on the playing row only.

## 4. Errors

| What happens | What the person gets |
|---|---|
| The picked file isn't an image the app can read | Toast with the error ("Couldn't read that image: …"); the old image, if any, stays |
| Writing `lobby.png` fails (disk full, permissions) | Toast with the error; the old image stays (temporary file + rename) |
| `lobby.png` was deleted outside the app | The address answers 404, the image just doesn't show; the next start reports `lobby: false` |
| A huge image (e.g. 8000 × 8000) | Shrunk to fit 2048 × 2048 before saving |
| The window is narrow (under 860 px) | The main-window image keeps its 45% width limit; in the full view the narrow layout hides the lobby image and shows the cover as today |

## 5. Testing

- **Rust (core):** `prepare_lobby` keeps an alpha channel (a half-transparent PNG comes back
  half-transparent); shrinks a 3000 × 1500 image to 2048 × 1024; refuses a text file.
- **Rust (desktop):** setting the image writes `lobby.png` and bumps the version; removing deletes it and
  is fine when there's nothing to remove; the lobby address serves `image/png`, and 404 when there's no
  file; a failed prepare leaves the old file untouched; `SettingsDto.lobby` follows the file.
- **UI (node --test):** the pure part of choosing the address and class (look + has-image → `--lobby`
  value or none); the pure row-range arithmetic of the virtual list with 32 px and 72 px rows (which rows
  are drawn for a scroll position, where index N scrolls to).
- **Browser harness (task cards):** with Blue Archive on, scroll the 345-song mock list to the end and
  check the last song is fully visible; keyboard Page Down / End land on the right rows; ▶ plays the
  clicked card's song; drag-to-reorder in a playlist drops at the right gap; the playing card's gauge
  moves; in another look the rows are 32 px with no cover cells and no cover requests.
- **Browser harness:** screenshots of light and dark mode, with and without a lobby image, main window and
  full view; `__contrast()` reports no failures for Blue Archive in either mode; the other nine looks
  unchanged (a screenshot of one other look before and after).
- **Real app:** choose a transparent PNG, check both places, switch look away and back, remove it.

## 6. Risks

- **See-through panels and contrast.** Text sits over a busy picture. Panels stay at least 88% opaque, and
  the contrast check runs on the composited panel color.
- **`:has()` and backdrop work in WebView2** (Chromium); the mock harness runs Chromium too, so what the
  screenshots show is what the app shows.
- **The row height becoming a variable touches every look's song list.** The default stays 32 px, and
  the harness checks one other look's list before and after.
- **Fewer songs on screen.** With 72 px rows, about half as many songs fit as today. That's the price of
  the Tasks look, and it only applies to Blue Archive.
- **Copyright.** The app ships no game art. The help text says the image stays on this PC, and nothing
  sends it anywhere.
