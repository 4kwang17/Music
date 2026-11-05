//! The lyrics on screen (lyrics.js): which line is being sung, and whether
//! there are words to show.

use crate::api::lyrics::LineDto;

/// The last line sung at `ms`, or `None` before the first.
pub fn sung_index(lines: &[LineDto], ms: u64) -> Option<usize> {
    lines.partition_point(|line| line.at_ms <= ms).checked_sub(1)
}

/// Whether lyrics in `state` have words to show (else the full view shows the cover alone).
pub fn shows_words(state: &str) -> bool {
    matches!(state, "synced" | "plain")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_synced_or_plain_lyrics_have_words_to_show() {
        for state in ["synced", "plain"] {
            assert!(shows_words(state), "{state}");
        }
        for state in ["none", "loading", "instrumental", "unreachable", "off", "nothing", ""] {
            assert!(!shows_words(state), "{state}");
        }
    }

    #[test]
    fn sung_index_is_the_last_line_started() {
        let lines: Vec<LineDto> = [1000, 4000, 8000].iter().map(|&at_ms| LineDto { at_ms, text: String::new() }).collect();
        assert_eq!(sung_index(&lines, 0), None);
        assert_eq!(sung_index(&lines, 1000), Some(0));
        assert_eq!(sung_index(&lines, 7999), Some(1));
        assert_eq!(sung_index(&lines, 60_000), Some(2));
        assert_eq!(sung_index(&[], 5), None);
    }
}
