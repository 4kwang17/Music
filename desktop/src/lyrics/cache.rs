//! Found lyrics, remembered between launches in `lyrics-cache.json`.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use music_core::lyrics::Lyrics;
use serde::{Deserialize, Serialize};

use super::Source;

/// A song whose lookup found nothing is tried again after this long.
pub const RECHECK_NONE_MS: u64 = 30 * 24 * 60 * 60 * 1000;
const VERSION: u32 = 1;

/// What is known about one song's lyrics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// The file's modification time and size when it was checked.
    pub mtime_ms: u64,
    pub size: u64,
    pub lyrics: Lyrics,
    pub source: Option<Source>,
    /// Chosen by the person: never replaced automatically.
    pub pinned: bool,
    pub checked_at_ms: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct CacheFile {
    version: u32,
    entries: HashMap<PathBuf, Entry>,
}

pub struct LyricsCache {
    file: PathBuf,
    entries: HashMap<PathBuf, Entry>,
}

/// `(modification time in ms, size)` of the file at `path`.
pub fn file_stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((modified.as_millis() as u64, meta.len()))
}

impl LyricsCache {
    /// The cache stored at `file`; empty when it is missing or unreadable.
    pub fn load(file: &Path) -> LyricsCache {
        let entries = fs::read_to_string(file)
            .ok()
            .and_then(|text| serde_json::from_str::<CacheFile>(&text).ok())
            .filter(|cache| cache.version == VERSION)
            .map(|cache| cache.entries)
            .unwrap_or_default();
        LyricsCache { file: file.to_path_buf(), entries }
    }

    /// Write the cache (to a temporary file, then renamed over the old one).
    pub fn save(&self) -> io::Result<()> {
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir)?;
        }
        let cache = CacheFile { version: VERSION, entries: self.entries.clone() };
        let tmp = self.file.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string(&cache)?)?;
        fs::rename(&tmp, &self.file)
    }

    #[cfg(test)]
    pub fn get(&self, path: &Path) -> Option<&Entry> {
        self.entries.get(path)
    }

    #[cfg(test)]
    pub fn put(&mut self, path: PathBuf, entry: Entry) {
        self.entries.insert(path, entry);
    }

    /// The entry that still applies to the file as it is now: a pinned
    /// choice, or one checked against the same time and size.
    pub fn current(&self, path: &Path, stamp: Option<(u64, u64)>) -> Option<&Entry> {
        self.entries
            .get(path)
            .filter(|e| e.pinned || Some((e.mtime_ms, e.size)) == stamp)
    }

    /// Store `lyrics` for the file at `path` as it is now. A lookup (not
    /// `pinned`) never replaces the person's choice; returns whether it was stored.
    pub fn record(
        &mut self,
        path: &Path,
        lyrics: Lyrics,
        source: Option<Source>,
        now_ms: u64,
        pinned: bool,
    ) -> bool {
        if !pinned && self.entries.get(path).is_some_and(|e| e.pinned) {
            return false;
        }
        let (mtime_ms, size) = file_stamp(path).unwrap_or((0, 0));
        let entry = Entry { mtime_ms, size, lyrics, source, pinned, checked_at_ms: now_ms };
        self.entries.insert(path.to_path_buf(), entry);
        true
    }

    /// Whether the song was looked up with its current tags and nothing was
    /// found (and the person didn't choose that).
    pub fn tried_before(&self, path: &Path, stamp: Option<(u64, u64)>) -> bool {
        self.current(path, stamp).is_some_and(|e| !e.pinned && e.lyrics == Lyrics::None)
    }

    /// Whether the song should be looked up (again).
    pub fn needs_check(&self, path: &Path, stamp: Option<(u64, u64)>, now_ms: u64) -> bool {
        match self.current(path, stamp) {
            None => true,
            Some(e) if e.pinned => false,
            Some(e) if e.lyrics == Lyrics::None => {
                now_ms.saturating_sub(e.checked_at_ms) >= RECHECK_NONE_MS
            }
            Some(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const DAY_MS: u64 = 24 * 60 * 60 * 1000;

    fn entry(lyrics: Lyrics, stamp: (u64, u64), checked_at_ms: u64) -> Entry {
        Entry {
            mtime_ms: stamp.0,
            size: stamp.1,
            lyrics,
            source: None,
            pinned: false,
            checked_at_ms,
        }
    }

    fn plain() -> Lyrics {
        Lyrics::Plain { text: "la la".into() }
    }

    #[test]
    fn round_trips_and_survives_a_bad_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("lyrics-cache.json");
        let mut cache = LyricsCache::load(&file);
        let song = dir.path().join("a.flac");
        let stored = Entry { source: Some(Source::Lrclib(7)), ..entry(plain(), (1, 2), 3) };
        cache.put(song.clone(), stored.clone());
        cache.save().unwrap();
        assert_eq!(LyricsCache::load(&file).get(&song), Some(&stored));

        fs::write(&file, "not json").unwrap();
        assert_eq!(LyricsCache::load(&file).get(&song), None);
    }

    #[test]
    fn changed_file_needs_a_check() {
        let mut cache = LyricsCache::load(Path::new("Z:/none.json"));
        let song = PathBuf::from("a.flac");
        assert!(cache.needs_check(&song, Some((1, 2)), 0), "never checked");
        cache.put(song.clone(), entry(plain(), (1, 2), 0));
        assert!(!cache.needs_check(&song, Some((1, 2)), 0));
        assert!(cache.needs_check(&song, Some((5, 2)), 0), "edited");
        assert_eq!(cache.current(&song, Some((5, 2))), None);
        assert!(cache.current(&song, Some((1, 2))).is_some());
    }

    #[test]
    fn found_lyrics_are_not_rechecked() {
        let mut cache = LyricsCache::load(Path::new("Z:/none.json"));
        let song = PathBuf::from("a.flac");
        cache.put(song.clone(), entry(plain(), (1, 2), 0));
        assert!(!cache.needs_check(&song, Some((1, 2)), 400 * DAY_MS));
    }

    #[test]
    fn none_is_rechecked_after_30_days() {
        let mut cache = LyricsCache::load(Path::new("Z:/none.json"));
        let song = PathBuf::from("a.flac");
        cache.put(song.clone(), entry(Lyrics::None, (1, 2), DAY_MS));
        assert!(!cache.needs_check(&song, Some((1, 2)), 30 * DAY_MS - 1));
        assert!(cache.needs_check(&song, Some((1, 2)), 31 * DAY_MS));
    }

    #[test]
    fn record_keeps_a_pinned_choice() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("a.flac");
        fs::write(&song, b"abc").unwrap();
        let mut cache = LyricsCache::load(&dir.path().join("c.json"));
        assert!(cache.record(&song, plain(), Some(Source::Lrclib(1)), 5, false));
        let entry = cache.get(&song).unwrap().clone();
        assert_eq!((entry.size, entry.checked_at_ms, entry.pinned), (3, 5, false));
        assert!(cache.record(&song, Lyrics::None, None, 6, true), "a choice replaces anything");
        assert!(!cache.record(&song, plain(), None, 7, false), "a lookup never replaces a choice");
        let kept = cache.get(&song).map(|e| (e.lyrics.clone(), e.pinned));
        assert_eq!(kept, Some((Lyrics::None, true)));
    }

    #[test]
    fn pinned_choice_survives_a_changed_file() {
        let mut cache = LyricsCache::load(Path::new("Z:/none.json"));
        let song = PathBuf::from("a.flac");
        cache.put(song.clone(), Entry { pinned: true, ..entry(Lyrics::None, (1, 2), 0) });
        assert!(!cache.needs_check(&song, Some((9, 9)), 400 * DAY_MS));
        assert_eq!(cache.current(&song, Some((9, 9))).map(|e| e.pinned), Some(true));
    }

    #[test]
    fn file_stamp_reads_time_and_size() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("a.flac");
        fs::write(&song, b"12345").unwrap();
        let (mtime, size) = file_stamp(&song).unwrap();
        assert_eq!(size, 5);
        assert!(mtime > 0);
        assert_eq!(file_stamp(&dir.path().join("missing")), None);
    }
}
