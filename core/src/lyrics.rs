//! Song lyrics: LRC text (lines with timestamps) and lyrics already in files.

use std::path::Path;

use lofty::prelude::*;
use serde::{Deserialize, Serialize};

/// One line of synced lyrics: sung from `at_ms` into the song.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub at_ms: u64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Lyrics {
    /// Lines with times, in time order.
    Synced { lines: Vec<LyricLine> },
    /// Text without timing.
    Plain { text: String },
    Instrumental,
    None,
}

/// Parse LRC text: `[mm:ss.xx]` stamps (several per line allowed), an
/// `[offset:±ms]` tag (positive means earlier), other `[key:value]` tags
/// ignored. Text without any stamp is plain lyrics.
pub fn parse_lrc(text: &str) -> Lyrics {
    let mut offset_ms: i64 = 0;
    let mut stamped: Vec<(i64, String)> = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut stamps = Vec::new();
        while let Some(inner) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let (tag, after) = inner;
            match timestamp_ms(tag) {
                Some(ms) => stamps.push(ms),
                None => {
                    if let Some(value) = tag.strip_prefix("offset:") {
                        offset_ms = value.trim().parse().unwrap_or(0);
                    }
                }
            }
            rest = after.trim_start();
        }
        for ms in stamps {
            stamped.push((ms, rest.trim_end().to_string()));
        }
    }
    if stamped.is_empty() {
        // ID tags (`[ti:…]`, `[ar:…]`, `[re:…]`) aren't lyrics; `[Chorus]` is kept.
        let lines: Vec<&str> = text.lines().map(str::trim_end).filter(|line| !is_id_tag(line)).collect();
        let plain = lines.join("\n");
        let plain = plain.trim();
        return if plain.is_empty() { Lyrics::None } else { Lyrics::Plain { text: plain.into() } };
    }
    stamped.sort_by_key(|&(ms, _)| ms);
    let lines = stamped
        .into_iter()
        .map(|(ms, text)| LyricLine { at_ms: (ms - offset_ms).max(0) as u64, text })
        .collect();
    Lyrics::Synced { lines }
}

/// A line that is only an LRC ID tag: `[key:value]` with a letters-only key.
fn is_id_tag(line: &str) -> bool {
    let Some(inner) = line.trim().strip_prefix('[').and_then(|r| r.strip_suffix(']')) else { return false };
    inner.split_once(':').is_some_and(|(key, _)| !key.is_empty() && key.chars().all(|c| c.is_ascii_alphabetic()))
}

/// A FLAC file's `SYNCEDLYRICS` comment, which the generic tag view drops.
fn synced_vorbis(path: &Path) -> Option<Lyrics> {
    let is_flac = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("flac"));
    if !is_flac {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?;
    let options = lofty::config::ParseOptions::new();
    let flac = lofty::flac::FlacFile::read_from(&mut file, options).ok()?;
    match parse_lrc(flac.vorbis_comments()?.get("SYNCEDLYRICS")?) {
        Lyrics::None => None,
        lyrics => Some(lyrics),
    }
}

/// `mm:ss`, `mm:ss.f…` or `mm:ss:ff` in milliseconds.
fn timestamp_ms(tag: &str) -> Option<i64> {
    let (minutes, rest) = tag.split_once(':')?;
    let minutes: i64 = minutes.trim().parse().ok()?;
    let (seconds, fraction) = match rest.split_once(['.', ':']) {
        Some((s, f)) => (s, f),
        None => (rest, ""),
    };
    let seconds: i64 = seconds.trim().parse().ok()?;
    if !fraction.chars().all(|c| c.is_ascii_digit()) || fraction.len() > 3 {
        return None;
    }
    let fraction_ms: i64 = format!("{fraction:0<3}").parse().ok()?;
    Some(minutes * 60_000 + seconds * 1000 + fraction_ms)
}

/// Lyrics stored in the file's tags, if any: Vorbis `SYNCEDLYRICS`, then
/// `LYRICS`, then unsynced lyrics (ID3 `USLT`, Vorbis `UNSYNCEDLYRICS`).
pub fn read_embedded(path: &Path) -> Option<Lyrics> {
    if let Some(lyrics) = synced_vorbis(path) {
        return Some(lyrics);
    }
    let file = lofty::read_from_path(path).ok()?;
    for key in [ItemKey::Lyrics, ItemKey::UnsyncLyrics] {
        for tag in file.tags() {
            if let Some(text) = tag.get_string(key) {
                match parse_lrc(text) {
                    Lyrics::None => {}
                    lyrics => return Some(lyrics),
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{TestTags, tag, tag_vorbis, write_flac, write_wav};

    fn synced(lines: &[(u64, &str)]) -> Lyrics {
        let line = |&(at_ms, text): &(u64, &str)| LyricLine { at_ms, text: text.into() };
        let lines = lines.iter().map(line).collect();
        Lyrics::Synced { lines }
    }

    #[test]
    fn parses_timestamps() {
        let lyrics = parse_lrc("[00:12.34]A\n[01:02]B\n[01:02.345]C");
        assert_eq!(lyrics, synced(&[(12_340, "A"), (62_000, "B"), (62_345, "C")]));
    }

    #[test]
    fn sync_format_round_trips() {
        // What Find lyrics… → Sync… writes (ui/js/sync.js).
        let lyrics = parse_lrc("[00:05.00]a
[61:00.00]b");
        assert_eq!(lyrics, synced(&[(5_000, "a"), (3_660_000, "b")]));
    }

    #[test]
    fn one_line_two_stamps() {
        assert_eq!(parse_lrc("[00:01.00][00:05.00]Hey"), synced(&[(1_000, "Hey"), (5_000, "Hey")]));
    }

    #[test]
    fn offset_moves_lines_earlier() {
        assert_eq!(parse_lrc("[offset:+500]\n[00:02.00]A"), synced(&[(1_500, "A")]));
        assert_eq!(parse_lrc("[offset:-500]\n[00:02.00]A"), synced(&[(2_500, "A")]));
    }

    #[test]
    fn metadata_tags_dropped_and_lines_sorted() {
        let lyrics = parse_lrc("[ar:Someone]\n[ti:Song]\n[00:05]B\n[00:01]A");
        assert_eq!(lyrics, synced(&[(1_000, "A"), (5_000, "B")]));
    }

    #[test]
    fn plain_and_empty() {
        let plain = Lyrics::Plain { text: "first\nsecond".into() };
        assert_eq!(parse_lrc("  first\nsecond  \n"), plain);
        assert_eq!(parse_lrc("  \n "), Lyrics::None);
    }

    #[test]
    fn korean_and_japanese_text_kept() {
        let lyrics = parse_lrc("[00:01.00]사랑해\n[00:02.00]夜に駆ける");
        assert_eq!(lyrics, synced(&[(1_000, "사랑해"), (2_000, "夜に駆ける")]));
    }

    #[test]
    fn reads_lyrics_in_files() {
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("plain.flac");
        write_flac(&plain, 1.0);
        tag_vorbis(&plain, &[("LYRICS", "la la")]);
        assert_eq!(read_embedded(&plain), Some(Lyrics::Plain { text: "la la".into() }));

        let timed = dir.path().join("timed.flac");
        write_flac(&timed, 1.0);
        tag_vorbis(&timed, &[("SYNCEDLYRICS", "[00:01.00]A")]);
        assert_eq!(read_embedded(&timed), Some(synced(&[(1_000, "A")])));

        let id3 = dir.path().join("id3.wav");
        write_wav(&id3, 0.2, 440.0);
        tag(&id3, &TestTags { lyrics: Some("hello"), ..Default::default() });
        assert_eq!(read_embedded(&id3), Some(Lyrics::Plain { text: "hello".into() }));

        let bare = dir.path().join("bare.wav");
        write_wav(&bare, 0.2, 440.0);
        assert_eq!(read_embedded(&bare), None);
    }

    #[test]
    fn plain_text_drops_id_tags() {
        let text = "[ti:After Rain]\n[ar:Aimer]\n[re:Music Player]\nfirst\n[Chorus]\nsecond";
        assert_eq!(parse_lrc(text), Lyrics::Plain { text: "first\n[Chorus]\nsecond".into() });
        assert_eq!(parse_lrc("[ti:x]\n[ar:y]\n"), Lyrics::None, "only tags: no lyrics");
    }
}
