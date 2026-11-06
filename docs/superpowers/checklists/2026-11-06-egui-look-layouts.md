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

## Future (branch `egui-look-future`)

The CSS's bridge starts at 981 points; here it needs 1160 × 570 (the data feed keeps room for a page's
header beside the 420 and 300 columns, and the viewport for its rings). Narrower or shorter windows keep the
shared layout with Future's colours (from 981 points with the tabs' brackets).

| # | Check | What "right" looks like | Linux | Windows | macOS |
|---|---|---|---|---|---|
| 1 | The bridge | Wide window (1160 × 570 points or more): the status bar across the top (the surface see-through, a line under it) with ▸ SYS in the accent; DATA FEED (the library) on the left; the radial viewport, 420 wide, between two hairlines with a faint accent light; TRAJECTORY (Up next / Lyrics), 300 wide, on the right; the control strip along the bottom with an accent line along its top; a faint 24-point grid behind everything | ✓ | | |
| 2 | Viewport | A round 230-point cover on the raised colour with a hairline ring (glowing at night); the progress ring around it in the accent as far as the song was last heard to be, the line colour after (it moves on with each position update, no faster); the scan ring's 40 ticks outside it, standing still from the top; the title in spaced capitals (two lines at most), the artist and the album in the mono font. Nothing loaded: the note and STANDBY in the accent. Clicking the cover (only its circle) opens the lyrics view | ✓ (looks; clicks unchecked) | | |
| 3 | Nothing moves | The scan ring never turns; the playing line has no sweeping scanline; the window redraws only as before | ✓ (looks) | | |
| 4 | Telemetry lines | Every width: each song is "› 1" in the mono font, the playing song's still bars, the title, the artist, the album, a dotted run where the genre was, and the length in the mono font, 32 apart; the playing line faintly lit with a 2-point accent bar at its left and its title bold in the accent; a selected line in the see-through accent, a hovered one raised; a playlist song not found muted, its title in italics, "Not found" | ✓ (looks; hover, selection and not-found unchecked) | | |
| 5 | Lines and keys | Arrow keys, Page Up/Down, Home/End and a song played elsewhere keep the right line in view; double-click plays, right-click gives the menu | | | |
| 6 | Column heads | TITLE ARTIST ALBUM GENRE TIME in spaced mono capitals over their columns (GENRE over the run, TIME at the right), a line under them; the sorted one and a hovered one in the text colour; clicking a head sorts, the gaps between them don't | ✓ (looks; clicks unchecked) | | |
| 7 | Brackets | From 981 points: the tabs read [ SONGS ] [ ALBUMS ] … in spaced mono capitals, the chosen one in the accent with its brackets, glowing at night; narrower: the capitals without brackets | ✓ | | |
| 8 | Status bar fits | The search is at the right, the status in the mono font; on a narrow window or with a long folder name the search gives way first, then the name is cut short with …; at 981 points with a long folder name Settings stays in the window | ✓ | | |
| 9 | Cut corners | The search, the buttons (Play and Shuffle on a page, the dialogs' buttons, New playlist, Find lyrics…), the dialogs, square pictures (albums, genres, playlists, a page's picture) have their top left and bottom right corners cut by 8 points; a dialog's border runs along its straight sides only; a cut corner doesn't answer a click; a square picture shows no hover outline (the cut clips it away) | ✓ (looks; clicks unchecked) | | |
| 10 | Menus | Right-click menus, a page's ⋯ and Add to playlist ▸ stand on the surface with their corners cut and a line along their straight sides | | | |
| 11 | Trajectory | On the bridge: Up next's section names in spaced mono capitals; its songs numbered 01, 02, … through both sections; the one next marked ›NEXT in the accent with an accent bar at its left; double-click, remove and Clear still work | ✓ (looks; clicks unchecked) | | |
| 12 | Control strip | Play is round in the text colour with the surface's mark (only its circle answers); the seek line 3 points (5 hovered), its played part the accent fading in from 40 %, the rest the line colour, a tick every 24 points on the bridge, an accent thumb with a ring on hover; click or drag seeks. The volume: a 4-point track, the muted colour up to the level, a round thumb; dimmed with Lossless | ✓ (looks; drags unchecked) | | |
| 13 | Lyrics view | Wide: on the grid, the round cover, the lines in mono capitals on a see-through panel with cut corners and a line border, the sung line on a band of the accent fading out with a 3-point accent bar (glowing at night); the control strip stays under it. Narrow: the shared view in Future's colours | ✓ | | |
| 14 | Numbers | The lengths, the times, the track count, card, list and page counts in the mono font (Cascadia Mono on Windows) | ✓ | | |
| 15 | Short windows | 1100 × 520 and 1000 × 600 with a page open: the shared layout, the page's header and songs in view; 1160 × 600: the bridge with the page's header whole | ✓ | | |
| 16 | Narrow | At 980 points or less: the shared layout with Future's colours, grid, telemetry lines, heads, tabs, cut search and buttons, round Play and seek line | ✓ | | |
| 17 | Day and night | By day a pale instrument panel with deep cyan; with Dark deep blue-black with bright cyan and the glows | ✓ | | |
| 18 | Other looks | Material, Glass, Studio, Vinyl and Neon look as before | ✓ (pixel-identical to `main` in 23 screenshots) | | |

## DJ (branch `egui-look-dj`)

The CSS's booth starts at 980 points; here it also needs 600 points of height (the deck, the transport and
the browser's bar take 324, and the browser keeps room for a page's header and a few songs). Shorter windows
keep the shared layout with DJ's colours and rows.

| # | Check | What "right" looks like | Linux | Windows | macOS |
|---|---|---|---|---|---|
| 1 | The booth | Wide window (980 × 600 points or more): the deck across the top (176 tall) on a dark plate (dark in both modes), the transport under it (96 tall) on the plate too, the browser's bar (folder, search, status, Settings) between two lines, the crates down the left (184 wide) and the songs beside them | ✓ | | |
| 2 | Deck A | DECK A in orange over the title (big), the artist and the album; at its left a jog wheel 140 across: a grooved grey platter with a dark ring near its edge, rims of black and grey, a drop shadow, the cover round in its middle and an orange marker glowing at the top. Nothing loaded: NO TRACK spaced in grey and the note in the middle | ✓ | | |
| 3 | The wheel stands still | The jog wheel never turns, playing or not; its marker stays at the top; the window redraws only as before | ✓ (looks) | | |
| 4 | Wheel opens the view | Clicking the jog wheel (only its circle, not the square round it) opens the lyrics view | | | |
| 5 | Deck B | Up next / Lyrics on the right 360 of the deck, a shade darker with a faint line at its left; the tabs small capitals of the numbers font, the chosen one raised. The next song cued: taller, its title bigger and bold, in a box of the accent at half strength, CUED in orange at its corner; the others one line each, the title and the artist side by side; the section names in small capitals; nothing to play: "Queue empty". Double-click plays, the × (shown on hover) removes, Clear clears | ✓ (looks; clicks unchecked) | | |
| 6 | Waveform | Across the transport, 24 in from each side: bars of different heights (the same pattern every 40 points, never changing), the played part in the accent and the rest the accent under a faint white (as the CSS layers them, so the two differ only slightly); a white playhead 40 tall where the song was last heard (it moves with each position update, no faster). Nothing loaded: a thin grey dotted line. Click or drag seeks | ✓ (looks; drags unchecked) | | |
| 7 | Transport and LCD | The song with its cover at the left; Shuffle, Previous, a round light Play with a dark mark, Next, Repeat in the middle beside the LCD: dark glass with an amber ring, the time played and the time left ("-1:56", fainter) in a bold mono font; the volume at the right (drag changes it; dimmed with Lossless) | ✓ (looks; clicks unchecked) | | |
| 8 | Crates | CRATES over the five tabs, each with a coloured square (red, orange, green, cyan, blue, dimmed); the chosen one raised, bold, with an accent bar at its left and its square lit and glowing; clicking one changes tab | ✓ (looks; clicks unchecked) | | |
| 9 | Dense table | Every width: each song its place number, the playing one's still bars, the title, artist, album, the genre after a small square in its hot-cue colour, the length in the numbers font, and ◀ DECK A in the accent beside the playing song; the row's left edge in the genre's cue colour (none without a genre); the playing row lit with the accent at 10 %, its title bold in the accent; selected rows in the selection colour, hovered ones raised | ✓ (looks; hover and selection unchecked) | | |
| 10 | Rows and keys | Arrow keys, Page Up/Down, Home/End and a song played elsewhere keep the right row in view (32 a row); double-click plays, right-click gives the menu; clicking a column head (capitals of the numbers font, spaced) sorts | | | |
| 11 | Hot cues in genres | Genres tab, cards and list: a small square in the genre's cue colour before each name (none for No genre); the same genre always the same colour | ✓ | | |
| 12 | Lyrics view | Wide: black over the whole window (the deck and the transport too), the cover as a jog wheel, the names light, the lines on black glass with a thin border in a mono font: grey, the sung one white and bigger, the next one lighter and a little bigger; clicking the wheel (only its circle) or Esc closes it. Narrow: the shared view with DJ's colours | ✓ (looks) | | |
| 13 | Numbers | The lengths, the track count, card, list and page counts in the numbers font (Bahnschrift on Windows); the narrow player's times larger in the text colour | ✓ | | |
| 14 | Short windows | 1100 × 520 with a page open: the shared layout; 1000 × 600 and 980 × 700: the booth with the page's header and its first songs in view | ✓ | | |
| 15 | Narrow | Below 980 points: the shared layout with DJ's colours, dense table, hot cues, heads, round Play, waveform (its playhead only on hover) and times | ✓ | | |
| 16 | Day and night | By day a light grey browser under the dark hardware with a burnt-orange accent; with Dark everything dark with a bright orange accent and brighter cue colours | ✓ | | |
| 17 | Other looks | Material, Glass, Studio, Vinyl, Neon and Future look as before | ✓ (pixel-identical to `main` in 14 screenshots; 6 more differ only where the desktop's pointer hovered a row or a list's scroll bar was showing) | | |

## Blue Archive (branch `egui-look-bluearchive`)

Blue Archive has three widths: from 860 points the tabs stand in a column down the left; above 980 the
now-playing panel stands on the right too; below 860 the tabs are back in the header. Every width has
the sky, the see-through panes, the task cards and the bottom menu. Only what the CSS draws is drawn:
no game logos, characters or artwork.

| # | Check | What "right" looks like | Linux | Windows | macOS |
|---|---|---|---|---|---|
| 1 | Sky | Behind everything a sky fading from light blue at the top to near-white at the bottom (deep navy at night) with five white clouds (dark blue-grey at night) at fixed places; the clouds never drift; the panes show the sky faintly through them | ✓ | | |
| 2 | Lobby bar | No line under the header; faint blue diagonal stripes fade in from a third of the way across; the folder on a white plate with a blue notch at its left and its right edge slanted (white hovered; dimmed while songs are written); at the right the search, the status as a slanted white stat chip with a blue note and bold words, and Settings | ✓ (looks; clicks unchecked) | | |
| 3 | Top bar fits | A long folder name is cut short with … (its whole name on hover) and the search narrows first; at 850 points with the tabs in the bar nothing runs off the edge | ✓ | | |
| 4 | Tasks column | 860 points or wider: Songs … Playlists down the left, 44 tall, 10 apart, each a white layer leaning 14° with a soft shadow (white hovered); the chosen one blue with white words and a yellow halo hanging under its middle; clicking one changes tab (the leaning layer answers, not the box's corners) | ✓ (looks; clicks unchecked) | | |
| 5 | Header tabs | Below 860 points: the tabs in the bar, muted words (darker hovered); the chosen one on a white leaning layer with a shadow and the yellow halo under it | ✓ | | |
| 6 | Panes | The library and (above 980 points) the panel are white see-through panes, 8 round, with a soft shadow and a small blue triangle in the top left corner; between 860 and 980 the library reaches the window's right edge | ✓ | | |
| 7 | Task cards | Every song a white card 64 tall with 8 under it and a soft shadow: the title bold, "artist · album" under it, the genre on a slanted chip, the cover 40 across (a blue note on a tile when there's none), the length, and a yellow slanted ▶; hovered a touch blue, selected bluer; a song not found is grey, its title in italics, "Not found", no ▶ | ✓ (looks; hover, selection and missing songs unchecked) | | |
| 8 | Playing card | The playing song's card has a blue edge at its left, still bars in its first column, its title in blue, and a blue gauge along its bottom as far as the song has played (moving with each position update, no faster) | ✓ | | |
| 9 | ▶ and rows | Clicking ▶ plays from that song without selecting it; a click on a card selects, double-click plays, right-click gives the menu; the gap between cards answers nothing; arrow keys, Page Up/Down and a song played elsewhere keep the row in view (72 a row) | | | |
| 10 | Column heads | Title, Artist, Album, Genre, Time as slanted chips 6 apart; the sorted one blue with white words and ▲/▼; clicking one sorts | ✓ (looks; clicks unchecked) | | |
| 11 | Bottom menu | No bar: three slanted white segments on the sky: the song with its cover at the left, Shuffle, Previous, Play, Next, Repeat over "0:02 / 1:59" in the middle, Mute and the volume at the right | ✓ | | |
| 12 | Horizon and Play | The seek line runs across the whole window at the menu's top edge: light blue into the accent as far as played, then grey; a white thumb with a ring shows on hover; click or drag seeks. Play is round and dark (light at night) with a yellow ring and a soft yellow glow that never pulses; its ring answers clicks too | ✓ (looks; drags unchecked) | | |
| 13 | Panel | The playing title on a slanted yellow plate in dark ink ("Nothing playing" too); the cover with a soft shadow, at most 40 % of the window's height; Up next / Lyrics slanted, the chosen one blue with a yellow slash; on Lyrics the full-view button on a small white plate | ✓ | | |
| 14 | MomoTalk lyrics | Synced lyrics in the panel and the view as chat bubbles: lines grey bubbles on the left with a tail at their bottom left, the line being sung a blue bubble on the right with a tail at its bottom right, the lines after it faded; clicking a bubble seeks there; plain lyrics stay plain | ✓ (looks; clicks unchecked) | | |
| 15 | Lyrics view | The shared view (the cover blurred behind) with a pink strip across the top of the glass: the title bold and the artist in dark ink (not while nothing plays); the bubbles bigger, those not being sung a little smaller | ✓ | | |
| 16 | Buttons and strips | Play, Shuffle, New playlist, Find lyrics…, Cancel, Save, Close and the like are parallelograms (only the slant answers); dialog titles sit on a blue strip with a yellow slash across the dialog's top; a dialog without a title has the blue corner triangle | ✓ (looks; clicks unchecked) | | |
| 17 | Green checkmarks | Settings' radio choices (Color, the library views) show the chosen one as a green ring and dot; choosing still works | ✓ (looks; clicks unchecked) | | |
| 18 | Pictures | Album cards, the page's cover and the panel's cover have a soft shadow; card, page and dialog titles are bold (700) | ✓ | | |
| 19 | Short windows | 1100 × 520 and 1000 × 600 with a page open: the column, the page's header and its first cards in view; 900 × 700: the column and no panel | ✓ | | |
| 20 | Day and night | By day white panes on a light sky with a blue accent; with Dark navy panes on a dark sky, a bright blue accent, darker shadows; the yellow stays the same | ✓ | | |
| 21 | Other looks | Material, Glass, Studio, Vinyl, Neon, Future and DJ look as before | ✓ (pixel-identical to `main` in 15 of 36 screenshots — songs, dark and playing, a page, 900 × 700, the lyrics view, Settings; the rest differ only where the desktop's pointer hovered a row, a list's scroll bar showed, or the playing position moved between runs) | | |

## Konosuba (branch `egui-look-konosuba`)

Konosuba is the Adventurers' Guild in the chosen character's colours (Settings → Appearance →
Character: Megumin, Aqua, Darkness). From 981 points wide it is the guild's oak; narrower it keeps the
shared layout with the character's colours and the quest notices. Only what the CSS draws is drawn:
no characters or artwork, the names are labels. Try each character without saving it:

```
cargo run --release -p music-app -- --look konosuba --character aqua --play
cargo run --release -p music-app -- --look konosuba --character darkness --dark --play --size 900x700
```

| # | Check | What "right" looks like | Linux | Windows | macOS |
|---|---|---|---|---|---|
| 1 | Oak | 981 points or wider: the top bar, the wall at the left, the board in the middle and the counter along the bottom are the same brown oak (darker at night) with faint rings across and grain lines down, and 3-point dark edges between them; the oak never moves | ✓ | | |
| 2 | Sign board | The folder's name in the serif, light on the oak; at the right the search (a faint light field), the status and Settings; a long folder name is cut short with … (its whole name on hover) and the search narrows first; at 981 points nothing runs off the edge | ✓ (looks; long names unchecked) | | |
| 3 | Signboards | The tabs are serif signboards with a dark rim hanging 6 points low from two dotted chains; the chosen one in the character's colour with a shadow; a hovered one's name white; clicking a board or its chains changes tab, its rounded corners don't | ✓ (looks; clicks unchecked) | | |
| 4 | Quest notices | Every width: each song a paper notice 56 tall with 8 under it and a soft shadow, a pin in the character's colour at its left, the title bold in the serif, the artist under it, and at the right "Reward" in italics, the length and a gold coin lit from its top left; hovered a touch of the colour, selected more; album and genre aren't shown | ✓ (looks; hover and selection unchecked) | | |
| 5 | Playing notice | The playing song's notice outlined in the character's colour, its title in the text colour, still bars standing on its pin | ✓ | | |
| 6 | Notices answer | A click on a notice selects, double-click plays, right-click gives the menu; the gap under a notice answers nothing; arrow keys and Page Up/Down keep the row in view (64 a row) | | | |
| 7 | Column heads | Title, Artist, Album, Genre, Time in small capitals of the serif, 10 apart, no line under them; light on the oak (muted on a narrow window); the sorted one in the text colour with ▲/▼; clicking one sorts | ✓ (looks; clicks unchecked) | | |
| 8 | Adventurer card | On the wall: a card with a double border in the character's colour and a deep shadow; the cover ringed in the colour (a note when there's none; it opens the full lyrics); the title in the serif (cut with …, whole on hover), "Party" the artist, "Guild" the album, "Class Arch Wizard" / "Arch Priest" / "Crusader"; a progress bar along its bottom as far as the song has played; nothing loaded: "No quest accepted" in italics | ✓ (looks; the cover's click unchecked) | | |
| 9 | Megumin | Crimson: a crimson magic circle (three rings, a star, eight ticks) behind the card, faint, standing still while she plays; no explosion on Play | ✓ | | |
| 10 | Aqua | Water blue: faint white and pale blue bubbles over the wall behind the card and the quest log, standing still; no ripple on Play | ✓ | | |
| 11 | Darkness | Gold: the card steel-lit with four rivets at its corners, a navy shield with a gold cross behind it (its point showing between the card and the quest log); no glint on Play | ✓ | | |
| 12 | Character choice | Settings shows the Character row only in Konosuba; choosing another character changes the colours, the class and the motif at once | ✓ (the row; choosing unchecked) | | |
| 13 | Quest log | Under the card a light sheet, 8 round with a shadow: Up next / Lyrics (the chosen one raised, bold) and the queue or the lyrics | ✓ | | |
| 14 | Counter | The controls on the oak: the song at the left in light words, Play round in the character's colour, the playback line from gold into the colour (a white thumb with a ring on hover; click or drag seeks), the volume at the right; narrow, Play is dark round and the bar is the surface | ✓ (looks; drags unchecked) | | |
| 15 | Lyrics view | 981 points or wider: the oak behind everything (no cover), the names light under the cover, the lines on a parchment scroll with darker rollers top and bottom, big bold serif lines, the sung one in the character's colour | ✓ | | |
| 16 | Board's pages | Albums and a page on the oak, titles in the serif; the empty message on the window's background across the board; dialogs have brown-tinted backdrops and soft shadows, titles in the serif | ✓ | | |
| 17 | Short windows | 1100 × 520 and 1000 × 600 with a page open: the card, the quest log's tabs, the page's header and its first notices in view; 981 × 700 the guild; 900 × 700 the shared layout | ✓ | | |
| 18 | Day and night | Each character by day (parchment, pale water, steel) and at night (black, deep blue, navy) with her own accent; the oak and the coin the same for all three | ✓ | | |
| 19 | Other looks | Material, Glass, Studio, Vinyl, Neon, Future, DJ and Blue Archive look as before | ✓ (pixel-identical to `main` in 36 of 40 screenshots — songs, dark and playing, a page, 900 × 700 playing for all eight; the lyrics view and Settings for four; the other four differ in 5–49 pixels on a seek line or Future's progress ring, where the playing position moved between runs) | | |
