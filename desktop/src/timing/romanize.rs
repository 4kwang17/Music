//! Lyrics lines into the letters the MMS aligner knows (a–z and `'`):
//! Hangul by Revised Romanization, Japanese by its readings (IPADIC) in
//! Hepburn romaji, Latin script without accents, digits spelled out.

use std::borrow::Cow;
use std::sync::OnceLock;

use icu_normalizer::DecomposingNormalizerBorrowed;
use lindera::dictionary::load_dictionary;
use lindera::mode::Mode;
use lindera::segmenter::Segmenter;

/// Hangul: initial consonants, vowels and final consonants (Revised Romanization).
const INITIALS: [&str; 19] = ["g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t", "p", "h"];
const VOWELS: [&str; 21] = [
    "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we", "wi", "yu", "eu", "ui", "i",
];
const FINALS: [&str; 28] = [
    "", "k", "k", "k", "n", "n", "n", "t", "l", "k", "m", "l", "l", "l", "p", "l", "m", "p", "p", "t", "t", "ng", "t", "t", "k",
    "t", "p", "t",
];
const DIGITS: [&str; 10] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
/// IPADIC's reading (katakana) among a token's details.
const READING: usize = 7;

/// The romanizer: the Japanese dictionary is loaded once.
pub struct Romanizer {
    segmenter: Segmenter,
}

/// What a character is written in, for romanizing runs of it.
#[derive(Clone, Copy, PartialEq)]
enum Script {
    Hangul,
    Japanese,
    Other,
}

fn script(c: char) -> Script {
    match c {
        '\u{AC00}'..='\u{D7A3}' => Script::Hangul,
        '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '々' => Script::Japanese,
        _ => Script::Other,
    }
}

impl Romanizer {
    pub fn new() -> Result<Romanizer, String> {
        let dictionary = load_dictionary("embedded://ipadic").map_err(|e| format!("Couldn't load the Japanese dictionary: {e}"))?;
        Ok(Romanizer { segmenter: Segmenter::new(Mode::Normal, dictionary, None) })
    }

    /// `line` in lower-case letters a–z and `'` only.
    pub fn romanize(&self, line: &str) -> String {
        let mut out = String::new();
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let kind = script(chars[i]);
            let end = (i..chars.len()).find(|&j| script(chars[j]) != kind).unwrap_or(chars.len());
            let run: String = chars[i..end].iter().collect();
            match kind {
                Script::Hangul => run.chars().for_each(|c| out.push_str(&hangul(c))),
                Script::Japanese => out.push_str(&self.japanese(&run)),
                Script::Other => out.push_str(&latin(&run)),
            }
            i = end;
        }
        out
    }

    /// Japanese by each word's reading (kanji included), in romaji.
    fn japanese(&self, run: &str) -> String {
        let Ok(mut tokens) = self.segmenter.segment(Cow::Borrowed(run)) else { return kana(run) };
        let mut kana_text = String::new();
        for token in tokens.iter_mut() {
            let surface = token.surface.to_string();
            let details = token.details();
            match details.get(READING) {
                Some(reading) if *reading != "*" => kana_text.push_str(reading),
                _ => kana_text.push_str(&surface),
            }
        }
        kana(&kana_text)
    }
}

/// One Hangul syllable by its jamo.
fn hangul(c: char) -> String {
    let index = c as u32 - 0xAC00;
    let (initial, vowel, last) = (index / 588, (index % 588) / 28, index % 28);
    format!("{}{}{}", INITIALS[initial as usize], VOWELS[vowel as usize], FINALS[last as usize])
}

/// Latin script: accents removed, lower case, digits spelled out; anything else dropped.
fn latin(run: &str) -> String {
    let decomposed = DecomposingNormalizerBorrowed::new_nfkd().normalize(run);
    let mut out = String::new();
    for c in decomposed.chars() {
        if c.is_ascii_alphabetic() || c == '\'' {
            out.push(c.to_ascii_lowercase());
        } else if let Some(d) = c.to_digit(10) {
            out.push_str(DIGITS[d as usize]);
        }
    }
    out
}

/// The romaji of one hiragana (katakana are mapped to hiragana first).
fn kana_romaji(c: char) -> Option<&'static str> {
    const TABLE: &[(char, &str)] = &[
        ('あ', "a"), ('い', "i"), ('う', "u"), ('え', "e"), ('お', "o"),
        ('か', "ka"), ('き', "ki"), ('く', "ku"), ('け', "ke"), ('こ', "ko"),
        ('が', "ga"), ('ぎ', "gi"), ('ぐ', "gu"), ('げ', "ge"), ('ご', "go"),
        ('さ', "sa"), ('し', "shi"), ('す', "su"), ('せ', "se"), ('そ', "so"),
        ('ざ', "za"), ('じ', "ji"), ('ず', "zu"), ('ぜ', "ze"), ('ぞ', "zo"),
        ('た', "ta"), ('ち', "chi"), ('つ', "tsu"), ('て', "te"), ('と', "to"),
        ('だ', "da"), ('ぢ', "ji"), ('づ', "zu"), ('で', "de"), ('ど', "do"),
        ('な', "na"), ('に', "ni"), ('ぬ', "nu"), ('ね', "ne"), ('の', "no"),
        ('は', "ha"), ('ひ', "hi"), ('ふ', "fu"), ('へ', "he"), ('ほ', "ho"),
        ('ば', "ba"), ('び', "bi"), ('ぶ', "bu"), ('べ', "be"), ('ぼ', "bo"),
        ('ぱ', "pa"), ('ぴ', "pi"), ('ぷ', "pu"), ('ぺ', "pe"), ('ぽ', "po"),
        ('ま', "ma"), ('み', "mi"), ('む', "mu"), ('め', "me"), ('も', "mo"),
        ('や', "ya"), ('ゆ', "yu"), ('よ', "yo"),
        ('ら', "ra"), ('り', "ri"), ('る', "ru"), ('れ', "re"), ('ろ', "ro"),
        ('わ', "wa"), ('ゐ', "i"), ('ゑ', "e"), ('を', "o"), ('ん', "n"), ('ゔ', "vu"),
        ('ぁ', "a"), ('ぃ', "i"), ('ぅ', "u"), ('ぇ', "e"), ('ぉ', "o"),
        ('ゃ', "ya"), ('ゅ', "yu"), ('ょ', "yo"), ('ゎ', "wa"),
    ];
    TABLE.iter().find(|(k, _)| *k == c).map(|(_, r)| *r)
}

/// Kana in Hepburn romaji: small ゃゅょ combine, small vowels replace the
/// vowel before, っ doubles the next consonant, ー repeats the vowel before;
/// kanji left without a reading are dropped.
fn kana(text: &str) -> String {
    let hira: Vec<char> = text
        .chars()
        .map(|c| match c {
            '\u{30A1}'..='\u{30F6}' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
            _ => c,
        })
        .collect();
    let mut out = String::new();
    let mut double_next = false;
    for (i, &c) in hira.iter().enumerate() {
        let small_y = matches!(c, 'ゃ' | 'ゅ' | 'ょ');
        let small_vowel = matches!(c, 'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ');
        if c == 'っ' || c == 'ッ' {
            double_next = true;
            continue;
        }
        if c == 'ー' {
            if let Some(vowel) = out.chars().rev().find(|v| "aiueo".contains(*v)) {
                out.push(vowel);
            }
            continue;
        }
        let Some(romaji) = kana_romaji(c) else { continue };
        let previous_is_kana = i > 0 && kana_romaji(hira[i - 1]).is_some();
        if (small_y || small_vowel) && previous_is_kana && out.ends_with(|v: char| "aiueo".contains(v)) {
            out.pop();
            if small_y && !(out.ends_with("sh") || out.ends_with("ch") || out.ends_with('j')) {
                out.push_str(romaji);
            } else if small_y {
                out.push_str(&romaji[1..]);
            } else {
                out.push_str(romaji);
            }
            continue;
        }
        if double_next {
            double_next = false;
            match romaji.chars().next() {
                Some('c') => out.push('t'),
                Some(first) if !"aiueon".contains(first) => out.push(first),
                _ => {}
            }
        }
        out.push_str(romaji);
    }
    out
}

/// `romanize` with a dictionary loaded once for the whole app.
pub fn romanize(line: &str) -> String {
    static ROMANIZER: OnceLock<Option<Romanizer>> = OnceLock::new();
    match ROMANIZER.get_or_init(|| Romanizer::new().ok()) {
        Some(r) => r.romanize(line),
        None => latin(line),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_romanize() {
        let r = Romanizer::new().unwrap();
        assert_eq!(r.romanize("雪国"), "yukiguni");
        assert_eq!(r.romanize("고래야"), "goraeya");
        assert_eq!(r.romanize("Love is War!"), "loveiswar");
        assert_eq!(r.romanize("♪"), "");
        assert_eq!(r.romanize("(…)"), "");
        assert_eq!(r.romanize("10 years"), "onezeroyears");
        assert_eq!(r.romanize("Café"), "cafe");
        assert_eq!(r.romanize("きゃっと"), "kyatto");
        assert_eq!(r.romanize("ラーメン"), "raamen");
        assert_eq!(r.romanize("夜に駆ける"), "yorunikakeru");
        assert_eq!(r.romanize("사랑해 I love you"), "saranghaeiloveyou");
    }
}
