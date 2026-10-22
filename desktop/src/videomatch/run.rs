//! Suggesting the song a YouTube video belongs to: the candidates by name
//! (names.rs), then their sound compared with the video's audio. Songs'
//! fingerprints are cached by file; a matched video's own audio fingerprint
//! (and its thumbnail) is kept, since the audio goes to the Recycle Bin, so
//! an unmatched video can be compared again.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

use music_core::fingerprint::{self, Fingerprint, Verdict};
use music_core::{Library, Track, TrackId};
use percent_encoding::percent_decode_str;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::http::Response;
use tauri::http::header::{CACHE_CONTROL, CONTENT_TYPE};

use super::links::{Link, path_key};
use super::names::{VideoInfo, candidates};
use crate::youtube::jobs::youtube_id;

/// What the dialog stops a superseded run's suggestion with.
pub const STOPPED: &str = "stopped";
const VIDEO_EXTENSIONS: &[&str] = &["webm", "mp4"];
/// The folder YouTube downloads go into, inside the music folder.
const YOUTUBE_FOLDER: &str = "YouTube";

/// A YouTube video Match videos can offer.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoDto {
    pub video: String,
    pub title: String,
    /// Its YouTube download (the thumbnail is its cover); `None` once matched and unmatched.
    pub track_id: Option<TrackId>,
    /// The kept thumbnail (`artwork://localhost/video-thumb/<key>`), for a video without its download.
    pub thumb: Option<String>,
    pub duration_ms: Option<u64>,
}

/// The song suggested for a video.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub song_id: Option<TrackId>,
    /// "same" | "other" | "none".
    pub verdict: &'static str,
    /// For the same recording: the video's time at the song's start.
    pub offset_ms: Option<i64>,
    /// The library generation `song_id` belongs to (set by the commands).
    pub generation: u64,
}

impl Suggestion {
    fn of(song_id: Option<TrackId>, verdict: Verdict) -> Suggestion {
        let (verdict, offset_ms) = match verdict {
            Verdict::Same { offset_ms } => ("same", Some(offset_ms)),
            Verdict::Other { .. } => ("other", None),
            Verdict::None => ("none", None),
        };
        Suggestion { song_id, verdict, offset_ms, generation: 0 }
    }
}

/// A matched video, for the dialog's Matched list.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkDto {
    /// The song it plays on, in the loaded library.
    pub song_id: Option<TrackId>,
    pub video: String,
    pub title: String,
    pub thumb: Option<String>,
}

/// What Settings and the dialog show: the videos to match and the matched ones.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VideoMatchSummary {
    pub videos: Vec<VideoDto>,
    pub links: Vec<LinkDto>,
    /// The library generation the links' song ids belong to (set by the command).
    pub generation: u64,
}

pub struct VideoMatcher {
    /// The fingerprint cache; kept fingerprints and thumbnails in `kept/`.
    dir: PathBuf,
    run: AtomicU64,
}

fn sha_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// (modification time in ms, size) of a file.
fn stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64;
    Some((modified, meta.len()))
}

/// Whether `path` is a song's video: `<stem>.video.webm|mp4`.
fn is_video(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    VIDEO_EXTENSIONS.iter().any(|e| name.ends_with(&format!(".video.{e}")))
}

/// The videos under `dir`, at any depth.
fn video_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            video_files(&path, out);
        } else if is_video(&path) {
            out.push(path);
        }
    }
}

/// A title without its trailing ` [<id>]` (and a video file's `.video`).
fn title_of(stem: &str) -> String {
    let stem = stem.strip_suffix(".video").unwrap_or(stem);
    match stem.rfind(" [") {
        Some(at) if stem.ends_with(']') && youtube_id(Path::new(&format!("{stem}.x"))).is_some() => stem[..at].to_string(),
        _ => stem.to_string(),
    }
}

fn channel_of(video: &Path) -> String {
    video.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The YouTube download whose video (beside it) is `video`.
pub(crate) fn download_of<'a>(library: &'a Library, video: &Path) -> Option<&'a Track> {
    let key = path_key(video);
    library
        .tracks
        .iter()
        .find(|t| youtube_id(&t.path).is_some() && t.video.as_deref().is_some_and(|v| path_key(v) == key))
}

impl VideoMatcher {
    pub fn new(dir: PathBuf) -> VideoMatcher {
        VideoMatcher { dir, run: AtomicU64::new(0) }
    }

    /// Start a run of suggestions; those of earlier runs stop.
    pub fn new_run(&self) -> u64 {
        self.run.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub(crate) fn cache_file(&self, song: &Path) -> PathBuf {
        self.dir.join(format!("{}.fp", sha_hex(&path_key(song))))
    }

    /// The key a video's kept fingerprint and thumbnail go by.
    pub fn kept_key(video: &Path) -> String {
        sha_hex(&path_key(video))
    }

    pub(crate) fn kept_file(&self, video: &Path, extension: &str) -> PathBuf {
        self.dir.join("kept").join(format!("{}.{extension}", Self::kept_key(video)))
    }

    /// `path`'s fingerprint, from the cache while the file is unchanged.
    pub fn fingerprint(&self, path: &Path) -> Result<Fingerprint, String> {
        let file = self.cache_file(path);
        let now = stamp(path).ok_or_else(|| format!("{} is gone", path.display()))?;
        if let Ok(bytes) = fs::read(&file)
            && bytes.len() >= 16
            && bytes[..8] == now.0.to_le_bytes()
            && bytes[8..16] == now.1.to_le_bytes()
            && let Some(cached) = Fingerprint::from_bytes(&bytes[16..])
        {
            return Ok(cached);
        }
        let fresh = fingerprint::from_file(path)?;
        let mut bytes = now.0.to_le_bytes().to_vec();
        bytes.extend_from_slice(&now.1.to_le_bytes());
        bytes.extend(fresh.to_bytes());
        // Best effort: the next run decodes the song again.
        let _ = fs::create_dir_all(&self.dir).and_then(|()| fs::write(&file, bytes));
        Ok(fresh)
    }

    fn kept_fingerprint(&self, video: &Path) -> Option<Fingerprint> {
        Fingerprint::from_bytes(&fs::read(self.kept_file(video, "fp")).ok()?)
    }

    /// The video's audio: its YouTube download's, else the one kept when it was matched.
    fn video_fingerprint(&self, library: &Library, video: &Path) -> Result<Fingerprint, String> {
        match download_of(library, video) {
            Some(track) => self.fingerprint(&track.path),
            None => self.kept_fingerprint(video).ok_or_else(|| "This video's sound is gone".to_string()),
        }
    }

    fn video_info(&self, library: &Library, video: &Path) -> VideoInfo {
        let stem = video.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let (title, duration_ms) = match download_of(library, video) {
            Some(track) => (title_of(&track.meta.title), track.meta.duration_ms),
            None => (title_of(&stem), self.kept_fingerprint(video).map(|f| f.duration_ms())),
        };
        VideoInfo { title, channel: channel_of(video), duration_ms }
    }

    /// The video's title, for the dialog and reports.
    pub fn title(&self, library: &Library, video: &Path) -> String {
        self.video_info(library, video).title
    }

    /// The videos to offer: YouTube downloads with their video beside them,
    /// and videos whose download went (matched, then unmatched) with a kept
    /// fingerprint; not linked ones. Kept files of vanished videos are removed.
    pub fn videos(&self, library: &Library, links: &[Link]) -> Vec<VideoDto> {
        let linked: HashSet<String> = links.iter().map(|l| path_key(&l.video)).collect();
        self.tidy();
        let mut files = Vec::new();
        // No library yet (the first scan is on): no videos, not the current folder's.
        if !library.root.as_os_str().is_empty() {
            video_files(&library.root.join(YOUTUBE_FOLDER), &mut files);
        }
        files
            .iter()
            .filter(|video| !linked.contains(&path_key(video)))
            .filter_map(|video| {
                let info = self.video_info(library, video);
                let dto = |track_id, thumb| VideoDto {
                    video: video.display().to_string(),
                    title: info.title.clone(),
                    track_id,
                    thumb,
                    duration_ms: info.duration_ms,
                };
                match download_of(library, video) {
                    Some(track) => Some(dto(Some(track.id), None)),
                    None if self.kept_file(video, "fp").is_file() => {
                        let thumb = self.thumb(&Self::kept_key(video)).map(|_| Self::kept_key(video));
                        Some(dto(None, thumb))
                    }
                    None => None,
                }
            })
            .collect()
    }

    /// Remove the kept files of videos that are gone: their folder is there
    /// but they aren't (an unplugged drive or another music folder keeps them).
    fn tidy(&self) {
        let Ok(entries) = fs::read_dir(self.dir.join("kept")) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "video") {
                continue;
            }
            let Ok(video) = fs::read_to_string(&path).map(PathBuf::from) else { continue };
            if video.parent().is_some_and(Path::is_dir) && !video.exists() {
                self.unkeep(&video);
            }
        }
    }

    /// The videos to match, and the links whose song and video are there.
    pub fn summary(&self, library: &Library, links: &[Link]) -> VideoMatchSummary {
        let videos = self.videos(library, links);
        let links = links
            .iter()
            .filter(|l| l.video.is_file())
            .filter_map(|l| {
                let key = path_key(&l.song);
                let song_id = library.tracks.iter().find(|t| path_key(&t.path) == key)?.id;
                let thumb = Some(Self::kept_key(&l.video)).filter(|k| self.thumb(k).is_some());
                Some(LinkDto { song_id: Some(song_id), video: l.video.display().to_string(), title: self.title(library, &l.video), thumb })
            })
            .collect();
        VideoMatchSummary { videos, links, generation: 0 }
    }

    /// The song `video` most likely belongs to: candidates by name, compared
    /// by sound until one is the same recording, else the best other version.
    pub fn suggest(&self, library: &Library, links: &[Link], video: &Path, run: u64) -> Result<Suggestion, String> {
        let current = || self.run.load(Ordering::SeqCst) == run;
        if !current() {
            return Err(STOPPED.into());
        }
        let heard = self.video_fingerprint(library, video)?;
        let taken: HashSet<PathBuf> = links.iter().map(|l| l.song.clone()).collect();
        let mut best_other: Option<(u16, TrackId)> = None;
        for candidate in candidates(library, &self.video_info(library, video), &taken) {
            if !current() {
                return Err(STOPPED.into());
            }
            let Some(track) = library.get(candidate.id) else { continue };
            // A song that can't be decoded just isn't this video's.
            let Ok(song) = self.fingerprint(&track.path) else { continue };
            match fingerprint::compare(&heard, &song) {
                same @ Verdict::Same { .. } => return Ok(Suggestion::of(Some(track.id), same)),
                Verdict::Other { score } if best_other.is_none_or(|(top, _)| score > top) => {
                    best_other = Some((score, track.id));
                }
                _ => {}
            }
        }
        Ok(match best_other {
            Some((score, id)) => Suggestion::of(Some(id), Verdict::Other { score }),
            None => Suggestion::of(None, Verdict::None),
        })
    }

    /// The verdict for a song the person chose for `video`.
    pub fn compare_one(&self, library: &Library, video: &Path, song: TrackId) -> Result<Suggestion, String> {
        let heard = self.video_fingerprint(library, video)?;
        let track = library.get(song).ok_or("The library changed; run Match videos again")?;
        Ok(Suggestion::of(Some(song), fingerprint::compare(&heard, &self.fingerprint(&track.path)?)))
    }

    /// Before `audio` (the video's download) goes: keep its fingerprint and cover for `video`.
    pub fn keep(&self, video: &Path, audio: &Path) -> Result<(), String> {
        let heard = self.fingerprint(audio)?;
        let save = || -> std::io::Result<()> {
            fs::create_dir_all(self.dir.join("kept"))?;
            fs::write(self.kept_file(video, "fp"), heard.to_bytes())?;
            // Whose they are, so they're removed only once that video is gone.
            fs::write(self.kept_file(video, "video"), video.to_string_lossy().as_bytes())?;
            if let Some(cover) = music_core::find_cover(audio) {
                let extension = if cover.mime == "image/png" { "png" } else { "jpg" };
                fs::write(self.kept_file(video, extension), cover.data)?;
            }
            Ok(())
        };
        save().map_err(|e| format!("Couldn't keep the video's sound: {e}"))
    }

    /// Forget what [`VideoMatcher::keep`] kept for `video`.
    pub fn unkeep(&self, video: &Path) {
        for extension in ["fp", "jpg", "png", "video"] {
            let _ = fs::remove_file(self.kept_file(video, extension));
        }
    }

    /// A kept thumbnail and its type, by key (64 hex digits).
    pub fn thumb(&self, key: &str) -> Option<(Vec<u8>, &'static str)> {
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let kept = self.dir.join("kept");
        [("jpg", "image/jpeg"), ("png", "image/png")]
            .into_iter()
            .find_map(|(extension, mime)| fs::read(kept.join(format!("{key}.{extension}"))).ok().map(|data| (data, mime)))
    }
}

/// Serve `artwork://localhost/video-thumb/<key>`: a kept thumbnail, or 404.
/// The interface's address encodes the slash, so the path is decoded first.
pub fn thumb_response(matcher: &VideoMatcher, request_path: &str) -> Option<Response<Vec<u8>>> {
    let path = percent_decode_str(request_path).decode_utf8().ok()?;
    let key = path.strip_prefix("/video-thumb/")?;
    Some(match matcher.thumb(key) {
        Some((data, mime)) => Response::builder()
            .header(CONTENT_TYPE, mime)
            .header(CACHE_CONTROL, "no-cache")
            .body(data)
            .expect("static response parts are valid"),
        None => Response::builder().status(404).body(Vec::new()).expect("static response parts are valid"),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use music_core::scan;
    use music_core::testutil::write_pcm_wav;

    use super::*;

    const RATE: u32 = 11_025;

    /// `count` three-note chords from a fixed pseudo-random sequence (the same
    /// seed is the same music), each 0.4–1.2 s long.
    pub(crate) fn chords(seed: u64, count: usize) -> Vec<f32> {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = move || {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) as f32 / (1u64 << 31) as f32
        };
        let mut out = Vec::new();
        for _ in 0..count {
            let length = ((0.4 + next() * 0.8) * RATE as f32) as usize;
            let pitches: Vec<f32> =
                (0..3).map(|_| 440.0 * 2f32.powf((48.0 + (next() * 37.0).floor() - 69.0) / 12.0)).collect();
            let start = out.len();
            for i in 0..length {
                let t = (start + i) as f32 / RATE as f32;
                out.push(pitches.iter().map(|f| (t * f * std::f32::consts::TAU).sin() * 0.2).sum());
            }
        }
        out
    }

    pub(crate) fn write_samples(path: &Path, samples: &[f32]) {
        let pcm: Vec<i32> = samples.iter().map(|s| (s * i16::MAX as f32) as i32).collect();
        write_pcm_wav(path, RATE, 1, 16, &pcm);
    }

    /// A YouTube download of song `seed` with a 3 s intro, and its video.
    pub(crate) fn youtube_download(root: &Path, seed: u64) -> (PathBuf, PathBuf) {
        let audio = root.join("YouTube/Chan/Song [aaaaaaaaaaa].wav");
        let mut samples = chords(99, 8)[..3 * RATE as usize].to_vec();
        samples.extend(chords(seed, 80));
        write_samples(&audio, &samples);
        let video = root.join("YouTube/Chan/Song [aaaaaaaaaaa].video.webm");
        fs::write(&video, b"webm").unwrap();
        (audio, video)
    }

    fn matcher(dir: &Path) -> VideoMatcher {
        VideoMatcher::new(dir.join("fingerprints"))
    }

    fn id_of(library: &Library, name: &str) -> TrackId {
        library.tracks.iter().find(|t| t.path.ends_with(name)).unwrap().id
    }

    #[test]
    fn the_same_recording_is_found_among_other_songs() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("music");
        let (_, video) = youtube_download(&root, 1);
        write_samples(&root.join("Album/one.wav"), &chords(2, 80));
        write_samples(&root.join("Album/two.wav"), &chords(1, 80));
        write_samples(&root.join("Album/three.wav"), &chords(3, 80));
        let library = scan(&root, None, |_, _| {});
        let m = matcher(dir.path());
        let run = m.new_run();
        let found = m.suggest(&library, &[], &video, run).unwrap();
        assert_eq!(found.song_id, Some(id_of(&library, "two.wav")));
        assert_eq!(found.verdict, "same");
        assert!((found.offset_ms.unwrap() - 3000).abs() <= 100, "{found:?}");
    }

    /// A real library, for checking by hand: every video in `VM_ROOT` (a
    /// music folder) and the song suggested for it. Fingerprints go to `VM_CACHE`.
    #[test]
    #[ignore]
    fn real_library() {
        let root = PathBuf::from(std::env::var("VM_ROOT").unwrap());
        let library = scan(&root, None, |_, _| {});
        let m = VideoMatcher::new(PathBuf::from(std::env::var("VM_CACHE").unwrap()));
        let run = m.new_run();
        for video in m.videos(&library, &[]) {
            let started = std::time::Instant::now();
            let found = m.suggest(&library, &[], Path::new(&video.video), run).unwrap();
            let song = found.song_id.and_then(|id| library.get(id)).map(|t| t.path.display().to_string());
            println!("{}\n  -> {song:?} {} {:?} ({:.1} s)", video.title, found.verdict, found.offset_ms, started.elapsed().as_secs_f32());
        }
    }

    #[test]
    fn a_superseded_run_stops() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("music");
        let (_, video) = youtube_download(&root, 1);
        write_samples(&root.join("Album/two.wav"), &chords(1, 80));
        let library = scan(&root, None, |_, _| {});
        let m = matcher(dir.path());
        let old = m.new_run();
        m.new_run();
        assert_eq!(m.suggest(&library, &[], &video, old), Err("stopped".to_string()));
    }

    #[test]
    fn nothing_alike_is_no_match_and_choosing_a_song_compares_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("music");
        let (_, video) = youtube_download(&root, 1);
        write_samples(&root.join("Album/one.wav"), &chords(2, 80));
        let library = scan(&root, None, |_, _| {});
        let m = matcher(dir.path());
        let found = m.suggest(&library, &[], &video, m.new_run()).unwrap();
        assert_eq!((found.song_id, found.verdict, found.offset_ms), (None, "none", None));
        let chosen = m.compare_one(&library, &video, id_of(&library, "one.wav")).unwrap();
        assert_eq!(chosen.verdict, "none");
        assert_eq!(chosen.song_id, Some(id_of(&library, "one.wav")));
    }

    #[test]
    fn fingerprints_are_cached_until_the_file_changes() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("a.wav");
        write_samples(&song, &chords(1, 20));
        let m = matcher(dir.path());
        let first = m.fingerprint(&song).unwrap();
        let cached = fs::read(m.cache_file(&song)).unwrap();
        assert_eq!(Fingerprint::from_bytes(&cached[16..]), Some(first.clone()));
        write_samples(&song, &chords(2, 30));
        assert_ne!(m.fingerprint(&song).unwrap(), first);
    }

    #[test]
    fn an_unmatched_video_is_listed_only_with_its_kept_fingerprint() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("music");
        let (audio, video) = youtube_download(&root, 1);
        let m = matcher(dir.path());
        let library = scan(&root, None, |_, _| {});
        let listed = m.videos(&library, &[]);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].title, "Song");
        assert_eq!(listed[0].track_id, Some(0));

        // Matched: the audio goes, so the video has no song beside it.
        m.keep(&video, &audio).unwrap();
        let elsewhere = dir.path().join("recycled.wav");
        fs::rename(&audio, &elsewhere).unwrap();
        let library = scan(&root, None, |_, _| {});
        let listed = m.videos(&library, &[]);
        assert_eq!(listed.len(), 1, "listed again from its kept fingerprint");
        assert_eq!(listed[0].track_id, None);
        assert!(listed[0].duration_ms.unwrap() > 40_000);
        let link = Link { song: elsewhere.clone(), video: video.clone(), offset_ms: 0 };
        assert!(m.videos(&library, &[link]).is_empty(), "a linked video isn't offered");

        // Without its kept fingerprint it isn't listed; a vanished video's kept files go.
        m.unkeep(&video);
        assert!(m.videos(&library, &[]).is_empty());
        m.keep(&video, &elsewhere).unwrap();
        fs::remove_file(&video).unwrap();
        assert!(m.videos(&library, &[]).is_empty());
        assert!(!m.kept_file(&video, "fp").exists());
    }

    #[test]
    fn the_summary_lists_the_videos_and_the_links_with_their_songs() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("music");
        let (_, video) = youtube_download(&root, 1);
        write_samples(&root.join("Album/two.wav"), &chords(1, 20));
        let other = root.join("YouTube/Chan/Other [bbbbbbbbbbb].video.mp4");
        fs::write(&other, b"mp4").unwrap();
        let mut library = scan(&root, None, |_, _| {});
        let link = Link { song: root.join("Album/two.wav"), video: other.clone(), offset_ms: 0 };
        crate::videomatch::links::apply(&mut library, std::slice::from_ref(&link));
        let m = matcher(dir.path());
        let summary = m.summary(&library, &[link]);
        assert_eq!(summary.videos.len(), 1);
        assert_eq!(path_key(Path::new(&summary.videos[0].video)), path_key(&video));
        assert_eq!(summary.links.len(), 1);
        assert_eq!(summary.links[0].song_id, Some(id_of(&library, "two.wav")));
        assert_eq!(summary.links[0].title, "Other");
        assert_eq!(summary.links[0].thumb, None);
    }

    #[test]
    fn a_kept_thumbnail_is_served_at_video_thumb() {
        let dir = tempfile::tempdir().unwrap();
        let m = matcher(dir.path());
        let video = dir.path().join("v.video.mp4");
        let key = VideoMatcher::kept_key(&video);
        fs::create_dir_all(dir.path().join("fingerprints/kept")).unwrap();
        fs::write(m.kept_file(&video, "jpg"), b"jpeg").unwrap();
        let found = thumb_response(&m, &format!("/video-thumb/{key}")).unwrap();
        assert_eq!(found.status(), 200);
        assert_eq!(found.headers()["content-type"], "image/jpeg");
        assert_eq!(found.body(), b"jpeg");
        // The interface's address encodes the slash (convertFileSrc).
        assert_eq!(thumb_response(&m, &format!("/video-thumb%2F{key}")).unwrap().status(), 200);
        assert_eq!(thumb_response(&m, &format!("/video-thumb/{}", "0".repeat(64))).unwrap().status(), 404);
        assert!(thumb_response(&m, "/artist/x").is_none());
    }

    #[test]
    fn kept_files_survive_while_their_video_exists_whatever_library_is_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("music");
        let (audio, video) = youtube_download(&root, 1);
        let m = matcher(dir.path());
        m.keep(&video, &audio).unwrap();
        // Settings opened while the library loads, or another folder is shown.
        m.videos(&Library::default(), &[]);
        let elsewhere = dir.path().join("other");
        fs::create_dir_all(elsewhere.join("YouTube")).unwrap();
        m.videos(&scan(&elsewhere, None, |_, _| {}), &[]);
        assert!(m.kept_file(&video, "fp").exists());
        // Its folder there but the video gone: its kept files go.
        fs::remove_file(&video).unwrap();
        m.videos(&Library::default(), &[]);
        assert!(!m.kept_file(&video, "fp").exists());
    }

    #[test]
    fn thumbnails_are_served_only_for_kept_keys() {
        let dir = tempfile::tempdir().unwrap();
        let m = matcher(dir.path());
        assert_eq!(m.thumb(&"0".repeat(64)), None);
        assert_eq!(m.thumb("../../secret"), None);
    }
}
