# Appearance Settings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Settings section that sets the color mode (Match Windows, Light, Dark), the accent (Look's own or
ten swatches) and the look (ten designed looks), applied at once and remembered.

**Architecture:** The backend stores `appearance` in `settings.json` and sets the window theme, which the web
view reports as `prefers-color-scheme`. The shared `styles.css` keeps the layout and names each look's values;
each look is its own stylesheet in `desktop/ui/looks/`, all linked and all but one switched off with
`media="not all"`. A boot script applies the cached choice before the first paint; `accents.css` overrides
the accent.

**Tech Stack:** Rust (Tauri 2.12, serde), plain ES modules, CSS custom properties, `color-mix()`;
node `--test`; Playwright against `desktop/ui-dev/mock-tauri.js`.

**Spec:** `docs/superpowers/specs/2026-10-20-appearance-design.md`

## Global Constraints

- Ids, exactly: color modes `system`, `light`, `dark`; accents `own`, `rose`, `red`, `orange`, `amber`,
  `lime`, `green`, `teal`, `sky`, `blue`, `violet`; looks `dusk`, `glass`, `studio`, `vinyl`, `neon`,
  `future`, `dj`, `material`, `anime`, `bluearchive`.
- Names shown: Match Windows (macOS: Match system), Light, Dark; Look's own, Rose, Red, Orange, Amber,
  Lime, Green, Teal, Sky, Blue, Violet; Dusk, Glass, Studio, Vinyl, Neon, Future, DJ, Material Grey,
  Japanese Anime, Blue Archive.
- `settings.json`: `"appearance": { "colorMode": "system", "accent": "own", "look": "dusk" }` are the
  defaults; an unknown or missing field falls back to its default and keeps everything else.
- Window storage key: `music-player.appearance` (JSON of the three fields).
- Messages: "Unknown appearance", "Couldn't load that look", "Couldn't save the appearance".
- Colors: spec §4's table and §5's swatches, exactly. Contrast in every look × mode × accent: text ≥ 7:1
  and muted ≥ 4.5:1 on `--bg`, `--surface`, `--raised`; `--accent` ≥ 3:1 on `--bg` and `--surface`;
  `--on-accent` ≥ 4.5:1 on `--accent`.
- A look must not change: the 32 px row height, the table's columns (`--cols`), the header's and player
  bar's heights, `[hidden]`, or anything the scripts measure.
- Fonts: installed ones only (Windows and macOS names in spec §4), each stack ending in Korean and Japanese
  fallbacks (Malgun Gothic, Yu Gothic UI; Apple SD Gothic Neo, Hiragino Sans).
- Blue Archive: inspired by the game's interface; no game logos, characters or artwork.
- Tests never write under `C:\Users\PC\Desktop\MUSIC\music`. The user may be running their own player:
  test copies only by PID, after backing up and restoring `settings.json`, or built with
  `TAURI_CONFIG='{"identifier":"com.musicplayer.desktop.test"}'` so they're fully separate.
- Rust lines ≤ 100 characters, JS ≤ 120; keep each file's line endings. Commit messages end with the
  session's `Co-Authored-By` and `Claude-Session` lines.

## Review Focus

1. **A `settings.json` from another version** (`"look": "sunset"`, `"accent": 7`, `"views": {"albums":
   "grid"}`): that field falls back to its default and every other setting survives. Test: Task 1.
2. **No window storage** (blocked or throwing): the app starts in Dusk with Look's own, then applies
   `settings.json`; nothing throws. Test: Task 3.
3. **Glass without a usable cover** (nothing playing, a song without a cover, a cover that fails): the
   soft gradient, never a blank or black window. Test: Task 6.
4. **Korean and Japanese titles in every look:** they render in a matching font, not tofu or a fallback
   serif. Test: before the screenshots of Tasks 6–10, one song is retitled 夜に駆ける with Edit… (the mock
   already has Korean titles), and both stay in view.
5. **The system theme changing while "Match Windows" is chosen:** the window and every look follow live;
   with Light or Dark chosen, they don't. Test: Task 11's real-app check.

---

Start from `appearance` rebased onto the current `master` (it brings the review fixes these tasks build on).

### Task 1: Appearance in the settings and the window theme

**Files:**
- Modify: `desktop/src/settings.rs`, `desktop/src/commands.rs`, `desktop/src/backend.rs` (`setup`),
  `desktop/src/main.rs`

**Interfaces:**
- Produces:
  - `settings::ColorMode { System, Light, Dark }`, `settings::Accent { Own, Rose, Red, Orange, Amber,
    Lime, Green, Teal, Sky, Blue, Violet }`, `settings::Look { Dusk, Glass, Studio, Vinyl, Neon, Future,
    Dj, Material, Anime, Bluearchive }`: serde `lowercase`, `Default` = the first variant.
  - `settings::Appearance { color_mode, accent, look }` (serde `camelCase`); `Settings.appearance`.
  - `settings::parse_appearance(color_mode: &str, accent: &str, look: &str) -> Result<Appearance, String>`
    → `Err("Unknown appearance")` for any unknown id.
  - `backend::apply_color_mode(app: &AppHandle, mode: ColorMode)`: `app.set_theme(None | Some(Light) |
    Some(Dark))`.
  - Command `get_settings` → `SettingsDto { views, appearance }`; command
    `set_appearance(colorMode, accent, look) -> Result<SettingsDto, String>`.

- [ ] **Step 1: Write the failing tests** in `settings.rs`'s test module:

```rust
#[test]
fn appearance_round_trips_and_defaults_to_dusk() {
    assert_eq!(Settings::default().appearance, Appearance::default());
    let json = r#"{"appearance":{"colorMode":"dark","accent":"teal","look":"bluearchive"}}"#;
    let settings: Settings = serde_json::from_str(json).unwrap();
    assert_eq!(settings.appearance.look, Look::Bluearchive);
    let again: Settings = serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
    assert_eq!(again, settings);
}

#[test]
fn an_unknown_value_falls_back_for_that_field_only() {
    let json = r#"{"volume":0.3,"appearance":{"colorMode":"dark","accent":7,"look":"sunset"},
                   "views":{"albums":"grid","genres":"cards"}}"#;
    let settings: Settings = serde_json::from_str(json).unwrap();
    assert_eq!(settings.volume, 0.3);
    assert_eq!(settings.appearance.color_mode, ColorMode::Dark);
    assert_eq!((settings.appearance.accent, settings.appearance.look), (Accent::Own, Look::Dusk));
    assert_eq!((settings.views.albums, settings.views.genres), (View::Cards, View::Cards));
}

#[test]
fn parse_appearance_refuses_unknown_ids() {
    let parsed = parse_appearance("light", "violet", "dj").unwrap();
    assert_eq!((parsed.color_mode, parsed.accent, parsed.look), (ColorMode::Light, Accent::Violet, Look::Dj));
    assert_eq!(parse_appearance("dim", "own", "dusk"), Err("Unknown appearance".into()));
}
```

- [ ] **Step 2: Run them.** `cargo test -p music-desktop --bin music-desktop settings::` → FAIL (types missing).
- [ ] **Step 3: Implement.** Each `Appearance` field and each `Views` field gets
  `#[serde(default, deserialize_with = "or_default")]`, where `or_default` deserializes a
  `serde_json::Value` and falls back to `T::default()` when it doesn't fit. `parse_appearance` reuses serde
  (`serde_json::from_value(Value::String(..))`). `setup` calls `apply_color_mode` with the loaded mode;
  `set_appearance` parses, stores through `update_settings`, applies the mode, returns the DTO. Register
  `set_appearance` in `main.rs`.
- [ ] **Step 4: Run them again.** Same command → PASS; then `cargo test -p music-desktop --bin music-desktop`
  → all pass.
- [ ] **Step 5: Commit** `feat(desktop): remember the appearance and set the window theme`.

### Task 2: Today's look moves into `looks/dusk.css`, unchanged

**Files:**
- Create: `desktop/ui/looks/dusk.css`
- Modify: `desktop/ui/styles.css`, `desktop/ui/index.html`

**Interfaces:**
- Produces — the values every look sets (on `:root`, and inside `@media (prefers-color-scheme: dark)`):
  `--bg --surface --raised --line --text --muted --look-accent --look-on-accent --select --menu-shadow
  --backdrop --thumb --thumb-ring --font-ui --font-record --font-numbers --radius-small --radius
  --radius-large --radius-dialog --horizon`. That's spec §3.2's list plus four the stylesheet needs to
  stay unchanged for Dusk (the dialog backdrop, the seek thumb and its ring, and dialogs' 12 px corners,
  which differ from pictures' 10 px).
  - `--select` is made from `var(--accent)` with `color-mix(in srgb, var(--accent) N%, transparent)`.
  - `styles.css` sets `--accent: var(--look-accent); --on-accent: var(--look-on-accent)` and keeps
    `--row-h` and `--cols`.

- [ ] **Step 1: Snapshot today's computed styles.** In the mock (fresh context per state), record for every
  element `color, background-color, background-image, border-color, border-radius, box-shadow,
  font-family, font-weight, outline-color` in four states: Songs light; Albums cards dark; the "Rainy days"
  page light with a row selected; Settings open dark. Save the JSON in the scratchpad.
- [ ] **Step 2: Move the values.** `dusk.css` gets today's `:root` color, font and gradient values
  (`--dusk` becomes `--horizon`), plus `--radius-small: 6px; --radius: 8px; --radius-large: 10px;
  --radius-dialog: 12px; --backdrop: rgba(10, 6, 20, 0.45); --thumb: #fff8f0;
  --thumb-ring: rgba(242, 104, 90, 0.4); --font-numbers: var(--font-ui)`, and `--select` as
  `color-mix(in srgb, var(--accent) 10%, transparent)` (13 % in dark). `styles.css` names these values
  where it had 6, 8, 10 and 12 px corners and the three literal colors; round shapes (`50%`) stay.
  `index.html` links `looks/dusk.css` after `styles.css` with `data-look="dusk" media="all"`.
- [ ] **Step 3: Compare.** Record the same snapshot. Expected: identical JSON (diff empty), no page errors.
- [ ] **Step 4: Commit** `refactor(desktop): today's look in its own stylesheet`.

### Task 3: Switching looks and accents

**Files:**
- Create: `desktop/ui/js/appearance.js`, `desktop/ui/js/boot.js`, `desktop/ui/looks/accents.css`,
  `desktop/ui-dev/tests/appearance.test.mjs`
- Modify: `desktop/ui/index.html`, `desktop/ui/js/main.js`, `desktop/ui-dev/mock-tauri.js`

**Interfaces:**
- Produces (`appearance.js`):
  - `COLOR_MODES`, `ACCENTS`, `LOOKS`: arrays of `{ id, name }` in Global Constraints' order.
  - `DEFAULT_APPEARANCE = { colorMode: "system", accent: "own", look: "dusk" }`.
  - `normalizeAppearance(value) -> { colorMode, accent, look }`: unknown or missing fields → defaults.
  - `readCachedAppearance(storage) -> appearance` and `cacheAppearance(storage, appearance)`: never throw.
  - `applyAppearance(doc, appearance) -> boolean`: switches on `link[data-look=<look>]` (`media="all"`, the
    others `"not all"`) and sets `data-accent` on `<html>`; returns `false` and changes nothing when that
    link's stylesheet didn't load (`link.sheet` is null).
- `boot.js`: a plain script in `<head>`, after the links, doing what `readCachedAppearance` +
  `applyAppearance` do (no imports), so the first paint is already right.
- `index.html` links all ten looks (`looks/<id>.css`, `data-look`, `media="not all"` except dusk) and
  `looks/accents.css`. Looks added in later tasks fail to load until then; that exercises the
  "Couldn't load that look" path.
- Mock: `get_settings` returns `appearance` (from `?appearance=<json>`, else the defaults);
  `set_appearance` stores and returns it, and fails with "Couldn't save" text under `?saveFails`.

- [ ] **Step 1: Write the failing node tests** (`appearance.test.mjs`):

```js
test("normalizeAppearance keeps known ids and replaces the rest", () => {
  assert.deepEqual(normalizeAppearance({ colorMode: "dark", accent: "teal", look: "dj" }),
    { colorMode: "dark", accent: "teal", look: "dj" });
  assert.deepEqual(normalizeAppearance({ colorMode: "dim", look: "sunset" }), DEFAULT_APPEARANCE);
  assert.deepEqual(normalizeAppearance(null), DEFAULT_APPEARANCE);
});
test("the stored copy survives broken or missing storage", () => {
  const throwing = { getItem() { throw new Error("blocked"); }, setItem() { throw new Error("blocked"); } };
  assert.deepEqual(readCachedAppearance(throwing), DEFAULT_APPEARANCE);
  cacheAppearance(throwing, DEFAULT_APPEARANCE); // doesn't throw
  const memory = new Map();
  const storage = { getItem: (k) => memory.get(k) ?? null, setItem: (k, v) => memory.set(k, v) };
  cacheAppearance(storage, { colorMode: "light", accent: "rose", look: "vinyl" });
  assert.deepEqual(readCachedAppearance(storage), { colorMode: "light", accent: "rose", look: "vinyl" });
  memory.set("music-player.appearance", "{not json");
  assert.deepEqual(readCachedAppearance(storage), DEFAULT_APPEARANCE);
});
test("the lists hold exactly the spec's ids", () => {
  assert.deepEqual(LOOKS.map((l) => l.id), ["dusk", "glass", "studio", "vinyl", "neon", "future", "dj",
    "material", "anime", "bluearchive"]);
  assert.deepEqual(ACCENTS.map((a) => a.id), ["own", "rose", "red", "orange", "amber", "lime", "green",
    "teal", "sky", "blue", "violet"]);
});
```

- [ ] **Step 2: Run them.** `node --test "desktop/ui-dev/tests/*.test.mjs"` → FAIL (module missing).
- [ ] **Step 3: Implement.** `accents.css` holds spec §5's swatches as `:root[data-accent="<id>"]` rules for
  light and, inside the dark media query, dark. `main.js`'s `loadSettings` applies `appearance`
  (`applyAppearance`, then `cacheAppearance`); a `false` from `applyAppearance` toasts "Couldn't load that
  look".
- [ ] **Step 4: Run them again.** Same command → PASS.
- [ ] **Step 5: Verify with the mock.** Expected: `?appearance={"accent":"teal"}` → `--accent` computes to
  `#0f766e` (light) and `#2dd4bf` (dark); a reload with storage holding Dusk opens in Dusk before
  `get_settings` answers; storage blocked (an init script that makes `localStorage` throw) → no page errors.
- [ ] **Step 6: Commit** `feat(desktop): switch looks and accents`.

### Task 4: The Appearance section of Settings

**Files:**
- Create: `desktop/ui/looks/previews.css`
- Modify: `desktop/ui/index.html` (Settings markup), `desktop/ui/js/settings.js`, `desktop/ui/js/main.js`,
  `desktop/ui/styles.css`

**Interfaces:**
- Consumes: `COLOR_MODES`, `ACCENTS`, `LOOKS`, `applyAppearance`, `cacheAppearance` (Task 3);
  `set_appearance` (Task 1).
- Produces: `createSettings(root, { onChange, onAppearance })`; `open(views, appearance)`. Markup:
  `#settings-dialog` gains `section#appearance` with radio groups named `color-mode`, `accent` and
  `look`; swatches are `input[name=accent]` with `aria-label` and `title` (the name); tiles are
  `label.look-tile` holding `input[name=look]`, a `span.look-preview[data-preview=<id>]` and the name.

- [ ] **Step 1: Implement.** "Look's own" shows `var(--look-accent)`; other swatches show their color for
  the current mode (from `accents.css` values copied into `previews.css`'s swatch rules). Every tile is
  drawn by `previews.css` (always on): background, a panel, a title line, a play button, in that look's
  light and dark values. The dialog widens to fit five tiles a row and scrolls on short windows. A change
  applies at once (`applyAppearance`), is cached, and sends `set_appearance`; a failed send toasts
  "Couldn't save the appearance" and keeps the change. On macOS the first color option reads "Match
  system" (`navigator.platform` starts with "Mac").
- [ ] **Step 2: Verify with the mock.** Expected: Settings shows the three groups with the current values
  checked; arrow keys move within a group and apply; picking Glass before Task 6 toasts "Couldn't load that
  look" and keeps Dusk; `?saveFails` → "Couldn't save the appearance" and the change stays; light and dark
  screenshots of the dialog.
- [ ] **Step 3: Commit** `feat(desktop): appearance settings`.

### Task 5: Hooks the looks use

**Files:**
- Modify: `desktop/ui/js/groups.js`, `desktop/ui/js/player.js`, `desktop/ui/js/tracklist.js`,
  `desktop/ui/js/browse.js`, `desktop/ui-dev/tests/groups.test.mjs` (or a new test file if none)

**Interfaces:**
- Produces: `cueOf(name: string) -> 0..7` in `groups.js` (FNV-1a of `nameKey(name)`, modulo 8); the
  player sets `--now-cover` on `<html>` (`url("<cover>")` or `none`) whenever the shown cover changes;
  genre cells, genre cards and rows carry `data-cue`.

- [ ] **Step 1: Write the failing node test:**

```js
test("cueOf gives a genre the same slot however it's written", () => {
  assert.equal(cueOf("Rock"), cueOf("rock"));
  assert.equal(cueOf("Café"), cueOf("Cafe\u0301"));
  for (const name of ["Piano", "Pop", "J-Pop", "Live", "재즈"]) assert.ok(cueOf(name) >= 0 && cueOf(name) < 8);
});
```

- [ ] **Step 2: Run it** → FAIL (no `cueOf`). **Step 3: Implement.** **Step 4: Run it** → PASS.
- [ ] **Step 5: Verify with the mock.** Expected: playing a song sets `--now-cover` to its cover's URL;
  stopping sets `none`; every genre cell with a genre has `data-cue`.
- [ ] **Step 6: Commit** `feat(desktop): hooks for looks (cover, genre cues)`.

### Tasks 6–10: The looks

Each look task follows the same steps; only the files and the look's spec section differ.

| Task | Looks | Files (Create) | Spec |
|---|---|---|---|
| 6 | Glass, Studio | `looks/glass.css`, `looks/studio.css` | §4.2, §4.3 |
| 7 | Vinyl, Neon | `looks/vinyl.css`, `looks/neon.css` | §4.4, §4.5 |
| 8 | Future, DJ | `looks/future.css`, `looks/dj.css` | §4.6, §4.7 |
| 9 | Material Grey, Japanese Anime | `looks/material.css`, `looks/anime.css` | §4.8, §4.9 |
| 10 | Blue Archive | `looks/bluearchive.css` | §4.10 |

Each also modifies `looks/previews.css` (its tiles) and, in Task 10, adds `desktop/ui-dev/contrast.js`.

- [ ] **Step 1: Write the look's stylesheet** from its spec section: §4's values exactly, the type, shapes
  and signature touch described there, only installed fonts with the Korean and Japanese fallbacks, and
  none of the changes Global Constraints forbid. Glass's backdrop layers `var(--now-cover)` over its
  gradient, so a missing or failed cover shows the gradient.
- [ ] **Step 2: Draw its preview tiles** in `previews.css` (light and dark).
- [ ] **Step 3: Verify with the mock** in fresh contexts, light and dark (`emulateMedia`). Expected:
  - every value of Task 2's list is non-empty on `<html>` with the look on;
  - for the look × both modes × all eleven accents, the contrast rules in Global Constraints hold
    (computed values; a small page function computes the ratios);
  - screenshots of the Songs tab (Korean titles in view), the Albums cards, a playlist page and Settings,
    inspected; the 32 px rows and the player bar height unchanged (`getBoundingClientRect`);
  - switching to the look and back to Dusk leaves no trace (Task 2's snapshot of Dusk still matches);
  - Task 6 only: Glass with nothing playing, with a song whose cover fails (the mock's every fifth song)
    and with a cover shows the gradient, the gradient, and the blurred cover;
  - Task 8 only: DJ genre markers sit beside the genre's name and match across the table and cards;
  - no page errors.
- [ ] **Step 4 (Task 10 only): The whole check.** `desktop/ui-dev/contrast.js` (an init script exposing
  `window.__contrast()`) runs the contrast rules for all ten looks × two modes × eleven accents.
  Expected: 220 combinations pass.
- [ ] **Step 5: Commit** `feat(desktop): the <names> looks`.

### Task 11: README, real-app check and final checks

**Files:**
- Modify: `README.md`

- [ ] **Step 1: README.** In "Using the desktop app": the Appearance settings (color, accent, the ten looks
  by name) and that Match Windows follows the system.
- [ ] **Step 2: Real app** (debug build; a separate test identifier or the settings backup, per Global
  Constraints; the scratch library from the photos plan). Expected:
  - Dark chosen on a light system: after a restart the first frame is dark and the title bar is dark
    (screenshot of the window right after launch); Light the same way round;
  - Match Windows: switching the system theme (Settings → Personalization → Colors) changes the app live —
    ask the user before changing their system theme; skip this item if they decline;
  - each look shows; the look and accent survive a restart; no console errors.
  If the first frame isn't in the chosen mode, create the main window in `setup` with the saved theme
  (spec §2.3's fallback) and check again.
- [ ] **Step 3: Final checks.** `cargo test --workspace`; `cargo clippy --workspace --all-targets` (0
  warnings); `node --test "desktop/ui-dev/tests/*.test.mjs"`. Rebuild `target\release` only if the user's
  player isn't running.
- [ ] **Step 4: Commit** `docs: appearance settings in the README`.
