# Checklist: now playing, the lyrics view and Glass (branch `egui-now-playing`)

`music-app` now has the now-playing panel (cover, names, Up next, Lyrics), the full-window lyrics view
(L) and the Glass look. Phase 2's list (`2026-11-05-egui-shell.md`) still applies; its item 12
(`MUSIC_FROST=1`) is gone: Glass replaces it.

```
git switch main
cargo run --release -p music-app
```

Set the look to Glass in the Tauri app's Settings (the egui app has no Settings yet), or put
`"appearance": {"look": "glass"}` in `settings.json`.

## The checks

✓ = checked on the Linux laptop on 2026-11-06 (screenshots). Empty = yours to check.

| # | Check | What "right" looks like | Linux | Windows | macOS |
|---|---|---|---|---|---|
| 1 | Panel | A wide window shows the panel on the right: cover, title, artist, album; "Nothing playing" before a song plays; narrower than about 980 points it hides | ✓ | | |
| 2 | Up next | Up next lists the queue (with Clear and ×) and then "Next from Library" (or "Next from “search”"); double-click jumps there | ✓ (list) | | |
| 3 | Lyrics tab | A song with synced lyrics: the sung line is bold and stays in view; scroll by hand and it waits 5 s; click a line and the song jumps there | ✓ (sung line) | | |
| 4 | Lyrics states | "Looking for lyrics…", "No lyrics found" with Find lyrics…, "Couldn't reach the lyrics service" with Retry, "Lyrics lookup is off", plain lyrics with "Not synced", the credit under them | | | |
| 5 | Tab kept | Switch to Lyrics, quit, start again: still Lyrics | | | |
| 6 | Lyrics view | L opens the full view, L or Esc closes it; the panel's cover and expand button open it; its cover and × close it; it opens and closes at once | ✓ (look) | | |
| 7 | Korean and Japanese lyrics | Lines in Korean and Japanese show (try 駆, 気) | ✓ | | |
| 8 | Glass, wide | Glass: the windows float over the playing cover, blurred; the tab pill on the left; the controls on a pill underneath; light and dark | ✓ | | |
| 9 | Glass, narrow | Narrow the window: the shared layout over the glass | ✓ | | |
| 10 | Glass without a cover | Nothing playing, or a song with no cover: the blue-pink gradient only | ✓ | | |
| 11 | Smooth | `MUSIC_PERF=1 cargo run --release -p music-app -- --play --seconds 20 --autoscroll`, window in front: your screen's refresh rate, few hitches | | | |
| 12 | Quiet | `cargo run --release -p music-app -- --play --seconds 30`, window in front, untouched: the printed "second half" redraws/s is about 5 (the position) plus one per lyric line; paused: under 1 | | | |
| 13 | Find lyrics from ⋯ | On the Lyrics tab, ⋯ beside the full-window button opens a menu with Find lyrics… (off while nothing plays), in every look's panel | ✓ (look, 9 looks) | | |
| 14 | Nothing playing | "Double-click a song to play it." under the panel's "Nothing playing" (each look's own words for it) | ✓ (9 looks) | | |
| 15 | Player tooltips | Hover Previous, Play, Next: "Previous (Ctrl+←)", "Play or pause (Space)", "Next (Ctrl+→)" (⌘ on a Mac) | | | |
| 16 | Badge tooltip | Windows, Lossless on, a song that fell back to Shared: hovering the badge says why | — | | — |
| 17 | Album's cover in the view | A song with no cover of its own whose album has one: the lyrics view shows (and blurs) the album's | ✓ | | |
| 18 | Lyrics after an edit | Edit the playing song's title: its lyrics are looked up again | | | |
| 19 | ~~Media controls' names~~ | ~~With an alias and the Language set to it, the system's media controls show the playing song's names as the window does~~ (removed 2026-11-06: the controls show the song's tags) | — | — | — |
| 20 | Player errors | A playing song's file deleted, or the sound device unplugged: a toast says what went wrong | | | |
