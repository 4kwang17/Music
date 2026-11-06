# Future, Glass and Konosuba: their own layouts: design

Status: agreed in conversation on 2026-10-21 ("good").

## 1. Goal

The second batch of looks rebuilt to Blue Archive depth, each with a whole-window layout of its own (the
first batch, Vinyl / DJ / Neon, merged at 115713f). The user also replaced the Japanese Anime look with a
**Konosuba** look that has three characters to choose from.

| Question | Answer |
|---|---|
| Looks in this batch | **Future**, **Glass**, and **Konosuba**, which replaces Japanese Anime |
| Konosuba's settings | A character choice: **Megumin**, **Aqua**, **Darkness** |
| Character pictures | **One image per character**, the person's own, kept on this PC only (like Blue Archive's lobby image) |
| Approach | As batch 1: each look's stylesheet rearranges the window at ≥ 980 px and redraws it in CSS and inline SVG; small shared app changes (§3) |

References (web search, 2026-10-21): the FUI/HUD convention of telemetry around a central viewport, cyan or
amber on blue-black with red kept for errors (daisyUI trend overview); visionOS windows: glass by default, a
vertical tab bar of six or fewer items on the left, ornaments (floating control bars) overlapping a window's
bottom edge, a drag bar under each window (WWDC23 "Design for spatial user interfaces" notes).

No official art is drawn or bundled for Konosuba: the character names are labels, the colors and motifs are
drawn here, and the pictures are the person's own.

## 2. What the person sees

As in batch 1: every layout applies in windows 980 px and wider (`min-width: 981px`, so the shared
`max-width: 980px` rule that hides the panel never overlaps). Narrower windows keep the look's colors, type
and rows on the shared layout. No image files ship.

### 2.1 Future: a starship HUD

```
┌ ▸ SYS  music · 345 TRACKS · 03:12 ──────────── [search] ┐
│ DATA FEED          │      ╭───────────╮      │ TRAJECTORY│
│ ›01 DIVA ......2:55│    ╭─┤  (cover)  ├─╮    │ ›NEXT  …  │
│ ›02 …              │   (( ring = song  ))    │ ›      …  │
│ [SONGS][ALBUMS]…   │      ╰───────────╯      │           │
│                    │  TITLE · artist         │           │
├──────── ◀◀  ▶  ▶▶ · control strip · ▮▮▮ ─────────────────┤
```

- **Layout.** Three columns: the library on the left ("DATA FEED"), the radial viewport in the middle
  (now playing), Up next and lyrics on the right ("TRAJECTORY"). A status bar across the top (folder, track
  count, search) and a control strip across the bottom.
- **The viewport.** The cover, round, inside concentric rings: an outer ring that fills clockwise as the song
  plays (`--progress`), a dashed scan ring that turns while a song plays (spin hook, one turn per 12 s), tick
  marks around it. Under it the title in caps and the artist.
- **Data feed.** Songs as telemetry lines: `›` and the place number, the title, a dotted run, the length, in
  monospaced numbers; the playing line is highlighted with a moving scanline.
- **Tabs.** Targeting brackets `[ SONGS ]` above the feed; the chosen one is bright with corner ticks.
- **Trajectory.** Up next as a readout: `›NEXT` then the queue as numbered lines.
- **Colors.** Cyan on deep blue-black (dark); a pale instrument panel with dark-cyan lines (light). Red only
  for errors.
- **Full lyrics view.** Lines scroll like a readout; the sung line sits in a bright scanning band.

### 2.2 Glass: floating windows

```
   (the playing cover, blurred, fills everything)
 ┌○┐ ╭──────── library window ────────╮  ╭─ now playing ─╮
 │♪│ │  songs / albums …             │  │   cover       │
 │▦│ │                               │  │   title       │
 └○┘ ╰───────────────────────────────╯  ╰───────────────╯
          ▔▔▔▔▔                         ╭ ◀◀  ▶  ▶▶ ─────╮  ← ornament
                                        ╰───────────────╯
```

- **Layout.** No chrome: the blurred cover fills the window, and the library and the now-playing panel are
  separate rounded glass windows floating over it, with space between them. The header's folder and search sit
  in a slim glass bar at the top of the library window.
- **Tab bar.** A vertical pill of icon buttons with labels floating left of the library window (Songs, Albums,
  Artists, Genres, Playlists), like visionOS's tab bar.
- **Ornament.** The player controls are a glass bar under the windows, clear of them (the user chose no
  overlap on 2026-10-21: overlapping hid the last songs in the list).
- **Drag bars.** A short rounded bar under each window, as visionOS draws (decoration only).
- **Full lyrics view.** One large glass window over the blurred cover.
- **Light / dark.** Light: bright frosted glass, dark text. Dark: smoked glass, light text. Text contrast is
  checked against the glass composited over the darkest and lightest backdrop (a fallback solid panel when no
  cover).

### 2.3 Konosuba: the Adventurers' Guild

```
┌ ADVENTURERS' GUILD · search ──────────────────────────────┐
│ QUEST BOARD (wood, pinned parchment)  │ ╔ ADVENTURER CARD ╗ │
│ 📜 DIVA — Aiobahn …   Reward 2:55 ◆   │ ║ [cover] Name    ║ │
│ 📜 …                                  │ ║ Class  Arch Wiz.║ │
│ [Songs][Albums]… hanging signboards   │ ║ EXP ▰▰▰▱        ║ │
│                                       │ ╚═════════════════╝ │
│                                       │  (character picture)│
└── controls on the guild counter ───────────────────────────┘
```

- **Layout.** The quest board (library) on the left, the adventurer card and the character's picture on the
  right, the controls on a wooden guild counter across the bottom, the guild's sign board across the top (no words on it: the user's choice, 2026-10-21).
- **Quest board.** A wooden board; each song is a parchment quest notice pinned to it (a pin drawn at the
  top-left): title, artist, and "Reward 2:55" with a coin. Tabs are signboards hanging from chains.
- **Adventurer card.** The now-playing panel as a guild card (no heading text on it): the cover as the portrait, Name = title,
  Party = artist, Guild = album, Class = the character's class, and an EXP bar that fills as the song plays.
  Up next and lyrics below it as the card's "Quest log".
- **Character picture.** The person's picture of the chosen character stands beside / behind the card
  (bottom-right of the window), like Blue Archive's lobby image; none chosen → the card alone.
- **Characters:**

| | Colors | Class on the card | While playing |
|---|---|---|---|
| **Megumin** | crimson, black, gold | Arch Wizard | A magic circle (drawn SVG) turns behind the card. Pressing Play sets off an explosion: a flash and expanding rings, once, with no words (the user's choice, 2026-10-21) |
| **Aqua** | water blue, white | Arch Priest | Bubbles rise behind the card. Play sends out a water ripple |
| **Darkness** | gold, steel, navy | Crusader | Panels are riveted armor plates with a shield crest. Play flashes a glint across the card |

- **Full lyrics view.** A parchment scroll in the character's colors; the sung line in the character's
  color.
- **Light / dark.** Light: daylight guild (pale wood, parchment). Dark: a tavern at night (dark wood,
  lantern-warm parchment). Each character's colors adapt to both.

### 2.4 Settings

- The Look tile **Japanese Anime** becomes **Konosuba** (its own preview tile).
- With Konosuba chosen, two rows appear under the Look tiles:
  - **Character**: Megumin, Aqua, Darkness (radio chips). Changing it applies at once.
  - **Picture of Megumin** (or Aqua / Darkness, the chosen one): Choose image… / Change… / Remove, with the
    help text "Kept on this PC only. Transparent PNGs look best." — the same as Blue Archive's lobby row.
- Someone whose look was Japanese Anime opens on Konosuba with Megumin.

### 2.5 Everywhere

- Reduced motion: no turning, bubbles, bursts, ripples or glints.
- Contrast: `__contrast()` passes, and text and focus rings on drawn surfaces (wood, parchment, glass,
  plates) are checked separately: text ≥ 4.5:1, rings ≥ 3:1.
- Every control keeps a visible focus ring.
- Every other look stays pixel-identical (checked: Dusk, Blue Archive, Vinyl).

## 3. How it works

### 3.1 Settings

- `Look::Anime` becomes `Look::Konosuba` with `#[serde(alias = "anime")]`, so saved settings carry over.
- New `Character` enum (`megumin` default, `aqua`, `darkness`), and `Appearance.character` with the same
  `or_default` fallback. `set_appearance` gains a `character` argument.
- `appearance.js`: `LOOKS` entry `{ id: "konosuba", name: "Konosuba" }`; `CHARACTERS`; `normalizeAppearance`
  maps the old `"anime"` id to `"konosuba"` and adds `character` (default `"megumin"`), so the cached copy at
  start shows Konosuba too.
- `<html data-character="megumin|aqua|darkness">` while the look is Konosuba (removed otherwise); the look's
  stylesheet switches palettes and effects on it.
- `looks/anime.css` is deleted; `looks/konosuba.css` takes its link in `index.html`; `previews.css` gets the
  Konosuba tile (and loses the anime one).

### 3.2 Pictures

Blue Archive's lobby image becomes one of four **picture slots**: `bluearchive`, `megumin`, `aqua`,
`darkness`.

- Files in the config folder: `lobby.png` for `bluearchive` (unchanged, so an existing lobby image stays),
  `picture-megumin.png`, `picture-aqua.png`, `picture-darkness.png`.
- Commands `set_lobby_image` / `remove_lobby_image` gain a `slot` argument (unknown slot → error
  "Unknown picture"); same saving rules (PNG with transparency, ≤ 2048 px, temp file + rename).
- `SettingsDto.lobby: bool` becomes `pictures: string[]` (the slots that have a file).
- Served at `artwork://localhost/picture/<slot>` (404 without a file or for an unknown slot);
  `artwork://localhost/lobby` stays as the Blue Archive address.
- The window shows a slot's picture through `--lobby` and `has-lobby` as today, for whichever slot the
  current look and character use (Blue Archive → `bluearchive`; Konosuba → the character). Settings shows the
  matching row.

### 3.3 Layout mechanics

- Layouts set `.app`'s grid inside `@media (min-width: 981px)`.
- Future places the now-playing panel's two parts in different columns with `.panel { display: contents }`;
  the panel's "Now playing" landmark is checked with the accessibility tree in the harness (if it is lost, the
  panel keeps `display: grid` spanning the two right columns instead).
- Effects that play once on Play (Megumin's burst, Aqua's ripple, Darkness's glint) are CSS animations on a
  pseudo-element keyed to `html[data-playing]`; they replay each time playing starts because the attribute
  is removed on pause and added on play.
- Rotations (Future's scan ring, Megumin's magic circle) use the spin hook (`--spin-period`) on a dedicated
  `.np-spin`-classed element where possible, or a CSS animation gated by `html[data-playing]` and reduced
  motion.

## 4. Errors and edge cases

| Case | What the person gets |
|---|---|
| Saved look "anime" | Konosuba with Megumin |
| Unknown character in settings | Megumin |
| Picking an unreadable picture / cancelling | As the lobby image: toast with the error / nothing changes |
| A picture deleted outside the app | Nothing drawn, no broken icon |
| No cover (Glass) | The fallback solid backdrop; the windows still read |
| Nothing playing | Future: rings empty, "STANDBY"; Konosuba: a blank card "No quest accepted"; Glass: the now-playing window shows the usual "Nothing playing" |
| Window < 980 px | Shared layout with the look's colors |

## 5. Testing

- **Rust:** `Look` reads "anime" as Konosuba; `Character` defaults and round-trips; `parse_appearance` with a
  character; picture slots: save/remove per slot, `lobby.png` kept for `bluearchive`, unknown slot refused,
  `/picture/<slot>` serves PNG or 404, `SettingsDto.pictures` lists the slots with files.
- **UI (node --test):** `normalizeAppearance` maps "anime" → konosuba and fills `character`; the slot a look
  and character use (pure helper `pictureSlot(look, character)`).
- **Browser harness:** each look light + dark at 1280 × 800 (Songs, Albums, an album page, full view, playing
  and nothing playing); Konosuba × 3 characters; contrast on drawn surfaces (text 4.5, rings 3); 1000 / 960
  px; reduced motion; Tab-walk; Konosuba picture per character (choose for Megumin, switch to Aqua → no
  picture, back → Megumin's); Blue Archive's lobby image still works; Dusk, Blue Archive and Vinyl
  pixel-identical.
- **Real app:** test copy with its own identifier; switch through the three looks and characters.

## 6. Risks

- **`display: contents`** on the now-playing panel can drop its landmark in some engines; checked, with a
  fallback layout.
- **Glass over any cover**: a busy or very light cover can fight the text; the glass keeps enough opacity that
  the composited contrast check passes for black and white backdrops.
- **Konosuba naming**: the look uses the series' and characters' names as labels only; no logos or art.
