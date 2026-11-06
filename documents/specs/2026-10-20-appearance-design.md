# Appearance settings design (sub-project E)

Date: 2026-10-20
Status: approved in chat; awaiting written-spec review
Builds on: `2026-10-20-photos-playlists-design.md` (merged to `master`)

## 1. Goal

Let the user make the app's appearance their own, from the Settings dialog:

- **Color:** Match Windows (the default), Light or Dark.
- **Accent:** "Look's own" (the default) or one of ten colors.
- **Look:** one of ten designed looks: Dusk (today's), Glass, Studio, Vinyl, Neon, Future, DJ,
  Material Grey, Japanese Anime and Blue Archive.

### Decisions (from the user)

| Topic | Decision |
|---|---|
| "Aesthetics" | Whole-look presets, each designed as a set |
| Looks | The ten above |
| Accent | Curated swatches plus "Look's own"; no free color picker, no accent taken from the cover |
| Light and dark | Every look comes in both |
| Building the looks | A stylesheet per look, switched at runtime |

## 2. Settings and backend (`desktop/src`)

### 2.1 Stored settings

`settings.json` gains:

```json
"appearance": { "colorMode": "system", "accent": "own", "look": "dusk" }
```

- `colorMode`: `system`, `light` or `dark`.
- `accent`: `own`, `rose`, `red`, `orange`, `amber`, `lime`, `green`, `teal`, `sky`, `blue` or `violet`.
- `look`: `dusk`, `glass`, `studio`, `vinyl`, `neon`, `future`, `dj`, `material`, `anime` or
  `bluearchive`.
- A missing `appearance`, or a field holding a value the app doesn't know (written by another
  version), falls back to that field's default. The other fields, and the rest of the settings, are
  kept.

In `desktop/src/settings.rs`: `Appearance { color_mode: ColorMode, accent: Accent, look: Look }`, three
enums with the values above, each field deserialized leniently.

### 2.2 Commands

- `get_settings` returns `SettingsDto { views, appearance }`.
- `set_appearance(colorMode, accent, look)` saves the appearance, applies the color mode to the
  window, and returns the `SettingsDto`. An unknown value is refused with "Unknown appearance" (the
  interface never sends one).

### 2.3 Light and dark

- The color mode sets the app's window theme: `system` → none (follow the system), `light` → Light,
  `dark` → Dark, with `AppHandle::set_theme`, at startup (in `setup`) and in `set_appearance`.
- The web view gets the theme from the window: on Windows a theme change sets WebView2's preferred
  color scheme (tauri-runtime-wry 2.12 and wry 0.57 do this on every `ThemeChanged`); on macOS the web
  view follows the window's appearance. So stylesheets style dark with the standard
  `@media (prefers-color-scheme: dark)`, the title bar matches, scrollbars and form controls follow,
  and "Match Windows" follows a system change live.
- After a restart in a forced mode, the first frame must already be in that mode. If it isn't, the
  plan's fallback is creating the main window with the saved theme.

## 3. Stylesheets (`desktop/ui`)

### 3.1 The shared layout: `styles.css`

It keeps what every look shares: the page structure, sizes, positions and spacing, the 32 px song
rows and the table's columns (the scrolling table's arithmetic depends on them), the header's and
player bar's heights, stacking and behavior. It holds no color, font, corner or shadow values of its
own: where it needs one, it names the look's value (`var(--surface)`), so a look that only sets its
values still gets a complete, consistent app.

The first step moves today's values into `looks/dusk.css` with no visible change, checked with
before and after screenshots.

### 3.2 A stylesheet per look: `looks/<look>.css`

Each is that look's whole visual layer. It sets the values below on `:root` (light) and again inside
`@media (prefers-color-scheme: dark)`, and it may restyle any part of the app where its design calls
for it.

| Values | Meaning |
|---|---|
| `--bg`, `--surface`, `--raised`, `--line` | Page background, panels, raised controls, dividers |
| `--text`, `--muted` | Text and secondary text |
| `--look-accent`, `--look-on-accent` | The look's own accent, and text on it |
| `--select` | Selected rows; made from `var(--accent)` (e.g. `color-mix()`) so the accent reaches it |
| `--menu-shadow` | Menus and dialogs |
| `--font-ui`, `--font-record`, `--font-numbers` | Interface, titles of the record playing, times and counts |
| `--radius-small`, `--radius`, `--radius-large` | Corners of small controls, panels, pictures and dialogs |
| `--horizon` | The playback line in the player bar |

The shared layout sets `--accent: var(--look-accent)` and `--on-accent: var(--look-on-accent)`;
everything that shows the accent uses `--accent`.

A look must not change the 32 px row height, the table's columns, the header and player bar heights,
`[hidden]`, or anything the scripts measure.

### 3.3 Switching

- `index.html` links all ten look stylesheets. Only the chosen one has `media="all"`; the others have
  `media="not all"`, so they're loaded but off. Switching flips the two `media` values: no reload, no
  flicker.
- A small boot script (`js/boot.js`, a plain script in `<head>`) reads the last appearance from the
  window's storage (`music-player.appearance`) and, before the page draws, switches on that look and
  sets `data-accent` on `<html>`. With nothing stored, or no storage, it uses Dusk and Look's own.
- Once `get_settings` answers, `settings.json` wins: the interface applies it and updates the stored
  copy.
- A look switches on only if its stylesheet loaded; if it didn't, the current look stays and a toast
  says "Couldn't load that look".

### 3.4 Accent: `looks/accents.css`

Always on. For each swatch, `:root[data-accent="<swatch>"]` sets `--accent` and `--on-accent`, and
again inside the dark media query. "Look's own" (`data-accent="own"`) has no rules, so the look's own
values show.

### 3.5 Hooks the looks may use

- `--now-cover` on `<html>`: the playing song's cover URL, or `none`. The player sets it; Glass draws
  it.
- `data-cue="0"`…`"7"` on genre cells, genre cards and rows: a fixed slot per genre name (the same
  genre, the same slot, everywhere). DJ colors them.
- Existing attributes and classes (`data-tab`, `.page-cover`, `#pt-cover`, `.card`, `.row.current`…).
  Japanese Anime's katakana subtitles are CSS content on `[data-tab]` and page headings.

### 3.6 The Settings dialog

An **Appearance** section above Library views:

- **Color:** three radio buttons: Match Windows ("Match system" on macOS), Light, Dark.
- **Accent:** a radio group of eleven round swatches. "Look's own" comes first and shows the current
  look's own accent (`var(--look-accent)`); the others show their color for the current mode. Each
  has a name for screen readers and as a tooltip.
- **Look:** a radio group of ten tiles in a grid. Each tile is a small drawing of the look (its
  background, a panel, a title line and a play button in its own accent) with its name below. The
  drawings come from `looks/previews.css`, which is always on, since the other looks' stylesheets
  are off.
- Arrow keys move within a group; Space and Enter pick. Choices apply at once and are saved.
- The dialog widens to fit the tiles and scrolls when the window is short.

## 4. The looks

Values are given as light / dark. Every look keeps a Korean and Japanese fallback in its fonts
(Malgun Gothic and Yu Gothic UI on Windows, Apple SD Gothic Neo and Hiragino Sans on macOS), and uses
only fonts already on the system.

| Look | bg | surface | raised | line | text | muted | own accent / text on it |
|---|---|---|---|---|---|---|---|
| Dusk light | #f5f3f8 | #ffffff | #ece8f2 | #e1dce9 | #221c2e | #6c647d | #c2366b / #ffffff |
| Dusk dark | #15121d | #1c1827 | #262033 | #2d2740 | #f2edf5 | #a39bb4 | #ffb25b / #241a12 |
| Glass light | #e9ecf4 | #f7f8fb | #eceff6 | #d9deea | #14161c | #4b5261 | #4a55c8 / #ffffff |
| Glass dark | #11131a | #1b1e27 | #242834 | #2e3342 | #f4f6fb | #b3bacb | #a8b1ff / #14163a |
| Studio light | #ececec | #f7f7f7 | #e2e2e2 | #d0d0d0 | #1a1a1a | #575757 | #9a5600 / #ffffff |
| Studio dark | #161616 | #1e1e1e | #262626 | #303030 | #e8e8e8 | #a0a0a0 | #ffb020 / #1a1205 |
| Vinyl light | #f2ebe0 | #faf6ef | #e8dfd1 | #dccfbb | #2a1f17 | #6b5a4a | #8c2a2a / #fff6ea |
| Vinyl dark | #18120e | #211912 | #2b2118 | #3a2c20 | #f3e9da | #b9a58c | #e0b04a / #1e1508 |
| Neon light | #ffffff | #f6f4fb | #ece8f7 | #dcd5ee | #0d0a14 | #5a5370 | #c8006f / #ffffff |
| Neon dark | #07060b | #0f0d16 | #18152a | #2a2540 | #f7f3ff | #a59cc0 | #ff2e97 / #14000b |
| Future light | #f2f7fa | #ffffff | #e5eef4 | #c9dbe6 | #0b1a26 | #4d6577 | #00719f / #ffffff |
| Future dark | #050b14 | #0a1422 | #0f1d30 | #17304a | #e6f6ff | #8fb3c9 | #00e5ff / #001820 |
| DJ light | #e9ebee | #f6f7f9 | #dde1e6 | #c9ced6 | #121418 | #4f5661 | #b44800 / #ffffff |
| DJ dark | #0d0e10 | #15171a | #1e2125 | #2a2e33 | #eceff3 | #9aa2ad | #ff6a00 / #160800 |
| Material Grey light | #f9f9f9 | #f3f3f3 | #e8e8e8 | #c4c7c5 | #1b1b1b | #474747 | #5d5f5f / #ffffff |
| Material Grey dark | #131313 | #1f1f1f | #2a2a2a | #444746 | #e3e3e3 | #c4c7c5 | #c6c6c7 / #2f3131 |
| Japanese Anime light | #f4f8ff | #ffffff | #ffeef6 | #f3c9dc | #2a1b3d | #6b5a80 | #cc1a74 / #ffffff |
| Japanese Anime dark | #141029 | #1c1736 | #261f47 | #3a2f63 | #fbf3ff | #b9a9d6 | #ff8cc6 / #2a0c1d |
| Blue Archive light | #eaf6ff | #ffffff | #e3f1fc | #c4def3 | #1d2b45 | #536580 | #0a72c2 / #ffffff |
| Blue Archive dark | #0e1a2e | #15243b | #1c2f4b | #27405f | #eef6ff | #a6bdd6 | #4cb8ff / #04121f |

### 4.1 Dusk

Today's look, unchanged. Segoe UI Variable for the interface; the playing title and the library name
in Sitka (a serif). Corners of 6 to 12 px. Signature: the sunset playback line (#ffb25b → #f2685a →
#c2366b).

### 4.2 Glass

The playing song's cover, enlarged and blurred (about 60 px), fills the window behind everything,
under a light veil (about 55 % white) or a dark one (about 60 % black). Panels are see-through with a
backdrop blur; their solid values above are the fallback and what the contrast checks use. With
nothing playing, a soft gradient in the look's colors. Type: Segoe UI Variable Display for titles,
Text for the rest (SF Pro on macOS). Corners: 14 px panels, 10 px buttons; soft, wide shadows.

### 4.3 Studio

Calm and precise, like pro audio software: neutral grays with no tint, flat (no shadows), 3 px
corners, hairline dividers. Headings in Bahnschrift (DIN Alternate on macOS); times and counts in
tabular figures. The playing row is marked by a thin amber bar, like a level meter.

### 4.4 Vinyl

Record-store warmth. Titles, headings and the library name in a bookish serif (Constantia, then
Georgia; Iowan Old Style on macOS); the song table in Segoe UI. Corners of 2 px. Album cards and the
page picture are record sleeves: a black disc with grooves peeks out to the right of the cover and
slides out a little further on hover. A faint paper grain on the page.

### 4.5 Neon

Night-club contrast. Headings and the playing title in Bahnschrift SemiBold Condensed (Avenir Next
Condensed on macOS); the rest in Segoe UI. Corners of 8 px. The accent, the playback line and the
playing song glow (accent-colored shadows), more strongly in dark.

### 4.6 Future

A heads-up display. Bahnschrift for the interface (Avenir Next on macOS), Cascadia Mono for times and
counts (SF Mono on macOS). Panels are square with 8 px cut corners and thin bracket marks at two
corners; a faint 24 px grid lies behind the page.

### 4.7 DJ

A DJ booth. Segoe UI Variable; the time and counts large, in Bahnschrift with tabular figures.
Corners of 4 px. The playback line is drawn as a waveform: bars from a repeating gradient, the played
part in the accent. Genres carry one of eight hot-cue colors (red, orange, yellow, green, cyan, blue,
violet, pink) through `data-cue`, the same color for a genre everywhere, as a small marker beside the
genre's name (never behind text); `dj.css` defines both modes' cue colors.

### 4.8 Material Grey

Material 3 with a grey base. Roboto when installed, else Segoe UI Variable (SF Pro on macOS). No
borders: surfaces are told apart by tone. Corners of 12 px on cards and 28 px on dialogs; tabs and
buttons are pills; the play button is a 16 px rounded square; the selected tab and items are tonal
pills.

### 4.9 Japanese Anime

Yu Gothic UI (Hiragino Sans on macOS), headings bold. Corners of 16 px; badges and buttons look like
stickers (a 2 px outline and an offset shadow). Halftone dots in the header and page header, speed
lines behind the playing title, a sakura-to-sky playback line, and decorative katakana subtitles on
the tabs and headings (ソング, アルバム, アーティスト, ジャンル, プレイリスト), hidden from screen readers.

### 4.10 Blue Archive

Inspired by the game's interface; no game logos, characters or artwork. Noto Sans JP or KR when
installed, else Segoe UI Variable Display, Yu Gothic UI and Malgun Gothic; headings bold. A pale sky
gradient behind the page; white panels with 6 px corners; buttons and tabs slanted like
parallelograms; a halo ring above the playing cover and under the active tab; the playing title
highlighted in yellow (#ffd43b, navy text); green checkmarks on the Settings choices; a few diagonal
stripes in the header.

## 5. Accent swatches

| Swatch | Light | Text on it | Dark | Text on it |
|---|---|---|---|---|
| Rose | #c2185b | #ffffff | #ff7aa8 | #2a0716 |
| Red | #c62828 | #ffffff | #ff6b6b | #2a0505 |
| Orange | #c2410c | #ffffff | #ff8a3d | #2a1203 |
| Amber | #955200 | #ffffff | #ffb547 | #2a1a03 |
| Lime | #4b7a0e | #ffffff | #a3e635 | #142004 |
| Green | #1b7f3b | #ffffff | #4ade80 | #04210f |
| Teal | #0f766e | #ffffff | #2dd4bf | #03211e |
| Sky | #0369a1 | #ffffff | #38bdf8 | #04182a |
| Blue | #2952cc | #ffffff | #7aa2ff | #0a1533 |
| Violet | #6d3fd1 | #ffffff | #b294ff | #1c0d3d |

Every look × mode × accent (220 combinations) meets: text at least 7:1 and secondary text at least
4.5:1 on the background, panels and raised controls; the accent at least 3:1 against the background
and panels; text on the accent at least 4.5:1. The values above were checked against these.

## 6. Testing

- **Rust (`settings.rs`):** the appearance is saved and loaded; a file without `appearance` loads the
  defaults; an unknown value in one field gives that field's default and keeps the others;
  `set_appearance` refuses unknown values.
- **Node (`desktop/ui-dev/tests`):** reading and writing the stored copy (unknown or broken values →
  defaults); the swatch and look lists match the ids in §2.1.
- **Browser mock:**
  - For all 220 combinations, the computed values meet the contrast rules in §5, and every look
    defines every value in §3.2.
  - Screenshots of all 20 look and mode pairs, inspected.
  - Switching applies at once with no reload; a reload opens in the chosen look and accent.
  - Settings works by keyboard.
- **Dusk unchanged:** screenshots before and after moving today's values into `looks/dusk.css` match.
- **Real app:** after a restart in a forced mode the first frame is in that mode and the title bar
  matches; Match Windows follows a system change; the look and accent survive a restart; no console
  errors.

## 7. Error handling

| Situation | What happens |
|---|---|
| Unknown or missing settings | That field's default (§2.1) |
| No window storage | Dusk and Look's own until `get_settings` answers |
| A look's stylesheet didn't load | The current look stays; toast "Couldn't load that look" |
| Glass with no cover, or a cover that fails | The soft gradient |
| `set_appearance` fails (disk) | The change stays for this session; toast "Couldn't save the appearance" |

## 8. Out of scope

- A free color picker, and an accent taken from the cover.
- Layout differences between looks beyond §3.2's limits.
- Downloading or bundling fonts.
- Changing the app's icon per look.
- Animated backgrounds beyond Glass changing with the song.
- The terminal player.
