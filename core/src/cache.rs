//! Remembers tags between scans, keyed by path, modification time and size.
//!
//! The cache is an optimisation only: a missing, corrupt or foreign file is
//! treated as empty, and failing to write it never fails a scan.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::library::TrackMeta;

/// Bumped whenever `TrackMeta` gains a field, so older caches are re-read.
const VERSION: u32 = 2;

#[derive(Serialize, Deserialize)]
struct CacheFile {
    version: u32,
    root: PathBuf,
    entries: Vec<Entry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Entry {
    pub path: PathBuf,
    pub mtime_ms: u64,
    pub size: u64,
    pub meta: TrackMeta,
}

/// `(modified time in ms since the epoch, size)`, or `None` if unavailable.
pub(crate) fn stamp(path: &Path) -> Option<(u64, u64)> {
    let metadata = fs::metadata(path).ok()?;
    let modified = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((modified.as_millis() as u64, metadata.len()))
}

/// Entries cached for `root`, keyed by path.
pub(crate) fn load(path: &Path, root: &Path) -> HashMap<PathBuf, Entry> {
    let Ok(text) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    match serde_json::from_str::<CacheFile>(&text) {
        Ok(file) if file.version == VERSION && file.root == root => file
            .entries
            .into_iter()
            .map(|e| (e.path.clone(), e))
            .collect(),
        _ => HashMap::new(),
    }
}

/// Replace the cache with `entries`, writing to a temporary file first.
pub(crate) fn save(path: &Path, root: &Path, entries: Vec<Entry>) -> io::Result<()> {
    let file = CacheFile {
        version: VERSION,
        root: root.to_path_buf(),
        entries,
    };
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string(&file)?)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use serde_json::Value;

    use crate::scan;
    use crate::testutil::{TestTags, tag, write_wav};

    fn tagged(path: &Path, secs: f32) {
        write_wav(path, secs, 440.0);
        tag(
            path,
            &TestTags {
                title: Some("Tagged"),
                ..Default::default()
            },
        );
    }

    fn edit_json(cache: &Path, edit: impl FnOnce(&mut Value)) {
        let mut json: Value = serde_json::from_str(&fs::read_to_string(cache).unwrap()).unwrap();
        edit(&mut json);
        fs::write(cache, json.to_string()).unwrap();
    }

    /// Overwrite every cached title, so a scan that uses the cache shows `title`.
    fn tamper(cache: &Path, title: &str) {
        edit_json(cache, |json| {
            for entry in json["entries"].as_array_mut().unwrap() {
                entry["meta"]["title"] = title.into();
            }
        });
    }

    fn cache_entry_count(cache: &Path) -> usize {
        let json: Value = serde_json::from_str(&fs::read_to_string(cache).unwrap()).unwrap();
        json["entries"].as_array().unwrap().len()
    }

    #[test]
    fn second_scan_reuses_cache() {
        let dir = tempfile::tempdir().unwrap();
        let (root, cache) = (dir.path().join("music"), dir.path().join("cache.json"));
        tagged(&root.join("a.wav"), 0.2);
        scan(&root, Some(&cache), |_, _| {});
        tamper(&cache, "FROM CACHE");
        assert_eq!(
            scan(&root, Some(&cache), |_, _| {}).tracks[0].meta.title,
            "FROM CACHE"
        );
    }

    #[test]
    fn changed_file_is_reread() {
        let dir = tempfile::tempdir().unwrap();
        let (root, cache) = (dir.path().join("music"), dir.path().join("cache.json"));
        tagged(&root.join("a.wav"), 0.2);
        scan(&root, Some(&cache), |_, _| {});
        tamper(&cache, "FROM CACHE");
        tagged(&root.join("a.wav"), 0.4);
        assert_eq!(
            scan(&root, Some(&cache), |_, _| {}).tracks[0].meta.title,
            "Tagged"
        );
    }

    #[test]
    fn deleted_files_are_pruned() {
        let dir = tempfile::tempdir().unwrap();
        let (root, cache) = (dir.path().join("music"), dir.path().join("cache.json"));
        tagged(&root.join("a.wav"), 0.2);
        tagged(&root.join("b.wav"), 0.2);
        scan(&root, Some(&cache), |_, _| {});
        fs::remove_file(root.join("a.wav")).unwrap();
        scan(&root, Some(&cache), |_, _| {});
        assert_eq!(cache_entry_count(&cache), 1);
    }

    #[test]
    fn corrupt_cache_is_ignored_and_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let (root, cache) = (dir.path().join("music"), dir.path().join("cache.json"));
        tagged(&root.join("a.wav"), 0.2);
        fs::write(&cache, "not json").unwrap();
        assert_eq!(scan(&root, Some(&cache), |_, _| {}).tracks.len(), 1);
        let rewritten = fs::read_to_string(&cache).unwrap();
        assert!(serde_json::from_str::<Value>(&rewritten).is_ok());
    }

    #[test]
    fn version_1_cache_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let (root, cache) = (dir.path().join("music"), dir.path().join("cache.json"));
        tagged(&root.join("a.wav"), 0.2);
        scan(&root, Some(&cache), |_, _| {});
        tamper(&cache, "FROM CACHE");
        edit_json(&cache, |json| json["version"] = 1.into());
        assert_eq!(
            scan(&root, Some(&cache), |_, _| {}).tracks[0].meta.title,
            "Tagged"
        );
    }

    #[test]
    fn cache_for_other_root_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let (root, cache) = (dir.path().join("music"), dir.path().join("cache.json"));
        tagged(&root.join("a.wav"), 0.2);
        scan(&root, Some(&cache), |_, _| {});
        tamper(&cache, "FROM CACHE");
        edit_json(&cache, |json| json["root"] = "elsewhere".into());
        assert_eq!(
            scan(&root, Some(&cache), |_, _| {}).tracks[0].meta.title,
            "Tagged"
        );
    }
}
