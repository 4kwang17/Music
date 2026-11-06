# Checklist: the egui app's first version (branch `egui-shell`)

`music-app` is the new egui app that will replace the Tauri app on every system (spec
`2026-11-05-egui-everywhere-design.md`). This first version has the Songs tab, search, the player
bar, the keyboard, one instance, the media keys, the Material look and a frosted check mode. The
other tabs say "Coming in a later version". The Tauri app is unchanged and still works.

This list checks the risks that only show on each system (spec §7) before the rest is built on it.
Windows and macOS were compile-checked on the Linux laptop; these runs are the only check of how
the app actually behaves there.

## Before you start

```
git fetch
git switch main            # after egui-shell is merged; else: git switch egui-shell
cargo test -p music-app
cargo run --release -p music-app
```

It opens your music folder and settings, the same ones the Tauri app uses. Close the Tauri app
first: both use the same files.

Options for checking (they don't change your settings):

| Run with | What it does |
|---|---|
| `MUSIC_PERF=1` | Frame rate, frame times and redraws at the top left |
| `MUSIC_FROST=1` | The playing song's cover, blurred, behind see-through panels |
| `-- --seconds 20` | Quit after 20 s and print the numbers |

## The checks

✓ = checked on the Linux laptop on 2026-11-05. Empty = yours to check.

| # | Check | What "right" looks like | Linux | Windows | macOS |
|---|---|---|---|---|---|
| 1 | Build | `cargo run --release -p music-app` builds and opens a window titled Music Player, with the app's icon | ✓ | | |
| 2 | Your settings | Your music folder, volume, shuffle and repeat are as you left them; light or dark follows your setting | ✓ (folder, volume) | | |
| 3 | Library | Your songs are listed; the status line says how many tracks | ✓ (11,000 test songs) | | |
| 4 | Korean and Japanese | Titles in Korean and Japanese show as text, not boxes; search 夜に駆ける, 気 and 恋 too (kanji only a Japanese font has) | ✓ | | |
| 5 | Playing | Double-click a song: it plays; the player bar shows it and its cover; pause, next, previous, seek, volume, mute, shuffle and repeat work | ✓ (play, next, pause through the media controls) | | |
| 6 | Keyboard | Space plays and pauses; ↑/↓ and Shift+↑/↓ select; Enter plays; ←/→ skip 5 s; Ctrl+←/→ (⌘ on a Mac) previous/next; Ctrl+F (⌘F) goes to search; Esc clears it | | | |
| 7 | Typing Korean and Japanese | In the search field, type 안녕 with the Korean keyboard and おんがく → 音楽 with the Japanese one: the letters being composed show in the field, the result is right, Backspace removes one letter | ✓ (phase 0 gate) | | |
| 8 | Media keys | The play/pause key works; the song shows in GNOME's player panel / the Windows media flyout / macOS Control Center, with its name and cover | ✓ (MPRIS: title, play, pause, next) | | |
| 9 | Media keys while minimised | Minimise the window, press next: the next song plays and the OS's panel shows its name | | | |
| 10 | One window | Start the app again while it runs: no second window; the first comes to the front | ✓ (second launch exits) | | |
| 11 | Window size | Resize the window, quit, start again: same size (and place, on Windows and macOS) | ✓ (size) | | |
| 12 | Frosted check | `MUSIC_FROST=1`: while a song plays, its cover, blurred, fills the window behind see-through panels | ✓ | | |
| 13 | Smooth | `MUSIC_PERF=1`: scrolling the list stays at your screen's refresh rate with few hitches | ✓ (143 fps on 144 Hz) | | |
| 14 | Idle | `-- --seconds 30`, don't touch it, paused: the printed line's "second half" redraws/s is under 1 | ✓ (0.00) | | |
| 15 | Firewall | Windows: no firewall prompt on start (the app listens on 127.0.0.1 only, for item 10) | — | | — |
| 16 | Tauri app | `cargo run --release -p music-desktop` still works as before | | | |
| 17 | Maximized kept | Maximize the window, quit, start again: maximized; un-maximize: the size it had before | ✓ (opens maximized) | | |

Anything that's wrong: note the number and what happened, and I'll fix it before the next phase
builds on it. A Korean or Japanese typing problem (item 7) is fixed in egui itself if needed (spec §4.2).
