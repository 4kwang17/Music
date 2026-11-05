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

## Vinyl (branch `egui-look-vinyl`)

| # | Check | What "right" looks like | Linux | Windows | macOS |
|---|---|---|---|---|---|
| 1 | Listening room | Wide window (980 points or more): the top bar is a paper-and-cardboard sign with a thick walnut edge under it and the folder name bigger, in italics; the turntable fills the left 46 % on walnut (dark grain lines, a hair off vertical); the crate is on the right; the controls sit on walnut along the bottom | ✓ | | |
| 2 | The record stands still | The playing cover is the round label in the middle of a black grooved record with a spindle, a darker platter ring around it and two faint wedges of light; with nothing playing the label is the accent with a light note. Nothing turns, ever | ✓ | | |
| 3 | Tonearm | Nothing loaded: the arm stands off the record on the right. Playing or paused: it rests on the record's edge at the start and moves in towards the label as the song goes on, a step with each position update (every 200 ms while playing, no faster) | ✓ (start, 19 %; looks) | | |
| 4 | Names on the wood | Under the record: the title big in the serif, the artist and the album in light wood colours; clicking the record opens the lyrics view | ✓ (looks; clicks unchecked) | | |
| 5 | Booklet | Up next / Lyrics on a paper page with a shadow above it; the tabs in small capitals of the serif; Up next's songs in the serif; double-click, remove and Clear still work | ✓ (looks; clicks unchecked) | | |
| 6 | Dividers | The tabs stand along the crate's top as cardboard dividers with rounded tops in the serif; the chosen one is lighter, stands up and merges with the cardboard band; a hovered one rises a little; clicking one changes tab | ✓ (looks; hover and clicks unchecked) | | |
| 7 | Sleeves in the bin | Wide, Albums tab: sleeves in rows 104 apart, each showing its title on a paper tab and the top of its cover, the row in front hiding the rest; the last row whole; hovering lifts a sleeve whole, in front; clicking opens the album; right-click gives its menu | ✓ (looks; hover and clicks unchecked) | | |
| 8 | Records in sleeves | Every width, album cards (not artists, genres or playlists): the cover is 88 % of the card with a black record peeking out on the right; hovering slides the record a little further out. An album's page: its record peeks out further, the gaps around the cover are wider. Every card and page picture has a soft shadow | ✓ (looks; hover unchecked) | | |
| 9 | Printed songs | Every width: the list is on paper; each row is the track number, the title in the serif, "— artist" in italics, a dotted leader and the length; the playing song has still bars at the left and its title bolder, underlined with a wavy red pencil line; the heads are Title Artist Album Genre Time in small capitals, the sorted one darker, clicking still sorts | ✓ (looks; clicks unchecked) | | |
| 10 | Plinth controls | Play/pause is a square red button standing on a darker edge (it sinks when pressed); the seek line is a strip from gold to the accent, the rest darker, a thumb on hover; click or drag seeks. The volume is a pitch fader: tick marks every 10 behind a thin track; dragging changes it; with Lossless on it's dimmed | ✓ (looks; drags unchecked) | | |
| 11 | Pencil | The sung lyric line is underlined with a wavy red line, in the booklet and in the lyrics view, at every width | ✓ | | |
| 12 | Lyrics view | Wide: walnut all over, the record (label = cover) on the left, the names in wood colours, the lyrics on a paper page in the bold serif, the plinth still under it. Narrow: the shared view with the pencil | ✓ | | |
| 13 | Paper grain | A very faint dot pattern on the background (around the list, in the narrow top bar) | ✓ | | |
| 14 | Narrow | At less than 980 points: the shared layout (no turntable, dividers or bin) with Vinyl's colours, printed rows, sleeves' records and pencil | ✓ | | |
| 15 | Espresso | With Dark: dark walnut, dark cardboard with light labels, espresso paper, gold accent; records' edges picked out with a faint light rim | ✓ | | |
| 16 | Dialogs | Settings and the other dialogs have 3-point corners on Vinyl's surface | ✓ (Settings) | | |
| 17 | Other looks | Material, Glass and Studio look as before | ✓ (Material, Glass, Studio) | | |

## Neon (branch `egui-look-neon`)

| # | Check | What "right" looks like | Linux | Windows | macOS |
|---|---|---|---|---|---|
| 1 | The club | Wide window (980 points or more): the marquee across the top, the tabs under it, the songs in a centred column (860 wide at most, 14 round, the surface see-through) and the player as a chrome pill along the bottom, all on a brick wall at night (darker towards the bottom corners) or white tile by day | ✓ | | |
| 2 | Marquee | A sign with a 2-point accent border, 18 round; at night it glows outside and in. The playing cover 150 across with a 3-point accent ring (glowing at night); NOW PLAYING spaced out in the accent; the title big in tube letters (white core and pink glow at night, the accent by day, no glow); the artist and album under it; Up next / Lyrics on the right behind a faint accent line | ✓ | | |
| 3 | Dark tubes | Nothing loaded: the title reads SELECT A SONG in outlined letters (muted outline, no fill), the cover is the note | ✓ | | |
| 4 | Nothing flickers | The title, the chosen tab and the sung lyric are lit and steady; nothing blinks or pulses, ever; the window redraws only as before | ✓ (looks) | | |
| 5 | Cover opens the view | Clicking the marquee's cover opens the lyrics view; its rounded corners' outsides don't | ✓ (looks; clicks unchecked) | | |
| 6 | Signs | Wide: the tabs are capitals of the record font, 19 points, spaced; the chosen one lit in tube letters, the others dimmer (the text colour hovered); the folder, tabs, search, status and Settings centred as one row; the search narrows when the row doesn't fit. Narrow: the shared tabs, the chosen one in the accent (glowing at night). Clicking one changes tab | ✓ (looks; hover and clicks unchecked) | | |
| 7 | Title strips | Every width: each song is a cream strip 56 tall, 8 apart, with a soft shadow: its number from 100 in pink in a box behind a dashed line, the title in capitals, the length on the right, the artist on a band of the accent across the middle to the strip's edge. Selected: a pink tint. Hovered: a faint accent outline. Playing: an accent outline (glowing at night). A playlist song not found: faded, its title in italics | ✓ (looks; hover, selection and not-found unchecked) | | |
| 8 | Strips and keys | Arrow keys, Page Up/Down, Home/End and a song played elsewhere keep the right strip in view (64 a row); double-click plays, right-click gives the menu; clicks between strips do nothing | | | |
| 9 | Column heads | TITLE ARTIST ALBUM GENRE TIME in capitals of the record font, 8 apart; the sorted one and a hovered one in the text colour; clicking sorts | ✓ (looks; clicks unchecked) | | |
| 10 | Chrome console | Wide: the player is a chrome pill (light chrome by day, gunmetal at night) with a light line along its top and a shadow under it; Play is black with a white mark and an accent ring: 3 points when stopped (glowing at night), 4 points with a wide accent glow (by day too) while playing, still; only the round button answers | ✓ (looks; clicks unchecked) | | |
| 11 | Playback line and volume | Every width: the seek line 3 points thick (5 hovered), the played part in the accent, glowing at night, a white thumb with an accent ring on hover; click or drag seeks. The volume is a 4-point track, the muted colour up to the level and a round thumb; dragging changes it; with Lossless on it's dimmed and still | ✓ (looks; drags unchecked) | | |
| 12 | Narrow Play | Narrow: Play is a round button in the text colour with the surface's mark, glowing at night | ✓ | | |
| 13 | Lyrics view | Wide: the view on the wall, the lines in capitals of the record font on a see-through glass with a 2-point accent border (glowing at night), the sung line in tube letters; the console stays under it. Narrow: the shared view | ✓ | | |
| 14 | Primary buttons | Play on a page, Settings' Close and the dialogs' main buttons glow at night | ✓ (page, Settings) | | |
| 15 | Short window | A short wide window (1100×520): the marquee keeps its 216 points, the songs get what's left | ✓ | | |
| 16 | Narrow | Below 980 points: the shared layout (no marquee, wall or chrome) with Neon's colours, strips, heads, tabs, Play, seek line and volume | ✓ | | |
| 17 | Other looks | Material, Glass, Studio and Vinyl look as before | ✓ (Material, Glass, Studio, Vinyl, Vinyl's view) | | |
