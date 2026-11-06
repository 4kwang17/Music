//! DJ (looks/dj.css): a booth, laid out like DJ software. On wide windows the deck runs across
//! the top on a dark plate: Deck A is the playing song in a jog wheel, Deck B is Up next with the
//! next song cued. Under it the waveform across the full width and the transport with an LCD
//! (elapsed and remaining). The browser fills the bottom: crates (the tabs) down the left, the
//! songs as a dense numbered table with hot-cue colours per genre. Narrow windows keep the shared
//! layout with these colours and rows.
//! Nothing turns (spec §6.2): the jog wheel stands at its starting angle (its marker at the top);
//! the waveform is the CSS's fixed bar pattern, the played part drawn from the position last
//! heard from the player.

use eframe::egui::{self, Color32, Pos2, Rect, pos2, vec2};

use crate::theme::{Tokens, hex};

/// The hardware (the deck's plate and the LCD: dark in both modes) and the hot cues (dj.css `:root`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hardware {
    /// --plate: top to bottom.
    pub plate: [Color32; 2],
    pub on_plate: Color32,
    pub on_plate_muted: Color32,
    pub lcd: Color32,
    pub lcd_text: Color32,
    /// Labels on the plate (DECK A, CUED).
    pub plate_label: Color32,
    /// --cue-0 … --cue-7.
    pub cues: [Color32; 8],
}

pub fn hardware(dark: bool) -> Hardware {
    let cues = |values: [u32; 8]| values.map(hex);
    Hardware {
        plate: if dark { [hex(0x1a1c20), hex(0x0f1013)] } else { [hex(0x2a2d33), hex(0x1b1d21)] },
        on_plate: hex(0xeef1f5),
        on_plate_muted: hex(0xa9b0bb),
        lcd: hex(0x0c1110),
        lcd_text: hex(0xffb366),
        plate_label: hex(0xff8a3d),
        cues: if dark {
            cues([0xff4d4d, 0xff8c1a, 0xffd60a, 0x3ddc5f, 0x1ad6e6, 0x4d8dff, 0xa066ff, 0xff4fd8])
        } else {
            cues([0xd92626, 0xe06600, 0xc99a00, 0x1f9e3d, 0x0f9fae, 0x2b63e0, 0x7a3be0, 0xd12aa8])
        },
    }
}

/// A song's hot-cue colour: its genre's cue's (none without a genre).
pub fn cue_color(hw: &Hardware, cue: Option<u8>) -> Option<Color32> {
    cue.and_then(|c| hw.cues.get(c as usize).copied())
}

/// The cue colour of the `index`th crate (the tabs: dj.css .tabs nth-child 1–5: cues 0, 1, 3, 4, 5).
pub fn crate_cue(index: usize) -> usize {
    [0, 1, 3, 4, 5][index.min(4)]
}

/// dj.css's breakpoint: the booth from 980 points.
pub const WIDE: f32 = 980.0;
/// The booth also needs height: the deck, the transport and the browser's header take 324
/// points, and the browser keeps room for a page's header, its column heads and two rows. The
/// CSS has no such floor; below it the shared layout stays usable.
pub const TALL: f32 = 600.0;
/// The booth's rows (--deck-h, --transport-h, --top-h) and columns (the crates, Deck B).
pub const DECK: f32 = 176.0;
pub const TRANSPORT: f32 = 96.0;
pub const TOP: f32 = 52.0;
pub const CRATES: f32 = 184.0;
pub const DECK_B: f32 = 360.0;

/// Whether the window is the booth: DJ, wide and tall enough.
pub fn in_booth_at(t: &Tokens, size: egui::Vec2) -> bool {
    t.look == music_backend::settings::Look::Dj && size.x >= WIDE && size.y >= TALL
}

pub fn in_booth(t: &Tokens, ctx: &egui::Context) -> bool {
    in_booth_at(t, ctx.viewport_rect().size())
}

/// Where the booth's parts go in the window `area`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Booth {
    pub deck_a: Rect,
    pub deck_b: Rect,
    pub transport: Rect,
    pub top: Rect,
    pub crates: Rect,
    pub library: Rect,
}

pub fn booth(area: Rect) -> Booth {
    let row = |top: f32, height: f32| Rect::from_min_max(pos2(area.left(), top), pos2(area.right(), top + height));
    let deck = row(area.top(), DECK);
    let transport = row(deck.bottom(), TRANSPORT);
    let top = row(transport.bottom(), TOP);
    let split = (deck.right() - DECK_B).max(deck.left());
    let browser = Rect::from_min_max(pos2(area.left(), top.bottom()), area.max);
    let crates_right = (browser.left() + CRATES).min(browser.right());
    Booth {
        deck_a: deck.with_max_x(split),
        deck_b: deck.with_min_x(split),
        transport,
        top,
        crates: browser.with_max_x(crates_right),
        library: browser.with_min_x(crates_right),
    }
}

/// Deck A's parts (dj.css .np: padded 14 24, the jog wheel 140 across, 22 before the words):
/// the jog wheel's square and where the words start, and the tops of DECK A, the title, the
/// artist and the album.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeckA {
    pub wheel: Rect,
    pub words: egui::Rangef,
    pub rows: [f32; 4],
}

/// The heights of DECK A (11px), the title (30px, 1.15), the artist (15px) and the album (13px)
/// at the body's line height (1.45).
pub const DECK_A_ROWS: [f32; 4] = [11.0 * 1.45, 30.0 * 1.15, 15.0 * 1.45, 13.0 * 1.45];

pub fn deck_a(rect: Rect) -> DeckA {
    let wheel = Rect::from_min_size(rect.min + vec2(24.0, 14.0), vec2(140.0, 140.0));
    let label = rect.top() + 14.0;
    // margin: 4 0 2 round the title, the album 2 under the artist (styles.css .np-album).
    let title = label + DECK_A_ROWS[0] + 4.0;
    let artist = title + DECK_A_ROWS[1] + 2.0;
    let album = artist + DECK_A_ROWS[2] + 2.0;
    DeckA { wheel, words: egui::Rangef::new(wheel.right() + 22.0, rect.right() - 24.0), rows: [label, title, artist, album] }
}

/// A jog wheel (dj.css .np-cover, .lv-cover) of `diameter` round `center`: the platter's dark
/// ring (66.5–69 % of the way to the square's corner), the cover's circle (inset 18 %) and the
/// marker (4 wide, 13 % tall, 3 % in from the top), standing at the top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Jog {
    pub center: Pos2,
    pub radius: f32,
    pub ring: (f32, f32),
    pub label: f32,
    pub marker: Rect,
}

pub fn jog(center: Pos2, diameter: f32) -> Jog {
    let corner = diameter / 2.0 * std::f32::consts::SQRT_2;
    let marker = Rect::from_min_size(pos2(center.x - 2.0, center.y - diameter / 2.0 + 0.03 * diameter), vec2(4.0, 0.13 * diameter));
    Jog { center, radius: diameter / 2.0, ring: (0.665 * corner, 0.69 * corner), label: 0.32 * diameter, marker }
}

/// The waveform's bars (dj.css .horizon's mask, a 40-wide tile of ten bars 2 wide, 4 apart):
/// each bar's height as a share of the track's, centred on it.
pub const WAVE: [f32; 10] = [0.4, 0.8, 0.6, 1.0, 0.7, 0.9, 0.5, 0.8, 1.0, 0.6];

/// The bars across `track`: the tile repeated from its left edge, cut at its right.
pub fn wave_bars(track: Rect) -> Vec<Rect> {
    let mut bars = Vec::new();
    for k in 0.. {
        let left = track.left() + 4.0 * k as f32;
        if left >= track.right() {
            break;
        }
        let height = WAVE[k % WAVE.len()] * track.height();
        let x = egui::Rangef::new(left, (left + 2.0).min(track.right()));
        bars.push(Rect::from_x_y_ranges(x, egui::Rangef::new(track.center().y - height / 2.0, track.center().y + height / 2.0)));
    }
    bars
}

/// `bars` split at `x`: the parts before it (played) and after it; a bar crossing it is cut.
pub fn split_bars(bars: &[Rect], x: f32) -> (Vec<Rect>, Vec<Rect>) {
    let mut played = Vec::new();
    let mut rest = Vec::new();
    for bar in bars {
        if bar.right() <= x {
            played.push(*bar);
        } else if bar.left() >= x {
            rest.push(*bar);
        } else {
            played.push(bar.with_max_x(x));
            rest.push(bar.with_min_x(x));
        }
    }
    (played, rest)
}

/// The playhead (the range input's thumb, 3 wide): `share` of the way along `track` as a range
/// input puts its thumb, `height` tall, centred on the track.
pub fn playhead(track: Rect, share: f32, height: f32) -> Rect {
    let left = track.left() + (track.width() - 3.0) * share.clamp(0.0, 1.0);
    Rect::from_min_size(pos2(left, track.center().y - height / 2.0), vec2(3.0, height))
}

/// The LCD's words: the time played (0:00 with nothing loaded) and the time left ("-3:07";
/// empty while the length isn't known or nothing is loaded) (player.js showPosition).
pub fn lcd(position_ms: u64, duration_ms: Option<u64>, loaded: bool) -> (String, String) {
    use music_backend::view::text::format_time;
    let elapsed = format_time(Some(if loaded { position_ms } else { 0 }));
    let left = duration_ms.filter(|&d| d > 0 && loaded).map(|d| d.saturating_sub(position_ms));
    (elapsed, left.map_or(String::new(), |ms| format!("-{}", format_time(Some(ms)))))
}

/// The browser's columns (dj.css .row: `40px 18px 2.2fr 1.4fr 1.4fr 0.9fr 56px 76px`, 12 apart,
/// padded 8 on the left and 16 on the right).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Columns {
    pub no: egui::Rangef,
    pub mark: egui::Rangef,
    pub title: egui::Rangef,
    pub artist: egui::Rangef,
    pub album: egui::Rangef,
    pub genre: egui::Rangef,
    pub time: egui::Rangef,
    pub deck: egui::Rangef,
}

pub fn columns(left: f32, right: f32) -> Columns {
    const GAP: f32 = 12.0;
    let (start, end) = (left + 8.0, right - 16.0);
    // What the fr columns share: the width less the fixed columns and the seven gaps.
    let free = end - start - 40.0 - 18.0 - 56.0 - 76.0 - 7.0 * GAP;
    let fr = (free / 5.9).max(0.0);
    let mut x = start;
    let mut next = |width: f32| {
        let range = egui::Rangef::new(x, x + width);
        x += width + GAP;
        range
    };
    let [no, mark, title, artist, album, genre, time, deck] = [40.0, 18.0, 2.2 * fr, 1.4 * fr, 1.4 * fr, 0.9 * fr, 56.0, 76.0].map(&mut next);
    Columns { no, mark, title, artist, album, genre, time, deck }
}

/// What a row of Deck B's cue list is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CueRow {
    /// A section's name; `clear`: with its Clear button (the queue's).
    Section { clear: bool },
    /// A song: `cued` is the next one (right after the first section), `removable` a queued one
    /// (its remove button makes it taller).
    Song { cued: bool, removable: bool },
    Empty,
}

/// A cue list row's height (dj.css .un-section, .un-item, the cued one with its margins).
pub fn cue_row_height(row: CueRow) -> f32 {
    match row {
        // margin 6 6 2; the name at 10.5 points (1.45), or the Clear button (12 points, padded 2).
        CueRow::Section { clear: false } => 24.0,
        CueRow::Section { clear: true } => 30.0,
        // padding 2 above and below; min-height 26; the remove button 28.
        CueRow::Song { cued: false, removable: false } => 26.0,
        CueRow::Song { cued: false, removable: true } => 32.0,
        // The title at 16 and the artist at 12 (1.45), padded 2, a 1-point border, 2 above, 6 under.
        CueRow::Song { cued: true, .. } => 55.0,
        // margin 8 12, 12 points (1.45).
        CueRow::Empty => 34.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_backend::settings::{Accent, Look};

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn the_hardware_matches_the_css() {
        let day = hardware(false);
        assert_eq!(day.plate, [hex(0x2a2d33), hex(0x1b1d21)]);
        assert_eq!((day.on_plate, day.on_plate_muted, day.lcd, day.lcd_text, day.plate_label), (hex(0xeef1f5), hex(0xa9b0bb), hex(0x0c1110), hex(0xffb366), hex(0xff8a3d)));
        assert_eq!(day.cues, [0xd92626, 0xe06600, 0xc99a00, 0x1f9e3d, 0x0f9fae, 0x2b63e0, 0x7a3be0, 0xd12aa8].map(hex));
        let night = hardware(true);
        assert_eq!(night.plate, [hex(0x1a1c20), hex(0x0f1013)]);
        assert_eq!((night.on_plate, night.lcd, night.lcd_text), (hex(0xeef1f5), hex(0x0c1110), hex(0xffb366)), "the hardware is dark in both modes");
        assert_eq!(night.cues, [0xff4d4d, 0xff8c1a, 0xffd60a, 0x3ddc5f, 0x1ad6e6, 0x4d8dff, 0xa066ff, 0xff4fd8].map(hex));
    }

    #[test]
    fn a_songs_hot_cue_is_its_genres() {
        let hw = hardware(false);
        assert_eq!(cue_color(&hw, Some(0)), Some(hex(0xd92626)));
        assert_eq!(cue_color(&hw, Some(7)), Some(hex(0xd12aa8)));
        assert_eq!(cue_color(&hw, None), None, "no genre, no cue");
        assert_eq!(cue_color(&hw, Some(8)), None);
        // The same genre, however it's written, has the same cue (groups.js cueOf).
        let rock = music_backend::view::groups::cue_of("Rock");
        assert_eq!(cue_color(&hw, Some(rock)), cue_color(&hw, Some(music_backend::view::groups::cue_of("rock"))));
        // The crates: cues 0, 1, 3, 4, 5.
        assert_eq!((0..5).map(crate_cue).collect::<Vec<_>>(), [0, 1, 3, 4, 5]);
    }

    #[test]
    fn the_booth_is_only_dj_on_wide_tall_windows() {
        let dj = crate::theme::tokens(Look::Dj, false, Accent::Own);
        assert!(in_booth_at(&dj, vec2(1180.0, 720.0)));
        assert!(in_booth_at(&dj, vec2(980.0, 720.0)), "min-width: 980px");
        assert!(!in_booth_at(&dj, vec2(979.0, 720.0)));
        assert!(in_booth_at(&dj, vec2(1000.0, TALL)));
        assert!(!in_booth_at(&dj, vec2(1100.0, 520.0)), "too short for a page under the deck");
        assert!(!in_booth_at(&dj, vec2(1100.0, TALL - 1.0)));
        assert!(!in_booth_at(&crate::theme::tokens(Look::Studio, false, Accent::Own), vec2(1573.0, 960.0)));
    }

    #[test]
    fn the_booth_has_the_deck_the_transport_the_bar_and_the_browser() {
        let b = booth(Rect::from_min_size(Pos2::ZERO, vec2(1180.0, 720.0)));
        assert_eq!(b.deck_a, Rect::from_min_max(pos2(0.0, 0.0), pos2(820.0, 176.0)));
        assert_eq!(b.deck_b, Rect::from_min_max(pos2(820.0, 0.0), pos2(1180.0, 176.0)), "360");
        assert_eq!(b.transport, Rect::from_min_max(pos2(0.0, 176.0), pos2(1180.0, 272.0)), "96");
        assert_eq!(b.top, Rect::from_min_max(pos2(0.0, 272.0), pos2(1180.0, 324.0)), "52");
        assert_eq!(b.crates, Rect::from_min_max(pos2(0.0, 324.0), pos2(184.0, 720.0)));
        assert_eq!(b.library, Rect::from_min_max(pos2(184.0, 324.0), pos2(1180.0, 720.0)));
    }

    #[test]
    fn the_shortest_booth_keeps_room_for_a_page() {
        let b = booth(Rect::from_min_size(Pos2::ZERO, vec2(WIDE, TALL)));
        // A page's header (168), the space under it (4), the column heads (34) and two rows.
        assert!(b.library.height() >= 168.0 + 4.0 + 34.0 + 2.0 * 32.0, "{}", b.library.height());
        // And room beside the crates for a page's header (back, the picture, Play, Shuffle, ⋯).
        assert!(b.library.width() - 24.0 >= 440.0);
    }

    #[test]
    fn deck_a_stacks_the_words_beside_the_jog_wheel() {
        let d = deck_a(Rect::from_min_max(pos2(0.0, 0.0), pos2(820.0, 176.0)));
        assert_eq!(d.wheel, Rect::from_min_size(pos2(24.0, 14.0), vec2(140.0, 140.0)));
        assert_eq!(d.words, egui::Rangef::new(186.0, 796.0), "22 after the wheel, 24 in from the right");
        let [label, title, artist, album] = d.rows;
        assert!(close(label, 14.0));
        assert!(close(title, 14.0 + DECK_A_ROWS[0] + 4.0), "the title 4 under DECK A");
        assert!(close(artist, title + DECK_A_ROWS[1] + 2.0));
        assert!(close(album, artist + DECK_A_ROWS[2] + 2.0));
        assert!(album + DECK_A_ROWS[3] <= 176.0 - 14.0, "all inside the deck");
    }

    #[test]
    fn the_jog_wheel_stands_with_its_marker_at_the_top() {
        let j = jog(pos2(100.0, 100.0), 140.0);
        assert_eq!((j.center, j.radius), (pos2(100.0, 100.0), 70.0));
        // radial-gradient(circle) reaches the square's corner: 70√2.
        let corner = 70.0 * std::f32::consts::SQRT_2;
        assert!(close(j.ring.0, 0.665 * corner) && close(j.ring.1, 0.69 * corner), "{:?}", j.ring);
        assert!(j.ring.1 < j.radius, "the ring is inside the wheel");
        assert!(close(j.label, 0.32 * 140.0), "the cover inset 18 %");
        assert!(close(j.marker.width(), 4.0) && close(j.marker.center().x, 100.0), "{:?}", j.marker);
        assert!(close(j.marker.top(), 30.0 + 0.03 * 140.0) && close(j.marker.height(), 0.13 * 140.0), "at the top: {:?}", j.marker);
        // The view's bigger wheel scales the same way.
        let big = jog(pos2(0.0, 0.0), 300.0);
        assert!(close(big.label, 96.0) && close(big.marker.height(), 39.0));
    }

    #[test]
    fn the_waveform_is_the_css_tile_and_never_changes() {
        let track = Rect::from_min_size(pos2(24.0, 11.0), vec2(80.0, 34.0));
        let bars = wave_bars(track);
        assert_eq!(bars.len(), 20, "ten bars every 40");
        assert_eq!(bars[0], Rect::from_min_max(pos2(24.0, 11.0 + 0.3 * 34.0), pos2(26.0, 11.0 + 0.7 * 34.0)), "M0 3h2v4");
        assert_eq!((bars[3].left(), bars[3].height()), (36.0, 34.0), "M12 0h2v10: the full height");
        assert_eq!(bars[10].left(), 64.0, "the tile again from 40");
        assert!(bars.iter().all(|b| close(b.center().y, track.center().y) && b.width() == 2.0));
        assert_eq!(wave_bars(track), bars, "the same every frame");
        // Cut at the track's right edge.
        let short = wave_bars(Rect::from_min_size(pos2(0.0, 0.0), vec2(9.0, 10.0)));
        assert_eq!(short.len(), 3);
        assert_eq!(short[2].right(), 9.0, "the last bar cut by the edge");
    }

    #[test]
    fn the_played_part_ends_where_the_song_was_heard() {
        let bars = wave_bars(Rect::from_min_size(pos2(0.0, 0.0), vec2(40.0, 10.0)));
        let (played, rest) = split_bars(&bars, 13.0);
        assert_eq!(played.len(), 4, "0, 4, 8 and half of 12");
        assert_eq!(played[3].x_range(), egui::Rangef::new(12.0, 13.0));
        assert_eq!(rest[0].x_range(), egui::Rangef::new(13.0, 14.0), "the cut bar's other half");
        assert_eq!(rest.len(), 7);
        let (none, all) = split_bars(&bars, 0.0);
        assert!(none.is_empty() && all.len() == 10, "nothing played");
        let (all_played, nothing_left) = split_bars(&bars, 40.0);
        assert!(all_played.len() == 10 && nothing_left.is_empty());
        let (between, _) = split_bars(&bars, 3.0);
        assert_eq!(between.len(), 1, "a split between bars cuts none");
    }

    #[test]
    fn the_playhead_moves_as_a_range_thumb() {
        let track = Rect::from_min_size(pos2(24.0, 11.0), vec2(1000.0, 34.0));
        assert_eq!(playhead(track, 0.0, 40.0), Rect::from_min_size(pos2(24.0, 8.0), vec2(3.0, 40.0)));
        assert_eq!(playhead(track, 1.0, 40.0).right(), 1024.0);
        assert!(close(playhead(track, 0.5, 40.0).left(), 24.0 + 0.5 * 997.0));
        assert_eq!(playhead(track, 2.0, 40.0).right(), 1024.0, "never past the end");
    }

    #[test]
    fn the_lcd_shows_elapsed_and_remaining() {
        assert_eq!(lcd(65_000, Some(187_000), true), ("1:05".to_string(), "-2:02".to_string()));
        assert_eq!(lcd(0, Some(187_000), true), ("0:00".to_string(), "-3:07".to_string()));
        assert_eq!(lcd(200_000, Some(187_000), true), ("3:20".to_string(), "-0:00".to_string()), "never less than nothing left");
        assert_eq!(lcd(5_000, None, true), ("0:05".to_string(), String::new()), "the length not known yet");
        assert_eq!(lcd(5_000, Some(0), true).1, "", "nor a length of 0");
        assert_eq!(lcd(5_000, Some(187_000), false), ("0:00".to_string(), String::new()), "nothing loaded");
    }

    #[test]
    fn the_browser_columns_share_the_width() {
        let c = columns(0.0, 1000.0);
        let r = |a: f32, b: f32| egui::Rangef::new(a, b);
        assert_eq!((c.no, c.mark), (r(8.0, 48.0), r(60.0, 78.0)), "8 in, 40, then 18, 12 apart");
        // 976 between the paddings, less 190 fixed and 84 of gaps: 702 for 5.9 fr.
        let fr = 702.0 / 5.9;
        assert!(close(c.title.min, 90.0) && close(c.title.span(), 2.2 * fr));
        assert!(close(c.artist.span(), 1.4 * fr) && close(c.album.span(), 1.4 * fr) && close(c.genre.span(), 0.9 * fr));
        assert!(close(c.time.min, c.genre.max + 12.0) && close(c.time.span(), 56.0));
        assert_eq!(c.deck, r(908.0, 984.0), "76 wide, 16 in from the right");
        // Too narrow: the fr columns are empty, nothing goes backwards.
        let tiny = columns(0.0, 200.0);
        assert_eq!(tiny.title.span(), 0.0);
        assert!(tiny.deck.min >= tiny.time.max);
    }

    #[test]
    fn the_cued_song_stands_taller_in_deck_b() {
        assert_eq!(cue_row_height(CueRow::Song { cued: false, removable: false }), 26.0, "min-height 26");
        assert_eq!(cue_row_height(CueRow::Song { cued: false, removable: true }), 32.0, "the remove button, 28, padded 2");
        assert_eq!(cue_row_height(CueRow::Song { cued: true, removable: false }), 55.0, "44 at least, its two lines, the border and 2 + 6 round it");
        assert_eq!(cue_row_height(CueRow::Song { cued: true, removable: true }), 55.0);
        assert_eq!(cue_row_height(CueRow::Section { clear: false }), 24.0, "6 + 10.5 at 1.45 + 2");
        assert_eq!(cue_row_height(CueRow::Section { clear: true }), 30.0, "Clear is taller");
        assert_eq!(cue_row_height(CueRow::Empty), 34.0);
    }

    #[test]
    fn dj_rows_are_the_shared_32() {
        assert_eq!(crate::theme::tokens(Look::Dj, false, Accent::Own).row_height, 32.0, "dj.css doesn't change --row-height");
    }
}
