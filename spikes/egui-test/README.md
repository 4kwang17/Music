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
