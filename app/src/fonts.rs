//! The system's fonts: the UI font, and fonts for Korean and Japanese (and
//! the Chinese characters both use), loaded only as far as they're needed.

use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

/// The UI font's families, most wanted first (the first one found is used).
pub fn latin_families() -> &'static [&'static str] {
    if cfg!(windows) {
        &["Segoe UI Variable Text", "Segoe UI"]
    } else if cfg!(target_os = "macos") {
        &["SF Pro Text", "SF Pro", "Helvetica Neue"]
    } else {
        &["Noto Sans", "Cantarell", "DejaVu Sans"]
    }
}

/// Fonts for Korean, Japanese and Chinese characters, most wanted first.
pub fn cjk_families() -> &'static [&'static str] {
    if cfg!(windows) {
        &["Malgun Gothic", "Yu Gothic UI", "Microsoft YaHei UI", "Microsoft YaHei"]
    } else if cfg!(target_os = "macos") {
        &["Apple SD Gothic Neo", "Hiragino Sans", "PingFang SC"]
    } else {
        &["Noto Sans CJK KR", "Noto Sans CJK JP", "Noto Sans CJK SC", "Noto Sans KR", "Noto Sans JP", "Droid Sans Fallback"]
    }
}

/// A font face read from the system.
pub struct LoadedFont {
    pub family: String,
    pub bytes: Vec<u8>,
    /// Its face in a font collection (`.ttc`).
    pub index: u32,
}

/// The first of `latin` found, then from `cjk` only the fonts that add a
/// script still missing (Hangul, kana, Chinese characters), in order.
pub fn load(db: &fontdb::Database, latin: &[&str], cjk: &[&str]) -> Vec<LoadedFont> {
    let mut fonts: Vec<LoadedFont> = latin.iter().find_map(|family| face(db, family)).into_iter().collect();
    // The CJK fonts are read one by one, only until every script is covered.
    let candidates = cjk.iter().filter_map(|family| face(db, family));
    let cjk_fonts = choose(candidates, has_glyph);
    fonts.extend(cjk_fonts);
    fonts
}

/// A letter of each script the CJK fonts are for: Hangul, kana, Chinese characters, and kanji
/// only Japanese fonts have (a Korean font with kana lacks 駆 and 気: 夜に駆ける would show boxes).
const SCRIPTS: [char; 5] = ['가', 'あ', '音', '駆', '気'];

/// From `candidates` in order, the ones that add a script still missing.
fn choose<F>(candidates: impl IntoIterator<Item = F>, has: impl Fn(&F, char) -> bool) -> Vec<F> {
    let mut chosen: Vec<F> = Vec::new();
    for font in candidates {
        let missing: Vec<char> = SCRIPTS.iter().copied().filter(|&c| !chosen.iter().any(|f| has(f, c))).collect();
        if missing.is_empty() {
            break;
        }
        if missing.iter().any(|&c| has(&font, c)) {
            chosen.push(font);
        }
    }
    chosen
}

fn has_glyph(font: &LoadedFont, c: char) -> bool {
    ttf_parser::Face::parse(&font.bytes, font.index).is_ok_and(|face| face.glyph_index(c).is_some())
}

/// The regular face of `family`, if the system has it.
fn face(db: &fontdb::Database, family: &str) -> Option<LoadedFont> {
    let query = fontdb::Query { families: &[fontdb::Family::Name(family)], ..fontdb::Query::default() };
    let id = db.query(&query)?;
    db.with_face_data(id, |bytes, index| LoadedFont { family: family.to_string(), bytes: bytes.to_vec(), index })
}

/// A look's font lists as its CSS gives them (`--font-ui`, `--font-record`, `--font-numbers`),
/// without the Korean and Japanese fonts, which come from [`cjk_families`].
#[derive(Clone, Copy, Debug)]
pub struct LookFonts {
    pub ui: &'static [&'static str],
    pub record: &'static [&'static str],
    pub numbers: &'static [&'static str],
}

const UI: &[&str] = &["Segoe UI Variable Text", "Segoe UI", "system-ui", "sans-serif"];
const DISPLAY: &[&str] = &["Segoe UI Variable Display", "Segoe UI", "system-ui", "sans-serif"];

pub fn look_fonts(look: music_backend::settings::Look) -> LookFonts {
    use music_backend::settings::Look;
    let fonts = |ui, record, numbers| LookFonts { ui, record, numbers };
    match look {
        Look::Material => {
            const UI: &[&str] = &["Roboto", "Segoe UI Variable Text", "Segoe UI", "system-ui", "sans-serif"];
            fonts(UI, &["Roboto", "Segoe UI Variable Display", "Segoe UI", "system-ui", "sans-serif"], UI)
        }
        Look::Glass => fonts(UI, DISPLAY, UI),
        Look::Dj => fonts(UI, DISPLAY, &["Bahnschrift", "DIN Alternate", "Segoe UI", "sans-serif"]),
        Look::Vinyl => fonts(UI, &["Constantia", "Georgia", "Iowan Old Style", "Palatino", "serif"], UI),
        Look::Neon => fonts(
            UI,
            &["Bahnschrift SemiBold Condensed", "Bahnschrift Condensed", "Avenir Next Condensed", "Bahnschrift", "Segoe UI", "sans-serif"],
            &["Bahnschrift", "Avenir Next", "Segoe UI Variable Text", "Segoe UI", "system-ui", "sans-serif"],
        ),
        Look::Future => fonts(
            &["Bahnschrift", "Avenir Next", "Segoe UI", "system-ui", "sans-serif"],
            &["Bahnschrift SemiBold", "Bahnschrift", "Avenir Next Demi Bold", "Avenir Next", "Segoe UI", "sans-serif"],
            &["Cascadia Mono", "SF Mono", "Consolas", "ui-monospace", "monospace"],
        ),
        Look::Studio => fonts(
            UI,
            &["Bahnschrift", "DIN Alternate", "Segoe UI Variable Display", "Segoe UI", "system-ui", "sans-serif"],
            &["Bahnschrift", "DIN Alternate", "Segoe UI Variable Text", "Segoe UI", "system-ui", "sans-serif"],
        ),
        Look::Bluearchive => {
            const UI: &[&str] = &["Noto Sans JP", "Noto Sans KR", "Noto Sans", "Segoe UI Variable Text", "Segoe UI", "system-ui", "sans-serif"];
            fonts(UI, &["Noto Sans JP", "Noto Sans KR", "Noto Sans", "Segoe UI Variable Display", "Segoe UI", "system-ui", "sans-serif"], UI)
        }
        Look::Konosuba => fonts(UI, &["Palatino Linotype", "Book Antiqua", "Constantia", "Georgia", "serif"], UI),
    }
}

/// What a name in a CSS font list asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wanted<'a> {
    Name(&'a str),
    /// The system's UI font (`system-ui`, `-apple-system`, `sans-serif`, …).
    Ui,
    Generic(Generic),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Generic {
    Serif,
    Monospace,
    Cursive,
}

fn wanted(name: &str) -> Wanted<'_> {
    match name {
        "system-ui" | "-apple-system" | "BlinkMacSystemFont" | "sans-serif" => Wanted::Ui,
        "serif" => Wanted::Generic(Generic::Serif),
        "monospace" | "ui-monospace" => Wanted::Generic(Generic::Monospace),
        "cursive" => Wanted::Generic(Generic::Cursive),
        name => Wanted::Name(name),
    }
}

/// The families a generic name stands for on this system, most wanted first.
fn generic_families(generic: Generic) -> &'static [&'static str] {
    match generic {
        Generic::Serif if cfg!(windows) => &["Georgia", "Times New Roman"],
        Generic::Serif if cfg!(target_os = "macos") => &["Georgia", "Times New Roman", "Times"],
        Generic::Serif => &["Noto Serif", "DejaVu Serif", "Liberation Serif", "FreeSerif"],
        Generic::Monospace if cfg!(windows) => &["Cascadia Mono", "Consolas", "Courier New"],
        Generic::Monospace if cfg!(target_os = "macos") => &["SF Mono", "Menlo", "Monaco"],
        Generic::Monospace => &["Noto Sans Mono", "DejaVu Sans Mono", "Liberation Mono"],
        Generic::Cursive => &["Comic Sans MS", "Bradley Hand"],
    }
}

/// The face of `family` nearest `weight` (CSS matching), if the system has the family.
fn face_at(db: &fontdb::Database, family: &str, weight: u16) -> Option<LoadedFont> {
    let query = fontdb::Query { families: &[fontdb::Family::Name(family)], weight: fontdb::Weight(weight), ..fontdb::Query::default() };
    let id = db.query(&query)?;
    db.with_face_data(id, |bytes, index| LoadedFont { family: family.to_string(), bytes: bytes.to_vec(), index })
}

/// The first font of `list` the system has, at `weight`; the UI font for `system-ui` and the like.
fn pick(db: &fontdb::Database, list: &[&str], weight: u16) -> Option<LoadedFont> {
    list.iter().find_map(|name| match wanted(name) {
        Wanted::Name(family) => face_at(db, family, weight),
        Wanted::Ui => latin_families().iter().find_map(|family| face_at(db, family, weight)),
        Wanted::Generic(generic) => generic_families(generic).iter().find_map(|family| face_at(db, family, weight)),
    })
}

/// The system's fonts, read once.
fn system_fonts() -> &'static fontdb::Database {
    static DB: std::sync::OnceLock<fontdb::Database> = std::sync::OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db
    })
}

/// The families text is drawn in besides the UI font (egui's Proportional).
pub const RECORD: &str = "record";
pub const NUMBERS: &str = "numbers";
pub const BOLD: &str = "bold";
/// Studio's console tape (`--font-tape`, its tabs); the UI font in other looks.
pub const TAPE: &str = "tape";

/// Studio's tape font list (studio.css `--font-tape`).
pub const TAPE_FONTS: &[&str] = &["Ink Free", "Segoe Print", "Bradley Hand", "Comic Sans MS", "cursive"];

/// The record font at its normal weight (Vinyl's printed rows and booklet); the record font
/// (600) in other looks.
pub const RECORD_TEXT: &str = "record-text";

/// DJ's monospaced font at 600 (`--font-mono`: the LCD, the lyrics view's lines); the numbers
/// font in other looks.
pub const MONO: &str = "mono";

/// DJ's mono font list (dj.css `--font-mono`, without the Korean and Japanese fonts).
pub const MONO_FONTS: &[&str] = &["Cascadia Mono", "Consolas", "SF Mono", "Menlo", "monospace"];

pub fn mono() -> FontFamily {
    FontFamily::Name(MONO.into())
}

pub fn record_text() -> FontFamily {
    FontFamily::Name(RECORD_TEXT.into())
}

pub fn tape() -> FontFamily {
    FontFamily::Name(TAPE.into())
}

pub fn record() -> FontFamily {
    FontFamily::Name(RECORD.into())
}

pub fn numbers() -> FontFamily {
    FontFamily::Name(NUMBERS.into())
}

pub fn bold() -> FontFamily {
    FontFamily::Name(BOLD.into())
}

/// The font of a card's title: the UI font at 600 (.card-title), Neon's, Vinyl's and Blue
/// Archive's record font (Blue Archive's at 700).
pub fn card_title(look: music_backend::settings::Look) -> FontFamily {
    use music_backend::settings::Look;
    if matches!(look, Look::Neon | Look::Vinyl | Look::Bluearchive | Look::Konosuba) { record() } else { bold() }
}

/// Whether `look`'s numbers are in its UI font (`--font-numbers: var(--font-ui)`). The CSS
/// keeps their digits one width (tabular-nums), which egui can't ask of a font; such looks
/// draw times in egui's monospace font, so they don't jump as they change.
pub fn numbers_are_the_ui_font(look: music_backend::settings::Look) -> bool {
    let fonts = look_fonts(look);
    std::ptr::eq(fonts.numbers, fonts.ui) || fonts.numbers == fonts.ui
}

/// The font of numbers that stand still (the songs' lengths): the numbers font, or the UI font
/// where the CSS's numbers are the UI font (only moving numbers need digits of one width).
pub fn still_numbers(look: music_backend::settings::Look) -> FontFamily {
    if numbers_are_the_ui_font(look) { FontFamily::Proportional } else { numbers() }
}

/// The system's Korean and Japanese fonts, read once.
fn cjk_fonts() -> &'static [LoadedFont] {
    static CJK: std::sync::OnceLock<Vec<LoadedFont>> = std::sync::OnceLock::new();
    CJK.get_or_init(|| load(system_fonts(), &[], cjk_families()))
}

/// Use `look`'s fonts in the window, the system's Korean and Japanese fonts after each, and
/// egui's own after them: the UI font (Proportional, and Monospace after egui's mono font),
/// the record font at 600 (titles), the numbers font, and the UI font at 600 (bold).
pub fn install(ctx: &egui::Context, look: music_backend::settings::Look) {
    let db = system_fonts();
    let lists = look_fonts(look);
    let cjk = cjk_fonts().iter().map(|f| LoadedFont { family: f.family.clone(), bytes: f.bytes.clone(), index: f.index });
    let ui = pick(db, lists.ui, 400);
    let mut definitions = FontDefinitions::default();
    let mut add = |font: LoadedFont, name: String| {
        let mut data = FontData::from_owned(font.bytes);
        data.index = font.index;
        definitions.font_data.insert(name.clone(), Arc::new(data));
        name
    };
    let ui_name = ui.map(|f| add(f, "ui".into()));
    let cjk_names: Vec<String> = cjk.enumerate().map(|(i, font)| {
        let name = format!("cjk-{i}-{}", font.family);
        add(font, name)
    }).collect();
    let mut faces = |role: &str, list: &[&str], weight: u16| -> Vec<String> {
        let own = pick(db, list, weight).map(|f| add(f, role.to_string()));
        own.or_else(|| ui_name.clone()).into_iter().chain(cjk_names.iter().cloned()).collect()
    };
    // Blue Archive's titles are 700 (bluearchive.css .page-title, .np-title, .card-title, …).
    let record = faces(RECORD, lists.record, if look == music_backend::settings::Look::Bluearchive { 700 } else { 600 });
    let numbers = if numbers_are_the_ui_font(look) {
        // egui's monospace font first: digits of one width (see numbers_are_the_ui_font).
        let mono = definitions.families.get(&FontFamily::Monospace).and_then(|list| list.first().cloned());
        mono.into_iter().chain(ui_name.clone()).chain(cjk_names.iter().cloned()).collect()
    } else {
        faces(NUMBERS, lists.numbers, 400)
    };
    let bold = faces(BOLD, lists.ui, 600);
    // Read from disk only for Studio; every look has the family, so asking for it never fails.
    let tape = if look == music_backend::settings::Look::Studio { faces(TAPE, TAPE_FONTS, 600) } else { bold.clone() };
    // Vinyl's and Konosuba's record font at its normal weight too (vinyl.css .row .title;
    // konosuba.css .tl-head, the signboards, "Reward").
    let record_text = if matches!(look, music_backend::settings::Look::Vinyl | music_backend::settings::Look::Konosuba) { faces(RECORD_TEXT, lists.record, 400) } else { record.clone() };
    let mono = if look == music_backend::settings::Look::Dj { faces(MONO, MONO_FONTS, 600) } else { numbers.clone() };
    let ui_faces: Vec<String> = ui_name.clone().into_iter().chain(cjk_names.iter().cloned()).collect();
    let egui_own = definitions.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (family, faces) in [(RECORD, record), (NUMBERS, numbers), (BOLD, bold), (TAPE, tape), (RECORD_TEXT, record_text), (MONO, mono)] {
        definitions.families.insert(FontFamily::Name(family.into()), faces.into_iter().chain(egui_own.iter().cloned()).collect());
    }
    let proportional = definitions.families.entry(FontFamily::Proportional).or_default();
    for (i, name) in ui_faces.iter().enumerate() {
        proportional.insert(i, name.clone());
    }
    let mono = definitions.families.entry(FontFamily::Monospace).or_default();
    let at = mono.len().min(1);
    for (i, name) in ui_faces.iter().enumerate() {
        mono.insert((at + i).min(mono.len()), name.clone());
    }
    ctx.set_fonts(definitions);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face_has(font: &LoadedFont, c: char) -> bool {
        has_glyph(font, c)
    }

    /// A stand-in font: its name and the characters it has.
    struct Fake(&'static str, &'static str);

    #[test]
    fn a_korean_font_with_kana_still_brings_the_japanese_one() {
        // Malgun Gothic (and Apple SD Gothic Neo) have Hangul, kana and common kanji, but not
        // Japanese-only forms such as 駆 (夜に駆ける) or 気; the Japanese font must come too.
        let korean = Fake("Malgun Gothic", "가あ音");
        let japanese = Fake("Yu Gothic UI", "あ音駆気");
        let chinese = Fake("Microsoft YaHei UI", "音");
        let chosen = choose([korean, japanese, chinese], |font: &Fake, c| font.1.contains(c));
        assert_eq!(chosen.iter().map(|f| f.0).collect::<Vec<_>>(), ["Malgun Gothic", "Yu Gothic UI"]);
    }

    #[test]
    fn the_ui_font_and_korean_and_japanese_fallbacks_are_found() {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let fonts = load(&db, latin_families(), cjk_families());
        assert!(!fonts.is_empty(), "no UI font found");
        assert!(face_has(&fonts[0], 'a'), "the first font is the UI font");
        let covers = |c: char| fonts.iter().any(|f| face_has(f, c));
        assert!(covers('가'), "no Korean font");
        assert!(covers('あ'), "no Japanese font");
        assert!(covers('音'), "no font for Chinese characters");
        assert!(fonts.len() <= 3, "only the fonts needed: {:?}", fonts.iter().map(|f| &f.family).collect::<Vec<_>>());
    }

    #[test]
    fn font_lists_match_the_css() {
        use music_backend::settings::Look;
        let vinyl = look_fonts(Look::Vinyl);
        assert_eq!(vinyl.record.first(), Some(&"Constantia"));
        assert_eq!(vinyl.record.last(), Some(&"serif"));
        assert_eq!(look_fonts(Look::Future).numbers.first(), Some(&"Cascadia Mono"));
        assert_eq!(look_fonts(Look::Future).ui.first(), Some(&"Bahnschrift"));
        assert_eq!(look_fonts(Look::Material).ui.first(), Some(&"Roboto"));
        assert_eq!(look_fonts(Look::Konosuba).record.first(), Some(&"Palatino Linotype"));
        assert_eq!(look_fonts(Look::Bluearchive).ui.first(), Some(&"Noto Sans JP"));
        assert_eq!(look_fonts(Look::Neon).numbers, ["Bahnschrift", "Avenir Next"].iter().chain(look_fonts(Look::Neon).ui).copied().collect::<Vec<_>>().as_slice());
    }

    #[test]
    fn generic_names_map_to_the_systems_fonts() {
        assert_eq!(wanted("-apple-system"), Wanted::Ui);
        assert_eq!(wanted("system-ui"), Wanted::Ui);
        assert_eq!(wanted("BlinkMacSystemFont"), Wanted::Ui);
        assert_eq!(wanted("serif"), Wanted::Generic(Generic::Serif));
        assert_eq!(wanted("ui-monospace"), Wanted::Generic(Generic::Monospace));
        assert_eq!(wanted("monospace"), Wanted::Generic(Generic::Monospace));
        assert_eq!(wanted("sans-serif"), Wanted::Ui);
        assert_eq!(wanted("cursive"), Wanted::Generic(Generic::Cursive));
        assert_eq!(wanted("Georgia"), Wanted::Name("Georgia"));
    }

    #[test]
    fn a_looks_record_font_is_found_at_600() {
        use music_backend::settings::Look;
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        // Vinyl's serif: whichever the system has, at a heavier weight than regular.
        let font = pick(&db, look_fonts(Look::Vinyl).record, 600).expect("a serif");
        let face = ttf_parser::Face::parse(&font.bytes, font.index).unwrap();
        assert!(face.weight().to_number() >= 600, "{} at {}", font.family, face.weight().to_number());
        assert!(pick(&db, look_fonts(Look::Future).numbers, 400).is_some(), "a mono font");
        assert!(pick(&db, MONO_FONTS, 600).is_some(), "DJ's mono font");
    }

    #[test]
    fn card_titles_and_times_follow_the_css() {
        use music_backend::settings::Look;
        // .card-title is the UI font at 600; Neon and Vinyl set it in their record font.
        assert_eq!(card_title(Look::Vinyl), record(), "vinyl.css: .card-title in the record font");
        assert_eq!(card_title(Look::Material), bold());
        assert_eq!(card_title(Look::Neon), record());
        assert_eq!(card_title(Look::Bluearchive), record(), "bluearchive.css: .card-title in the record font at 700");
        assert_eq!(card_title(Look::Konosuba), record(), "konosuba.css: .card-title in the record font");
        // Where --font-numbers is the UI font, times keep a font whose digits are all one width.
        assert!(numbers_are_the_ui_font(Look::Material));
        assert!(numbers_are_the_ui_font(Look::Vinyl));
        assert!(!numbers_are_the_ui_font(Look::Future));
        assert!(!numbers_are_the_ui_font(Look::Neon));
    }
}