# egui test (throwaway)

Is egui smoother than the app's WebKit window? This draws the two slowest screens the
way a native egui player would: the full lyrics view (drifting blurred cover, frosted
lyrics pane, growing sung line) and the big video with its two-line lyrics strip.

Not part of the app or its workspace. Delete `spikes/` when done.

## Run

```
cargo run --release                          # lyrics view, the 4K "Party Tonight" song
cargo run --release --features video -- --video   # big video (needs libmpv-dev)
cargo run --release -- path/to/song.opus     # any song (.lrc beside it for lyrics)
```

Keys: `1` lyrics view, `2` big video, `Space` pause, `H` hide the numbers, `Esc` quit.
The numbers at the top left are frame rate, median and worst frame time, dropped frames
(over 1.5× the usual frame), and this process's CPU in % of one core.

`--seconds N` quits after N seconds and prints the numbers; `--shot file.png` saves a
screenshot just before. Keep the window on screen: covered windows get no frames.

## Compare with the app

Same song, same screen, window on screen, for 20 seconds each:

```
WEBKIT_SHOW_FPS=1 cargo run --release -p music-desktop   # from the repo root: prints its frame rate
./measure.sh 20                              # CPU of the app's processes (WebKit's, mpv)
./measure.sh 20                              # …and again while this test runs
```

## Gates (plan 1, phase 0)

### IME (Task 1): passes on Wayland

`./ime-type.py` types through IBus with a virtual keyboard (`/dev/uinput`), checking before
every key that the test window has the focus. Run on 2026-11-05, GNOME Wayland, IBus 1.5
with ibus-hangul (two-set, switch key Right Super) and Mozc:

| Check | Result |
|---|---|
| Type 안녕하세요 음악 | pass |
| Backspace mid-syllable removes one jamo (안 → 아) | pass |
| Leaving the field mid-syllable (Tab) keeps 한 once | pass |
| Ctrl+A, Delete | pass |
| Mozc: おんがく → 音楽 | pass |
| Paste with Ctrl+V | not checked (no `wl-copy` here to fill the clipboard) |
| Composition drawn inline, candidate window placement | not checked by the script: egui receives every `Preedit` (logged), and its text fields draw it |

Decision: egui on Wayland as planned; no X11 fallback needed.
Noticed: egui receives the same `Preedit` again every frame while composing (harmless here).

### Hitches (Task 2)

`--seconds N` now also prints each hitch (a frame over 1.5× the median) with the two frames
before it: CPU time building the frame (`ui`), the GPU time of our layer (a timer query),
and whether a lyric line started, egui's glyph atlas grew, or our targets were rebuilt.

One clean 20 s run of the lyrics view, Intel GPU, 2026-11-05 (four more were covered by
other windows and don't count): 143.7 fps, median 6.9 ms, worst 14.0 ms.

| Cause | Hitches per 5 s |
|---|---|
| New lyric line / new glyphs | 0 |
| Our CPU work (`ui` ≤ 0.4 ms on every hitch) | 0 |
| Our GPU layer | 0.6, all in the first 3 s (first use of the blur passes: 8–10 ms) |
| Our textures rebuilt | 0 |
| Nothing of ours busy: one missed refresh (14 ms) | 3.3 |
| Total | 3.9 (goal: ≤ 5) |

For phase 3: draw the blur passes once before the view shows (first use costs 8–10 ms of GPU).
Open: egui's own tessellation and painting aren't in the `ui` time; eframe's
`frame.info().cpu_usage` would show them if the missed refreshes ever grow.
