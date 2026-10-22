//! Finding audio files under a folder and reading their tags.

use std::path::{Path, PathBuf};

use lofty::prelude::*;
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::{TrackId, cache};

const AUDIO_EXTENSIONS: &[&str] = &["mp3", "flac", "wav", "ogg", "oga", "opus", "m4a", "mp4", "aac"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TrackMeta {
    /// Tag title, else the file name without extension.
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub duration_ms: Option<u64>,
    pub genre: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Track {
    pub id: TrackId,
    pub path: PathBuf,
    /// Folder the track lives in, relative to the library root.
    pub folder: String,
    pub meta: TrackMeta,
    /// The song's video beside it (`<stem>.video.webm` / `.mp4`), if any.
    pub video: Option<PathBuf>,
    /// The video's time at the song's start, in ms (a matched video, see
    /// the desktop's videomatch); 0 for a video beside its song.
    pub video_offset_ms: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Library {
    pub root: PathBuf,
    pub tracks: Vec<Track>,
}

impl Library {
    pub fn get(&self, id: TrackId) -> Option<&Track> {
        self.tracks.get(id as usize)
    }
}

/// The `music` folder at the root of this project, where both players look
/// for music by default. It is fixed when the crate is built, so it points
/// at this checkout; on another computer it usually doesn't exist.
pub fn project_music_dir() -> PathBuf {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    crate_dir.parent().unwrap_or(crate_dir).join("music")
}

/// Recursively collect every supported audio file under `root` and read its tags.
///
/// With a `cache` file, tags of files whose modification time and size are
/// unchanged are reused, and the cache is rewritten afterwards.
/// `progress(done, total)` is called after each file.
pub fn scan(root: &Path, cache: Option<&Path>, mut progress: impl FnMut(usize, usize)) -> Library {
    let paths: Vec<PathBuf> = WalkDir::new(root)
        .follow_links(true)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && is_audio(e.path()))
        .map(|e| e.into_path())
        .collect();

    let cached = cache.map(|c| cache::load(c, root)).unwrap_or_default();
    let mut entries = Vec::new();

    let total = paths.len();
    let mut tracks: Vec<Track> = paths
        .into_iter()
        .enumerate()
        .map(|(i, path)| {
            let stamp = cache.and_then(|_| cache::stamp(&path));
            let meta = match (stamp, cached.get(&path)) {
                (Some((mtime_ms, size)), Some(e)) if e.mtime_ms == mtime_ms && e.size == size => {
                    e.meta.clone()
                }
                _ => read_meta(&path),
            };
            if let Some((mtime_ms, size)) = stamp {
                entries.push(cache::Entry {
                    path: path.clone(),
                    mtime_ms,
                    size,
                    meta: meta.clone(),
                });
            }
            progress(i + 1, total);
            let folder = path
                .parent()
                .and_then(|p| p.strip_prefix(root).ok())
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let video = video_for(&path);
            Track { id: 0, path, folder, meta, video, video_offset_ms: 0 }
        })
        .collect();

    if let Some(cache_path) = cache {
        // Best effort: the next scan just reads every file again.
        let _ = cache::save(cache_path, root, entries);
    }

    tracks.sort_by_cached_key(sort_key);
    for (i, track) in tracks.iter_mut().enumerate() {
        track.id = i as TrackId;
    }
    Library {
        root: root.to_path_buf(),
        tracks,
    }
}

/// Read tags and duration. Files lofty cannot read keep their file-stem title.
pub fn read_meta(path: &Path) -> TrackMeta {
    let mut meta = TrackMeta {
        title: path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        ..Default::default()
    };
    let Ok(file) = lofty::read_from_path(path) else {
        return meta;
    };

    let duration = file.properties().duration();
    meta.duration_ms = (!duration.is_zero()).then_some(duration.as_millis() as u64);

    if let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) {
        if let Some(title) = non_blank(tag.title().as_deref()) {
            meta.title = title;
        }
        meta.artist = non_blank(tag.artist().as_deref());
        meta.album = non_blank(tag.album().as_deref());
        meta.genre = non_blank(tag.genre().as_deref());
        meta.album_artist = non_blank(tag.get_string(ItemKey::AlbumArtist));
        meta.track_no = tag.track();
        meta.disc_no = tag.disk();
    }
    meta
}

fn non_blank(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Album artist (else artist), album, disc, track; tracks without artist and
/// album go last, ordered by path.
fn sort_key(track: &Track) -> (bool, String, String, u32, u32, PathBuf) {
    let m = &track.meta;
    let artist = m.album_artist.as_ref().or(m.artist.as_ref());
    (
        artist.is_none() && m.album.is_none(),
        artist.map(|a| a.to_lowercase()).unwrap_or_default(),
        m.album.as_ref().map(|a| a.to_lowercase()).unwrap_or_default(),
        m.disc_no.unwrap_or(0),
        m.track_no.unwrap_or(0),
        track.path.clone(),
    )
}

/// The extensions a song's video can have, beside it as `<stem>.video.<ext>`.
const VIDEO_EXTENSIONS: &[&str] = &["webm", "mp4"];

fn is_audio(path: &Path) -> bool {
    let audio = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));
    audio && !is_video(path)
}

/// Whether `path` is a song's video (`<stem>.video.<ext>`), not a song.
fn is_video(path: &Path) -> bool {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let extension = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    stem.ends_with(".video") && VIDEO_EXTENSIONS.contains(&extension.as_str())
}

/// The video beside the song at `path`, if there is one. Two quick checks
/// per song (Windows and macOS ignore the letter case of the extension).
fn video_for(path: &Path) -> Option<PathBuf> {
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    VIDEO_EXTENSIONS
        .iter()
        .map(|extension| path.with_file_name(format!("{stem}.video.{extension}")))
        .find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::testutil::{TestTags, tag, write_wav};

    fn tagged(path: &Path, tags: TestTags) {
        write_wav(path, 0.2, 440.0);
        tag(path, &tags);
    }

    #[test]
    fn a_video_beside_the_song_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sine-440.opus"),
            root.join("a.opus"),
        )
        .unwrap();
        fs::write(root.join("a.video.webm"), b"webm").unwrap();
        write_wav(&root.join("b.wav"), 0.2, 440.0);
        fs::write(root.join("b.video.MP4"), b"mp4").unwrap();
        write_wav(&root.join("c.wav"), 0.2, 440.0);
        let library = scan(root, None, |_, _| {});
        let videos: Vec<(String, Option<String>)> = library
            .tracks
            .iter()
            .map(|t| {
                let name = |p: &Path| p.file_name().unwrap().to_string_lossy().to_lowercase();
                (name(&t.path), t.video.as_deref().map(name))
            })
            .collect();
        // The videos themselves aren't songs, even an .mp4 one.
        assert_eq!(videos.len(), 3, "{videos:?}");
        assert!(videos.contains(&("a.opus".into(), Some("a.video.webm".into()))));
        assert!(videos.contains(&("b.wav".into(), Some("b.video.mp4".into()))));
        assert!(videos.contains(&("c.wav".into(), None)));
    }

    fn titles(lib: &Library) -> Vec<String> {
        lib.tracks.iter().map(|t| t.meta.title.clone()).collect()
    }

    #[test]
    fn reads_tags_and_falls_back_to_file_stem() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        tagged(
            &root.join("a/one.wav"),
            TestTags {
                title: Some("Song One"),
                artist: Some("Artist A"),
                album: Some("Album X"),
                track: Some(1),
                ..Default::default()
            },
        );
        write_wav(&root.join("b/plain.wav"), 1.0, 440.0);

        let lib = scan(root, None, |_, _| {});
        let one = lib.tracks.iter().find(|t| t.meta.title == "Song One").unwrap();
        assert_eq!(
            (one.meta.artist.as_deref(), one.folder.as_str()),
            (Some("Artist A"), "a")
        );
        let plain = lib.tracks.iter().find(|t| t.meta.title == "plain").unwrap();
        assert_eq!(plain.meta.artist, None);
        assert!((950..=1050).contains(&plain.meta.duration_ms.unwrap()));
    }

    #[test]
    fn sorts_artist_album_disc_track_untagged_last() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let song = |title, artist, album, track| TestTags {
            title: Some(title),
            artist: Some(artist),
            album: Some(album),
            track: Some(track),
            ..Default::default()
        };
        tagged(&root.join("Z/1.wav"), song("1-Z", "Zed", "B", 1));
        tagged(&root.join("A/2.wav"), song("2-A", "abba", "A", 2));
        tagged(&root.join("A/1.wav"), song("1-A", "Abba", "A", 1));
        tagged(
            &root.join("C/3.wav"),
            TestTags {
                album_artist: Some("abba"),
                disc: Some(2),
                ..song("3-C", "Zed feat. X", "A", 1)
            },
        );
        write_wav(&root.join("000.wav"), 0.2, 440.0);

        assert_eq!(
            titles(&scan(root, None, |_, _| {})),
            ["1-A", "2-A", "3-C", "1-Z", "000"]
        );
    }

    #[test]
    fn ignores_non_audio_and_accepts_uppercase_ext() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("cover.jpg"), b"jpeg").unwrap();
        fs::write(root.join("notes.txt"), b"text").unwrap();
        write_wav(&root.join("LOUD.WAV"), 0.2, 440.0);
        assert_eq!(scan(root, None, |_, _| {}).tracks.len(), 1);
    }

    #[test]
    fn ids_match_positions_and_progress_reaches_total() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["c.wav", "a.wav", "b.wav"] {
            write_wav(&dir.path().join(name), 0.2, 440.0);
        }
        let mut last = (0, 0);
        let lib = scan(dir.path(), None, |done, total| last = (done, total));
        assert!(lib.tracks.iter().enumerate().all(|(i, t)| t.id as usize == i));
        assert_eq!(last, (3, 3));
    }

    #[test]
    fn reads_genre_and_treats_blank_as_none() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        tagged(
            &root.join("a.wav"),
            TestTags {
                title: Some("A"),
                genre: Some("Piano"),
                ..Default::default()
            },
        );
        tagged(
            &root.join("b.wav"),
            TestTags {
                title: Some("B"),
                genre: Some("  "),
                ..Default::default()
            },
        );
        write_wav(&root.join("c.wav"), 0.2, 440.0);

        let lib = scan(root, None, |_, _| {});
        let genre = |title: &str| {
            lib.tracks
                .iter()
                .find(|t| t.meta.title == title)
                .unwrap()
                .meta
                .genre
                .clone()
        };
        assert_eq!(
            (genre("A"), genre("B"), genre("c")),
            (Some("Piano".to_string()), None, None)
        );
    }

    #[test]
    fn project_music_dir_is_music_next_to_the_workspace_manifest() {
        let dir = project_music_dir();
        assert_eq!(dir.file_name().unwrap(), "music");
        let manifest = fs::read_to_string(dir.parent().unwrap().join("Cargo.toml")).unwrap();
        assert!(manifest.contains("[workspace]"));
    }

    #[test]
    fn missing_root_gives_empty_library() {
        let lib = scan(Path::new("Z:/definitely/missing"), None, |_, _| {});
        assert!(lib.tracks.is_empty());
    }

    #[test]
    fn unicode_paths_and_tags() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        tagged(
            &root.join("가수/노래 1.wav"),
            TestTags {
                title: Some("사랑해"),
                ..Default::default()
            },
        );
        write_wav(&root.join("한글 파일.wav"), 0.2, 440.0);

        let lib = scan(root, None, |_, _| {});
        assert!(lib.tracks.iter().any(|t| t.meta.title == "사랑해" && t.folder == "가수"));
        assert!(lib.tracks.iter().any(|t| t.meta.title == "한글 파일"));
    }

    #[test]
    fn unreadable_file_listed_with_stem() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("broken.mp3"), b"not audio").unwrap();
        let lib = scan(dir.path(), None, |_, _| {});
        let t = &lib.tracks[0];
        assert_eq!((t.meta.title.as_str(), t.meta.duration_ms), ("broken", None));
    }
}
