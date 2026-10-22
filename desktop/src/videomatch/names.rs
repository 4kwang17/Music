//! Which songs a YouTube video could belong to, best first, by name and
//! length. This only orders the comparisons by sound (run.rs); it never
//! decides a match.

use std::collections::HashSet;
use std::path::PathBuf;

use icu_normalizer::ComposingNormalizerBorrowed;
use music_core::{Library, TrackId};

use crate::youtube::jobs::youtube_id;

/// A song may be this much shorter than its video (intros, outros)...
const SHORTER_MS: u64 = 90_000;
/// ...or this much longer.
const LONGER_MS: u64 = 15_000;
/// Bracketed parts holding one of these are dropped from a title.
const NOISE: &[&str] = &[
    "official", "video", "mv", "m v", "pv", "music video", "lyric", "lyrics", "audio", "visualizer", "4k", "hd",
    "hq", "full", "ver",
];
const BRACKETS: &[(char, char)] = &[('(', ')'), ('[', ']'), ('【', '】'), ('「', '」')];

/// A YouTube video as matching sees it.
#[derive(Clone, Debug)]
pub struct VideoInfo {
    /// The title, without ` [<id>]`.
    pub title: String,
    /// The channel (its folder's name).
    pub channel: String,
    pub duration_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub id: TrackId,
    pub score: f64,
}

fn nfkc_lower(text: &str) -> String {
    ComposingNormalizerBorrowed::new_nfkc().normalize(text).to_lowercase()
}

/// Letters and digits only, in words separated by single spaces.
fn words_only(text: &str) -> String {
    let spaced: String = text.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `text` (already lower case) without bracketed parts that hold a noise word.
fn without_noise(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((at, open)) = rest.char_indices().find(|(_, c)| BRACKETS.iter().any(|(o, _)| o == c)) {
        let close = BRACKETS.iter().find(|(o, _)| *o == open).map(|(_, c)| *c).unwrap_or(open);
        let inner_start = at + open.len_utf8();
        let Some(length) = rest[inner_start..].find(close) else { break };
        let inner = &rest[inner_start..inner_start + length];
        out.push_str(&rest[..at]);
        let padded = format!(" {} ", words_only(inner));
        if !NOISE.iter().any(|noise| padded.contains(&format!(" {noise} "))) {
            out.push(' ');
            out.push_str(inner);
            out.push(' ');
        }
        rest = &rest[inner_start + length + close.len_utf8()..];
    }
    out.push_str(rest);
    out
}

/// A name for comparing: NFKC, lower case, noise in brackets dropped, letters
/// and digits only.
fn clean_text(text: &str) -> String {
    words_only(&without_noise(&nfkc_lower(text)))
}

/// A YouTube title for comparing, and the artist named before its first
/// spaced dash (`Artist - Title`), if any.
pub fn clean_title(raw: &str) -> (String, Option<String>) {
    let text = nfkc_lower(raw);
    let dash = [" - ", " – "].iter().filter_map(|d| text.find(d).map(|at| (at, d.len()))).min();
    if let Some((at, length)) = dash {
        let (artist, title) = (words_only(&text[..at]), clean_text(&text[at + length..]));
        if !artist.is_empty() && !title.is_empty() {
            return (title, Some(artist));
        }
    }
    (clean_text(&text), None)
}

/// The channel as an artist: without YouTube's ` - Topic` or an ` Official`.
pub fn channel_hint(folder_name: &str) -> String {
    let name = folder_name.trim();
    let name = name.strip_suffix(" - Topic").unwrap_or(name).trim();
    let name = name.strip_suffix(" Official").unwrap_or(name);
    words_only(&nfkc_lower(name))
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

/// 1 at the video's length, falling to 0 at the window's edge; `None` when
/// the song is outside the window. Unknown lengths give 0.5.
fn closeness(video_ms: Option<u64>, song_ms: Option<u64>) -> Option<f64> {
    let (Some(video), Some(song)) = (video_ms, song_ms) else { return Some(0.5) };
    let (gap, edge) = if song <= video { (video - song, SHORTER_MS) } else { (song - video, LONGER_MS) };
    (gap <= edge).then(|| 1.0 - gap as f64 / edge as f64)
}

/// The songs `video` could belong to, best first: not YouTube downloads, not
/// songs that already have a video or are in `taken`, and of a fitting length.
pub fn candidates(library: &Library, video: &VideoInfo, taken: &HashSet<PathBuf>) -> Vec<Candidate> {
    let (title, artist) = clean_title(&video.title);
    let hints: Vec<String> = artist.into_iter().chain([channel_hint(&video.channel)]).filter(|h| !h.is_empty()).collect();
    let mut found: Vec<Candidate> = library
        .tracks
        .iter()
        .filter(|t| youtube_id(&t.path).is_none() && t.video.is_none() && !taken.contains(&t.path))
        .filter_map(|t| {
            let close = closeness(video.duration_ms, t.meta.duration_ms)?;
            let names: Vec<String> = [&t.meta.artist, &t.meta.album_artist].into_iter().flatten().map(|n| clean_text(n)).collect();
            let artist = hints.iter().flat_map(|h| names.iter().map(move |n| similarity(h, n))).fold(0.0, f64::max);
            let score = 3.0 * similarity(&title, &clean_text(&t.meta.title)) + artist + close;
            Some(Candidate { id: t.id, score })
        })
        .collect();
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    found
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::path::PathBuf;

    use music_core::{Library, Track, TrackMeta};

    use super::*;

    fn track(id: u32, path: &str, title: &str, artist: Option<&str>, duration_ms: Option<u64>) -> Track {
        Track {
            id,
            path: PathBuf::from(path),
            folder: String::new(),
            meta: TrackMeta {
                title: title.into(),
                artist: artist.map(Into::into),
                duration_ms,
                ..Default::default()
            },
            video: None,
            video_offset_ms: 0,
        }
    }

    fn the_video() -> VideoInfo {
        VideoInfo {
            title: "ヨルシカ - 忘れてください（OFFICIAL VIDEO）".into(),
            channel: "ヨルシカ n-buna Official".into(),
            duration_ms: Some(227_060),
        }
    }

    #[test]
    fn titles_lose_their_noise_and_give_the_artist() {
        assert_eq!(clean_title("ヨルシカ - 忘れてください（OFFICIAL VIDEO）"), ("忘れてください".into(), Some("ヨルシカ".into())));
        assert_eq!(clean_title("Yorushika - Haru (MV)").0, "haru");
        assert_eq!(clean_title("Yorushika – Haru").1.as_deref(), Some("yorushika"));
        assert_eq!(clean_title("【MV】Seishun Complex").0, "seishun complex");
        assert_eq!(clean_title("Song (feat. Miku) [4K]").0, "song feat miku");
        assert_eq!(clean_title("ヨルシカ - LIVE「前世」").0, "live 前世");
        assert_eq!(clean_title("Plain").1, None);
    }

    #[test]
    fn channels_lose_topic_and_official() {
        assert_eq!(channel_hint("Yorushika - Topic"), "yorushika");
        assert_eq!(channel_hint("ヨルシカ n-buna Official"), "ヨルシカ n buna");
    }

    #[test]
    fn similarity_counts_words_and_characters() {
        assert_eq!(similarity("haru", "haru"), 1.0);
        assert_eq!(similarity("忘れてください", "忘れてください"), 1.0);
        assert!(similarity("忘れてください", "忘れて") >= 0.5);
        assert_eq!(similarity("설국", "忘れてください"), 0.0);
        assert_eq!(similarity("", "haru"), 0.0);
    }

    #[test]
    fn the_live_mp3_ranks_first_for_the_real_video() {
        let library = Library {
            root: PathBuf::from("m"),
            tracks: vec![
                track(0, "m/Other/Haru.flac", "Haru", Some("Someone"), Some(227_000)),
                track(1, "m/Yorushika/설국.m4a", "설국", Some("Yorushika"), Some(230_000)),
                track(2, "m/Yorushika - LIVE/忘れてください.mp3", "忘れてください", Some("Yorushika"), Some(224_000)),
            ],
        };
        let found = candidates(&library, &the_video(), &HashSet::new());
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].id, 2, "{found:?}");
    }

    #[test]
    fn the_length_window_and_exclusions() {
        let v = 227_060;
        let mut youtube = track(5, "m/YouTube/C/Song [aaaaaaaaaaa].opus", "Song", None, Some(v));
        youtube.video = Some(PathBuf::from("m/YouTube/C/Song [aaaaaaaaaaa].video.mp4"));
        let mut with_video = track(6, "m/B/with.flac", "With", None, Some(v));
        with_video.video = Some(PathBuf::from("m/YouTube/C/Other [bbbbbbbbbbb].video.mp4"));
        let library = Library {
            root: PathBuf::from("m"),
            tracks: vec![
                track(0, "m/A/short.flac", "A", None, Some(v - 91_000)),
                track(1, "m/A/long.flac", "B", None, Some(v + 16_000)),
                track(2, "m/A/edge-short.flac", "C", None, Some(v - 90_000)),
                track(3, "m/A/edge-long.flac", "D", None, Some(v + 15_000)),
                track(4, "m/A/unknown.flac", "E", None, None),
                youtube,
                with_video,
                track(7, "m/A/taken.flac", "F", None, Some(v)),
            ],
        };
        let taken = HashSet::from([PathBuf::from("m/A/taken.flac")]);
        let mut ids: Vec<u32> = candidates(&library, &the_video(), &taken).iter().map(|c| c.id).collect();
        ids.sort();
        assert_eq!(ids, vec![2, 3, 4]);
    }
}
