//! `video-links.json`: which song plays which YouTube video, and how far
//! ahead the video is (written by the Match videos feature, since removed;
//! the links it made are still read). The video stays in `music/YouTube/`; no
//! song file is touched.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use icu_normalizer::ComposingNormalizerBorrowed;
use music_core::Library;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Link {
    pub song: PathBuf,
    pub video: PathBuf,
    /// The video's time at the song's start (video time = song time + offset).
    pub offset_ms: i64,
}

#[derive(Serialize, Deserialize)]
struct LinksFile {
    version: u32,
    links: Vec<Link>,
}

/// The links in `file`; none when it's missing or can't be read (it's left
/// as it is, so nothing is lost before the next save).
pub fn load(file: &Path) -> Vec<Link> {
    fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str::<LinksFile>(&text).ok())
        .map(|f| f.links)
        .unwrap_or_default()
}

/// Save `links`, without those whose song or video is gone, atomically.
#[cfg(test)]
pub fn save(file: &Path, links: &[Link]) -> std::io::Result<()> {
    let links: Vec<Link> = links.iter().filter(|l| l.song.is_file() && l.video.is_file()).cloned().collect();
    let text = serde_json::to_string_pretty(&LinksFile { version: 1, links }).map_err(std::io::Error::other)?;
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension("json.tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, file)
}

/// A path for comparing: Windows and macOS ignore case, and either slash or
/// Unicode composition may differ between where a path came from.
pub fn path_key(path: &Path) -> String {
    ComposingNormalizerBorrowed::new_nfc().normalize(&path.to_string_lossy()).to_lowercase().replace('\\', "/")
}

/// Give each linked song in `library` its video and offset, while the video exists.
pub fn apply(library: &mut Library, links: &[Link]) {
    let by_song: HashMap<String, &Link> = links.iter().map(|l| (path_key(&l.song), l)).collect();
    for track in &mut library.tracks {
        if let Some(link) = by_song.get(&path_key(&track.path)).filter(|l| l.video.is_file()) {
            track.video = Some(link.video.clone());
            track.video_offset_ms = link.offset_ms;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use music_core::scan;
    use music_core::testutil::write_wav;

    use super::*;

    /// A library with `Album/a.wav` and a YouTube video, and a link between them.
    fn linked() -> (tempfile::TempDir, Link) {
        let dir = tempfile::tempdir().unwrap();
        write_wav(&dir.path().join("Album/a.wav"), 0.2, 440.0);
        let video = dir.path().join("YouTube/Chan/A [aaaaaaaaaaa].video.mp4");
        fs::create_dir_all(video.parent().unwrap()).unwrap();
        fs::write(&video, b"mp4").unwrap();
        let link = Link { song: dir.path().join("Album/a.wav"), video, offset_ms: 3100 };
        (dir, link)
    }

    #[test]
    fn links_round_trip() {
        let (dir, link) = linked();
        let file = dir.path().join("config/video-links.json");
        save(&file, std::slice::from_ref(&link)).unwrap();
        assert_eq!(load(&file), vec![link]);
        let json: serde_json::Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(json["version"], 1);
        assert_eq!(json["links"][0]["offsetMs"], 3100);
        assert!(!file.with_extension("json.tmp").exists());
    }

    #[test]
    fn a_link_to_a_missing_file_is_ignored_and_dropped_on_save() {
        let (dir, link) = linked();
        let gone_song = Link { song: dir.path().join("Album/gone.wav"), ..link.clone() };
        let gone_video = Link { video: dir.path().join("YouTube/Chan/gone.video.mp4"), ..link.clone() };
        let mut library = scan(dir.path(), None, |_, _| {});
        apply(&mut library, &[gone_song.clone(), gone_video.clone()]);
        assert_eq!(library.tracks[0].video, None);
        let file = dir.path().join("video-links.json");
        save(&file, &[gone_song, link.clone(), gone_video]).unwrap();
        assert_eq!(load(&file), vec![link]);
    }

    #[test]
    fn a_damaged_file_is_no_links_and_left_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("video-links.json");
        fs::write(&file, "{oops").unwrap();
        assert_eq!(load(&file), vec![]);
        assert_eq!(fs::read_to_string(&file).unwrap(), "{oops");
        assert_eq!(load(&dir.path().join("missing.json")), vec![]);
    }

    #[test]
    fn apply_gives_the_song_its_video_and_offset_whatever_the_case_and_slashes() {
        let (dir, link) = linked();
        let mut library = scan(dir.path(), None, |_, _| {});
        let song = link.song.to_string_lossy().to_uppercase().replace('\\', "/");
        apply(&mut library, &[Link { song: PathBuf::from(song), ..link.clone() }]);
        assert_eq!(library.tracks[0].video.as_deref(), Some(link.video.as_path()));
        assert_eq!(library.tracks[0].video_offset_ms, 3100);
    }
}
