# Lyrics as .lrc files beside songs: design

Status: agreed in conversation on 2026-10-26 ("approved"); this spec awaits review.

## 1. Goal

Make the songs' lyrics travel with the music: on another PC running this app, and in other players (phone or
desktop: Poweramp, Musicolet, foobar2000…). Today all lyrics live only in the app's cache
(`%LOCALAPPDATA%\com.musicplayer.desktop\lyrics-cache.json`): 369 synced and 17 plain songs, plus the person's
own lyrics and Sync… results.

Choices the person made:

| Question | Answer |
|---|---|
| Who reads them | Both: this app on another device, and other players |
| Where | Beside each song, with the song's name (`music/Aimer/After Rain.lrc`), since that is where other players look; not a hidden `music/.lyrics/` folder |

## 2. What the person sees

- **Files:** a `.lrc` file beside every song whose lyrics are synced or plain. Instrumental songs and songs
  without lyrics get no file. The songs' own audio files are never opened for writing.
- **Settings → Lyrics:** a switch, **Save lyrics as .lrc files beside songs**, on by default.
  - Help text: "Other players and this app on other PCs read them."
  - When on, the switch writes the missing files in the background, then keeps them up to date.
  - When off, it writes nothing; files already written stay.
  - A line under it: "Saved lyrics for 386 songs"; with failures, "Saved lyrics for 383 songs · Couldn't save 3".
- **On another PC:** a copied `music/` folder shows its lyrics at once, with no lookups.
- **Files from elsewhere:** a `.lrc` the app didn't write is used as the song's lyrics and never changed. That
  includes one from TIDAL Downloader or another player, and one the person edited and saved as their own.

## 3. How it works

### 3.1 The file

UTF-8 without a byte-order mark, lines ending in `\n`:

```
[ti:After Rain]
[ar:Aimer]
[re:Music Player]
[00:12.34]first line
[00:18.02]second line
```

- `[ti:]` and `[ar:]` come from the song's tags, and are left out when blank.
- `[re:Music Player]` marks the file as the app's; nothing else does.
- **Synced** lyrics: one line per lyric line, `[mm:ss.xx]text`. Minutes are two digits (more past 99), and
  hundredths are rounded (as Sync… writes).
- **Plain** lyrics: the text's lines, unchanged, without stamps.

The file name is the song's file name with its extension replaced by `.lrc`. `Song.flac` becomes `Song.lrc`.

### 3.2 Whose file it is

A file is the app's when its first 10 lines include `[re:Music Player]`. The app writes, replaces or removes only
its own files; any other `.lrc` is the person's, or another app's.

### 3.3 Reading

`find` (lyrics/find.rs) looks, in order:

1. at the song's embedded lyrics (as now);
2. at its `.lrc`;
3. at LRCLIB, then NetEase (as now).

A `.lrc` is read with `parse_lrc` and becomes `Source::File`, like embedded lyrics.

**A file that isn't the app's wins over the cache.** On each lookup and each display (`get_lyrics`), a song whose
`.lrc` isn't the app's and changed since the cache entry was made (file time or size) takes its lyrics from that
file. The cache entry records the `.lrc`'s stamp: `lrc: Option<(u64, u64)>`, with serde default `None`. The app's
own `.lrc` is only a copy of the cache, and is never read back while the cache has the song.

### 3.4 Writing

Every place that records lyrics into the cache calls `sidecar::save(song, lyrics)`: the background pass,
`get_lyrics`, `choose_lyrics`, `own_lyrics`/Sync…, and the NetEase and timing passes.

- **Synced or plain**, with no `.lrc` or one that is the app's: write it.
- **None or instrumental** with the app's `.lrc`: remove it. This happens, for example, after "No lyrics for this
  song".
- **A `.lrc` that isn't the app's:** do nothing.
- **The switch off:** do nothing.

Writes go to `Song.lrc.tmp`, which is then renamed over `Song.lrc`. A write that fails (read-only folder, disk
full) is skipped and counted.

**The sweep:** when the switch is on (at start, and whenever it is turned on), a background worker goes through
the library once. It writes the files that are missing, or whose content differs from the cache, for every song
whose cached lyrics are synced or plain. It works one song at a time, without blocking playback, and is idle when
done. Progress is the Settings line.

### 3.5 Songs that move

- **Match videos** sends a YouTube download to the Recycle Bin. Its `.lrc` goes to the Recycle Bin with it, if
  it is the app's.
- A song renamed or moved outside the app leaves its `.lrc` behind under the old name; the app doesn't know of the
  rename.

### 3.6 Units

| Unit | File | Purpose |
|---|---|---|
| `sidecar` | `desktop/src/lyrics/sidecar.rs` (new) | Pure parts: `path_for(song)`, `render(lyrics, title, artist) -> Option<String>`, `is_ours(text)`. File parts: `read(song) -> Option<(Lyrics, ours, stamp)>`, `save(song, lyrics, title, artist) -> Result<Saved, io::Error>`, `remove_ours(song)` |
| The sweep | `desktop/src/lyrics/sidecar.rs` (`SidecarSweep`) | The worker; counts saved and failed |
| `find` | `desktop/src/lyrics/find.rs` | The `.lrc` step (§3.3) |
| Cache | `desktop/src/lyrics/cache.rs` | `Entry.lrc` stamp |
| Writers | `pass.rs`, `commands.rs` (`get_lyrics`, `choose_lyrics`, `own_lyrics`), `videomatch/apply.rs` (recycle) | Call `sidecar::save` / recycle the `.lrc` |
| Setting | `settings.rs` `lyrics_files` (default `true`), command `set_lyrics_files`, event `lyrics-files { saved, failed }` | §2 |
| UI | `index.html`, `settings.js`, `main.js` | The switch and line |

## 4. Errors

| Situation | Result |
|---|---|
| A folder can't be written to, or the disk is full | That file is skipped and counted under "Couldn't save N"; nothing else fails |
| A `.lrc` isn't UTF-8 (another app's, in a legacy encoding) | Read with the same decoding as Open .lrc file… (UTF-8 or UTF-16 with a byte-order mark); otherwise ignored, as if it weren't there, and never overwritten |
| The app's `.lrc` was edited by hand but kept its tag | Treated as the app's, and replaced from the cache on the next change. To keep an edit, remove the `[re:Music Player]` line, which makes the file the person's |
| A song with two files of the same name (`Song.flac` and `Song.mp3` in one folder) | Both map to `Song.lrc`. The one written last wins. This is rare; accepted |

## 5. Testing

- **`sidecar` (unit):**
  - `render` for synced, plain, none and instrumental, with and without a title and artist;
  - `path_for` (`.flac`, `.opus`, `.m4a`; a name with dots);
  - `is_ours` with the tag on line 1, on line 4, and absent;
  - `save` writes, replaces the app's file and leaves another file alone;
  - `remove_ours` removes only the app's file;
  - a failed write (read-only file) is counted, not raised.
- **`find`:** a song with a `.lrc` and no tags gives `Source::File` with no request to the fake server; a
  non-app `.lrc` that changed replaces a cached LRCLIB entry.
- **The sweep:** writes missing files, rewrites the app's files that differ, skips non-app files, counts failures,
  and does nothing with the switch off.
- **Match videos:** recycling a download also recycles its `.lrc`, through the same fake `recycle` the tests use.
- **UI (mock):** the switch and the line.
- **By hand at the end:** with the person's player closed, run the sweep on the real library. Report the count,
  check a few files open in a text editor as expected, and confirm the songs' audio files are unchanged (time
  and size) and TIDAL Downloader's files untouched.
