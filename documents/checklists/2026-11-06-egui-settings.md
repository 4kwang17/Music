# Checklist: Settings (branch `egui-settings`)

`music-app` now has the Settings dialog (the gear at the top right, or Settings under the lyrics).
Every choice applies at once and is saved. The looks other than Material Grey and Glass are drawn in
a later phase: choosing one saves it, and the window stays Material Grey until then. Edit aliases…
and Find genres… say "Coming in a later version". Phase 2's, 3's and 4a's lists still apply.

The Language setting and Edit aliases… were removed with the aliases on 2026-11-06; their rows are
struck.

```
git switch main
cargo run --release -p music-app
```

## The checks

✓ = checked on the Linux laptop on 2026-11-06 (screenshots). Empty = yours to check.

| # | Check | What "right" looks like | Linux | Windows | macOS |
|---|---|---|---|---|---|
| 1 | Open and close | The gear opens Settings; Close, Esc or a click outside closes it; Space and the arrows don't play or move the list behind it | ✓ (look) | | |
| 2 | Color | "Match Windows" (Windows) / "Match system" (macOS, Linux), Light, Dark: the window changes at once and stays so after a restart | ✓ (look) | | |
| 3 | Accent | Eleven swatches; the first is the look's own, half and half; picking one recolours buttons and the selection at once | ✓ (look) | | |
| 4 | Looks | Nine tiles, each in its look's colours, light and dark; Glass switches the window to Glass; Konosuba shows the Character row | ✓ | | |
| 5 | ~~Language~~ | ~~System, English, 한국어, 日本語: names with an alias in that language change at once~~ (removed 2026-11-06) | — | — | — |
| 6 | ~~Aliases~~ | ~~"No aliases yet. …" or "3 aliases. …"; Edit aliases… closes Settings with a toast for now~~ (removed 2026-11-06) | — | — | — |
| 7 | Lossless | Windows only: the Sound section and its switch | | | |
| 8 | Lyrics | Turning lookups off turns NetEase and Look again off; "Lyrics checked for 812 of 5,031 songs" counts up while Settings is open; .lrc files: "Saved lyrics for 386 songs" | | | |
| 9 | Look again | Says "Looking again for 3 songs" or "No songs without lyrics" | | | |
| 10 | Library views | Cards or List for each tab; the tab changes at once and after a restart | | | |
| 11 | Find genres | "Every song has a genre" or "12 songs have no genre"; the button is off with none missing or while scanning | ✓ (look) | | |
| 12 | Short window | Settings scrolls; Close stays in view | ✓ | | |
| 13 | Quiet | With Settings closed and lyrics checking in the background, the window doesn't redraw for it (`MUSIC_PERF=1`) | | | |
| 14 | Title bar | Color Light or Dark: the system's title bar is light or dark with the window; Match follows the system | | | |
