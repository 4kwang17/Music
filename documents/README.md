# Documents

The project's design documents, plans and test checklists. The code is described in the
[README](../README.md); these record what was decided, how it was built, and what still has to be
checked by hand.

## Checklists: what to check on each computer

Each list says what "right" looks like, with a column per system. ✓ on Linux means it was seen in a
screenshot; clicks, drags, hovering, pickers and media controls weren't tried by hand. Windows and
macOS are yours to check.

Run the app with `cargo run --release -p music-app` (see the README for the build tools).

| Checklist | Covers |
|---|---|
| [egui-shell](checklists/2026-11-05-egui-shell.md) | The window, the Songs list, playback, the keyboard, single instance, media keys, Korean and Japanese typing |
| [egui-now-playing](checklists/2026-11-06-egui-now-playing.md) | The now-playing panel, Up next, lyrics in the panel and the full window, the Glass look |
| [egui-browse](checklists/2026-11-06-egui-browse.md) | Albums, Artists, Genres and Playlists, pages, menus, playlists (incl. dragging), photos, Rescan |
| [egui-settings](checklists/2026-11-06-egui-settings.md) | Settings: appearance, sound, lyrics, library views, Find genres |
| [egui-dialogs](checklists/2026-11-06-egui-dialogs.md) | Edit, Find lyrics (and Sync…), Find genres, the report |
| [egui-look-tokens](checklists/2026-11-06-egui-look-tokens.md) | Each look's colours, corners and fonts |
| [egui-look-layouts](checklists/2026-11-06-egui-look-layouts.md) | Each look's own layout and drawings, wide and narrow |

Done with: [backend-split](checklists/2026-11-05-backend-split.md) (it checked the old Tauri app).

## Specs: what was decided

`specs/` holds one design per feature or change, named by the date it was agreed. The current shape of
the app is [egui-everywhere](specs/2026-11-05-egui-everywhere-design.md): one egui app on Windows,
macOS and Linux, nothing animated, nine looks. Specs for features that were later removed say so at
the top (video and YouTube, Shazam, lyric timing, look pictures, aliases), and so does the old Tauri
app's.

## Plans: how it was built

`plans/` holds the step-by-step implementation plan for each spec, named the same way. The egui app
was built in phases 1–6 (`2026-11-05-egui-everywhere-*` and `2026-11-06-egui-everywhere-*`).

## The old web interface

Until November 2026 the app was a Tauri app with an HTML, CSS and JavaScript interface, which the egui
app was matched to; comments in `app/` cite its files. They can still be read in the last commit that
had them, e.g. `git show 8947b32^:desktop/ui/looks/vinyl.css`.
