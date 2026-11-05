//! Comparing names written differently: Unicode forms, case, punctuation,
//! and scripts written without spaces.

use std::collections::HashSet;

use icu_normalizer::ComposingNormalizerBorrowed;

/// NFKC and lower case.
pub fn nfkc_lower(text: &str) -> String {
    ComposingNormalizerBorrowed::new_nfkc().normalize(text).to_lowercase()
}

/// Letters and digits only, in words separated by single spaces.
pub fn words_only(text: &str) -> String {
    let spaced: String = text.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 0–1: the better of shared words (Jaccard) and shared character pairs
/// (Dice), so names in scripts without spaces compare by their characters.
pub fn similarity(a: &str, b: &str) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    let words_a: HashSet<&str> = a.split(' ').collect();
    let words_b: HashSet<&str> = b.split(' ').collect();
    let jaccard = words_a.intersection(&words_b).count() as f64 / words_a.union(&words_b).count() as f64;
    let pairs = |s: &str| -> Vec<(char, char)> {
        let chars: Vec<char> = s.chars().filter(|c| *c != ' ').collect();
        chars.windows(2).map(|w| (w[0], w[1])).collect()
    };
    let (pairs_a, mut pairs_b) = (pairs(a), pairs(b));
    let total = pairs_a.len() + pairs_b.len();
    if total == 0 {
        return jaccard;
    }
    let mut shared = 0;
    for pair in &pairs_a {
        if let Some(i) = pairs_b.iter().position(|p| p == pair) {
            pairs_b.swap_remove(i);
            shared += 1;
        }
    }
    jaccard.max(2.0 * shared as f64 / total as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn similarity_counts_words_and_characters() {
        assert_eq!(similarity("haru", "haru"), 1.0);
        assert_eq!(similarity("忘れてください", "忘れてください"), 1.0);
        assert!(similarity("忘れてください", "忘れて") >= 0.5);
        assert_eq!(similarity("설국", "忘れてください"), 0.0);
        assert_eq!(similarity("", "haru"), 0.0);
    }
}
