//! Found lyrics, remembered between launches in `lyrics-cache.json`.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use music_core::lyrics::{LyricLine, Lyrics};
use serde::{Deserialize, Serialize};

use super::Source;
use super::sidecar::{self, Sidecars};
use std::sync::Arc;
use super::find::Tried;

/// A song whose lookup found nothing is tried again after this long.
pub const RECHECK_NONE_MS: u64 = 30 * 24 * 60 * 60 * 1000;
const VERSION: u32 = 1;
/// The lookup that wrote an entry; "none" found by an older one is looked up
/// again once (it tries fewer names).
pub const FINDER_VERSION: u32 = 3;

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
    /// The lookup version (FINDER_VERSION) that wrote it; 0 before versions.
    #[serde(default)]
    pub finder: u32,
    /// The time and size of a `.lrc` beside the song that isn't the app's, when recorded.
    #[serde(default)]
    pub lrc: Option<(u64, u64)>,
    /// What Shazam heard the song as (or that it heard nothing), when asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recognized: Option<Recognition>,
    /// Whether timing its plain lyrics on this PC was tried, and worked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timing: Option<TimingTry>,
}

/// A try at timing a song's plain lyrics on this PC.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimingTry {
    pub ok: bool,
    pub at_ms: u64,
}

/// A song recognized from its audio: the name its lyrics were looked up
/// under, or none when it wasn't recognized; and whether its synced lyrics
/// were fitted to the file's timing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recognition {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub at_ms: u64,
    pub fitted: bool,
    /// Whether the lyrics stored are the ones found under this name (not
    /// chosen or found by the tags since): only then is it credited.
    #[serde(default)]
    pub credited: bool,
}

/// A song recognized as nothing, or as a song without lyrics, is tried again after this long.
const RECOGNIZE_AGAIN_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// The file: each entry read on its own, so one this version doesn't know
/// (written by a newer app) is kept as it is instead of failing the rest.
#[derive(Default, Serialize, Deserialize)]
struct CacheFile {
    version: u32,
    entries: HashMap<PathBuf, serde_json::Value>,
}

pub struct LyricsCache {
    file: PathBuf,
    entries: HashMap<PathBuf, Entry>,
    /// Entries this version can't read (a newer app's), written back as they were.
    foreign: HashMap<PathBuf, serde_json::Value>,
    /// Whether lookups ask NetEase (its switch); what they owe it depends on that.
    netease: bool,
    /// The app's `.lrc` files, kept in step with every record.
    sidecars: Option<Arc<Sidecars>>,
}

/// The lookup version whose LRCLIB part is the current one; a "none" or plain
/// entry at this version still owes NetEase its check.
const LRCLIB_DONE: u32 = 2;

/// `(modification time in ms, size)` of the file at `path`.
pub fn file_stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((modified.as_millis() as u64, meta.len()))
}

impl LyricsCache {
    /// The cache stored at `file`; empty when it is missing or unreadable.
    /// A file that can't be read (damaged, or from a newer version) is set
    /// aside as `<name>.unreadable-<time>.json` first, never written over.
    pub fn load(file: &Path) -> LyricsCache {
        let read = fs::read_to_string(file).ok();
        let parsed = read.as_deref().and_then(|text| serde_json::from_str::<CacheFile>(text).ok()).filter(|c| c.version == VERSION);
        if read.is_some() && parsed.is_none() {
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
            let aside = file.with_extension(format!("unreadable-{stamp}.json"));
            eprintln!("lyrics cache {} can't be read; kept as {}", file.display(), aside.display());
            let _ = fs::rename(file, &aside);
        }
        let (mut entries, mut foreign) = (HashMap::new(), HashMap::new());
        for (path, value) in parsed.map(|c| c.entries).unwrap_or_default() {
            match serde_json::from_value::<Entry>(value.clone()) {
                Ok(entry) => {
                    entries.insert(path, entry);
                }
                Err(_) => {
                    foreign.insert(path, value);
                }
            }
        }
        LyricsCache { file: file.to_path_buf(), entries, foreign, netease: true, sidecars: None }
    }

    /// Write the cache (to a temporary file, then renamed over the old one).
    pub fn save(&self) -> io::Result<()> {
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut entries: HashMap<PathBuf, serde_json::Value> =
            self.foreign.iter().filter(|(p, _)| !self.entries.contains_key(*p)).map(|(p, v)| (p.clone(), v.clone())).collect();
        for (path, entry) in &self.entries {
            entries.insert(path.clone(), serde_json::to_value(entry)?);
        }
        let cache = CacheFile { version: VERSION, entries };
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
        // What Shazam heard stays while the file does; a lookup under the tag
        // names that finds nothing leaves the recognized song's lyrics alone.
        let same_file = self.entries.get(path).filter(|e| (e.mtime_ms, e.size) == (mtime_ms, size));
        let recognized = same_file.and_then(|e| e.recognized.clone()).map(|r| Recognition { credited: false, ..r });
        // A try at timing stays while the words do (a recheck finding them again).
        let timing = same_file.filter(|e| e.lyrics == lyrics).and_then(|e| e.timing.clone());
        let keeps = !pinned && lyrics == Lyrics::None && same_file.is_some_and(|e| e.lyrics != Lyrics::None && recognized_name(e));
        if keeps {
            // Checked all the same: not looked up again until a recheck is due.
            let lrc = sidecar::foreign_stamp(path);
            if let Some(e) = self.entries.get_mut(path) {
                e.lrc = lrc;
                e.checked_at_ms = now_ms;
            }
            return false;
        }
        // Without NetEase the lookup was the LRCLIB one only: NetEase is still owed.
        let finder = if self.netease { FINDER_VERSION } else { LRCLIB_DONE };
        let lrc = sidecar::foreign_stamp(path);
        if let Some(sidecars) = &self.sidecars {
            sidecars.on_record(path, &lyrics);
        }
        let entry = Entry { mtime_ms, size, lyrics, source, pinned, checked_at_ms: now_ms, finder, lrc, recognized, timing };
        self.entries.insert(path.to_path_buf(), entry);
        true
    }

    /// Whether the song's plain lyrics are waiting to be timed on this PC:
    /// found anywhere (or the person's own), and not tried with these words.
    pub fn needs_timing(&self, path: &Path, stamp: Option<(u64, u64)>) -> bool {
        self.current(path, stamp).is_some_and(waits_for_timing)
    }

    /// `needs_timing` without looking at the file (a first, cheap look).
    pub fn may_need_timing(&self, path: &Path) -> bool {
        self.entries.get(path).is_some_and(waits_for_timing)
    }

    /// The song's plain lyrics `timed` on this PC: synced from now on (the
    /// person's own stay theirs, pinned). Only while the entry still holds
    /// those words for the file as it is: lyrics chosen meanwhile stay.
    pub fn record_timed(&mut self, path: &Path, stamp: Option<(u64, u64)>, timed: &Lyrics, lines: Vec<LyricLine>, now_ms: u64) -> bool {
        let unchanged = |e: &&mut Entry| (e.pinned || Some((e.mtime_ms, e.size)) == stamp) && e.lyrics == *timed;
        let Some(entry) = self.entries.get_mut(path).filter(unchanged) else { return false };
        entry.lyrics = Lyrics::Synced { lines };
        entry.source = Some(Source::Timed);
        entry.checked_at_ms = now_ms;
        entry.timing = Some(TimingTry { ok: true, at_ms: now_ms });
        if let Some(sidecars) = &self.sidecars {
            sidecars.on_record(path, &entry.lyrics);
        }
        true
    }

    /// Timing the song's plain lyrics wasn't sure enough: they stay plain.
    pub fn mark_timing_failed(&mut self, path: &Path, now_ms: u64) -> bool {
        self.entries.get_mut(path).map(|e| e.timing = Some(TimingTry { ok: false, at_ms: now_ms })).is_some()
    }

    /// Songs timed on this PC, of those that are or were plain (and could be
    /// timed), and how many of those are still waiting.
    pub fn timing_counts(&self, paths: &[PathBuf]) -> (usize, usize, usize) {
        let entries = paths.iter().filter_map(|p| self.entries.get(p));
        entries.fold((0, 0, 0), |(timed, all, left), e| {
            let is_timed = e.source == Some(Source::Timed);
            let plain = matches!(e.lyrics, Lyrics::Plain { .. }) && (!e.pinned || e.source == Some(Source::Own));
            (timed + usize::from(is_timed), all + usize::from(is_timed || plain), left + usize::from(waits_for_timing(e)))
        })
    }

    /// Store the lyrics found under the name Shazam heard the song as.
    pub fn record_recognized(&mut self, path: &Path, lyrics: Lyrics, source: Option<Source>, heard: Recognition, now_ms: u64) -> bool {
        if !self.record(path, lyrics, source, now_ms, false) {
            return false;
        }
        self.mark_recognized(path, heard)
    }

    /// Note what Shazam heard the song as (nothing, or a song without lyrics).
    pub fn mark_recognized(&mut self, path: &Path, heard: Recognition) -> bool {
        self.entries.get_mut(path).map(|e| e.recognized = Some(heard)).is_some()
    }

    /// Whether to ask Shazam what the song is: a lookup found no lyrics, the
    /// person didn't choose that, and it wasn't asked within 30 days.
    pub fn to_recognize(&self, path: &Path, stamp: Option<(u64, u64)>, now_ms: u64) -> bool {
        self.current(path, stamp).is_some_and(|e| {
            !e.pinned
                && e.lyrics == Lyrics::None
                && e.recognized.as_ref().is_none_or(|r| now_ms.saturating_sub(r.at_ms) >= RECOGNIZE_AGAIN_MS)
        })
    }

    /// What Shazam heard the song as, for the file as it is now.
    pub fn recognized(&self, path: &Path, stamp: Option<(u64, u64)>) -> Option<&Recognition> {
        self.current(path, stamp).and_then(|e| e.recognized.as_ref())
    }

    /// Songs Shazam named, and songs it was asked about, of these.
    pub fn recognized_counts(&self, paths: &[PathBuf]) -> (usize, usize) {
        let marks = paths.iter().filter_map(|p| self.entries.get(p).and_then(|e| e.recognized.as_ref()));
        marks.fold((0, 0), |(named, asked), r| (named + usize::from(r.title.is_some()), asked + 1))
    }

    /// Look a "none" song up again (not one the person chose, and not one
    /// already waiting for a check); it keeps showing no lyrics meanwhile.
    pub fn put_back(&mut self, path: &Path, stamp: Option<(u64, u64)>, now_ms: u64) -> bool {
        if !self.tried_before(path, stamp) || self.needs_check(path, stamp, now_ms) {
            return false;
        }
        // As if an older lookup wrote it: looked up again, skipping what was tried.
        self.entries.get_mut(path).map(|e| e.finder = 0).is_some()
    }

    /// Whether the song was looked up with its current tags and nothing was
    /// found (and the person didn't choose that).
    pub fn tried_before(&self, path: &Path, stamp: Option<(u64, u64)>) -> bool {
        self.current(path, stamp).is_some_and(|e| !e.pinned && e.lyrics == Lyrics::None)
    }

    /// How much of the lookup the song still needs (find.rs `Tried`).
    pub fn tried(&self, path: &Path, stamp: Option<(u64, u64)>) -> Tried {
        match self.current(path, stamp) {
            // Plain lyrics LRCLIB found (by any version): only NetEase is left to ask.
            Some(e) if is_lrclib_plain(e) => Tried::LrclibDone { kept: e.lyrics.clone(), source: e.source.clone() },
            Some(e) if !e.pinned && e.lyrics == Lyrics::None && self.netease && e.finder == LRCLIB_DONE => {
                Tried::LrclibDone { kept: Lyrics::None, source: None }
            }
            Some(e) if !e.pinned && e.lyrics == Lyrics::None => Tried::Again,
            _ => Tried::Fresh,
        }
    }

    /// Every song the cache has an entry for, with its file's time and size then.
    pub fn stamps(&self) -> Vec<(PathBuf, (u64, u64))> {
        self.entries.iter().map(|(p, e)| (p.clone(), (e.mtime_ms, e.size))).collect()
    }

    /// Give `from`'s entry to `to` (a renamed song), unless `to` has one.
    pub fn move_entry(&mut self, from: &Path, to: &Path) -> bool {
        if from == to || self.entries.contains_key(to) {
            return false;
        }
        match self.entries.remove(from) {
            Some(entry) => {
                self.entries.insert(to.to_path_buf(), entry);
                true
            }
            None => false,
        }
    }

    /// The song's lyrics as cached for the file as it is now.
    pub fn lyrics_now(&self, path: &Path) -> Option<Lyrics> {
        self.current(path, file_stamp(path)).map(|e| e.lyrics.clone())
    }

    /// The app's `.lrc` files to keep in step with every record.
    pub fn set_sidecars(&mut self, sidecars: Arc<Sidecars>) {
        self.sidecars = Some(sidecars);
    }

    /// NetEase's switch: with it off, nothing is looked up again only for NetEase.
    pub fn set_netease(&mut self, on: bool) {
        self.netease = on;
    }

    /// Whether the song should be looked up (again).
    pub fn needs_check(&self, path: &Path, stamp: Option<(u64, u64)>, now_ms: u64) -> bool {
        match self.current(path, stamp) {
            None => true,
            Some(e) if e.pinned => false,
            // A `.lrc` from elsewhere appeared, changed or went away: it wins over the cache.
            Some(e) if e.lrc != sidecar::foreign_stamp(path) => true,
            // Lyrics found under the name Shazam heard: the tag names would find less.
            Some(e) if e.lyrics != Lyrics::None && recognized_name(e) => false,
            Some(e) if e.lyrics == Lyrics::None => {
                let owes_netease = self.netease && e.finder < FINDER_VERSION;
                e.finder < LRCLIB_DONE || owes_netease || now_ms.saturating_sub(e.checked_at_ms) >= RECHECK_NONE_MS
            }
            // Plain lyrics from LRCLIB: NetEase may have them synced (once).
            Some(e) if is_lrclib_plain(e) => self.netease && e.finder < FINDER_VERSION,
            Some(_) => false,
        }
    }
}

/// Plain lyrics (found anywhere, or the person's own) not yet tried for timing.
fn waits_for_timing(e: &Entry) -> bool {
    matches!(e.lyrics, Lyrics::Plain { .. }) && (!e.pinned || e.source == Some(Source::Own)) && e.timing.is_none()
}

/// Whether the song's lyrics are the ones found under the name Shazam heard.
fn recognized_name(e: &Entry) -> bool {
    e.recognized.as_ref().is_some_and(|r| r.credited && r.title.is_some())
}

/// Plain lyrics found on LRCLIB (not chosen by the person).
fn is_lrclib_plain(e: &Entry) -> bool {
    !e.pinned && matches!(e.lyrics, Lyrics::Plain { .. }) && matches!(e.source, Some(Source::Lrclib(_)))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::lyrics::find::Tried;

    const DAY_MS: u64 = 24 * 60 * 60 * 1000;

    fn entry(lyrics: Lyrics, stamp: (u64, u64), checked_at_ms: u64) -> Entry {
        Entry {
            mtime_ms: stamp.0,
            size: stamp.1,
            lyrics,
            source: None,
            pinned: false,
            checked_at_ms,
            finder: FINDER_VERSION,
            lrc: None,
            recognized: None,
            timing: None,
        }
    }

    fn plain_lyrics() -> Lyrics {
        plain()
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

    #[test]
    fn an_old_cache_without_finder_reads_and_rechecks_none() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("lyrics-cache.json");
        let (none_song, plain_song) = (dir.path().join("a.flac"), dir.path().join("b.flac"));
        fs::write(&none_song, b"a").unwrap();
        fs::write(&plain_song, b"b").unwrap();
        let (none_stamp, plain_stamp) = (file_stamp(&none_song).unwrap(), file_stamp(&plain_song).unwrap());
        let mut old = serde_json::json!({ "version": 1, "entries": {} });
        for (song, lyrics, stamp) in [(&none_song, Lyrics::None, none_stamp), (&plain_song, plain(), plain_stamp)] {
            let mut value = serde_json::to_value(entry(lyrics, stamp, DAY_MS)).unwrap();
            value.as_object_mut().unwrap().remove("finder");
            old["entries"][song.to_string_lossy().as_ref()] = value;
        }
        fs::write(&file, old.to_string()).unwrap();

        let mut cache = LyricsCache::load(&file);
        assert_eq!(cache.get(&none_song).map(|e| e.finder), Some(0));
        assert!(cache.needs_check(&none_song, Some(none_stamp), 2 * DAY_MS), "an old none is looked up again");
        assert!(!cache.needs_check(&plain_song, Some(plain_stamp), 2 * DAY_MS), "found lyrics are kept");

        cache.record(&none_song, Lyrics::None, None, 2 * DAY_MS, false);
        assert_eq!(cache.get(&none_song).map(|e| e.finder), Some(FINDER_VERSION));
        assert!(!cache.needs_check(&none_song, Some(none_stamp), 3 * DAY_MS));
        assert!(cache.needs_check(&none_song, Some(none_stamp), 33 * DAY_MS));
    }

    #[test]
    fn pinned_none_is_never_put_back() {
        let mut cache = LyricsCache::load(Path::new("Z:/none.json"));
        let (pinned, found, none) = (PathBuf::from("a.flac"), PathBuf::from("b.flac"), PathBuf::from("c.flac"));
        cache.put(pinned.clone(), Entry { pinned: true, ..entry(Lyrics::None, (1, 2), DAY_MS) });
        cache.put(found.clone(), entry(plain(), (1, 2), DAY_MS));
        cache.put(none.clone(), entry(Lyrics::None, (1, 2), DAY_MS));
        let now = 2 * DAY_MS;
        assert!(!cache.put_back(&pinned, Some((1, 2)), now));
        assert!(!cache.put_back(&found, Some((1, 2)), now));
        assert!(!cache.put_back(Path::new("missing.flac"), Some((1, 2)), now));
        assert!(!cache.needs_check(&none, Some((1, 2)), now));
        assert!(cache.put_back(&none, Some((1, 2)), now));
        assert!(cache.needs_check(&none, Some((1, 2)), now), "put back for a check");
        assert!(cache.get(&none).is_some_and(|e| e.lyrics == Lyrics::None), "still shows no lyrics meanwhile");
        assert!(!cache.put_back(&none, Some((1, 2)), now), "already waiting for a check");
    }

    fn v2(lyrics: Lyrics, source: Option<Source>, pinned: bool) -> Entry {
        Entry { source, pinned, finder: 2, ..entry(lyrics, (1, 2), DAY_MS) }
    }

    #[test]
    fn v2_entries_are_checked_once_for_netease() {
        let mut cache = LyricsCache::load(Path::new("Z:/none.json"));
        let (none, plain) = (PathBuf::from("a.flac"), PathBuf::from("b.flac"));
        cache.put(none.clone(), v2(Lyrics::None, None, false));
        cache.put(plain.clone(), v2(plain_lyrics(), Some(Source::Lrclib(1)), false));
        for path in [&none, &plain] {
            assert!(cache.needs_check(path, Some((1, 2)), 2 * DAY_MS), "{path:?}");
            assert!(matches!(cache.tried(path, Some((1, 2))), Tried::LrclibDone { .. }), "{path:?}");
        }
        cache.put(plain.clone(), Entry { finder: FINDER_VERSION, ..v2(plain_lyrics(), Some(Source::Lrclib(1)), false) });
        assert!(!cache.needs_check(&plain, Some((1, 2)), 2 * DAY_MS));
        assert!(matches!(cache.tried(&PathBuf::from("new.flac"), Some((1, 2))), Tried::Fresh));
    }

    #[test]
    fn v2_pinned_and_own_entries_are_left_alone() {
        let mut cache = LyricsCache::load(Path::new("Z:/none.json"));
        let rows = [
            ("pinned.flac", v2(Lyrics::None, None, true)),
            ("own.flac", v2(plain_lyrics(), Some(Source::Own), true)),
            ("file.flac", v2(plain_lyrics(), Some(Source::File), false)),
            ("synced.flac", v2(Lyrics::Synced { lines: Vec::new() }, Some(Source::Lrclib(2)), false)),
        ];
        for (name, e) in rows {
            cache.put(PathBuf::from(name), e);
            assert!(!cache.needs_check(Path::new(name), Some((1, 2)), 2 * DAY_MS), "{name}");
        }
    }

    #[test]
    fn older_plain_lrclib_entries_only_ask_netease() {
        let mut cache = LyricsCache::load(Path::new("Z:/none.json"));
        let (plain, none) = (PathBuf::from("a.flac"), PathBuf::from("b.flac"));
        cache.put(plain.clone(), Entry { source: Some(Source::Lrclib(4)), finder: 0, ..entry(plain_lyrics(), (1, 2), DAY_MS) });
        cache.put(none.clone(), Entry { finder: 0, ..entry(Lyrics::None, (1, 2), DAY_MS) });
        assert!(matches!(cache.tried(&plain, Some((1, 2))), Tried::LrclibDone { .. }), "no LRCLIB requests for it");
        assert_eq!(cache.tried(&none, Some((1, 2))), Tried::Again);
    }

    #[test]
    fn with_netease_off_its_check_is_kept_for_later() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("a.flac");
        fs::write(&song, b"a").unwrap();
        let stamp = file_stamp(&song);
        let mut cache = LyricsCache::load(&dir.path().join("c.json"));
        cache.set_netease(false);
        cache.put(song.clone(), Entry { finder: 2, ..entry(Lyrics::None, stamp.unwrap(), DAY_MS) });
        let plain = dir.path().join("b.flac");
        fs::write(&plain, b"b").unwrap();
        cache.put(plain.clone(), Entry { source: Some(Source::Lrclib(1)), finder: 2, ..entry(plain_lyrics(), file_stamp(&plain).unwrap(), DAY_MS) });
        assert!(!cache.needs_check(&song, stamp, 2 * DAY_MS), "a v2 none waits for NetEase");
        assert!(!cache.needs_check(&plain, file_stamp(&plain), 2 * DAY_MS), "so does a v2 plain");
        assert!(cache.needs_check(&song, stamp, 40 * DAY_MS), "its LRCLIB re-check still comes");
        assert_eq!(cache.tried(&song, stamp), Tried::Again);
        cache.record(&song, Lyrics::None, None, 40 * DAY_MS, false);
        assert_eq!(cache.get(&song).map(|e| e.finder), Some(2), "NetEase wasn't asked: still owed");
        cache.set_netease(true);
        assert!(cache.needs_check(&song, stamp, 41 * DAY_MS));
        assert!(cache.needs_check(&plain, file_stamp(&plain), 41 * DAY_MS));
    }

    fn song_in(dir: &Path) -> PathBuf {
        let song = dir.join("song.flac");
        fs::write(&song, b"x").unwrap();
        song
    }

    #[test]
    fn a_foreign_lrc_appearing_or_changing_needs_a_check() {
        let dir = tempfile::tempdir().unwrap();
        let song = song_in(dir.path());
        let mut cache = LyricsCache::load(&dir.path().join("c.json"));
        cache.record(&song, plain(), Some(Source::Lrclib(1)), DAY_MS, false);
        let stamp = file_stamp(&song);
        assert!(!cache.needs_check(&song, stamp, 2 * DAY_MS));
        fs::write(crate::lyrics::sidecar::path_for(&song), "[00:01.00]theirs").unwrap();
        assert!(cache.needs_check(&song, stamp, 2 * DAY_MS), "a file appeared");
        cache.record(&song, plain(), Some(Source::File), 2 * DAY_MS, false);
        assert!(!cache.needs_check(&song, stamp, 2 * DAY_MS));
        fs::write(crate::lyrics::sidecar::path_for(&song), "[00:01.00]theirs, longer now").unwrap();
        assert!(cache.needs_check(&song, stamp, 3 * DAY_MS), "the file changed");
        cache.record(&song, plain(), None, 3 * DAY_MS, true);
        fs::write(crate::lyrics::sidecar::path_for(&song), "[00:01.00]changed again").unwrap();
        assert!(!cache.needs_check(&song, stamp, 4 * DAY_MS), "the person's choice stays");
    }

    #[test]
    fn an_own_tagged_file_is_a_copy_not_a_source() {
        let dir = tempfile::tempdir().unwrap();
        let song = song_in(dir.path());
        let mut cache = LyricsCache::load(&dir.path().join("c.json"));
        cache.record(&song, plain(), Some(Source::Lrclib(1)), DAY_MS, false);
        fs::write(crate::lyrics::sidecar::path_for(&song), "[re:Music Player]\nhand edit").unwrap();
        assert!(!cache.needs_check(&song, file_stamp(&song), 2 * DAY_MS));
    }

    #[test]
    fn record_writes_the_lrc_through_the_hook() {
        let dir = tempfile::tempdir().unwrap();
        let song = song_in(dir.path());
        let sidecars = crate::lyrics::sidecar::Sidecars::new();
        sidecars.set_names(&[crate::lyrics::TrackInfo {
            path: song.clone(),
            title: "After Rain".into(),
            artist: Some("Aimer".into()),
            album: None,
            duration_ms: None,
        }]);
        let mut cache = LyricsCache::load(&dir.path().join("c.json"));
        cache.set_sidecars(sidecars.clone());
        let synced = Lyrics::Synced { lines: vec![music_core::lyrics::LyricLine { at_ms: 1_000, text: "a".into() }] };
        cache.record(&song, synced.clone(), Some(Source::Lrclib(1)), DAY_MS, false);
        let text = fs::read_to_string(crate::lyrics::sidecar::path_for(&song)).unwrap();
        assert!(text.starts_with("[ti:After Rain]\n[ar:Aimer]\n[re:Music Player]\n[00:01.00]a"), "{text}");
        sidecars.set_enabled(false);
        fs::remove_file(crate::lyrics::sidecar::path_for(&song)).unwrap();
        cache.record(&song, synced, Some(Source::Lrclib(1)), DAY_MS, false);
        assert!(!crate::lyrics::sidecar::path_for(&song).exists(), "the switch off writes nothing");
    }

    fn heard(title: &str, at_ms: u64) -> Recognition {
        Recognition { title: Some(title.into()), artist: Some("ITZY".into()), at_ms, fitted: true, credited: true }
    }

    #[test]
    fn songs_without_lyrics_are_recognized_once_a_month() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("rip.opus");
        fs::write(&song, b"x").unwrap();
        let stamp = file_stamp(&song);
        let mut cache = LyricsCache::load(&dir.path().join("c.json"));
        assert!(!cache.to_recognize(&song, stamp, 0), "not before the lookup");
        cache.record(&song, Lyrics::None, None, 0, false);
        assert!(cache.to_recognize(&song, stamp, 0));
        assert!(cache.mark_recognized(&song, Recognition { title: None, artist: None, at_ms: 0, fitted: false, credited: false }));
        assert!(!cache.to_recognize(&song, stamp, 29 * DAY_MS));
        assert!(cache.to_recognize(&song, stamp, 31 * DAY_MS));
        cache.record(&song, Lyrics::None, None, 0, true);
        assert!(!cache.to_recognize(&song, stamp, 31 * DAY_MS), "the person's choice");
    }

    #[test]
    fn a_recheck_keeps_recognized_lyrics() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("rip.opus");
        fs::write(&song, b"x").unwrap();
        let stamp = file_stamp(&song);
        let mut cache = LyricsCache::load(&dir.path().join("c.json"));
        cache.record(&song, Lyrics::None, None, 0, false);
        assert!(cache.record_recognized(&song, plain(), Some(Source::Lrclib(9)), heard("LOCO", 1), 1));
        assert!(!cache.needs_check(&song, stamp, 400 * DAY_MS), "no recheck under the tag names");
        assert!(!cache.to_recognize(&song, stamp, 400 * DAY_MS), "lyrics found: not again");
        // Look again under the tag names finds nothing: the recognized lyrics stay.
        assert!(!cache.record(&song, Lyrics::None, None, 2, false));
        assert_eq!(cache.get(&song).unwrap().lyrics, plain());
        // Better lyrics under the tag names do replace them, and the marker stays.
        let synced = Lyrics::Synced { lines: vec![music_core::lyrics::LyricLine { at_ms: 1, text: "a".into() }] };
        assert!(cache.record(&song, synced.clone(), Some(Source::Lrclib(10)), 3, false));
        assert_eq!(cache.recognized(&song, stamp).and_then(|r| r.title.clone()).as_deref(), Some("LOCO"));
    }

    #[test]
    fn the_marker_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let (song, file) = (dir.path().join("rip.opus"), dir.path().join("c.json"));
        fs::write(&song, b"x").unwrap();
        let mut cache = LyricsCache::load(&file);
        cache.record(&song, Lyrics::None, None, 0, false);
        cache.record_recognized(&song, plain(), None, heard("LOCO", 5), 5);
        cache.save().unwrap();
        let back = LyricsCache::load(&file);
        assert_eq!(back.get(&song).unwrap().recognized, Some(heard("LOCO", 5)));
    }

    #[test]
    fn an_old_cache_loads_without_it() {
        let old = r#"{"mtimeMs":1,"size":2,"lyrics":{"kind":"none"},"source":null,"pinned":false,"checkedAtMs":3}"#;
        let entry: Entry = serde_json::from_str(old).unwrap();
        assert_eq!(entry.recognized, None);
        assert!(!serde_json::to_string(&entry).unwrap().contains("recognized"), "left out while unset");
    }

    #[test]
    fn lyrics_chosen_later_end_the_credit() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("rip.opus");
        fs::write(&song, b"x").unwrap();
        let stamp = file_stamp(&song);
        let mut cache = LyricsCache::load(&dir.path().join("c.json"));
        cache.record(&song, Lyrics::None, None, 0, false);
        cache.record_recognized(&song, plain(), Some(Source::Lrclib(9)), heard("LOCO", 1), 1);
        // Find lyrics…: the person picks other lyrics for a wrong match.
        cache.record(&song, plain(), Some(Source::Lrclib(10)), 2, true);
        let kept = cache.recognized(&song, stamp).unwrap();
        assert_eq!((kept.title.as_deref(), kept.credited), (Some("LOCO"), false), "the name stays for Find lyrics…, the credit goes");
    }

    #[test]
    fn a_refused_none_still_counts_as_checked() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("rip.opus");
        fs::write(&song, b"x").unwrap();
        let mut cache = LyricsCache::load(&dir.path().join("c.json"));
        cache.record(&song, Lyrics::None, None, 0, false);
        cache.record_recognized(&song, plain(), None, heard("LOCO", 1), 1);
        assert!(!cache.record(&song, Lyrics::None, None, 50, false));
        assert_eq!(cache.get(&song).unwrap().checked_at_ms, 50);
    }

    fn line(at_ms: u64, text: &str) -> music_core::lyrics::LyricLine {
        music_core::lyrics::LyricLine { at_ms, text: text.into() }
    }

    /// A song file in `dir` with these lyrics recorded.
    fn song_with(dir: &Path, name: &str, lyrics: Lyrics, source: Option<Source>, pinned: bool) -> (PathBuf, LyricsCache) {
        let song = dir.join(name);
        fs::write(&song, b"x").unwrap();
        let mut cache = LyricsCache::load(&dir.join("c.json"));
        cache.record(&song, lyrics, source, 0, pinned);
        (song, cache)
    }

    #[test]
    fn plain_lyrics_from_anywhere_need_timing_once() {
        let dir = tempfile::tempdir().unwrap();
        for source in [Source::Lrclib(1), Source::Netease(2), Source::File] {
            let (song, cache) = song_with(dir.path(), "a.flac", plain(), Some(source.clone()), false);
            assert!(cache.needs_timing(&song, file_stamp(&song)), "{source:?}");
        }
        let (song, cache) = song_with(dir.path(), "own.flac", plain(), Some(Source::Own), true);
        assert!(cache.needs_timing(&song, file_stamp(&song)), "the person's own plain lyrics too");
        let (song, cache) = song_with(dir.path(), "chosen.flac", plain(), Some(Source::Lrclib(3)), true);
        assert!(!cache.needs_timing(&song, file_stamp(&song)), "a pinned choice that isn't their own");
        let synced = Lyrics::Synced { lines: vec![line(1, "a")] };
        let (song, cache) = song_with(dir.path(), "s.flac", synced, Some(Source::Lrclib(4)), false);
        assert!(!cache.needs_timing(&song, file_stamp(&song)));
        let (song, cache) = song_with(dir.path(), "n.flac", Lyrics::None, None, false);
        assert!(!cache.needs_timing(&song, file_stamp(&song)));
    }

    #[test]
    fn timed_lyrics_are_synced_and_keep_the_pin() {
        let dir = tempfile::tempdir().unwrap();
        let (song, mut cache) = song_with(dir.path(), "own.flac", plain(), Some(Source::Own), true);
        assert!(cache.record_timed(&song, file_stamp(&song), &plain(), vec![line(1000, "a"), line(4000, "b")], 9));
        let entry = cache.get(&song).unwrap();
        assert_eq!(entry.lyrics, Lyrics::Synced { lines: vec![line(1000, "a"), line(4000, "b")] });
        assert_eq!((entry.source.clone(), entry.pinned), (Some(Source::Timed), true));
        assert!(!cache.needs_timing(&song, file_stamp(&song)));
        assert!(!cache.needs_check(&song, file_stamp(&song), 400 * DAY_MS));
    }

    #[test]
    fn a_failed_timing_is_not_tried_again_while_the_lyrics_stay() {
        let dir = tempfile::tempdir().unwrap();
        let (song, mut cache) = song_with(dir.path(), "a.flac", plain(), Some(Source::Lrclib(1)), false);
        assert!(cache.mark_timing_failed(&song, 5));
        assert!(!cache.needs_timing(&song, file_stamp(&song)));
        // A recheck finds the same words: still not again.
        cache.record(&song, plain(), Some(Source::Lrclib(1)), 6, false);
        assert!(!cache.needs_timing(&song, file_stamp(&song)));
        // Other words: worth a try.
        cache.record(&song, Lyrics::Plain { text: "other words".into() }, Some(Source::Lrclib(2)), 7, false);
        assert!(cache.needs_timing(&song, file_stamp(&song)));
    }

    #[test]
    fn timing_counts() {
        let dir = tempfile::tempdir().unwrap();
        let (a, mut cache) = song_with(dir.path(), "a.flac", plain(), Some(Source::Lrclib(1)), false);
        let b = dir.path().join("b.flac");
        fs::write(&b, b"x").unwrap();
        cache.record(&b, plain(), Some(Source::Lrclib(2)), 0, false);
        cache.record_timed(&a, file_stamp(&a), &plain(), vec![line(0, "w")], 1);
        assert_eq!(cache.timing_counts(&[a.clone(), b.clone()]), (1, 2, 1), "b is left to time");
        cache.mark_timing_failed(&b, 2);
        assert_eq!(cache.timing_counts(&[a, b]), (1, 2, 0));
    }

    #[test]
    fn a_timing_never_lands_on_lyrics_changed_meanwhile() {
        let dir = tempfile::tempdir().unwrap();
        let (song, mut cache) = song_with(dir.path(), "a.flac", plain(), Some(Source::Lrclib(1)), false);
        let stamp = file_stamp(&song);
        // The person saves their own tapped lyrics while the song is being timed.
        let tapped = Lyrics::Synced { lines: vec![line(500, "theirs")] };
        cache.record(&song, tapped.clone(), Some(Source::Own), 3, true);
        assert!(!cache.record_timed(&song, stamp, &plain(), vec![line(1000, "a")], 4));
        assert_eq!(cache.get(&song).unwrap().lyrics, tapped);
    }

    /// The files beside `file` that a cache set aside.
    fn set_aside(file: &Path) -> Vec<PathBuf> {
        fs::read_dir(file.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().unwrap().to_string_lossy().contains(".unreadable-"))
            .collect()
    }

    #[test]
    fn an_entry_from_a_newer_app_is_kept_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("c.json");
        let song = dir.path().join("known.flac");
        fs::write(&song, b"x").unwrap();
        let future = r#"{"mtimeMs":1,"size":2,"lyrics":{"kind":"hummed","notes":[1]},"source":{"Future":7},"pinned":false,"checkedAtMs":3}"#;
        let text = format!(r#"{{"version":1,"entries":{{"C:/later.flac":{future}}}}}"#);
        fs::write(&file, text).unwrap();
        let mut cache = LyricsCache::load(&file);
        assert!(set_aside(&file).is_empty(), "nothing wrong with the file");
        cache.record(&song, plain(), Some(Source::Lrclib(1)), 5, false);
        cache.save().unwrap();
        let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(saved["entries"]["C:/later.flac"], serde_json::from_str::<serde_json::Value>(future).unwrap());
        assert!(LyricsCache::load(&file).get(&song).is_some());
    }

    #[test]
    fn an_unreadable_cache_is_set_aside_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("c.json");
        fs::write(&file, "{ not json").unwrap();
        let cache = LyricsCache::load(&file);
        cache.save().unwrap();
        let aside = set_aside(&file);
        assert_eq!(aside.len(), 1);
        assert_eq!(fs::read_to_string(&aside[0]).unwrap(), "{ not json");
    }

    #[test]
    fn a_cache_from_a_newer_version_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("c.json");
        fs::write(&file, r#"{"version":99,"entries":{}}"#).unwrap();
        LyricsCache::load(&file).save().unwrap();
        assert_eq!(set_aside(&file).len(), 1);
    }

    #[test]
    fn no_file_is_just_empty() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("c.json");
        LyricsCache::load(&file).save().unwrap();
        assert!(set_aside(&file).is_empty());
    }
}
