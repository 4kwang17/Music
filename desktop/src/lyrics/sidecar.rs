//! Lyrics as `.lrc` files beside the songs (`Song.flac` → `Song.lrc`), so they
//! travel with the music: this app on other PCs and other players read them.
//! The app writes, replaces and removes only its own files, tagged
//! `[re:Music Player]`; any other `.lrc` is the person's or another app's.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, PoisonError, RwLock};
use std::thread;

use music_core::lyrics::{Lyrics, parse_lrc};

use super::cache::{LyricsCache, file_stamp};
use super::decode_text;
use super::lrclib::TrackInfo;

/// The line that marks a `.lrc` as the app's.
pub const TAG: &str = "[re:Music Player]";
/// The tag is looked for in this many first lines.
const TAG_LINES: usize = 10;

/// What is beside a song.
#[derive(Debug, PartialEq)]
pub enum Lrc {
    Missing,
    /// The app's own file (its text).
    Ours(String),
    /// Someone else's file: its lyrics, and its time and size.
    Theirs { lyrics: Lyrics, stamp: (u64, u64) },
    /// A file that isn't text the app reads (a legacy encoding): never touched.
    Unreadable,
}

/// What `save` did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Saved {
    Written,
    Unchanged,
    Removed,
    Skipped,
}

/// Extensions in the order that decides which of same-name songs keeps `Song.lrc`.
const RANK: [&str; 10] = ["flac", "wav", "aiff", "m4a", "alac", "mp3", "aac", "ogg", "opus", "webm"];

/// `.lrc` paths of songs that share a name with another song in their folder
/// (set by the sweep for each library); every other song has `Stem.lrc`.
static SHARED: LazyLock<RwLock<HashMap<PathBuf, HashMap<PathBuf, PathBuf>>>> = LazyLock::new(Default::default);

/// The song's `.lrc`: its file name with the extension replaced, or
/// `Stem.<ext>.lrc` when another song in its folder has the same name.
pub fn path_for(song: &Path) -> PathBuf {
    let shared = SHARED.read().unwrap_or_else(PoisonError::into_inner);
    if let Some(path) = shared.values().find_map(|songs| songs.get(song)) {
        return path.clone();
    }
    song.with_extension("lrc")
}

/// For songs sharing a folder and a name (ignoring case, as Windows does):
/// the first by extension rank keeps `Stem.lrc`, the others get `Stem.<ext>.lrc`.
pub fn shared_names(songs: &[PathBuf]) -> HashMap<PathBuf, PathBuf> {
    let key = |p: &PathBuf| {
        let stem = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        (p.parent().map(Path::to_path_buf), stem)
    };
    let ext = |p: &PathBuf| p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let rank = |p: &PathBuf| (RANK.iter().position(|r| *r == ext(p)).unwrap_or(RANK.len()), ext(p), p.clone());
    let mut groups: HashMap<_, Vec<&PathBuf>> = HashMap::new();
    for song in songs {
        groups.entry(key(song)).or_default().push(song);
    }
    let mut map = HashMap::new();
    for mut group in groups.into_values().filter(|g| g.len() > 1) {
        group.sort_by_key(|p| rank(p));
        for song in group.into_iter().skip(1) {
            let name = format!("{}.lrc", song.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
            map.insert(song.clone(), song.with_file_name(name));
        }
    }
    map
}

/// What `path_for` uses for the songs under `root` that share a name.
pub fn set_shared_names(root: &Path, map: HashMap<PathBuf, PathBuf>) {
    SHARED.write().unwrap_or_else(PoisonError::into_inner).insert(root.to_path_buf(), map);
}

/// Whether a `.lrc`'s text is the app's (its tag in the first lines).
pub fn is_ours(text: &str) -> bool {
    text.lines().take(TAG_LINES).any(|line| line.trim() == TAG)
}

/// "[00:12.34]": minutes (at least two digits), seconds and hundredths.
fn stamp(ms: u64) -> String {
    let hundredths = (ms + 5) / 10;
    format!("[{:02}:{:02}.{:02}]", hundredths / 6000, (hundredths % 6000) / 100, hundredths % 100)
}

/// What an app's `.lrc` says about its song: title, artist and length (whole
/// seconds), each left out when unknown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Header {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub length_s: Option<u64>,
}

impl Header {
    pub fn of(title: &str, artist: Option<&str>, duration_ms: Option<u64>) -> Header {
        let named = |v: Option<&str>| v.map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
        Header { title: named(Some(title)), artist: named(artist), length_s: duration_ms.map(|ms| (ms + 500) / 1000) }
    }
}

/// The header in a `.lrc`'s first lines (`[ti:]`, `[ar:]`, `[length:mm:ss]`).
pub fn read_header(text: &str) -> Header {
    let value = |key: &str| {
        let prefix = format!("[{key}:");
        text.lines()
            .take(TAG_LINES)
            .find_map(|l| l.trim().strip_prefix(prefix.as_str()).and_then(|v| v.strip_suffix(']')).map(|v| v.trim().to_string()))
            .filter(|v| !v.is_empty())
    };
    let length_s = value("length").and_then(|v| {
        let (m, s) = v.split_once(':')?;
        Some(m.trim().parse::<u64>().ok()? * 60 + s.trim().parse::<u64>().ok()?)
    });
    Header { title: value("ti"), artist: value("ar"), length_s }
}

/// The `.lrc` text for `lyrics`; none for no lyrics or an instrumental.
pub fn render(lyrics: &Lyrics, header: &Header) -> Option<String> {
    let mut out = String::new();
    for (key, value) in [("ti", &header.title), ("ar", &header.artist)] {
        if let Some(value) = value.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
            out.push_str(&format!("[{key}:{value}]\n"));
        }
    }
    if let Some(s) = header.length_s {
        out.push_str(&format!("[length:{:02}:{:02}]\n", s / 60, s % 60));
    }
    out.push_str(TAG);
    out.push('\n');
    match lyrics {
        Lyrics::Synced { lines } => lines.iter().for_each(|l| out.push_str(&format!("{}{}\n", stamp(l.at_ms), l.text))),
        Lyrics::Plain { text } => text.lines().for_each(|l| out.push_str(&format!("{l}\n"))),
        Lyrics::None | Lyrics::Instrumental => return None,
    }
    Some(out)
}

/// What is beside `song`.
pub fn read(song: &Path) -> Lrc {
    let path = path_for(song);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Lrc::Missing,
        // There but not readable (a folder, an offline placeholder, no access): never touched.
        Err(_) => return Lrc::Unreadable,
    };
    let Some(text) = decode_text(&bytes) else { return Lrc::Unreadable };
    if is_ours(&text) {
        return Lrc::Ours(text);
    }
    let stamp = file_stamp(&path).unwrap_or((0, 0));
    Lrc::Theirs { lyrics: parse_lrc(&text), stamp }
}

/// Whether the app's file was written for the song as it is named now (its
/// `[ti:]`/`[ar:]` header): after a tag edit it's out of date.
pub fn names_match(text: &str, title: &str, artist: Option<&str>) -> bool {
    let (found, now) = (read_header(text), Header::of(title, artist, None));
    found.title == now.title && found.artist == now.artist
}

/// Lyrics on the PC itself, needing no lookup: embedded in the song, or in
/// someone else's `.lrc` beside it; and the app's own `.lrc` when `own_names`
/// (title, artist) are given and it still names the song.
pub fn local(song: &Path, own_names: Option<(&str, Option<&str>)>) -> Option<(Lyrics, super::Source)> {
    if let Some(lyrics) = music_core::lyrics::read_embedded(song) {
        return Some((lyrics, super::Source::File));
    }
    let lyrics = match read(song) {
        Lrc::Theirs { lyrics, .. } => lyrics,
        Lrc::Ours(text) if own_names.is_some_and(|(title, artist)| names_match(&text, title, artist)) => parse_lrc(&text),
        _ => Lyrics::None,
    };
    (lyrics != Lyrics::None).then_some((lyrics, super::Source::File))
}

/// The time and size of a `.lrc` beside `song` that isn't the app's.
pub fn foreign_stamp(song: &Path) -> Option<(u64, u64)> {
    match read(song) {
        Lrc::Theirs { stamp, .. } => Some(stamp),
        Lrc::Unreadable => file_stamp(&path_for(song)),
        Lrc::Missing | Lrc::Ours(_) => None,
    }
}

/// Keep `song`'s `.lrc` in step with `lyrics`: written when there are lyrics,
/// removed when there are none, and only ever the app's own file.
pub fn save(song: &Path, lyrics: &Lyrics, header: &Header) -> io::Result<Saved> {
    let existing = read(song);
    let ours = match &existing {
        Lrc::Missing => None,
        Lrc::Ours(text) => Some(text.as_str()),
        Lrc::Theirs { .. } | Lrc::Unreadable => return Ok(Saved::Skipped),
    };
    let path = path_for(song);
    let Some(text) = render(lyrics, header) else {
        if ours.is_some() {
            fs::remove_file(&path)?;
            return Ok(Saved::Removed);
        }
        return Ok(Saved::Unchanged);
    };
    if ours == Some(text.as_str()) {
        return Ok(Saved::Unchanged);
    }
    // Whole or not at all: a half-written file never replaces the old one.
    let tmp = path.with_extension("lrc.tmp");
    let written = fs::write(&tmp, &text).and_then(|()| fs::rename(&tmp, &path));
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(Saved::Written)
}

/// The app's `.lrc` files: the switch, the songs' names for the header, and
/// how the last sweep went (`saved`, `failed`).
#[derive(Default)]
pub struct Sidecars {
    enabled: AtomicBool,
    names: Mutex<HashMap<PathBuf, Header>>,
    saved: AtomicUsize,
    failed: AtomicUsize,
}

impl Sidecars {
    pub fn new() -> Arc<Sidecars> {
        Arc::new(Sidecars { enabled: AtomicBool::new(true), ..Default::default() })
    }

    /// The library's songs, for the title and artist written in each file.
    pub fn set_names(&self, tracks: &[TrackInfo]) {
        let mut names = self.names.lock().unwrap_or_else(PoisonError::into_inner);
        for t in tracks {
            names.insert(t.path.clone(), Header::of(&t.title, t.artist.as_deref(), t.duration_ms));
        }
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// `save` with the song's title, artist and length.
    fn save_song(&self, song: &Path, lyrics: &Lyrics) -> io::Result<Saved> {
        let header = self.names.lock().unwrap_or_else(PoisonError::into_inner).get(song).cloned().unwrap_or_default();
        save(song, lyrics, &header)
    }

    /// `song`'s lyrics were just recorded: keep its `.lrc` in step (while the switch is on).
    pub fn on_record(&self, song: &Path, lyrics: &Lyrics) {
        if !self.enabled() {
            return;
        }
        if let Err(e) = self.save_song(song, lyrics) {
            self.failed.fetch_add(1, Ordering::Relaxed);
            eprintln!("lyrics file for {}: {e}", song.display());
        }
    }

    /// Each song with the header its `.lrc` gets.
    fn headers(&self, songs: &[PathBuf]) -> Vec<(PathBuf, Header)> {
        let names = self.names.lock().unwrap_or_else(PoisonError::into_inner);
        songs.iter().map(|s| (s.clone(), names.get(s).cloned().unwrap_or_default())).collect()
    }

    /// Saved and failed songs, as the last sweep counted them.
    pub fn counts(&self) -> (usize, usize) {
        (self.saved.load(Ordering::Relaxed), self.failed.load(Ordering::Relaxed))
    }
}

/// What `follow` did: leftovers moved beside their song, and leftovers kept
/// where they were (no single song to give them to, or the move failed).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Followed {
    pub moved: usize,
    pub left: usize,
}

/// How far a leftover's length may be from its song's, in seconds.
const LENGTH_TOLERANCE_S: u64 = 2;

/// A path as Windows compares it: without regard to case.
fn path_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// Every `.lrc` under `root`; folders that can't be read are skipped.
fn lrc_files(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => folders.push(path),
                Ok(kind) if kind.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lrc")) => {
                    found.push(path)
                }
                _ => {}
            }
        }
    }
    found
}

/// Songs renamed or moved outside the app get their lyrics back: the app's
/// `.lrc` files that no song points to any more ("leftovers") move beside
/// the one song with the same title, artist and length (±2 s) that has no
/// `.lrc` yet, and that song's cache entry moves with them. A leftover with
/// no such song, or with several, or two leftovers for one song, stay put.
/// Cache entries whose path changed only in case follow too.
pub fn follow(root: &Path, songs: &[(PathBuf, Header)], cache: &Mutex<LyricsCache>) -> Followed {
    let current: HashSet<String> = songs.iter().map(|(p, _)| path_key(p)).collect();
    let expected: HashSet<String> = songs.iter().map(|(p, _)| path_key(&path_for(p))).collect();
    {
        // A change of case only (`song.flac` → `Song.flac`): the same file to Windows.
        let mut cache = cache.lock().unwrap_or_else(PoisonError::into_inner);
        let by_key: HashMap<String, PathBuf> = cache.paths().into_iter().map(|p| (path_key(&p), p)).collect();
        for (song, _) in songs {
            if let Some(old) = by_key.get(&path_key(song)).filter(|old| *old != song) {
                cache.move_entry(old, song);
            }
        }
    }
    let leftovers: Vec<(PathBuf, Header)> = lrc_files(root)
        .into_iter()
        .filter(|lrc| !expected.contains(&path_key(lrc)))
        .filter_map(|lrc| match fs::read(&lrc).ok().and_then(|b| decode_text(&b)) {
            Some(text) if is_ours(&text) => Some((lrc, read_header(&text))),
            _ => None,
        })
        .collect();
    let homeless: Vec<&(PathBuf, Header)> = songs.iter().filter(|(p, _)| !path_for(p).exists()).collect();
    let fits = |left: &Header, song: &Header| {
        left.title.is_some()
            && left.title == song.title
            && left.artist == song.artist
            && match (left.length_s, song.length_s) {
                (Some(a), Some(b)) => a.abs_diff(b) <= LENGTH_TOLERANCE_S,
                _ => true,
            }
    };
    // Each leftover's one candidate; a song two leftovers claim goes to neither.
    let claims: Vec<(usize, Option<&PathBuf>)> = leftovers
        .iter()
        .enumerate()
        .map(|(i, (_, header))| {
            let mut matching = homeless.iter().filter(|(_, h)| fits(header, h));
            match (matching.next(), matching.next()) {
                (Some((song, _)), None) => (i, Some(song)),
                _ => (i, None),
            }
        })
        .collect();
    let mut claimed: HashMap<&PathBuf, usize> = HashMap::new();
    for (_, song) in &claims {
        if let Some(song) = song {
            *claimed.entry(song).or_default() += 1;
        }
    }
    let mut followed = Followed::default();
    let old_entries: Vec<PathBuf> = cache.lock().unwrap_or_else(PoisonError::into_inner).paths();
    for (i, song) in claims {
        let (lrc, _) = &leftovers[i];
        let Some(song) = song.filter(|s| claimed.get(s) == Some(&1)) else {
            followed.left += 1;
            continue;
        };
        let target = path_for(song);
        if target.exists() || fs::rename(lrc, &target).is_err() {
            followed.left += 1;
            continue;
        }
        followed.moved += 1;
        // The song's old path: a cached song no longer in the library whose `.lrc` was this one.
        let old = old_entries.iter().find(|p| {
            !current.contains(&path_key(p)) && {
                let plain = path_key(&p.with_extension("lrc"));
                let own = path_key(&p.with_file_name(format!("{}.lrc", p.file_name().map(|n| n.to_string_lossy()).unwrap_or_default())));
                plain == path_key(lrc) || own == path_key(lrc)
            }
        });
        if let Some(old) = old {
            cache.lock().unwrap_or_else(PoisonError::into_inner).move_entry(old, song);
        }
    }
    followed
}

/// Writes the missing or outdated `.lrc` files for the whole library, one
/// song at a time in the background, while the switch is on.
pub struct SidecarSweep {
    shared: Arc<SweepShared>,
}

struct SweepShared {
    work: Mutex<SweepWork>,
    wake: Condvar,
}

#[derive(Default)]
struct SweepWork {
    root: PathBuf,
    songs: Vec<PathBuf>,
    /// Bumped by every request; a walk that sees it change starts again.
    asked: u64,
}

impl SidecarSweep {
    pub fn start(
        cache: Arc<Mutex<LyricsCache>>,
        sidecars: Arc<Sidecars>,
        on_done: Box<dyn Fn(usize, usize) + Send>,
    ) -> SidecarSweep {
        let shared = Arc::new(SweepShared { work: Mutex::new(SweepWork::default()), wake: Condvar::new() });
        let worker = Arc::clone(&shared);
        thread::Builder::new()
            .name("lyrics-files".into())
            .spawn(move || sweep(&worker, &cache, &sidecars, on_done.as_ref()))
            .expect("failed to start the lyrics files thread");
        SidecarSweep { shared }
    }

    /// The library's songs (after a scan): their files are checked again.
    pub fn set_library(&self, root: PathBuf, songs: Vec<PathBuf>) {
        let mut work = self.shared.work.lock().unwrap_or_else(PoisonError::into_inner);
        work.root = root;
        work.songs = songs;
        work.asked += 1;
        self.shared.wake.notify_all();
    }

    /// Check every song's file again (the switch was turned on).
    pub fn restart(&self) {
        self.shared.work.lock().unwrap_or_else(PoisonError::into_inner).asked += 1;
        self.shared.wake.notify_all();
    }
}

fn sweep(shared: &SweepShared, cache: &Mutex<LyricsCache>, sidecars: &Sidecars, on_done: &dyn Fn(usize, usize)) {
    let mut done = 0u64;
    loop {
        let (root, songs, asked) = {
            let mut work = shared.work.lock().unwrap_or_else(PoisonError::into_inner);
            while work.asked == done || !sidecars.enabled() {
                if work.asked != done && !sidecars.enabled() {
                    done = work.asked;
                }
                work = shared.wake.wait(work).unwrap_or_else(PoisonError::into_inner);
            }
            (work.root.clone(), work.songs.clone(), work.asked)
        };
        // First the names of same-name songs, then the files of renamed songs.
        set_shared_names(&root, shared_names(&songs));
        let headers = sidecars.headers(&songs);
        let followed = follow(&root, &headers, cache);
        if followed.moved > 0 {
            let _ = cache.lock().unwrap_or_else(PoisonError::into_inner).save();
        }
        let (mut saved, mut failed) = (0, 0);
        let mut interrupted = false;
        for song in &songs {
            let asked_now = shared.work.lock().unwrap_or_else(PoisonError::into_inner).asked;
            if asked_now != asked || !sidecars.enabled() {
                interrupted = true;
                break;
            }
            // The cache is held only to read the song's lyrics, never while writing.
            let lyrics = cache.lock().unwrap_or_else(PoisonError::into_inner).lyrics_now(song);
            let Some(lyrics) = lyrics.filter(|l| matches!(l, Lyrics::Synced { .. } | Lyrics::Plain { .. })) else { continue };
            match sidecars.save_song(song, &lyrics) {
                Ok(Saved::Written | Saved::Unchanged) => saved += 1,
                Ok(Saved::Removed | Saved::Skipped) => {}
                Err(e) => {
                    failed += 1;
                    eprintln!("lyrics file for {}: {e}", song.display());
                }
            }
        }
        done = asked;
        if !interrupted {
            sidecars.saved.store(saved, Ordering::Relaxed);
            sidecars.failed.store(failed, Ordering::Relaxed);
            on_done(saved, failed);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use music_core::lyrics::{LyricLine, parse_lrc};

    use super::*;

    fn h(title: Option<&str>, artist: Option<&str>) -> Header {
        Header { title: title.map(str::to_string), artist: artist.map(str::to_string), length_s: None }
    }

    fn line(at_ms: u64, text: &str) -> LyricLine {
        LyricLine { at_ms, text: text.into() }
    }

    fn synced() -> Lyrics {
        Lyrics::Synced { lines: vec![line(12_340, "first"), line(18_020, "second")] }
    }

    /// A song file in a fresh folder; its `.lrc` path beside it.
    fn song() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("song.flac");
        fs::write(&song, b"x").unwrap();
        let lrc = path_for(&song);
        (dir, song, lrc)
    }

    #[test]
    fn render_synced_plain_and_none() {
        assert_eq!(
            render(&synced(), &h(Some("After Rain"), Some("Aimer"))).unwrap(),
            "[ti:After Rain]\n[ar:Aimer]\n[re:Music Player]\n[00:12.34]first\n[00:18.02]second\n"
        );
        assert_eq!(render(&Lyrics::Plain { text: "a\n\nb".into() }, &h(None, Some(" "))).unwrap(), "[re:Music Player]\na\n\nb\n");
        assert_eq!(render(&Lyrics::None, &h(None, None)), None);
        assert_eq!(render(&Lyrics::Instrumental, &h(None, None)), None);
        // Read back by parse_lrc: the tags are ignored, the lines and times stay.
        assert_eq!(parse_lrc(&render(&synced(), &h(None, None)).unwrap()), synced());
    }

    #[test]
    fn path_for_replaces_only_the_extension() {
        assert_eq!(path_for(Path::new("m/Re:Re: -We will B- Live version.flac")), PathBuf::from("m/Re:Re: -We will B- Live version.lrc"));
        assert_eq!(path_for(Path::new("m/01. Song.v2.opus")), PathBuf::from("m/01. Song.v2.lrc"));
    }

    #[test]
    fn ownership_by_tag_in_the_first_lines() {
        assert!(is_ours("[re:Music Player]\n[00:01.00]a"));
        assert!(is_ours("[ti:x]\n[ar:y]\n[al:z]\n[re:Music Player]\n"));
        assert!(!is_ours("[re:TIDAL]\n[00:01.00]a"));
        let late = format!("{}[re:Music Player]", "x\n".repeat(10));
        assert!(!is_ours(&late));
    }

    #[test]
    fn save_writes_replaces_and_removes_ours() {
        let (_dir, song, lrc) = song();
        assert_eq!(save(&song, &synced(), &h(Some("T"), None)).unwrap(), Saved::Written);
        assert!(is_ours(&fs::read_to_string(&lrc).unwrap()));
        assert_eq!(save(&song, &synced(), &h(Some("T"), None)).unwrap(), Saved::Unchanged);
        assert_eq!(save(&song, &Lyrics::Plain { text: "words".into() }, &h(Some("T"), None)).unwrap(), Saved::Written);
        assert!(fs::read_to_string(&lrc).unwrap().ends_with("words\n"));
        assert_eq!(save(&song, &Lyrics::None, &h(None, None)).unwrap(), Saved::Removed);
        assert!(!lrc.exists());
        assert_eq!(fs::read(&song).unwrap(), b"x", "the song itself is never written");
    }

    #[test]
    fn save_leaves_other_files_alone() {
        let (_dir, song, lrc) = song();
        fs::write(&lrc, "[00:01.00]theirs").unwrap();
        assert_eq!(save(&song, &synced(), &h(None, None)).unwrap(), Saved::Skipped);
        assert_eq!(save(&song, &Lyrics::None, &h(None, None)).unwrap(), Saved::Skipped);
        assert_eq!(fs::read_to_string(&lrc).unwrap(), "[00:01.00]theirs");
    }

    #[test]
    fn a_legacy_encoded_file_is_left_alone() {
        let (_dir, song, lrc) = song();
        fs::write(&lrc, [0x82, 0xa0]).unwrap();
        assert!(matches!(read(&song), Lrc::Unreadable));
        assert_eq!(save(&song, &synced(), &h(None, None)).unwrap(), Saved::Skipped);
        assert!(foreign_stamp(&song).is_some());
        assert_eq!(fs::read(&lrc).unwrap(), [0x82, 0xa0]);
    }

    #[test]
    #[allow(clippy::permissions_set_readonly_false)]
    fn a_failed_write_leaves_no_tmp() {
        let (dir, song, lrc) = song();
        save(&song, &synced(), &h(None, None)).unwrap();
        let before = fs::read_to_string(&lrc).unwrap();
        let mut permissions = fs::metadata(&lrc).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&lrc, permissions.clone()).unwrap();
        let result = save(&song, &Lyrics::Plain { text: "new".into() }, &h(None, None));
        permissions.set_readonly(false);
        fs::set_permissions(&lrc, permissions).unwrap();
        assert!(result.is_err(), "{result:?}");
        assert_eq!(fs::read_to_string(&lrc).unwrap(), before);
        assert!(!dir.path().join("song.lrc.tmp").exists());
    }

    #[test]
    fn read_theirs_gives_lyrics_and_stamp() {
        let (_dir, song, lrc) = song();
        assert!(matches!(read(&song), Lrc::Missing));
        assert_eq!(foreign_stamp(&song), None);
        fs::write(&lrc, "[00:05.00]a").unwrap();
        let Lrc::Theirs { lyrics, stamp } = read(&song) else { panic!("theirs") };
        assert_eq!(lyrics, Lyrics::Synced { lines: vec![line(5_000, "a")] });
        assert_eq!(foreign_stamp(&song), Some(stamp));
        fs::remove_file(&lrc).unwrap();
        save(&song, &synced(), &h(None, None)).unwrap();
        assert!(matches!(read(&song), Lrc::Ours(_)));
        assert_eq!(foreign_stamp(&song), None, "the app's own file isn't foreign");
    }

    fn sweep_setup(dir: &Path) -> (Arc<Mutex<crate::lyrics::LyricsCache>>, Arc<Sidecars>, Vec<PathBuf>) {
        let songs: Vec<PathBuf> = (1..=5).map(|i| dir.join(format!("s{i}.flac"))).collect();
        let mut cache = crate::lyrics::LyricsCache::load(&dir.join("c.json"));
        for (i, song) in songs.iter().enumerate() {
            fs::write(song, b"x").unwrap();
            let lyrics = match i {
                1 => Lyrics::Plain { text: "plain".into() },
                2 => Lyrics::None,
                _ => synced(),
            };
            cache.record(song, lyrics, Some(crate::lyrics::Source::Lrclib(i as u64)), 1, false);
        }
        fs::write(path_for(&songs[3]), "[00:01.00]theirs").unwrap();
        // The app's file for s5, different and read-only: the write fails.
        fs::write(path_for(&songs[4]), "[re:Music Player]\nold").unwrap();
        let mut permissions = fs::metadata(path_for(&songs[4])).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(path_for(&songs[4]), permissions).unwrap();
        (Arc::new(Mutex::new(cache)), Sidecars::new(), songs)
    }

    #[allow(clippy::permissions_set_readonly_false)]
    fn unlock(path: &Path) {
        let mut permissions = fs::metadata(path).unwrap().permissions();
        permissions.set_readonly(false);
        fs::set_permissions(path, permissions).unwrap();
    }

    #[test]
    fn the_sweep_writes_missing_and_changed_files_and_counts() {
        let dir = tempfile::tempdir().unwrap();
        let (cache, sidecars, songs) = sweep_setup(dir.path());
        let (done, finished) = std::sync::mpsc::channel();
        let sweep = SidecarSweep::start(cache, sidecars.clone(), Box::new(move |saved, failed| done.send((saved, failed)).unwrap()));
        sweep.set_library(dir.path().to_path_buf(), songs.clone());
        let counts = finished.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        unlock(&path_for(&songs[4]));
        assert_eq!(counts, (2, 1));
        assert_eq!(sidecars.counts(), (2, 1));
        assert!(is_ours(&fs::read_to_string(path_for(&songs[0])).unwrap()));
        assert!(fs::read_to_string(path_for(&songs[1])).unwrap().ends_with("plain\n"));
        assert!(!path_for(&songs[2]).exists(), "no lyrics, no file");
        assert_eq!(fs::read_to_string(path_for(&songs[3])).unwrap(), "[00:01.00]theirs");
    }

    #[test]
    fn a_disabled_sweep_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (cache, sidecars, songs) = sweep_setup(dir.path());
        sidecars.set_enabled(false);
        let (done, finished) = std::sync::mpsc::channel();
        let sweep = SidecarSweep::start(cache, sidecars, Box::new(move |saved, failed| done.send((saved, failed)).unwrap()));
        sweep.set_library(dir.path().to_path_buf(), songs.clone());
        let counts = finished.recv_timeout(std::time::Duration::from_millis(300));
        unlock(&path_for(&songs[4]));
        assert!(counts.is_err(), "the sweep didn't run: {counts:?}");
        assert!(!path_for(&songs[0]).exists());
    }

    #[test]
    fn plain_lyrics_round_trip() {
        let plain = Lyrics::Plain { text: "a\n\nb".into() };
        assert_eq!(parse_lrc(&render(&plain, &h(Some("T"), Some("A"))).unwrap()), plain);
    }

    #[test]
    fn a_file_that_cant_be_read_is_left_alone() {
        let (_dir, song, lrc) = song();
        fs::create_dir(&lrc).unwrap();
        assert_eq!(read(&song), Lrc::Unreadable);
        assert_eq!(save(&song, &synced(), &h(None, None)).unwrap(), Saved::Skipped);
        assert!(lrc.is_dir());
    }

    #[test]
    fn the_apps_file_names_its_song() {
        let text = render(&synced(), &h(Some("After Rain"), Some("Aimer"))).unwrap();
        assert!(names_match(&text, "After Rain", Some("Aimer")));
        assert!(!names_match(&text, "Before Rain", Some("Aimer")), "retitled");
        assert!(!names_match(&text, "After Rain", None), "artist removed");
        assert!(names_match(&render(&synced(), &h(Some("T"), None)).unwrap(), "T", Some("  ")));
    }

    #[test]
    fn local_lyrics_need_no_lookup() {
        let (_dir, song, lrc) = song();
        assert_eq!(local(&song, Some(("T", None))), None);
        save(&song, &synced(), &h(Some("T"), None)).unwrap();
        assert!(local(&song, None).is_none(), "the app's own file only when its names are given");
        assert!(local(&song, Some(("T", None))).is_some(), "another PC with lookups off");
        assert!(local(&song, Some(("Retitled", None))).is_none());
        fs::write(&lrc, "[00:05.00]theirs").unwrap();
        assert_eq!(local(&song, None).map(|(l, _)| matches!(l, Lyrics::Synced { .. })), Some(true));
    }

    #[test]
    fn render_has_the_length() {
        let header = Header::of("451", Some("Yorushika"), Some(226_400));
        let text = render(&synced(), &header).unwrap();
        assert!(text.starts_with("[ti:451]\n[ar:Yorushika]\n[length:03:46]\n[re:Music Player]\n[00:12.34]first"), "{text}");
        assert_eq!(parse_lrc(&text), synced());
        assert_eq!(read_header(&text), header);
    }

    #[test]
    fn no_length_no_line() {
        let text = render(&synced(), &Header::of("T", Some("  "), None)).unwrap();
        assert!(!text.contains("[length:"), "{text}");
        assert!(!text.contains("[ar:"), "{text}");
        assert_eq!(read_header(&text), Header { title: Some("T".into()), artist: None, length_s: None });
    }

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn same_stem_songs_get_their_own_lrc() {
        let map = shared_names(&paths(&["d/Song.flac", "d/Song.mp3"]));
        assert_eq!(map, HashMap::from([(PathBuf::from("d/Song.mp3"), PathBuf::from("d/Song.mp3.lrc"))]));
    }

    #[test]
    fn stems_compare_ignoring_case() {
        let map = shared_names(&paths(&["d/song.FLAC", "d/Song.mp3"]));
        assert_eq!(map.get(Path::new("d/Song.mp3")), Some(&PathBuf::from("d/Song.mp3.lrc")));
        assert_eq!(map.len(), 1);
    }

    #[test]
    fn three_share_and_one_is_unique() {
        let map = shared_names(&paths(&["d/a.opus", "d/a.mp3", "d/a.wav", "d/b.flac", "e/a.mp3"]));
        assert_eq!(map.get(Path::new("d/a.mp3")), Some(&PathBuf::from("d/a.mp3.lrc")));
        assert_eq!(map.get(Path::new("d/a.opus")), Some(&PathBuf::from("d/a.opus.lrc")));
        assert_eq!(map.len(), 2, "a.wav keeps a.lrc; b and e/a are alone: {map:?}");
    }

    #[test]
    fn path_for_follows_the_map() {
        let song = PathBuf::from("zz-shared-test/Song.mp3");
        let root = Path::new("zz-shared-test");
        set_shared_names(root, HashMap::from([(song.clone(), PathBuf::from("zz-shared-test/Song.mp3.lrc"))]));
        assert_eq!(path_for(&song), PathBuf::from("zz-shared-test/Song.mp3.lrc"));
        assert_eq!(path_for(Path::new("zz-shared-test/Other.mp3")), PathBuf::from("zz-shared-test/Other.lrc"));
        set_shared_names(root, HashMap::new());
        assert_eq!(path_for(&song), PathBuf::from("zz-shared-test/Song.lrc"));
    }

    /// A library folder with songs (bytes "x"), the cache, and helpers.
    struct Lib {
        dir: tempfile::TempDir,
        cache: Mutex<crate::lyrics::LyricsCache>,
    }

    impl Lib {
        fn new() -> Lib {
            let dir = tempfile::tempdir().unwrap();
            let cache = Mutex::new(crate::lyrics::LyricsCache::load(&dir.path().join("c.json")));
            Lib { dir, cache }
        }

        fn path(&self, name: &str) -> PathBuf {
            self.dir.path().join(name)
        }

        /// A song with synced lyrics in the cache and its `.lrc` beside it.
        fn song(&self, name: &str, header: &Header) -> PathBuf {
            let song = self.path(name);
            fs::create_dir_all(song.parent().unwrap()).unwrap();
            fs::write(&song, b"x").unwrap();
            self.cache.lock().unwrap().record(&song, synced(), Some(crate::lyrics::Source::Lrclib(1)), 1, false);
            save(&song, &synced(), header).unwrap();
            song
        }

        fn follow(&self, songs: &[(&PathBuf, &Header)]) -> Followed {
            let songs: Vec<(PathBuf, Header)> = songs.iter().map(|(p, h)| ((*p).clone(), (*h).clone())).collect();
            follow(self.dir.path(), &songs, &self.cache)
        }

        fn lrc_files(&self) -> Vec<PathBuf> {
            let mut found = Vec::new();
            let mut folders = vec![self.dir.path().to_path_buf()];
            while let Some(folder) = folders.pop() {
                for entry in fs::read_dir(folder).unwrap().flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        folders.push(path);
                    } else if path.extension().is_some_and(|e| e == "lrc") {
                        found.push(path);
                    }
                }
            }
            found
        }
    }

    fn t_a(length_ms: u64) -> Header {
        Header::of("T", Some("A"), Some(length_ms))
    }

    #[test]
    fn a_rename_moves_the_lrc_and_the_entry() {
        let lib = Lib::new();
        let old = lib.song("Old.flac", &t_a(200_000));
        let new = lib.path("New.flac");
        fs::rename(&old, &new).unwrap();
        let followed = lib.follow(&[(&new, &t_a(200_000))]);
        assert_eq!(followed, Followed { moved: 1, left: 0 });
        assert!(is_ours(&fs::read_to_string(lib.path("New.lrc")).unwrap()));
        assert!(!lib.path("Old.lrc").exists());
        let cache = lib.cache.lock().unwrap();
        assert!(cache.get(&new).is_some() && cache.get(&old).is_none(), "the entry followed");
        assert!(!cache.needs_check(&new, crate::lyrics::file_stamp(&new), 2), "no lookup needed");
    }

    #[test]
    fn a_move_to_another_folder() {
        let lib = Lib::new();
        let old = lib.song("x/Old.flac", &t_a(200_000));
        fs::create_dir_all(lib.path("y")).unwrap();
        let new = lib.path("y/Old.flac");
        fs::rename(&old, &new).unwrap();
        assert_eq!(lib.follow(&[(&new, &t_a(200_000))]).moved, 1);
        assert!(lib.path("y/Old.lrc").exists() && !lib.path("x/Old.lrc").exists());
    }

    #[test]
    fn two_candidates_leave_it_alone() {
        let lib = Lib::new();
        let old = lib.song("Old.flac", &t_a(200_000));
        fs::remove_file(&old).unwrap();
        let (a, b) = (lib.path("A.flac"), lib.path("B.flac"));
        fs::write(&a, b"x").unwrap();
        fs::write(&b, b"x").unwrap();
        assert_eq!(lib.follow(&[(&a, &t_a(200_000)), (&b, &t_a(200_000))]), Followed { moved: 0, left: 1 });
        assert!(lib.path("Old.lrc").exists());
    }

    #[test]
    fn a_song_two_leftovers_match_takes_neither() {
        let lib = Lib::new();
        let one = lib.song("One.flac", &t_a(200_000));
        let two = lib.song("Two.flac", &t_a(200_000));
        fs::remove_file(&one).unwrap();
        fs::remove_file(&two).unwrap();
        let new = lib.path("New.flac");
        fs::write(&new, b"x").unwrap();
        assert_eq!(lib.follow(&[(&new, &t_a(200_000))]), Followed { moved: 0, left: 2 });
        assert!(!lib.path("New.lrc").exists());
    }

    #[test]
    fn a_length_5_s_off_isnt_matched() {
        let lib = Lib::new();
        let old = lib.song("Old.flac", &t_a(200_000));
        let new = lib.path("New.flac");
        fs::rename(&old, &new).unwrap();
        assert_eq!(lib.follow(&[(&new, &t_a(205_000))]).moved, 0);
    }

    #[test]
    fn others_leftovers_arent_touched() {
        let lib = Lib::new();
        fs::write(lib.path("Old.lrc"), "[ti:T]\n[ar:A]\n[00:01.00]theirs").unwrap();
        let new = lib.path("New.flac");
        fs::write(&new, b"x").unwrap();
        assert_eq!(lib.follow(&[(&new, &t_a(200_000))]), Followed { moved: 0, left: 0 });
        assert!(lib.path("Old.lrc").exists() && !lib.path("New.lrc").exists());
    }

    #[test]
    fn a_target_with_a_file_is_left_alone() {
        let lib = Lib::new();
        let old = lib.song("Old.flac", &t_a(200_000));
        let new = lib.path("New.flac");
        fs::rename(&old, &new).unwrap();
        fs::write(lib.path("New.lrc"), "[00:01.00]theirs").unwrap();
        assert_eq!(lib.follow(&[(&new, &t_a(200_000))]).moved, 0);
        assert_eq!(fs::read_to_string(lib.path("New.lrc")).unwrap(), "[00:01.00]theirs");
        assert!(lib.path("Old.lrc").exists());
    }

    #[test]
    fn a_case_only_rename_follows() {
        let lib = Lib::new();
        let old = lib.song("song.flac", &t_a(200_000));
        let new = lib.path("Song.flac");
        fs::rename(&old, &new).unwrap();
        lib.follow(&[(&new, &t_a(200_000))]);
        assert_eq!(lib.lrc_files().len(), 1, "{:?}", lib.lrc_files());
        assert!(path_for(&new).exists());
        let cache = lib.cache.lock().unwrap();
        assert!(cache.get(&new).is_some(), "the entry follows a change of case too");
    }

    #[test]
    fn losing_one_of_a_pair_moves_its_lrc_to_the_plain_name() {
        let lib = Lib::new();
        let (flac, mp3) = (lib.path("pair-test/Song.flac"), lib.path("pair-test/Song.mp3"));
        fs::create_dir_all(flac.parent().unwrap()).unwrap();
        fs::write(&flac, b"x").unwrap();
        fs::write(&mp3, b"x").unwrap();
        // The mp3 had its own file while the pair existed.
        fs::write(lib.path("pair-test/Song.mp3.lrc"), render(&synced(), &t_a(200_000)).unwrap()).unwrap();
        fs::remove_file(&flac).unwrap();
        assert_eq!(lib.follow(&[(&mp3, &t_a(200_000))]).moved, 1);
        assert!(lib.path("pair-test/Song.lrc").exists() && !lib.path("pair-test/Song.mp3.lrc").exists());
    }

    #[test]
    fn the_sweep_adds_the_length_once() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("s.flac");
        fs::write(&song, b"x").unwrap();
        let mut cache = crate::lyrics::LyricsCache::load(&dir.path().join("c.json"));
        cache.record(&song, synced(), Some(crate::lyrics::Source::Lrclib(1)), 1, false);
        // A file from before the length tag.
        save(&song, &synced(), &Header::of("T", Some("A"), None)).unwrap();
        let sidecars = Sidecars::new();
        sidecars.set_names(&[TrackInfo { path: song.clone(), title: "T".into(), artist: Some("A".into()), album: None, duration_ms: Some(200_000) }]);
        let (done, finished) = std::sync::mpsc::channel();
        let sweep = SidecarSweep::start(Arc::new(Mutex::new(cache)), sidecars, Box::new(move |s, f| done.send((s, f)).unwrap()));
        sweep.set_library(dir.path().to_path_buf(), vec![song.clone()]);
        assert_eq!(finished.recv_timeout(std::time::Duration::from_secs(5)).unwrap(), (1, 0));
        let text = fs::read_to_string(path_for(&song)).unwrap();
        assert!(text.contains("[length:03:20]"), "{text}");
        sweep.restart();
        assert_eq!(finished.recv_timeout(std::time::Duration::from_secs(5)).unwrap(), (1, 0));
        assert_eq!(fs::read_to_string(path_for(&song)).unwrap(), text, "the second walk leaves it as it is");
    }
}
