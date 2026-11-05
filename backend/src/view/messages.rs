//! What Edit… says after saving (editor.js).

use crate::backend::EditReport;
use crate::view::text::{format_count, format_number};

/// "Saved 3 songs" or "Saved 1 song".
pub fn saved_message(updated: usize) -> String {
    format!("Saved {}", format_count(updated, "song", "songs"))
}

/// What the dialog lists when songs couldn't be saved: a summary, then each file and why.
pub fn problem_lines(report: &EditReport) -> Vec<String> {
    let failed = report.failed.len();
    let summary = if report.updated > 0 {
        format!("{}. Couldn't save {}:", saved_message(report.updated), format_number(failed))
    } else if failed == 1 {
        "Couldn't save the song:".to_string()
    } else {
        format!("Couldn't save any of the {}:", format_count(failed, "song", "songs"))
    };
    std::iter::once(summary).chain(report.failed.iter().map(|f| format!("{}: {}", f.file, f.error))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::EditFailure;

    #[test]
    fn saved_message_counts_the_songs() {
        assert_eq!(saved_message(1), "Saved 1 song");
        assert_eq!(saved_message(1200), "Saved 1,200 songs");
    }

    #[test]
    fn problem_lines_list_every_song_that_couldnt_be_saved_with_why() {
        let failed = || {
            vec![
                EditFailure { file: "Sub\\a.mp3".into(), error: "Couldn't save tags: Access is denied. (os error 5)".into() },
                EditFailure { file: "b.flac".into(), error: "Couldn't read tags: unknown format".into() },
            ]
        };
        assert_eq!(
            problem_lines(&EditReport { updated: 3, failed: failed() }),
            vec!["Saved 3 songs. Couldn't save 2:", "Sub\\a.mp3: Couldn't save tags: Access is denied. (os error 5)", "b.flac: Couldn't read tags: unknown format"]
        );
        assert_eq!(
            problem_lines(&EditReport { updated: 0, failed: failed().into_iter().take(1).collect() }),
            vec!["Couldn't save the song:", "Sub\\a.mp3: Couldn't save tags: Access is denied. (os error 5)"]
        );
        assert_eq!(problem_lines(&EditReport { updated: 0, failed: failed() })[0], "Couldn't save any of the 2 songs:");
    }
}
