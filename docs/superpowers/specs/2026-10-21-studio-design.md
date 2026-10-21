# Studio as a producer's desk, and removing Dusk: design

Status: designed in conversation on 2026-10-21 and agreed as "Project B" when the last batch was split
("approved"). Project A (character pictures) merged at e451d12, its follow-ups at 0676d6f.

## 1. Goal

The last batch of looks: leave **Material Grey** as it is, **remove Dusk**, and rebuild **Studio** to Blue
Archive depth as a home producer's desk.

| Question | Answer |
|---|---|
| Material Grey | Unchanged, and the **new default** |
| Dusk | **Removed**; anyone on Dusk opens on Material Grey |
| Studio | A producer's desk: meter bridge, DAW screen, monitors, rack, mixing console |
| Approach | As batches 1 and 2: Studio's stylesheet rearranges the window at ≥ 981 px and draws everything in CSS; one small shared hook (§3.2) |

References (web search, 2026-10-21): home-studio desk layouts with monitors either side of the screen and a
rack beside the desk (Songwriting Magazine; StudioDesk guides); analog VU meters with a needle on a lit
scale (Wikipedia "VU meter"; PS Audio on meters in home playback); control-surface faders, transport keys
and scribble strips (Apple, Logic Pro control surfaces).

## 2. What the person sees

### 2.1 Removing Dusk

- Dusk leaves the Look list in Settings; nine looks remain.
- **Material Grey is the default** for a new install and whenever the saved look is unknown.
- A saved `"dusk"` (the settings file, or the window's cached copy used for the first paint) opens as
  Material Grey, the same way Japanese Anime opens as Konosuba. The settings file says `"material"` from
  the next save on.
- If a look's stylesheet fails to load, the window falls back to Material Grey (it fell back to Dusk).
- Dusk's stylesheet and its preview tile are deleted. Its sunset-coloured playback line goes with it.
- Material Grey looks exactly as it does today, in every state checked.
- The README's list of looks is brought up to date (no Dusk; Konosuba instead of Japanese Anime).

### 2.2 Studio: the producer's desk (windows ≥ 981 px)

```
┌ meter bridge: ◖VU L◗ ◖VU R◗  ● ON AIR   [SONGS][ALBUMS]…   music · 345 tracks  🔍 ⚙ ┐
│ ▐▌    │ TRACKS (the DAW screen)                           │ RACK          │    ▐▌ │
│ ▐▌spk │ 01 ▌DIVA ███████████░░░  Aiobahn      2:55        │ ┌ unit ─────┐ │spk ▐▌ │
│ (◎)   │ 02 ▌A Cruel Angel's ███████████████ Animenz 4:57  │ │cover │LCD │ │   (◎) │
│       │      (clip blocks sized by length, playhead line) │ ├ unit ─────┤ │       │
│       │                                                    │ │ Up next   │ │       │
├── console: [⏮][▶][⏭]  ═══timeline ruler═══        ▕═══fader═══▏ ────────────────────┤
```

- **The meter bridge (top bar):**
  - Two analog VU meters (left and right) with a warm backlight; the needles swing while music plays and
    settle to rest when it stops. They are decoration, not real levels: the app doesn't send audio levels
    to the window.
  - A red **ON AIR** light, lit while playing and dark otherwise.
  - The tabs are **scribble strips**: strips of white console tape with handwritten-style labels; the
    chosen one has a coloured tape mark.
  - The folder, track count, search and Settings stay on the bridge.
- **The DAW screen (middle):** the song list as a track arrangement. Each song is a lane:
  - its track number and a coloured **channel marker** (the colour comes from the song's genre, so songs
    of one genre share a colour; no genre: grey);
  - a **clip block** behind the title and artist whose width follows the song's length (a 10-minute song
    fills the lane; unknown length: no clip);
  - in the playing song's clip, a **playhead** line at how far the song is;
  - the columns, sorting, selection and menus work as in every look.
- **The monitors:** two studio speakers drawn in narrow columns at the window's left and right edges, with
  a woofer and a tweeter; the cones pulse gently while playing.
- **The rack (right):** the now-playing panel as rack units with a screw in each corner. The top unit holds
  the cover and an **LCD** with the title, artist and album. Up next (and Lyrics) is the unit below; queue
  items read as numbered patch-bay labels.
- **The console (bottom):** the player as a mixing desk:
  - transport buttons as square hardware keys, Play lit green while playing;
  - the playback line as a **timeline ruler** with tick marks;
  - the volume as a long **channel fader** with a cap and tick marks.
- **The full lyrics view:** a **teleprompter**: a dark screen, the current line large and lit, the next
  line below it, the others dim.
- **Light and dark:** light is a daytime studio (pale grey gear, a birch desk); dark is the night session
  (black anodized gear, amber meter glow).

### 2.3 As for every look

- Narrower windows (820–980 px) keep Studio's colours, type and lanes on the shared layout, with no
  sideways scroll.
- Reduced motion stops the needles' swing, the cones' pulse and the ON AIR glow (the light stays lit).
- Contrast is checked on every drawn surface (LCD, tape, clip blocks, fader) in light and dark, and focus
  rings show on every control.
- Every other look stays pixel-identical.

## 3. How it works

### 3.1 Removing Dusk

- Rust `settings.rs`: `Look::Dusk` goes; `Look::Material` becomes the `#[default]` and gains
  `#[serde(alias = "dusk")]` (Konosuba keeps `alias = "anime"`).
- `appearance.js`: `LOOKS` without Dusk; `DEFAULT_APPEARANCE.look = "material"`; `normalizeAppearance`
  maps `"dusk"` → `"material"`; the stylesheet fallback in `applyAppearance` is Material.
- `boot.js`: maps `"dusk"` → `"material"` like `"anime"` → `"konosuba"`.
- `index.html`: no Dusk link; Material's link starts `media="all"`.
- `looks/dusk.css` and Dusk's rules in `looks/previews.css` are deleted; comments naming Dusk are updated.
- The browser mock defaults to Material.

### 3.2 The song-length hook

`tracklist.js` sets `--length` on each row: the song's length as a fraction of 10 minutes, at most 1, and 0
when unknown, from a pure helper `laneLength(durationMs)` (unit-tested). The playing row already carries
`--progress`; rows already carry their genre cue (`data-cue` on the genre cell) and number (`data-n`).
Looks other than Studio ignore `--length`.

### 3.3 Studio's stylesheet

Everything else is `looks/studio.css`, rewritten, plus Studio's preview tile:

- Layout at ≥ 981 px: grid columns `56px minmax(0, 1fr) 340px 56px`, areas
  `"top top top top" "left library panel right" "player player player player"`; the monitors are drawn by
  `.app::before` / `.app::after` in the two outer columns.
- The VU needles and the speaker cones animate registered custom properties (`@property`) under
  `html[data-playing]`; at rest they sit still.
- The clip block and playhead are backgrounds on the row (`--length`, `--progress`); the channel colour is
  picked by the genre cue.
- The meter bridge is drawn on the top bar (`::before` meters, `::after` ON AIR), the rack on `.panel` /
  `.np` / `.upnext`, the console on `.player`, the teleprompter on the lyrics view.
- No image files, no new markup.

## 4. Errors and edge cases

| Case | What the person gets |
|---|---|
| Saved look `"dusk"` (file or cached copy) | Material Grey, no flash of another look |
| Unknown look in the settings | Material Grey |
| A look's stylesheet fails to load | Material Grey |
| Song of unknown length | A lane with no clip block |
| Song longer than 10 minutes | The clip fills the lane |
| Song without a genre | A grey channel marker |
| Paused / stopped | Needles at rest, ON AIR dark, cones still |

## 5. Testing

- **Rust:** a settings file with `"look": "dusk"` loads as Material; the default appearance is Material;
  `parse_appearance` accepts `"material"` (and still rejects unknown values).
- **UI (node --test):** `normalizeAppearance` maps `"dusk"` to `"material"` and defaults to Material; the
  Look list has nine looks without Dusk; `laneLength` (0 for unknown, fractions, capped at 1).
- **Browser harness:**
  - Studio light and dark, playing and paused, at 1400 × 900: screenshots; the meter bridge, lanes with clip
    widths proportional to length, the playhead in the playing lane, the rack, the console, the
    teleprompter.
  - Contrast on drawn surfaces; focus rings (Tab walk); reduced motion; 1000 / 960 / 820 px with no sideways
    scroll.
  - Every other look pixel-identical to master, Material Grey included; a cached `"dusk"` boots as Material.
- **Real app:** a test copy with a settings file saying `"dusk"` opens on Material Grey; Studio playing a
  song: needles moving, playhead advancing, fader working.
