# .lrc files follow renamed songs, and same-name songs get their own: design

Status: agreed in conversation on 2026-10-26 ("ok"); this spec awaits review.
Extends `docs/superpowers/specs/2026-10-26-lrc-files-design.md`. It closes two gaps that spec accepted in §3.5 and
§4.

## 1. Goal

- **Renames and moves:** a song renamed or moved outside the app (Explorer, TIDAL Downloader) keeps its lyrics.
  Its `.lrc`, and its entry in the lyrics cache, follow it. The app itself never renames songs.
- **Same name:** two songs with the same name in one folder (`Song.flac` and `Song.mp3`) each get their own
  `.lrc`.

## 2. What the person sees

- **A renamed or moved song** shows its lyrics after the next library scan (refresh, or the app starting), as
  before, without a lookup. Its `.lrc` sits beside it under its new name. Its pinned choice, own lyrics or Sync…
  result stays.
- **A song renamed and re-tagged at once,** or one of several songs that could be the match, isn't matched. Its
  old `.lrc` stays under the old name, and the song's lyrics are found again by the usual lookup.
- **`Song.flac` and `Song.mp3` in one folder:** the first in the order below keeps `Song.lrc`, and the other gets
  `Song.mp3.lrc`.
- Nothing new in Settings.

## 3. How it works

### 3.1 The length tag

The app's files gain `[length:mm:ss]`, the standard LRC tag, after `[ar:]`. It is the song's length, rounded to
the second, and left out when the song's length is unknown. Example:

```
[ti:451]
[ar:Yorushika]
[length:03:46]
[re:Music Player]
[00:00.79]あの太陽を見てた
```

`parse_lrc` already ignores it, as an ID tag. The 386 existing files lack it; the next sweep rewrites them once,
since their content differs.

### 3.2 Names for songs that share a name

The sweep, on every new library, groups the songs by folder and file stem (case-insensitively, as Windows does).
In a group of two or more:

- the first by extension rank keeps `Stem.lrc`;
- every other song gets `Stem.<ext>.lrc` (for example `Song.mp3.lrc`).

Extension rank: `flac`, `wav`, `aiff`, `m4a`, `alac`, `mp3`, `aac`, `ogg`, `opus`, `webm`, then any other
extension, alphabetically. Equal ranks are ordered by full file name.

`sidecar::path_for(song)` reads these exceptions from a map that the sweep sets: song path → its `.lrc` path. A
song not in the map keeps `Stem.lrc`. The map lives in `Sidecars`. A process-wide `RwLock<HashMap>` makes the free
function `path_for` see it, so every caller (find, cache, Match videos) stays as it is.

### 3.3 Following renames and moves

At the start of each sweep walk (after a scan), and before writing any files:

1. **Leftovers:** every `.lrc` under the library folder that is the app's (`is_ours`) and that no current song's
   `path_for` points to.
2. **Their song:** for each leftover, read its `[ti:]`, `[ar:]` and `[length:]`. The candidates are the songs that:
   - have no `.lrc` at their `path_for`;
   - have the same title and artist (`names_match`);
   - when the leftover has a length, are within 2 s of it.
3. **Exactly one candidate:**
   - move the leftover to the candidate's `path_for` with a rename, unless something is already there;
   - move the song's cache entry to the new path, if the old path has an entry and the new one has none. The entry
     keeps everything: lyrics, source, pinned, finder and its stamps.

   A renamed file keeps its modified time and size, so the entry is current at once and needs no lookup.
4. **Zero or several candidates:** leave the leftover where it is. Each candidate is used at most once per walk; a
   song two leftovers both match takes neither.

The cache is saved after moving entries. The library folder is walked with `std::fs::read_dir`, recursively,
skipping folders that can't be read.

### 3.4 Units

| Unit | File | Purpose |
|---|---|---|
| `render(…, length_ms)` | `sidecar.rs` | The `[length:]` line |
| `read_header(text) -> Header { title, artist, length_s }` | `sidecar.rs` | `names_match` uses it too |
| `shared_names(songs) -> HashMap<PathBuf, PathBuf>` | `sidecar.rs` | Pure: §3.2 |
| `path_for` | `sidecar.rs` | Consults the map |
| `follow(root, songs, names, cache) -> Followed { moved, left }` | `sidecar.rs` | §3.3 |
| `LyricsCache::move_entry(from, to) -> bool` | `cache.rs` | Moves an entry when `to` has none |
| `Sidecars.names` | `sidecar.rs` | Gains the length: `(title, artist, duration_ms)` |
| The sweep | `sidecar.rs` | Gets the library root with the songs (`set_library(root, songs)`) and runs `shared_names`, then `follow`, then the walk |
| backend | `backend.rs` | Passes the library root to `sweep.set_library` |

## 4. Errors

| Situation | Result |
|---|---|
| A rename fails (the target appeared meanwhile, or no access) | That leftover stays; it is counted under "Couldn't save" |
| The library folder or a subfolder can't be read | Skipped; no leftovers found there |
| A leftover's header has no title | Never matched (it has nothing to match on) |

## 5. Testing

- **`render`:** the length line, and none without a length. `parse_lrc` reads the file back without it.
- **`shared_names`:** `Song.flac` + `Song.mp3` (FLAC keeps `Song.lrc`, `Song.mp3.lrc` for the other);
  `song.FLAC` + `Song.mp3` (one group, ignoring case); three files; unique names give no entries.
- **`follow`:**
  - a rename in one folder moves the `.lrc` and the cache entry, and afterwards `needs_check` is false (no lookup);
  - a move to another folder;
  - two candidates leave the leftover alone;
  - a length 5 s off isn't matched;
  - another app's leftover isn't touched;
  - a target that already has a `.lrc` isn't overwritten;
  - when `Song.flac` goes, the pair's `Song.mp3.lrc` becomes a leftover and moves to `Song.lrc`.
- **The sweep:** existing files without `[length:]` are rewritten once.
- **By hand at the end,** with the player closed:
  - rename one song in Explorer, run the sweep on the real library, and check that its `.lrc` and cache entry
    followed it;
  - rename it back;
  - check that no audio file changed.
