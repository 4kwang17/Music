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

/// Use the system's fonts in the window, egui's own after them.
pub fn install(ctx: &egui::Context) {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let fonts = load(&db, latin_families(), cjk_families());
    let mut definitions = FontDefinitions::default();
    for (i, font) in fonts.into_iter().enumerate() {
        let name = format!("system-{i}-{}", font.family);
        let mut data = FontData::from_owned(font.bytes);
        data.index = font.index;
        definitions.font_data.insert(name.clone(), Arc::new(data));
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let mono = family == FontFamily::Monospace;
            let list = definitions.families.entry(family).or_default();
            // The system's fonts first, in order; for monospace after egui's own mono font.
            let at = if mono { list.len().min(1) + i } else { i };
            list.insert(at.min(list.len()), name.clone());
        }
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
}
