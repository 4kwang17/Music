//! Playlists: `.m3u8` files in the music folder's `My Playlists` folder.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};
use percent_encoding::percent_decode_str;

use crate::artwork::nfc;
use crate::library::{Library, Track};
use crate::TrackId;

pub const PLAYLIST_FOLDER: &str = "My Playlists";
const EXTENSION: &str = "m3u8";
const MAX_NAME_CHARS: usize = 100;
/// A file name holds 255 bytes on macOS, and the playlist's adds ".m3u8.tmp".
const MAX_NAME_BYTES: usize = 200;
/// Names Windows keeps for devices, whatever follows a dot.
const DEVICE_NAMES: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Playlist {
    /// The file name without `.m3u8`.
    pub name: String,
    pub entries: Vec<Entry>,
}

/// One song line of a playlist file.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Absolute path the line points to.
    pub path: PathBuf,
    /// The path line and the `#EXTINF` line before it, exactly as read
    /// (written back unchanged while the song isn't in the library).
    pub raw: Vec<String>,
    /// The title from `#EXTINF`, if any.
    pub title: Option<String>,
    pub duration_ms: Option<u64>,
}

impl Entry {
    /// An entry for a library song, written from its tags.
    pub fn for_track(track: &Track) -> Entry {
        Entry {
            path: track.path.clone(),
            raw: Vec::new(),
            title: Some(track.meta.title.clone()),
            duration_ms: track.meta.duration_ms,
        }
    }
}

pub fn playlist_dir(root: &Path) -> PathBuf {
    root.join(PLAYLIST_FOLDER)
}

pub fn playlist_path(root: &Path, name: &str) -> PathBuf {
    playlist_dir(root).join(format!("{name}.{EXTENSION}"))
}

/// Every playlist in the folder, A–Z ignoring case, and the names of files
/// that couldn't be read.
pub fn list_playlists(root: &Path) -> (Vec<Playlist>, Vec<String>) {
    read_playlists(root).unwrap_or_default()
}

/// [`list_playlists`], or why the folder couldn't be listed in full (missing
/// included), so a caller can tell "no playlists" from "couldn't tell".
pub fn read_playlists(root: &Path) -> io::Result<(Vec<Playlist>, Vec<String>)> {
    let mut playlists = Vec::new();
    let mut unreadable = Vec::new();
    let files = fs::read_dir(playlist_dir(root))?.collect::<io::Result<Vec<_>>>()?;
    for path in files.iter().map(|entry| entry.path()) {
        let is_playlist = path
            .extension()
            .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(EXTENSION));
        if !is_playlist {
            continue;
        }
        match read_playlist(&path) {
            Ok(playlist) => playlists.push(playlist),
            Err(_) => unreadable.push(name_of(&path)),
        }
    }
    playlists.sort_by_cached_key(|p| name_key(&p.name));
    unreadable.sort_by_cached_key(|name| name_key(name));
    Ok((playlists, unreadable))
}

/// `text` on one line: line breaks, tabs and other control characters become spaces.
fn one_line(text: &str) -> String {
    let parts: Vec<&str> = text.split(char::is_control).filter(|part| !part.is_empty()).collect();
    parts.join(" ")
}

fn name_of(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// How names compare: the same letters, whatever their capitals or composition.
fn name_key(name: &str) -> String {
    nfc(name).to_lowercase()
}

pub fn read_playlist(path: &Path) -> Result<Playlist> {
    let bytes = fs::read(path).with_context(|| format!("Couldn't read {}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    let dir = path.parent().unwrap_or(Path::new(""));
    let mut entries = Vec::new();
    // The `#EXTINF` line waiting for its song: the line, title and length.
    let mut info: Option<(String, Option<String>, Option<u64>)> = None;
    for line in text.trim_start_matches('\u{FEFF}').lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("#EXTINF:") {
            let (seconds, title) = rest.split_once(',').unwrap_or((rest, ""));
            let duration_ms = seconds
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|s| *s >= 0.0)
                .map(|s| (s * 1000.0) as u64);
            let title = Some(title.trim().to_string()).filter(|t| !t.is_empty());
            info = Some((line.to_string(), title, duration_ms));
        } else if !trimmed.starts_with('#') {
            let (info_line, title, duration_ms) = info.take().unwrap_or_default();
            let raw = [info_line, line.to_string()]
                .into_iter()
                .filter(|l| !l.is_empty())
                .collect();
            entries.push(Entry {
                path: resolve(dir, trimmed),
                raw,
                title,
                duration_ms,
            });
        }
    }
    Ok(Playlist {
        name: name_of(path),
        entries,
    })
}

/// The absolute path a playlist line points to, from the playlist's folder.
fn resolve(dir: &Path, line: &str) -> PathBuf {
    let line = match line.strip_prefix("file://") {
        Some(url) => {
            let path = percent_decode_str(url).decode_utf8_lossy().into_owned();
            // file:///C:/Music/… on Windows: the drive comes after the slash.
            let bytes = path.as_bytes();
            if bytes.len() > 2 && bytes[0] == b'/' && bytes[2] == b':' {
                path[1..].to_string()
            } else {
                path
            }
        }
        None => line.to_string(),
    };
    let path = PathBuf::from(line.replace('\\', "/"));
    let joined = if path.is_absolute() { path } else { dir.join(path) };
    let mut normal = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normal.pop();
            }
            other => normal.push(other),
        }
    }
    normal
}

/// Save `playlist` as `<root>/My Playlists/<name>.m3u8`. Library songs are
/// written from their tags, with paths relative to the playlist; songs not in
/// the library are written back as they were read.
pub fn write_playlist(
    root: &Path,
    playlist: &Playlist,
    library: &Library,
    matcher: &Matcher,
) -> Result<()> {
    let mut text = String::from("#EXTM3U\n");
    for entry in &playlist.entries {
        match matcher.find(&entry.path).and_then(|id| library.get(id)) {
            Some(track) => {
                let meta = &track.meta;
                let seconds = meta.duration_ms.map_or(-1, |ms| (ms / 1000) as i64);
                let label = match &meta.artist {
                    Some(artist) => format!("{artist} - {}", meta.title),
                    None => meta.title.clone(),
                };
                let _ = writeln!(text, "#EXTINF:{seconds},{}", one_line(&label));
                let _ = writeln!(text, "{}", relative(root, &track.path));
            }
            None if !entry.raw.is_empty() => {
                for line in &entry.raw {
                    let _ = writeln!(text, "{line}");
                }
            }
            None => {
                let label = one_line(&entry.title.clone().unwrap_or_else(|| name_of(&entry.path)));
                let _ = writeln!(text, "#EXTINF:-1,{label}");
                let _ = writeln!(text, "{}", relative(root, &entry.path));
            }
        }
    }
    let path = playlist_path(root, &playlist.name);
    let save = || -> Result<()> {
        fs::create_dir_all(playlist_dir(root))?;
        let tmp = path.with_extension(format!("{EXTENSION}.tmp"));
        fs::write(&tmp, &text)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    };
    save().with_context(|| format!("Couldn't save {}", playlist.name))
}

/// `path` as written in a playlist: relative to the playlist's folder with `/`
/// separators when it's in the music folder, else as it is.
fn relative(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(inside) => {
            let parts: Vec<_> = inside.iter().map(|part| part.to_string_lossy()).collect();
            format!("../{}", parts.join("/"))
        }
        Err(_) => path.display().to_string(),
    }
}

/// `name` trimmed, if it can be a playlist's name; else why not.
pub fn check_name(name: &str, taken: &[&str]) -> Result<String, String> {
    let name = name.trim();
    let base = name.split('.').next().unwrap_or_default().to_lowercase();
    if name.is_empty() {
        Err("Give the playlist a name".into())
    } else if name.chars().count() > MAX_NAME_CHARS {
        Err("Use 100 characters or fewer".into())
    } else if name.len() > MAX_NAME_BYTES {
        Err("That name is too long".into())
    } else if name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        Err(r#"A name can't contain \ / : * ? " < > |"#.into())
    } else if name.contains(char::is_control) {
        Err("A name can't contain tabs or line breaks".into())
    } else if name.starts_with('.') || name.ends_with(['.', ' ']) {
        Err("A name can't start with a dot or end with a dot or a space".into())
    } else if DEVICE_NAMES.contains(&base.as_str()) {
        Err("Windows doesn't allow that name".into())
    } else if let Some(existing) = taken.iter().find(|t| name_key(t) == name_key(name)) {
        Err(format!("There's already a playlist called {existing}"))
    } else {
        Ok(name.to_string())
    }
}

/// Move the items at `positions` (kept in their order) to index `to` of the
/// list without them.
pub fn move_entries<T>(items: &mut Vec<T>, positions: &[usize], to: usize) -> Result<(), String> {
    let positions: BTreeSet<usize> = positions.iter().copied().collect();
    let in_range = positions.iter().all(|&p| p < items.len());
    if !in_range || to > items.len() - positions.len() {
        return Err("The playlist changed. Try again".into());
    }
    let mut moved = Vec::with_capacity(positions.len());
    let mut rest = Vec::with_capacity(items.len() - positions.len());
    for (i, item) in items.drain(..).enumerate() {
        if positions.contains(&i) {
            moved.push(item);
        } else {
            rest.push(item);
        }
    }
    let tail = rest.split_off(to);
    items.extend(rest);
    items.extend(moved);
    items.extend(tail);
    Ok(())
}

/// Finds the library song a playlist path points to, ignoring case, `\`
/// versus `/` and Unicode composition.
pub struct Matcher {
    ids: HashMap<String, TrackId>,
}

impl Matcher {
    pub fn new(library: &Library) -> Matcher {
        let ids = library.tracks.iter().map(|t| (path_key(&t.path), t.id)).collect();
        Matcher { ids }
    }

    pub fn find(&self, path: &Path) -> Option<TrackId> {
        self.ids.get(&path_key(path)).copied()
    }
}

fn path_key(path: &Path) -> String {
    nfc(&path.to_string_lossy()).to_lowercase().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::scan;
    use crate::testutil::{TestTags, tag, write_wav};

    fn track<'a>(library: &'a Library, path: &Path) -> &'a Track {
        library.tracks.iter().find(|t| t.path == path).unwrap()
    }

    fn names(playlists: &[Playlist]) -> Vec<&str> {
        playlists.iter().map(|p| p.name.as_str()).collect()
    }

    #[test]
    fn write_then_read_round_trips_names_and_relative_paths() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (rain, plain) = (root.join("Yorushika/01 비.wav"), root.join("Animenz/a.wav"));
        write_wav(&rain, 2.0, 440.0);
        tag(
            &rain,
            &TestTags {
                title: Some("비"),
                artist: Some("Yorushika"),
                ..Default::default()
            },
        );
        write_wav(&plain, 2.0, 440.0);
        let library = scan(root, None, |_, _| {});
        let playlist = Playlist {
            name: "비 오는 날".into(),
            entries: vec![
                Entry::for_track(track(&library, &rain)),
                Entry::for_track(track(&library, &plain)),
            ],
        };

        write_playlist(root, &playlist, &library, &Matcher::new(&library)).unwrap();

        let file = playlist_path(root, "비 오는 날");
        assert_eq!(file, root.join("My Playlists/비 오는 날.m3u8"));
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            concat!(
                "#EXTM3U\n#EXTINF:2,Yorushika - 비\n../Yorushika/01 비.wav\n",
                "#EXTINF:2,a\n../Animenz/a.wav\n"
            )
        );
        let read = read_playlist(&file).unwrap();
        let paths: Vec<_> = read.entries.iter().map(|e| e.path.clone()).collect();
        assert_eq!(paths, [rain, plain]);
        assert_eq!(names(&list_playlists(root).0), ["비 오는 날"]);
    }

    #[test]
    fn reads_other_apps_path_styles() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (a, b) = (root.join("Animenz/a.wav"), root.join("With Space/b.wav"));
        let url = format!(
            "file:///{}",
            b.display().to_string().replace('\\', "/").trim_start_matches('/').replace(' ', "%20")
        );
        let text = format!(
            "\u{FEFF}#EXTM3U\n#EXTINF:215,Some Title\n{}\n..\\Animenz\\a.wav\n{url}\n",
            a.display()
        );
        let file = playlist_path(root, "Other");
        fs::create_dir_all(playlist_dir(root)).unwrap();
        fs::write(&file, text).unwrap();

        let playlist = read_playlist(&file).unwrap();

        let paths: Vec<_> = playlist.entries.iter().map(|e| e.path.clone()).collect();
        assert_eq!(paths, [a.clone(), a, b]);
        assert_eq!(playlist.entries[0].title.as_deref(), Some("Some Title"));
        assert_eq!(playlist.entries[0].duration_ms, Some(215_000));
        assert_eq!(playlist.entries[1].title, None);
    }

    #[test]
    fn matching_ignores_case_separators_and_composition() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_wav(&root.join("Sub/바다.wav"), 0.2, 440.0);
        let library = scan(root, None, |_, _| {});

        // 바다 decomposed into letters, as macOS stores file names.
        let other_spelling = root.join("SUB").join("\u{1107}\u{1161}\u{1103}\u{1161}.WAV");
        assert_eq!(Matcher::new(&library).find(&other_spelling), Some(library.tracks[0].id));
        assert_eq!(Matcher::new(&library).find(&root.join("Sub/other.wav")), None);
    }

    #[test]
    fn songs_not_in_the_library_are_written_back_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write_wav(&root.join("Animenz/a.wav"), 2.0, 440.0);
        let library = scan(root, None, |_, _| {});
        let file = playlist_path(root, "Mix");
        fs::create_dir_all(playlist_dir(root)).unwrap();
        let text = concat!(
            "#EXTM3U\n#EXTINF:100,Gone\n../missing/gone.mp3\n",
            "#EXTINF:2,a\n../Animenz/a.wav\n"
        );
        fs::write(&file, text).unwrap();

        let playlist = read_playlist(&file).unwrap();
        write_playlist(root, &playlist, &library, &Matcher::new(&library)).unwrap();

        assert_eq!(fs::read_to_string(&file).unwrap(), text);
    }

    #[test]
    fn check_name_explains_each_refusal() {
        let some = |name: &str| check_name(name, &["rainy DAYS"]);
        assert_eq!(some("  Sunny days  "), Ok("Sunny days".into()));
        assert_eq!(some("   "), Err("Give the playlist a name".into()));
        assert_eq!(some(&"a".repeat(101)), Err("Use 100 characters or fewer".into()));
        assert_eq!(some("AC/DC"), Err(r#"A name can't contain \ / : * ? " < > |"#.into()));
        let dots = "A name can't start with a dot or end with a dot or a space";
        assert_eq!(some(".hidden"), Err(dots.into()));
        assert_eq!(some("end."), Err(dots.into()));
        assert_eq!(some("con"), Err("Windows doesn't allow that name".into()));
        assert_eq!(some("LPT1.list"), Err("Windows doesn't allow that name".into()));
        assert_eq!(
            some("Rainy days"),
            Err("There's already a playlist called rainy DAYS".into())
        );
    }

    #[test]
    fn check_name_refuses_line_breaks_and_names_too_long_for_a_file() {
        let breaks = Err("A name can't contain tabs or line breaks".to_string());
        assert_eq!(check_name("Road\ntrip", &[]), breaks);
        assert_eq!(check_name("Road\ttrip", &[]), breaks);
        // 67 Hangul syllables take 201 bytes; macOS allows 255 for a whole file name.
        assert_eq!(check_name(&"가".repeat(67), &[]), Err("That name is too long".into()));
        assert_eq!(check_name(&"가".repeat(66), &[]), Ok("가".repeat(66)));
    }

    #[test]
    fn labels_with_line_breaks_stay_on_one_line() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let song = root.join("a.wav");
        write_wav(&song, 2.0, 440.0);
        let tags = TestTags {
            title: Some("Line one\nline two\r"),
            ..Default::default()
        };
        tag(&song, &tags);
        let library = scan(root, None, |_, _| {});
        let playlist = Playlist {
            name: "Mix".into(),
            entries: vec![Entry::for_track(track(&library, &song))],
        };

        write_playlist(root, &playlist, &library, &Matcher::new(&library)).unwrap();

        let read = read_playlist(&playlist_path(root, "Mix")).unwrap();
        let entries: Vec<_> =
            read.entries.iter().map(|e| (e.path.clone(), e.title.clone())).collect();
        assert_eq!(entries, [(song, Some("Line one line two".to_string()))]);
    }

    #[test]
    fn move_entries_moves_a_block() {
        let letters = || vec!['a', 'b', 'c', 'd', 'e'];
        let mut moved = letters();
        move_entries(&mut moved, &[3, 1], 0).unwrap();
        assert_eq!(moved, ['b', 'd', 'a', 'c', 'e']);
        let mut moved = letters();
        move_entries(&mut moved, &[3, 1], 3).unwrap();
        assert_eq!(moved, ['a', 'c', 'e', 'b', 'd']);
        let changed = Err("The playlist changed. Try again".to_string());
        assert_eq!(move_entries(&mut letters(), &[9], 0), changed);
        assert_eq!(move_entries(&mut letters(), &[3, 1], 4), changed);
    }

    #[test]
    fn unreadable_playlists_are_listed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(playlist_dir(root).join("Bad.m3u8")).unwrap();
        fs::write(playlist_path(root, "Good"), "#EXTM3U\n").unwrap();

        let (playlists, unreadable) = list_playlists(root);

        assert_eq!(names(&playlists), ["Good"]);
        assert_eq!(unreadable, ["Bad"]);
    }
}
