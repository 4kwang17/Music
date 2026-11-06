# Vinyl, DJ and Neon: their own layouts: design

Status: agreed in conversation on 2026-10-21 ("good").

## 1. Goal

The ten looks felt alike: apart from Blue Archive, each was a recolor (47–130 lines of CSS: colors, fonts,
corner radius and one signature detail). The user wants every look as distinct as Blue Archive became, with
"complete foreign layouts", done creatively and in batches of three. This is the first batch.

| Question | Answer |
|---|---|
| Depth | **Blue Archive depth**: each look has its own layout, shapes, song rows, lyrics and drawn art |
| Batches | Three looks per spec and plan; this batch is **Vinyl, DJ, Neon**. Later batches: Future, Anime, Glass; then Dusk, Studio, Material |
| Layouts | "Complete foreign layout, be creative": each look rearranges the whole window, not only restyles it |
| Approach | Each look's stylesheet rearranges the window's grid and redraws everything; a few small app hooks shared by all looks (§3). No live audio analysis (a bigger engine change, left for later) |

References found while designing (web search, 2026-10-21): Serato's "Extended" display mode (deck info
compact, waveform across the full width) and its crates panel; rekordbox 7's deck sub-panel (artwork, title,
artist, elapsed and remaining time); Thomas Park's Needledrop (a tonearm that travels across the record as
the song plays); a record label's site where the record spins up and slows down like a real platter;
crate-digging sites (sleeves flipped through in 3D); jukebox title strips (selection numbers from 100, the
artist in a band across the middle); CSS-Tricks' layered-shadow neon with a startup blink.

## 2. What the person sees

Everything in this section applies only while that look is on, in light and dark mode, in windows 980 px
wide and wider. Below 980 px each look keeps its colors, type and row style but falls back to the shared
layout (the right panel is hidden there anyway), so nothing gets cramped.

No look uses image files: everything is drawn with CSS gradients, shadows and inline SVG `data:` URLs.

### 2.1 Vinyl: the listening room

```
┌──────────── shop sign: folder · search ────────────┐
│   ╭────────────────────╮   │ ▤ CRATE  dividers     │
│   │   (( record ))──╮  │   │ ┌ sleeve card ──────┐ │
│   │   ((  label  ))  │ │   │ │ …                 │ │
│   │   (( spinning))  ╰─┤   │ └───────────────────┘ │
│   ╰──── turntable ─────╯   │                       │
│  Title in serif · artist   │                       │
│  [■ start/stop] ─pitch─    │                       │
│  liner notes: up next      │                       │
└────────────────────────────┴───────────────────────┘
```

- **Layout.** Two columns: the left (46%) is the turntable with the player under it and the liner-notes
  booklet; the right is the crate (the library). The header is a slim shop sign across the top.
- **The turntable.** The now-playing cover becomes the record's center label (a circle in the middle of a
  black record with grooves). The record turns at 33⅓ rpm (one turn per 1.8 s) while a song plays: on Play it
  speeds up over about 0.8 s, on pause it slows to a stop the same way, like a platter's inertia. A tonearm
  drawn beside it rests off the record when nothing plays and moves across the record as the song plays (its
  angle follows the song's position). Clicking the record still opens the full lyrics view.
- **The plinth.** Under the turntable: a wooden plinth holding the controls; play/pause is a square
  start/stop button; the volume slider is a pitch fader; the playback line is a brushed-metal strip.
- **The crate (Albums).** In card view, sleeves stand upright and overlap like records in a bin, each showing
  its top part; hovering one tips it forward in 3D, as if flipped through. Opening an album slides its record
  out of the sleeve sideways (the record already peeks out of sleeves in today's Vinyl).
- **Songs.** Printed like an LP's back cover: track number, title, a dotted leader to the length, on paper.
  The playing song is underlined in red pencil.
- **Tabs.** Cardboard crate dividers sticking up above the crate; the chosen one is pulled forward.
- **Liner notes (Up next / Lyrics).** A paper booklet under the plinth, serif type; the current lyric line is
  underlined in red pencil.
- **Full lyrics view.** The booklet opens wide beside the record, which keeps turning.
- **Light / dark.** Light: paper and walnut. Dark: espresso and a dim lamp; the record's edge is picked out.

### 2.2 DJ: deck on top, crates below

```
┌ DECK A ──────────────────────────────┬ DECK B · CUED ────┐
│ ◉ jog   TITLE (large)                │ next title        │
│ wheel   artist                       │ then… then…       │
├ ▮▮▮▯▮▮▮▮▯▮▮ waveform, full width ▮▮▮ ┴───────────────────┤
│ ◀◀ ▶ ▶▶ · shuffle · repeat     03:12  -01:47    fader    │
├ folder · search ─────────────────────────────────────────┤
│ CRATES   │▌ 01  Title          Artist     Genre  3:45     │
│ ■ Songs  │▌ 02  Title          Artist     Genre  4:02 ◀A  │
│ ■ Albums │                                                │
└──────────┴────────────────────────────────────────────────┘
```

- **Layout.** Turned upside down like DJ software: the deck across the top, the transport and waveform under
  it, then the browser filling the bottom with a crates column on its left.
- **Deck A (now playing).** The cover sits in a round jog wheel with a position marker that turns while a
  song plays (one turn per 1.8 s, the same spin-up and slow-down as Vinyl). Beside it the title in big type and
  the artist.
- **Deck B (Up next).** The right part of the deck. The next song shows large and dimmed with a "CUED" tag;
  the rest of the queue lists under it as a cue list. The Lyrics tab stays reachable there.
- **Waveform and transport.** The waveform playback line (today's DJ waveform) runs the full width, taller.
  Below it the transport, and the time as an LCD readout: elapsed and remaining, large.
- **Crates column.** Songs, Albums, Artists, Genres and Playlists stand as a vertical crate list left of the
  browser, each with a color square in the hot-cue colors; the chosen crate is lit.
- **Browser.** A dense numbered table (the number is the row's place in the list). Each song has a colored
  edge in its genre's cue color (today's hot-cue colors). The playing song is tagged "◀ DECK A".
- **Full lyrics view.** A booth display: the current line huge in monospace, the next line cued below it
  smaller, the others dim.
- **Light / dark.** Dark: the night booth (black, orange accent). Light: a daytime booth (light grey
  hardware).

### 2.3 Neon: a jukebox under a marquee

```
┌───────────────────────────────────────────────────────┐
│  ╔══ MARQUEE ══════════════════════════════════════╗  │
│  ║ [cover]  TITLE in neon tube letters  │ up next / ║  │
│  ║          artist                      │ lyric line║  │
│  ╚═════════════════════════════════════════════════╝  │
│     SONGS   ALBUMS   ARTISTS   GENRES   LISTS   🔍     │
│     ┌ 112 │ Title ──────────────────────── 3:45 ┐     │
│     │     │▓▓▓▓▓▓▓▓ Artist ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓│     │
│     └─────── jukebox title strips ──────────────┘     │
│              ( ◉ chrome console: ◀ ▶ ▶▶ )             │
└───────────────────────────────────────────────────────┘
```

- **Layout.** Centered and symmetric: the marquee across the top, the signs (tabs and search) under it, the
  library as a centered column (at most 860 px wide), and the console at the bottom.
- **The marquee.** The right panel turned into a lit sign across the top: the cover on the left, the playing
  title in neon tube letters (layered glow), the artist under it, and Up next / Lyrics on the right side of
  the sign. When a new song starts the title switches on with a short blink; after that it only flickers now
  and then (constant flicker distracts).
- **Signs (tabs).** The tabs are neon signs in a row: the chosen one is lit, the others are dark tubes (an
  outline, no glow).
- **Songs as jukebox title strips.** Each song is a white strip: the title on the top line, the artist in a
  colored band across the middle, and a selection number in a box on the left, counting from 100 (the first
  song in the list is 100, the 13th is 112), the way jukeboxes number selections.
- **The console.** The player as a rounded chrome console centered at the bottom; Play has a neon ring that
  pulses gently while a song plays.
- **Full lyrics view.** Each line switches on like a sign when it's sung (a brief flicker), earlier lines go
  dark.
- **Light / dark.** Dark: a brick wall at night, tubes lit. Light: daytime white tile; the tubes show their
  color but don't glow.

### 2.4 Everywhere

- With Windows "reduce motion" on, nothing turns, pulses or flickers: the record and jog wheel stand still,
  the tonearm still shows the position, the neon is steadily lit.
- Each look passes the app's contrast checks (`desktop/ui-dev/contrast.js`) in both modes; text on drawn
  backgrounds (paper, brick, tile) keeps at least 4.5:1.
- Blue Archive and the other six looks don't change: before/after screenshots compare pixel-identical.
- Keyboard: every control keeps a visible focus ring (slanted or clipped shapes draw it inside, as Blue
  Archive does). Tab order and shortcuts don't change.

## 3. How it works

### 3.1 Layouts

Each layout is the look's stylesheet setting `.app`'s `grid-template-columns`, `grid-template-rows` and
`grid-template-areas` (the areas `top`, `library`, `panel`, `player` exist today) inside
`@media (min-width: 980px)`, and arranging the inside of `.panel` (`.np` and `.upnext`) with its own grid.
Tabs that leave the header (DJ's crates column) are placed with `position: fixed`, as Blue Archive does
(`.topbar` is positioned in some looks, so `absolute` would anchor to it).

### 3.2 Shared hooks (small app changes, used by any look)

1. **Playing marker.** `<html data-playing>` is present while a song plays (set where the player state is
   rendered, `main.js` `renderPlayer`).
2. **Song position on the now-playing panel.** `--progress` (0–1) on `.np`, updated where the track list's
   progress is today (`showProgress`).
3. **Spinning.** `.np-cover` and `.lv-cover` get an inner wrapper `<span class="np-spin">` around their image
   and placeholder. A new module `desktop/ui/js/spin.js` turns every `.np-spin` while playing, using the Web
   Animations API: one turn per the look's `--spin-period` (read from the element; no value or `0s` means no
   spinning, so other looks don't spin). On play it ramps the playback rate from 0 to 1 over 800 ms, on pause
   from 1 to 0; with reduce motion it never starts. Its pure part,
   `spinRate(elapsedMs, rampMs, starting) -> number` (0–1, eased), is tested.
4. **Numbers on song rows.** Each track-list row gets a `.cell.no` holding the song's track number (empty
   when it has none) and `data-n` = its place in the list (1-based). `.cell.no` is `display: none` unless a
   look shows it. Rows also get `data-sel` = `99 + n` (Neon's selection number, shown with
   `content: attr(data-sel)`), set by tracklist.js because CSS can't do arithmetic on an attribute.

Nothing else in the app changes: the same elements, the same order, the same keyboard behavior.

### 3.3 Drawing

- Vinyl's record: radial gradients for grooves and the label ring; the cover is the label, clipped round.
  The tonearm: a `::after` on `.np` rotated by `calc(var(--progress) * 24deg + 6deg)` from a pivot at the top
  right; with nothing playing it rests at −14° (off the record).
- DJ's jog wheel: `.np-cover` round with a ring and a marker line on `.np-spin::after` (so it turns).
- Neon's tubes: layered `text-shadow` on the marquee title; the dark tubes are `-webkit-text-stroke` with no
  glow. Brick and tile: `repeating-linear-gradient`s.
- Neon's blink when a song starts: an animation on the marquee title keyed to the song, restarted by the
  title's text changing (the element is re-rendered); the occasional flicker is a long animation where the
  glow drops for a few frames at two points in a 9 s cycle.

## 4. Errors and edge cases

| Case | What the person gets |
|---|---|
| No cover for the playing song | Vinyl: a plain red label; DJ: the jog wheel with a note icon; Neon: a dark sign panel |
| Nothing playing | Vinyl: record still, tonearm at rest; DJ: deck empty ("NO TRACK"), Deck B shows the queue or "Queue empty"; Neon: marquee unlit with "SELECT A SONG" in dark tubes |
| Long titles | Ellipsis on one line (DJ deck, Neon marquee, strips); Vinyl wraps to two lines |
| A song without a track number | Vinyl's back-cover list shows no number |
| Window under 980 px | The shared layout with the look's colors and row style |
| Albums in list view (Settings) | Vinyl's crate applies to card view only; list view is styled as paper rows |
| Reduce motion | No spin, pulse, flicker or tilt; positions still update |

## 5. Testing

- **UI (node --test):** `spinRate` (ramp up/down, clamped, eased ends); the row's `data-n`/`data-sel` and
  track-number text for a few rows (tracklist's row filling, through a pure helper `rowNumbers(index, track)`).
- **Browser harness:** for each look, light and dark, 1280 × 800: screenshots of Songs, Albums, an album page,
  the full lyrics view, with a song playing and with nothing playing; `__contrast()` reports no failures;
  1000 px and 960 px widths (layout on, then fallback); reduce motion (no running animations on `.np-spin`,
  marquee, ring); the spin starts on play and stops on pause (WAAPI `playbackRate` reaches 1, then 0); the
  tonearm angle changes with position; keyboard Tab through each layout shows a focus ring on every control.
- **Other looks unchanged:** Dusk and Blue Archive screenshots before and after compare pixel-identical.
- **Real app:** a separate test copy (own identifier, as before) switched through the three looks.

## 6. Risks

- **Layout rewrites only in CSS** depend on the shared markup staying put; a later change to `index.html`
  can break a look. The harness screenshots catch it.
- **Spinning costs** a compositor animation on one or two elements; cheap, and off when paused or hidden.
- **Fixed positions** (DJ's crates column) assume the deck and transport heights; they're set as variables
  in the look so they stay in step.
- **Neon flicker** can bother people; it's rare, short, and off with reduce motion.
