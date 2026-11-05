//! Names as the window compares and keys them, and times and counts as it
//! writes them (groups.js's collator, format.js).

use std::cmp::Ordering;
use std::sync::OnceLock;

use icu_collator::options::{CollatorOptions, Strength};
use icu_collator::preferences::CollationNumericOrdering;
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences};
use icu_locale_core::Locale;

/// The order names sort in for a language: `Intl.Collator(language, { sensitivity:
/// "base", numeric: true })`, so case and accents are ignored and numbers inside
/// names sort as numbers.
pub struct NameOrder(CollatorBorrowed<'static>);

impl NameOrder {
    /// The order of `language` (a BCP 47 tag such as "ko-KR"); the default
    /// order when there's none or it can't be read.
    pub fn for_locale(language: Option<&str>) -> NameOrder {
        let locale = language.and_then(|tag| Locale::try_from_str(tag).ok());
        let mut prefs = locale.as_ref().map(CollatorPreferences::from).unwrap_or_default();
        prefs.numeric_ordering = Some(CollationNumericOrdering::True);
        let mut options = CollatorOptions::default();
        options.strength = Some(Strength::Primary);
        let collator = Collator::try_new(prefs, options).or_else(|_| Collator::try_new(CollatorPreferences::default(), options));
        NameOrder(collator.expect("the root collation is compiled in"))
    }

    pub fn compare(&self, a: &str, b: &str) -> Ordering {
        self.0.compare(a, b)
    }
}

/// The order [`compare_names`] uses, set once by [`use_language`].
static ORDER: OnceLock<NameOrder> = OnceLock::new();

/// Sort names in the system's language (its first preferred language, as a
/// BCP 47 tag), as the web UI did. Call it before anything is sorted; later
/// calls change nothing.
pub fn use_language(language: Option<&str>) {
    let _ = ORDER.set(NameOrder::for_locale(language));
}

/// Names that differ only in case or Unicode form (NFD from macOS) share a key.
pub fn name_key(text: &str) -> String {
    music_core::artwork::photo_key(text)
}

/// Names in the order of the system's language ([`use_language`]; the default order until then).
pub fn compare_names(a: &str, b: &str) -> Ordering {
    ORDER.get_or_init(|| NameOrder::for_locale(None)).compare(a, b)
}

/// "3:07", or "1:02:03" from an hour; "--:--" when unknown.
pub fn format_time(ms: Option<u64>) -> String {
    let Some(ms) = ms else { return "--:--".into() };
    let total = ms / 1000;
    let (h, m, s) = (total / 3600, total % 3600 / 60, total % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// A total length for a group of songs: "52 min" or "1 h 12 min".
pub fn format_duration(ms: u64) -> String {
    let minutes = (ms as f64 / 60_000.0).round() as u64;
    if minutes >= 60 { format!("{} h {} min", minutes / 60, minutes % 60) } else { format!("{minutes} min") }
}

/// "1 song", "5,031 songs".
pub fn format_count(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", format_number(n), if n == 1 { one } else { many })
}

/// `n` with a comma between each group of three digits: "5,031".
pub fn format_number(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_like_the_web_ui() {
        use std::cmp::Ordering::*;
        assert_eq!(compare_names("Track 2", "Track 10"), Less);
        assert_eq!(compare_names("abc", "ABC"), Equal);
        assert_eq!(compare_names("Beyoncé", "Beyonce\u{301}"), Equal);
        assert_eq!(compare_names("Apple", "banana"), Less);
        // Hangul and kana order is stable and total.
        let mut names = vec!["요루시카", "ヨルシカ", "Yorushika", "아이유"];
        names.sort_by(|a, b| compare_names(a, b));
        let again = {
            let mut n = names.clone();
            n.sort_by(|a, b| compare_names(a, b));
            n
        };
        assert_eq!(names, again);
    }

    #[test]
    fn times_and_counts_read_as_in_the_web_ui() {
        assert_eq!(format_time(None), "--:--");
        assert_eq!(format_time(Some(187_400)), "3:07");
        assert_eq!(format_time(Some(3_723_000)), "1:02:03");
        assert_eq!(format_duration(52 * 60_000), "52 min");
        assert_eq!(format_duration(72 * 60_000 + 20_000), "1 h 12 min");
        assert_eq!(format_count(1, "song", "songs"), "1 song");
        assert_eq!(format_count(5031, "song", "songs"), "5,031 songs");
    }

    #[test]
    fn name_key_is_the_photo_key() {
        assert_eq!(name_key("Beyonce\u{301}"), "beyoncé");
        assert_eq!(name_key("ITZY"), music_core::artwork::photo_key("ITZY"));
    }

    #[test]
    fn names_sort_in_the_systems_language() {
        use std::cmp::Ordering::*;
        // On a Korean system, Korean names come before Latin ones; on an English one, after.
        // (Japanese keeps Latin first, as Intl.Collator("ja") does.)
        assert_eq!(NameOrder::for_locale(Some("ko-KR")).compare("아이유", "Zed"), Less);
        assert_eq!(NameOrder::for_locale(Some("ko")).compare("初音ミク", "Zed"), Less);
        assert_eq!(NameOrder::for_locale(Some("ja")).compare("初音ミク", "Zed"), Greater);
        assert_eq!(NameOrder::for_locale(Some("en-US")).compare("아이유", "Zed"), Greater);
        assert_eq!(NameOrder::for_locale(None).compare("아이유", "Zed"), Greater);
        // Whatever the language: numbers as numbers, case ignored.
        let ko = NameOrder::for_locale(Some("ko"));
        assert_eq!(ko.compare("Track 2", "Track 10"), Less);
        assert_eq!(ko.compare("abc", "ABC"), Equal);
        // A tag that isn't a language falls back to the default order.
        assert_eq!(NameOrder::for_locale(Some("not a language!")).compare("아이유", "Zed"), Greater);
    }
}
