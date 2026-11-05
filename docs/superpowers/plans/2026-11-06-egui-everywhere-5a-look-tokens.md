# egui everywhere, phase 5a: every look's colours, corners and fonts — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Vinyl, Neon, Future, Studio, DJ, Blue Archive and Konosuba (with its three characters) stop drawing with Material's tokens: each gets its own colours in light and dark, its corners, and its fonts (the UI font, the record font for titles at 600, the numbers font), as in `desktop/ui/looks/*.css` `:root`. The chosen look's name in Settings is bold. Phase 5b draws each look's own layout and motifs (the turntable, the jukebox strips, the HUD lines, the meters, the decks, the sky and slanted tabs, the guild).

**Architecture:** `app/src/theme.rs` gets a table of each look's palette (`Palette`: light and dark hex values, select alpha, radii) from which `tokens_of(appearance, dark)` builds `Tokens` (Konosuba's character picks its palette); `tokens(look, dark, accent)` stays for the default character. `app/src/fonts.rs` gets each look's font lists (`look_fonts(look)`: record, numbers, as the CSS lists them, CSS generic names mapped to fontdb's) and installs three named families beside the UI font: `record` (weight 600), `numbers`, `bold` (the UI font at 600); they're installed again when the look changes. `Tokens` keeps `Copy`.

**Spec:** `docs/superpowers/specs/2026-11-05-egui-everywhere-design.md` §6.1.

## Global Constraints

- Values are the CSS's exactly (hex, alpha of `--select`'s colour-mix, radii in px). Studio and Konosuba have dark palettes too (Studio's "night session", each character's night).
- A font the system lacks falls to the next in the CSS list; `system-ui`, `-apple-system`, `BlinkMacSystemFont` stand for the UI font; `serif`, `sans-serif`, `monospace`, `cursive` map to fontdb's generic families.
- Nothing moves; changing the look reinstalls fonts once (not every frame).
- Commits end with the session's attribution lines. Branch `egui-looks-tokens` from `main`; merge locally.

---

### Task 1: Each look's palette

**Files:** `app/src/theme.rs`; callers in `app/src/app.rs`.

- [ ] Test `every_looks_tokens_match_the_css` (each look light and dark: bg, surface, text, accent, on-accent, radius; Konosuba's three characters both modes; Studio dark). FAIL → table → PASS. Commit.

### Task 2: Each look's fonts

**Files:** `app/src/fonts.rs`, `app/src/app.rs` (install on look change).

- [ ] Tests `font_lists_match_the_css`, `generic_names_map_to_fontdb`, `record_font_is_found_at_600` (on this system a serif face for Vinyl). Commit.

### Task 3: Titles in the record font, times in the numbers font, the chosen look in bold

**Files:** the ui modules that draw titles (kit::title, dialogs, settings, page, panel, view, browse cards, topbar folder) and times (songs list, player, up next).

- [ ] Screenshots of all nine looks, light and dark (`--look NAME --dark` dev flags, not saved). Commit.

### Task 4: Checks and merge

- [ ] Workspace tests (only the 3 sidecar failures), clippy (only media.rs), node 76, `desktop/` unchanged, `app/cross-check.sh`. Final review; fix pass; merge.
