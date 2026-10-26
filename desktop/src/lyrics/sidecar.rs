//! Lyrics as `.lrc` files beside the songs (`Song.flac` → `Song.lrc`), so they
//! travel with the music: this app on other PCs and other players read them.
//! The app writes, replaces and removes only its own files, tagged
//! `[re:Music Player]`; any other `.lrc` is the person's or another app's.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use music_core::lyrics::{Lyrics, parse_lrc};

use super::cache::file_stamp;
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

/// The song's `.lrc`: its file name with the extension replaced.
pub fn path_for(song: &Path) -> PathBuf {
    song.with_extension("lrc")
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

/// The `.lrc` text for `lyrics`; none for no lyrics or an instrumental.
pub fn render(lyrics: &Lyrics, title: Option<&str>, artist: Option<&str>) -> Option<String> {
    let mut out = String::new();
    for (key, value) in [("ti", title), ("ar", artist)] {
        if let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) {
            out.push_str(&format!("[{key}:{value}]\n"));
        }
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
    let Ok(bytes) = fs::read(&path) else { return Lrc::Missing };
    let Some(text) = decode_text(&bytes) else { return Lrc::Unreadable };
    if is_ours(&text) {
        return Lrc::Ours(text);
    }
    let stamp = file_stamp(&path).unwrap_or((0, 0));
    Lrc::Theirs { lyrics: parse_lrc(&text), stamp }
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
pub fn save(song: &Path, lyrics: &Lyrics, title: Option<&str>, artist: Option<&str>) -> io::Result<Saved> {
    let existing = read(song);
    let ours = match &existing {
        Lrc::Missing => None,
        Lrc::Ours(text) => Some(text.as_str()),
        Lrc::Theirs { .. } | Lrc::Unreadable => return Ok(Saved::Skipped),
    };
    let path = path_for(song);
    let Some(text) = render(lyrics, title, artist) else {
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
    names: Mutex<HashMap<PathBuf, (String, Option<String>)>>,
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
            names.insert(t.path.clone(), (t.title.clone(), t.artist.clone()));
        }
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// `song`'s lyrics were just recorded: keep its `.lrc` in step (while the switch is on).
    pub fn on_record(&self, song: &Path, lyrics: &Lyrics) {
        if !self.enabled() {
            return;
        }
        let names = self.names.lock().unwrap_or_else(PoisonError::into_inner).get(song).cloned();
        let (title, artist) = names.map_or((None, None), |(t, a)| (Some(t), a));
        if let Err(e) = save(song, lyrics, title.as_deref(), artist.as_deref()) {
            self.failed.fetch_add(1, Ordering::Relaxed);
            eprintln!("lyrics file for {}: {e}", song.display());
        }
    }

    /// Saved and failed songs, as the last sweep counted them.
    pub fn counts(&self) -> (usize, usize) {
        (self.saved.load(Ordering::Relaxed), self.failed.load(Ordering::Relaxed))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use music_core::lyrics::{LyricLine, parse_lrc};

    use super::*;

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
            render(&synced(), Some("After Rain"), Some("Aimer")).unwrap(),
            "[ti:After Rain]\n[ar:Aimer]\n[re:Music Player]\n[00:12.34]first\n[00:18.02]second\n"
        );
        assert_eq!(render(&Lyrics::Plain { text: "a\n\nb".into() }, None, Some(" ")).unwrap(), "[re:Music Player]\na\n\nb\n");
        assert_eq!(render(&Lyrics::None, None, None), None);
        assert_eq!(render(&Lyrics::Instrumental, None, None), None);
        // Read back by parse_lrc: the tags are ignored, the lines and times stay.
        assert_eq!(parse_lrc(&render(&synced(), None, None).unwrap()), synced());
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
        assert_eq!(save(&song, &synced(), Some("T"), None).unwrap(), Saved::Written);
        assert!(is_ours(&fs::read_to_string(&lrc).unwrap()));
        assert_eq!(save(&song, &synced(), Some("T"), None).unwrap(), Saved::Unchanged);
        assert_eq!(save(&song, &Lyrics::Plain { text: "words".into() }, Some("T"), None).unwrap(), Saved::Written);
        assert!(fs::read_to_string(&lrc).unwrap().ends_with("words\n"));
        assert_eq!(save(&song, &Lyrics::None, None, None).unwrap(), Saved::Removed);
        assert!(!lrc.exists());
        assert_eq!(fs::read(&song).unwrap(), b"x", "the song itself is never written");
    }

    #[test]
    fn save_leaves_other_files_alone() {
        let (_dir, song, lrc) = song();
        fs::write(&lrc, "[00:01.00]theirs").unwrap();
        assert_eq!(save(&song, &synced(), None, None).unwrap(), Saved::Skipped);
        assert_eq!(save(&song, &Lyrics::None, None, None).unwrap(), Saved::Skipped);
        assert_eq!(fs::read_to_string(&lrc).unwrap(), "[00:01.00]theirs");
    }

    #[test]
    fn a_legacy_encoded_file_is_left_alone() {
        let (_dir, song, lrc) = song();
        fs::write(&lrc, [0x82, 0xa0]).unwrap();
        assert!(matches!(read(&song), Lrc::Unreadable));
        assert_eq!(save(&song, &synced(), None, None).unwrap(), Saved::Skipped);
        assert!(foreign_stamp(&song).is_some());
        assert_eq!(fs::read(&lrc).unwrap(), [0x82, 0xa0]);
    }

    #[test]
    fn a_failed_write_leaves_no_tmp() {
        let (dir, song, lrc) = song();
        save(&song, &synced(), None, None).unwrap();
        let before = fs::read_to_string(&lrc).unwrap();
        let mut permissions = fs::metadata(&lrc).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&lrc, permissions.clone()).unwrap();
        let result = save(&song, &Lyrics::Plain { text: "new".into() }, None, None);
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
        save(&song, &synced(), None, None).unwrap();
        assert!(matches!(read(&song), Lrc::Ours(_)));
        assert_eq!(foreign_stamp(&song), None, "the app's own file isn't foreign");
    }
}
