//! How a downloaded video is named and tagged: "Artist - Title" titles split at
//! the dash, YouTube's " - Topic" channels without the suffix, and file names
//! Windows accepts.

/// Every download's genre, so YouTube songs sort and group together.
pub const GENRE: &str = "Video";
/// The longest title part of a file name (before ` [<id>]`), in characters.
const MAX_TITLE: usize = 150;
/// The longest channel folder name, in characters.
const MAX_FOLDER: usize = 80;

/// (title, artist, album) for a video: `Artist - Title` (or an en dash) splits
/// at the first spaced dash; otherwise the channel, without YouTube's
/// ` - Topic`, is the artist. The album is the playlist's title, or `YouTube`.
pub fn tags_for(title: &str, channel: &str, album: Option<&str>) -> (String, String, String) {
    let album = album.map(str::trim).filter(|a| !a.is_empty()).unwrap_or("YouTube").to_string();
    let dash = [" - ", " – "].iter().filter_map(|d| title.find(d).map(|at| (at, d.len()))).min();
    if let Some((at, len)) = dash {
        let (artist, rest) = (title[..at].trim(), title[at + len..].trim());
        if !artist.is_empty() && !rest.is_empty() {
            return (rest.to_string(), artist.to_string(), album);
        }
    }
    let artist = channel.trim().strip_suffix(" - Topic").unwrap_or(channel.trim()).trim();
    (title.trim().to_string(), artist.to_string(), album)
}

/// `text` without the characters Windows refuses in names, spaces collapsed,
/// at most `max` characters, no trailing dots or spaces.
fn clean(text: &str, max: usize) -> String {
    let replaced: String =
        text.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let collapsed = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = collapsed.chars().take(max).collect();
    cut.trim_end_matches(['.', ' ']).trim().to_string()
}

/// `<title> [<id>]`: the file name (without extension) for a video.
pub fn safe_name(title: &str, id: &str) -> String {
    let title = clean(title, MAX_TITLE);
    let title = if title.is_empty() { "untitled".to_string() } else { title };
    format!("{title} [{id}]")
}

/// The folder for a channel's downloads.
pub fn safe_folder(channel: &str) -> String {
    let name = clean(channel, MAX_FOLDER);
    if name.is_empty() {
        return "Unknown channel".into();
    }
    let reserved = matches!(name.to_ascii_lowercase().as_str(), "con" | "prn" | "aux" | "nul")
        || (name.len() == 4
            && ["com", "lpt"].iter().any(|p| name.to_ascii_lowercase().starts_with(p))
            && name.as_bytes()[3].is_ascii_digit());
    if reserved { format!("{name}_") } else { name }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(title: &str, channel: &str, album: Option<&str>) -> (String, String, String) {
        tags_for(title, channel, album)
    }

    #[test]
    fn artist_and_title_come_from_a_dashed_title() {
        assert_eq!(tags("Yorushika - Haru (MV)", "ヨルシカ", None), ("Haru (MV)".into(), "Yorushika".into(), "YouTube".into()));
        assert_eq!(tags("Yorushika – Haru", "ヨルシカ", None), ("Haru".into(), "Yorushika".into(), "YouTube".into()));
        // Only a spaced dash splits; the first one.
        assert_eq!(tags("Re-Make - Part 1 - Live", "Band", None), ("Part 1 - Live".into(), "Re-Make".into(), "YouTube".into()));
    }

    #[test]
    fn otherwise_the_channel_is_the_artist() {
        assert_eq!(tags("Haru", "Yorushika - Topic", Some("Plagiarism")), ("Haru".into(), "Yorushika".into(), "Plagiarism".into()));
        assert_eq!(tags("Haru", "ヨルシカ / n-buna Official", None), ("Haru".into(), "ヨルシカ / n-buna Official".into(), "YouTube".into()));
        // An empty side of the dash doesn't count.
        assert_eq!(tags(" - Haru", "Chan", None), ("- Haru".into(), "Chan".into(), "YouTube".into()));
    }

    #[test]
    fn file_names_are_safe_for_windows() {
        assert_eq!(safe_name("a<b>:c/d\\e|f?g*h.", "abcDEF12345"), "a b c d e f g h [abcDEF12345]");
        assert_eq!(safe_name("  spaced   out . ", "x"), "spaced out [x]");
        assert_eq!(safe_name("ヨルシカ 🌸 花", "id"), "ヨルシカ 🌸 花 [id]");
        assert_eq!(safe_name("", "id"), "untitled [id]");
        assert_eq!(safe_name("CON", "id"), "CON [id]");
        let long = "あ".repeat(300);
        let name = safe_name(&long, "abcDEF12345");
        assert_eq!(name.chars().count(), 150 + " [abcDEF12345]".chars().count());
        // Two videos with the same title differ by their ids.
        assert_ne!(safe_name("Same", "aaaaaaaaaaa"), safe_name("Same", "bbbbbbbbbbb"));
    }

    #[test]
    fn folders_are_safe_too() {
        assert_eq!(safe_folder("Yorushika - Topic"), "Yorushika - Topic");
        assert_eq!(safe_folder("a:b?"), "a b");
        assert_eq!(safe_folder("..."), "Unknown channel");
        assert_eq!(safe_folder("con"), "con_");
        assert_eq!(safe_folder(&"x".repeat(200)).len(), 80);
    }
}
