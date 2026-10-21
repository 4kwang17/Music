# Future, Glass and Konosuba layouts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Rebuild Future and Glass with their own layouts, and replace Japanese Anime with a Konosuba look that has three characters, each with its own picture slot.

**Architecture:** Settings gain `Look::Konosuba` (alias "anime") and `Appearance.character`; the lobby image becomes four picture slots served at `artwork://localhost/picture/<slot>`. Each look's stylesheet rearranges `.app`'s grid at ≥ 981 px and redraws everything, reusing batch 1's hooks (`data-playing`, `data-loaded`, `--progress` on `.np`, `.np-spin` + `--spin-period`, `.cell.no`).

**Tech Stack:** Rust (serde, Tauri 2), ES modules, CSS; `cargo test`, `node --test`, Playwright against `desktop/ui-dev/mock-tauri.js`.

**Spec:** `docs/superpowers/specs/2026-10-21-looks-batch2-design.md`

## Global Constraints

- Layouts only inside `@media (min-width: 981px)`; narrower windows keep the look's colors, type and rows on the shared layout.
- No image files ship; no Konosuba logos or art; character names are labels only.
- Picture slots: `bluearchive` → `lobby.png` (unchanged), `megumin` → `picture-megumin.png`, `aqua` → `picture-aqua.png`, `darkness` → `picture-darkness.png`, all in the app config folder; unknown slot → "Unknown picture".
- Copy, exact: look name "Konosuba"; row "Character"; picture rows "Lobby image" (Blue Archive) and "Picture of Megumin" / "Picture of Aqua" / "Picture of Darkness"; help "Kept on this PC only. Transparent PNGs look best."; classes "Arch Wizard", "Arch Priest", "Crusader"; idle texts Future "STANDBY", Konosuba "No quest accepted".
- Contrast: `__contrast()` passes; on drawn surfaces text ≥ 4.5:1 and focus rings ≥ 3:1, checked with the batch-1 `fixcheck.js` style (computed colors against the surface's darkest/lightest drawn color).
- Reduced motion: no turning, bubbles, bursts, ripples, glints.
- Other looks pixel-identical: Dusk, Blue Archive, Vinyl (baseline at the start of Task 1).
- Don't run `cargo fmt`; lint `cargo clippy --workspace --all-targets -- -D warnings`. Never kill `music-desktop` by name; test copies by PID with identifier `com.musicplayer.desktop.check`.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>` and `Claude-Session: https://claude.ai/code/session_01KebHY9Y8fBP2P45MNy3SXU`.

## Plan decisions beyond the spec

- Future's scan ring turns with a CSS animation gated by `html[data-playing]` rather than the spin hook: the spin hook turns `.np-spin`, which holds the cover image, and the cover itself must not turn (spec §2.1 said "spin hook").
- The existing `showsLobby` test and the three-field `normalizeAppearance` expectations change with the new shapes (replaced, not deleted silently: each is ledgered).

## Review Focus

1. Someone whose saved look is "anime" (settings.json and the window's cached copy): opens on Konosuba with Megumin, no flash of Dusk. → Task 1 Rust test + harness check with a cached `{"look":"anime"}`.
2. Switching character with Settings open and a picture set for one character only: the picture row's label, preview and the window's picture follow at once; the other character shows none. → Task 2 harness check.
3. An existing Blue Archive lobby image after upgrading: still shown, still removable. → Task 2 Rust test (`lobby.png` for `bluearchive`) + harness check.
4. Glass over a white or black cover: text and rings stay readable. → Task 4 composited contrast check against #fff and #000 backdrops.
5. Pressing Play repeatedly in Konosuba: the burst/ripple/glint plays each time, never stacks or loops; nothing plays under reduced motion. → Task 5 harness check (animations count after play, pause, play).

---

### Task 1: Konosuba and its character in the settings

**Files:**
- Modify: `desktop/src/settings.rs` (Look, Character, Appearance, parse_appearance, tests), `desktop/src/commands.rs` (`set_appearance` + `character`), `desktop/ui/js/appearance.js`, `desktop/ui/js/boot.js`, `desktop/ui/js/settings.js`, `desktop/ui/js/main.js`, `desktop/ui/index.html` (link + Character row), `desktop/ui/looks/previews.css`, `desktop/ui-dev/mock-tauri.js`
- Delete: `desktop/ui/looks/anime.css`; Create: `desktop/ui/looks/konosuba.css` (palette only for now: three characters × light/dark tokens, so contrast passes; the layout comes in Task 5)
- Test: `desktop/src/settings.rs` tests, `desktop/ui-dev/tests/appearance.test.mjs`

**Interfaces:**
- Produces:
  - Rust: `Look::Konosuba` (`#[serde(alias = "anime")]`, serialized `"konosuba"`); `pub enum Character { #[default] Megumin, Aqua, Darkness }` (lowercase); `Appearance.character: Character` (`or_default`); `parse_appearance(color_mode, accent, look, character) -> Result<Appearance, String>`; command `set_appearance(color_mode, accent, look, character)`.
  - JS: `LOOKS` entry `{ id: "konosuba", name: "Konosuba" }` in Anime's place; `export const CHARACTERS = [{ id: "megumin", name: "Megumin" }, { id: "aqua", name: "Aqua" }, { id: "darkness", name: "Darkness" }]`; `normalizeAppearance` returns `{ colorMode, accent, look, character }`, maps look `"anime"` → `"konosuba"`, unknown character → `"megumin"`; `applyAppearance` sets `<html data-character>` when the look is konosuba and removes it otherwise (boot.js does the same from the cached copy, mapping "anime" too).
  - Settings markup: `<div class="setting-row character-row" id="character-row" hidden>` with `<span id="character-label">Character</span>` and a `role="radiogroup"` of `input[type=radio][name=character]` (values megumin/aqua/darkness) after `#look-tiles`' row, before `#lobby-row`. settings.js: `showAppearance` also checks the character radio and shows `#character-row` only for konosuba; the change handler includes `character: checked("character")`; `showCharacter(look)` exposed.

- [ ] **Step 0: Baseline** screenshots (harness, 1280 × 800, light, reduced motion, a song loaded and paused): Dusk, Blue Archive, Vinyl → scratchpad `b2-base-<look>.png`.
- [ ] **Step 1: Failing tests.** settings.rs:

```rust
#[test]
fn anime_is_read_as_konosuba_with_megumin() {
    let s: Settings = serde_json::from_str(r#"{"appearance":{"look":"anime"}}"#).unwrap();
    assert_eq!((s.appearance.look, s.appearance.character), (Look::Konosuba, Character::Megumin));
    assert_eq!(serde_json::to_value(s.appearance).unwrap()["look"], "konosuba");
}

#[test]
fn character_round_trips_and_falls_back_to_megumin() {
    let s: Settings = serde_json::from_str(r#"{"appearance":{"look":"konosuba","character":"aqua"}}"#).unwrap();
    assert_eq!(s.appearance.character, Character::Aqua);
    let s: Settings = serde_json::from_str(r#"{"appearance":{"character":"bard"}}"#).unwrap();
    assert_eq!(s.appearance.character, Character::Megumin);
}

#[test]
fn parse_appearance_takes_a_character() {
    let a = parse_appearance("system", "own", "konosuba", "darkness").unwrap();
    assert_eq!((a.look, a.character), (Look::Konosuba, Character::Darkness));
    assert_eq!(parse_appearance("system", "own", "konosuba", "bard").unwrap_err(), "Unknown appearance");
}
```

  appearance.test.mjs:

```js
test("normalizeAppearance moves Japanese Anime to Konosuba and fills the character", () => {
  assert.deepEqual(normalizeAppearance({ colorMode: "dark", accent: "own", look: "anime" }),
    { colorMode: "dark", accent: "own", look: "konosuba", character: "megumin" });
  assert.equal(normalizeAppearance({ look: "konosuba", character: "aqua" }).character, "aqua");
  assert.equal(normalizeAppearance({ look: "konosuba", character: "bard" }).character, "megumin");
});
```

  (Existing appearance tests that `deepEqual` three-field objects get `character: "megumin"` added: ledger it.)
- [ ] **Step 2: Run** `cargo test -p music-desktop settings` → compile errors; `node --test "desktop/ui-dev/tests/*.test.mjs"` → FAIL.
- [ ] **Step 3: Implement** the Interfaces. konosuba.css: header comment, fonts (a storybook serif for titles: `"Palatino Linotype", "Book Antiqua", Constantia, Georgia, "Yu Mincho", serif`), and the token sets on `:root[data-character="megumin"|"aqua"|"darkness"]` for light and dark (Megumin: crimson `#a3122a` light / `#ff5470` dark accent on parchment/tavern; Aqua: `#0b72b9` / `#5cc8ff` on pale water/deep sea; Darkness: `#8a6a12` / `#e3b93c` on steel-white/navy). previews.css: a Konosuba tile (parchment with a crimson, a blue and a gold dot). main.js: `setAppearance` passes `character`; after an appearance applies, `settings.showCharacter(state.appearance.look)`. Mock: `set_appearance` stores `character`, `settingsDto.appearance.character`.
- [ ] **Step 4: Run** `cargo test -p music-desktop` and the UI tests → all pass; clippy clean.
- [ ] **Step 5: Harness:** cached `localStorage["music-player.appearance"] = {"look":"anime"}` → first paint has the konosuba link on and `data-character="megumin"`; Settings → Konosuba shows the Character row; choosing Aqua sets `data-character="aqua"` and `set_appearance` got `character: "aqua"`; switching to Dusk hides the row and removes `data-character`; `__contrast()` passes for each character light + dark; Dusk/BA/Vinyl pixel-identical to Step 0.
- [ ] **Step 6: Commit** `feat(desktop): Konosuba replaces Japanese Anime, with a character to choose`

---

### Task 2: Picture slots

**Files:**
- Modify: `desktop/src/lobby.rs`, `desktop/src/backend.rs` (`Paths.lobby_file` → `config_dir`), `desktop/src/commands.rs`, `desktop/src/photos.rs` (`artwork_response_for`), `desktop/ui/js/api.js`, `desktop/ui/js/appearance.js`, `desktop/ui/js/settings.js`, `desktop/ui/js/main.js`, `desktop/ui-dev/mock-tauri.js`
- Test: `desktop/src/lobby.rs` tests, `desktop/src/commands.rs` tests, `desktop/ui-dev/tests/appearance.test.mjs`

**Interfaces:**
- Consumes: Task 1's `character` in the appearance.
- Produces:
  - Rust: `pub const SLOTS: [&str; 4] = ["bluearchive", "megumin", "aqua", "darkness"]`; `pub fn picture_file(config_dir: &Path, slot: &str) -> Result<PathBuf, String>`; `save_lobby`/`remove_lobby`/`lobby_response` keep taking a file path; commands `set_lobby_image(slot: String, image_path: String) -> u64`, `remove_lobby_image(slot: String) -> u64`; `SettingsDto.pictures: Vec<String>` (slots with a file, in `SLOTS` order) replacing `lobby`; `artwork_response_for`: `/lobby` → bluearchive's file, `/picture/<slot>` → that slot's file, unknown slot → 404.
  - JS: `export function pictureSlot(look, character) -> string | null` (bluearchive → "bluearchive", konosuba → character, else null) replacing `showsLobby`; `lobbyUrl(version)` → `pictureUrl(slot, version)` (`convertFileSrc("picture/" + slot, "artwork")`); main.js `state.pictures: Set<string>`; `applyLobby()` uses `pictureSlot(...)` and `state.pictures.has(slot)`; `chooseLobby/removeLobby` pass `{ slot }`; settings.js `showLobby({ slot, has, url })`: row hidden when `slot` is null, label "Lobby image" for bluearchive else `Picture of ${name}`; main calls it after every appearance change (settings.js no longer updates the row on its own).

- [ ] **Step 1: Failing tests.** lobby.rs:

```rust
#[test]
fn picture_files_per_slot() {
    let dir = Path::new("C:/cfg");
    assert_eq!(picture_file(dir, "bluearchive").unwrap(), dir.join("lobby.png"));
    assert_eq!(picture_file(dir, "aqua").unwrap(), dir.join("picture-aqua.png"));
    assert_eq!(picture_file(dir, "../x").unwrap_err(), "Unknown picture");
}
```

  commands.rs: `settings_dto_lists_pictures` (temp config dir; write `lobby.png` and `picture-darkness.png` → `pictures == ["bluearchive", "darkness"]`); photos/lobby: `picture_address_serves_each_slot` (`/picture/megumin` 200 `image/png` after saving; `/picture/bard` 404; `/lobby` still serves bluearchive's). appearance.test.mjs:

```js
test("pictureSlot names the picture a look and character show", () => {
  assert.equal(pictureSlot("bluearchive", "aqua"), "bluearchive");
  assert.equal(pictureSlot("konosuba", "aqua"), "aqua");
  assert.equal(pictureSlot("dusk", "megumin"), null);
});
```

  (The `showsLobby` test is replaced by this one: ledger it.)
- [ ] **Step 2: Run** → compile errors / FAIL.
- [ ] **Step 3: Implement** the Interfaces; the artwork route for pictures reads `state.paths.config_dir` (test state: `PathBuf::new()`).
- [ ] **Step 4: Run** `cargo test --workspace`, clippy, UI tests → pass.
- [ ] **Step 5: Harness:** Blue Archive lobby choose/remove still works (`?lobby` start shows it); Konosuba + Megumin: row "Picture of Megumin", choose → `has-lobby` and `--lobby` with `picture/megumin`; switch to Aqua with Settings open → row "Picture of Aqua", "Choose image…" only, `has-lobby` gone; back to Megumin → picture back; mock `set_lobby_image` got `slot`.
- [ ] **Step 6: Commit** `feat(desktop): pictures per Blue Archive lobby and Konosuba character`

---

### Task 3: Future, a starship HUD

**Files:** Modify `desktop/ui/looks/future.css` (rewrite; keep its fonts and tokens' intent)

**Interfaces:** Consumes batch 1 hooks (`--progress` on `.np`, `.np-spin`/`--spin-period`, `data-loaded`, `.cell.no[data-n]`).

- [ ] **Step 1: Styles** (spec §2.1), inside `@media (min-width: 981px)`:
  - `.app`: columns `minmax(0, 1fr) 420px 300px`; rows `48px minmax(0, 1fr) 72px`; areas `"top top top" "library np queue" "player player player"`; `.panel { display: contents }`; `.np { grid-area: np }`, `.upnext { grid-area: queue }`.
  - Viewport: `.np-cover` round 260 px (the cover itself doesn't turn: no `--spin-period`); progress ring `.np::before` = `conic-gradient(var(--accent) calc(var(--progress, 0) * 360deg), transparent 0)` masked to a 6 px ring around the cover; the dashed scan ring with tick marks is `.np::after` (`repeating-conic-gradient`, masked to a ring), turning with `animation: hud-scan 12s linear infinite` only under `:root[data-playing]` and never with reduced motion.
  - Title caps, letter-spaced; idle: `:root:not([data-loaded]) .np-title` → "STANDBY" (font-size 0 + `::after`).
  - Data feed rows: `.no` shown with `content: "›" attr(data-n)`, title, dotted run (`.album` as leader like Vinyl), time; album/genre/artist columns per `--cols`; current row: a scanline sweep (`background: linear-gradient` animated `background-position`, gated).
  - Tabs as brackets `[ SONGS ]` (`::before`/`::after` content), chosen bright with corner ticks.
  - Queue: `.un-section` → "›NEXT" styling, items numbered by CSS counter.
  - Control strip: full-width, `.times` monospaced; horizon as a thin cyan line with tick marks.
  - Full lyrics view: readout lines, sung line in a bright band (`.lyric.sung` background band).
  - Light: pale instrument panel (#eef5f8), lines #0b6f86; dark: #050b14, cyan #35e0ff.
- [ ] **Step 2: Harness** (light + dark, 1280 × 800): screenshots (Songs, Albums, album page, full view, playing + idle "STANDBY"); `__contrast()` empty; drawn-surface contrast: feed text and rings ≥ 4.5 / 3 on the panel color; progress ring sweep changes with `--progress` (10% vs 80% computed `background`); scan ring animation running only while playing, none under reduced motion; landmark check: `page.accessibility.snapshot()` still has a region/complementary named "Now playing" — if not, switch to the fallback (panel `display: grid` spanning the two right columns) and ledger it; 1000 px layout on, 960 px shared; Tab-walk rings; Dusk/BA/Vinyl identical.
- [ ] **Step 3: Run** UI tests → pass. **Step 4: Commit** `feat(desktop): Future becomes a starship HUD`

---

### Task 4: Glass, floating windows

**Files:** Modify `desktop/ui/looks/glass.css` (rewrite; keep the blurred `--now-cover` backdrop idea and its fallback tokens)

**Interfaces:** Consumes `--now-cover` (set by player.js today), batch 1 hooks.

- [ ] **Step 1: Styles** (spec §2.2), inside `@media (min-width: 981px)`:
  - Backdrop: `body::before` fixed, `var(--now-cover)` cover-sized, `blur(48px) saturate(1.4)`, scaled 1.2; fallback gradient when no cover.
  - `.app`: columns `76px minmax(0, 1fr) 340px`; rows `minmax(0, 1fr) 96px`; areas `"tabs library panel" "tabs library player"`; gaps 18 px, padding 22 px; `.topbar` becomes a slim glass bar inside the library window's top (place `.topbar` in the library cell's top via `grid-area: library; align-self: start; z-index` and give `.library` `padding-top: 56px`).
  - Windows: `.library`, `.panel`: radius 28 px, glass (`background: color-mix(in srgb, var(--surface) 62%, transparent); backdrop-filter: blur(30px) saturate(1.6)`), a 1 px light rim, shadow; drag bar `::after` under each (40 × 5 px rounded, 10 px below).
  - Tab bar: `.tabs` fixed into the `tabs` column as a vertical pill (icons via `::before` `data:` SVGs per tab, label under each), chosen pill brighter.
  - Ornament: `.player` as a glass bar, `margin-top: -20px` (overlaps the panel window's bottom by 20 px), radius 999 px, centered under the panel.
  - Full lyrics view: the glass already there, enlarged; backdrop the same blurred cover.
  - Light frosted / dark smoked.
- [ ] **Step 2: Harness** (light + dark): screenshots as Task 3; composited contrast: text (`--text`, `--muted`) against the glass color composited at 62% over #fff and over #000 ≥ 4.5; rings ≥ 3; with no cover the fallback backdrop shows; ornament overlaps the panel window by 20 px (bounding boxes); 1000 / 960; reduced motion; Tab-walk; others identical.
- [ ] **Step 3: Run** UI tests → pass. **Step 4: Commit** `feat(desktop): Glass becomes floating windows`

---

### Task 5: Konosuba, the Adventurers' Guild

**Files:** Modify `desktop/ui/looks/konosuba.css` (Task 1's palette + the layout)

**Interfaces:** Consumes Task 1 (`data-character`), Task 2 (`has-lobby`, `--lobby` for the character's slot), batch 1 hooks.

- [ ] **Step 1: Styles** (spec §2.3), inside `@media (min-width: 981px)`:
  - `.app`: columns `minmax(0, 1fr) 380px`; rows `56px minmax(0, 1fr) 84px`; areas `"top top" "library panel" "player player"`. Header = the guild's sign ("ADVENTURERS' GUILD" via `.topbar::before`).
  - Quest board: `.library` wood (`repeating-linear-gradient` planks); rows (`--row-height: 64px`) as parchment notices with a pin (`::before` radial gradient), title, artist, `.time` prefixed "Reward " with a coin (`::before` gold circle).
  - Tabs: signboards hanging on chains (`::before` two thin lines), chosen one swings forward (no swing under reduced motion).
  - Adventurer card: `.np` as a bordered card: cover portrait 120 px left; `.np-title` = Name; labels via `::before` on `.np-artist` ("Party"), `.np-album` ("Guild"); the class line `.np::after` with `content` per character ("Class  Arch Wizard" / "Arch Priest" / "Crusader"); the EXP bar is a background layer of `.np`: `linear-gradient(var(--accent), var(--accent)) left bottom / calc(var(--progress, 0) * 100%) 6px no-repeat` over an empty track. Idle: "No quest accepted".
  - Quest log: `.upnext` below the card, parchment.
  - Character picture: `.has-lobby .app::before` bottom-right behind the card column, height ≤ 70vh, width ≤ 380 px.
  - Characters:
    - Megumin: crimson/black/gold; magic circle (SVG `data:` of two circles + star + runes) behind the card, `animation: kono-turn 24s linear infinite` while `:root[data-playing]`; burst: `:root[data-playing] .np::before` one-shot `kono-explosion 1.1s` (flash + expanding rings) and the word "EXPLOSION!".
    - Aqua: blue/white; bubbles (several radial gradients moving up, `kono-bubbles 6s linear infinite` while playing); ripple: one-shot `kono-ripple 1s` expanding ring.
    - Darkness: gold/steel/navy; panels with rivets (`radial-gradient` dots at corners), shield crest (SVG) on the card; glint: one-shot `kono-glint 0.9s` diagonal light sweep.
  - Full lyrics view: parchment scroll (rolled ends via gradients), sung line in the character's color.
  - All animations off under reduced motion.
- [ ] **Step 2: Harness** (each character × light + dark): screenshots (Songs, card playing + idle, full view, with and without a picture); `__contrast()`; drawn-surface contrast: notice text on parchment, card text on card, labels, rings ≥ 4.5 / 3; one-shot effect: after Play the effect's animation exists and finishes (`getAnimations()` empty after 1.5 s), Pause → Play replays it once; reduced motion → none; 1000 / 960; Tab-walk; Dusk/BA/Vinyl identical.
- [ ] **Step 3: Run** UI tests → pass. **Step 4: Commit** `feat(desktop): Konosuba becomes the Adventurers' Guild`

---

### Task 6: Real app check

- [ ] **Step 1:** `cargo test --workspace`, clippy, UI tests → pass.
- [ ] **Step 2:** If the user's player is running, build the test copy (identifier `com.musicplayer.desktop.check`, target `target\ba-check`) anyway (it's always the test copy); launch with CDP 9223; switch Future, Glass, Konosuba × 3 characters (`set_appearance` + reload); set a Megumin picture from a generated transparent PNG via `set_lobby_image({ slot: "megumin", imagePath })`, check `picture-megumin.png` in the check identifier's config folder and the picture showing; screenshot each; nothing played; `music/` unchanged; close by PID; remove the check folders and `target\ba-check`.
- [ ] **Step 3:** Ledger the result.
