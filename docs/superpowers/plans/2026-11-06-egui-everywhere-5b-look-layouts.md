# egui everywhere, phase 5b: each look's own layout and drawings — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Studio, Vinyl, Neon, Future, DJ, Blue Archive and Konosuba each look like the Tauri app's same look (desktop/ui/looks/<look>.css, styles.css), at rest: their own rows, tabs, buttons and panels at every width, and their own layout on wide windows (the CSS's `@media (min-width: 980px|981px)`; Blue Archive 860px), with their drawn motifs painted standing still.

**Architecture:** `app/src/app/layouts.rs` `arrange()` picks the layout by look and width (Glass's `floating` is the example: rects for each part, the shared parts — `top_bar`, `library`, `panel`, `player_bar` — drawn into child uis, the look's painters around them). Each look's painters, row drawing and pure geometry live in `app/src/looks/<look>.rs` (pure parts tested: positions, sizes, which colour where). Shared widgets take what they need from `Tokens` (`t.look`, `t.pill()`, radii) rather than branching on the look all over.

**Spec:** `docs/superpowers/specs/2026-11-05-egui-everywhere-design.md` §6.1–6.2 (the table of resting states).

## Global Constraints

- Nothing moves (§6.2): spins, pulses, flickers, sweeps, scans, blinks, turning circles and equaliser bars are drawn at their brightest resting frame, or left out where there's no sensible still frame. The window repaints only as it does now (no new timers).
- Drawn once from the CSS's values: gradients, glows (soft shapes, no blur passes per frame), textures as cached textures where a pattern is costly.
- Nothing from a series or a brand is drawn (Blue Archive, Konosuba: only the motifs the CSS draws).
- Every feature keeps working in every look (tabs, search, menus, pages, the panel, the lyrics view, dialogs, keys).
- Screenshots of each look, light and dark (Konosuba's three characters), at 1573×960 and at a narrow 900×700, compared with the CSS by reading it (the web UI can't be run here).
- Commits end with the session's attribution lines. One branch per look from `main`; merge locally after a review.

## Order

One sub-phase per look, each its own branch, plan section, review and merge: Studio, Vinyl, Neon, Future, DJ, Blue Archive, Konosuba.

### Task 0 (done on `egui-look-layouts`): the layouts move to `app/layouts.rs` with `arrange()`; `app/src/looks/` exists.

### Task per look

- [ ] Read the look's CSS whole; list what it changes at every width and on wide windows; decide each moving thing's resting frame.
- [ ] Pure parts with tests (geometry, colours) in `app/src/looks/<look>.rs`.
- [ ] Rows/tabs/buttons at every width; the wide layout in `layouts.rs`; the painters.
- [ ] Screenshots light/dark, wide and narrow; a page, the lyrics view and a dialog in the look.
- [ ] Checks (workspace tests with only the 3 sidecar failures, clippy only media.rs, node 76, `desktop/` unchanged, cross-check), checklist rows added to `docs/superpowers/checklists/2026-11-06-egui-look-layouts.md`, review, fix pass, merge.
