# Checklist: each look's own layout and drawings (phase 5b)

Each look gets its own layout on wide windows (its CSS's `min-width` rule) and its drawn motifs, all
standing still (spec §6.2); narrow windows keep the shared layout with the look's colours and rows.
One section per look, added on that look's branch. Try a look without saving it, and a narrow window:

```
cargo run --release -p music-app -- --look studio
cargo run --release -p music-app -- --look studio --dark --play --size 900x700
```

✓ = checked on the Linux laptop on 2026-11-06 (screenshots only: clicks and drags weren't tried). Empty = yours to check.

## Studio (branch `egui-look-studio`)

| # | Check | What "right" looks like | Linux | Windows | macOS |
|---|---|---|---|---|---|
| 1 | Meter bridge | Wide window (981 points or more): the top bar is grey gear with a darker edge under it; at its left two lit VU meters (cream faces with a scale arc and a red needle; amber faces at night) in one framed housing, then an ON AIR lamp | ✓ | | |
| 2 | Needles and lamp | Stopped: both needles rest at -45° (up-left) and ON AIR is dark red with pink letters. Playing: the needles stand still near the middle (8° and -2°), ON AIR is lit red with a red glow. Nothing moves | ✓ | | |
| 3 | Scribble strips | The tabs are strips of white console tape, slightly tilted (alternately left and right), in a handwriting font on Windows (Ink Free / Segoe Print; elsewhere the UI font); the chosen one has a strip of accent tape along its bottom; clicking one changes tab | ✓ (looks; clicks unchecked) | | |
| 4 | Monitors | A dark speaker cabinet stands at each edge between the top bar and the console, with a tweeter and a woofer | ✓ | | |
| 5 | Lanes | Every song row (every width) has a clip behind its title: a light box with a coloured 3-point edge, as long as the song (a 10-minute song reaches the time column), coloured by its genre (eight channel colours, grey without one); a faint line under each row | ✓ (grey) | | |
| 6 | Playhead | The playing song's row shows still bars in place of its number and a 2-point accent line in its clip that moves along with the song (every 200 ms, no faster) | ✓ (looks; clicks unchecked) | | |
| 7 | Column heads | Wide: TITLE, ARTIST, … in capitals in the numbers font, spaced; clicking still sorts | ✓ (looks; clicks unchecked) | | |
| 8 | Rack | The panel is gear with rail marks every 44 points down both edges; now playing is a rack unit with four screws, the cover beside a dark LCD with the title, artist and album in green (amber at night); clicking the cover opens the lyrics view | ✓ (looks; clicks unchecked) | | |
| 9 | Up next unit | Up next / Lyrics sit in a second rack unit; queue items have tape labels 01, 02, … counting through both sections; double-click, remove and Clear still work | ✓ (looks; clicks unchecked) | | |
| 10 | Console | The player is a birch desk (dark wood at night) with square hardware keys; Play is lit green while playing; Shuffle and Repeat turn the accent when on | ✓ | | |
| 11 | Ruler and fader | The seek line is a thin accent ruler with tick marks (a thumb shows on hover); click or drag seeks. The volume is a long fader with ticks and a grey fader cap; dragging it changes the volume; with Lossless on it's dimmed and still | ✓ (looks) | | |
| 12 | Teleprompter | The lyrics view (L, or the cover) is a black room with a black screen in a thin grey frame; lines grey, the sung one white, the next one brighter; on wide windows the console stays under it | ✓ (looks; clicks unchecked) | | |
| 13 | Pictures and numbers | Album cards, the page cover and the playing cover have a hairline ring; times, the track count, card and page counts use the numbers font (Bahnschrift on Windows) | ✓ | | |
| 14 | Narrow | At 980 points or less: the shared layout (no meters, monitors, rack or console), with Studio's colours, lanes and teleprompter | ✓ | | |
| 15 | Night session | With Dark: black anodized gear, amber meters and LCD, amber accent, dark desk | ✓ | | |
| 16 | Other looks | Material, Glass and the others look as before | ✓ (Material, Glass) | | |
