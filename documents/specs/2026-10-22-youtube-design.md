# YouTube tab: search, download, and videos in place of covers: design

> **Removed** 2026-11-05 with every video feature (the lightweight app). Kept as a record.

Status: agreed in conversation on 2026-10-22 ("approved", both halves). The terms-of-service concern was
raised first: YouTube's terms forbid downloading except through its own features or with the rights
holder's permission, and saving commercial music can infringe copyright; the person chose a built-in
downloader knowing that. The idea comes from their own tool, `C:\Users\PC\Desktop\youtube-crawl`
(Flask + yt-dlp, persistent queue, original streams).

## 1. Goal

A **YouTube** tab in the desktop app that finds videos, downloads their best audio and video, puts the
songs in the library like any other music, and plays a song's **video in place of its cover**, alongside
the lyrics.

| Question | Answer |
|---|---|
| Kind of tab | **Built-in downloader** (the app runs yt-dlp itself) |
| Tools | **Downloaded on first use** (yt-dlp, FFmpeg), checked, yt-dlp kept up to date; Node.js used for YouTube's JavaScript checks |
| Audio | **Best available, as-is**: usually Opus (`.opus`), else AAC (`.m4a`); the engine gains an Opus decoder |
| Video | **Best available, up to 4K**, video-only stream, as-is (`.webm` / `.mp4`) |
| Finding | **Search** (through yt-dlp, no API key) **and paste links** (videos, Shorts, playlists, channels) |

Facts checked on 2026-10-22: the engine (symphonia 0.5, features flac/mp3/aac/isomp4/ogg/vorbis/wav/pcm)
plays AAC in M4A but not Opus; symphonia 0.6 has no Opus decoder either. This PC has Node.js, no
yt-dlp, no FFmpeg, no cmake. The crawler's `.venv` was made on a Mac and can't be reused.

## 2. What the person sees

### 2.1 The tab

```
┌ Songs Albums Artists Genres Playlists  [YouTube] ──────────────────────┐
│ 🔍 Search YouTube…                     [Paste links ▾]                 │
│ ┌thumb┐ Yorushika - Haru (MV)        ヨルシカ · 4:31     [↓ Download]  │
│ ┌thumb┐ Haru (Live)                  ヨルシカ · 5:02     [✓ In library]│
│ ── Downloads ─────────────────────────────────────────────────────────  │
│ ▶ Haru (MV)     audio ✓  video ███████░░ 61%  · 38 MB of 62 MB · 0:12 │
│ ⏸ Kessoku - …  queued                                 [Cancel]         │
│ ✕ Members-only video: “Join this channel to get access”     [Try again]│
│ Download only what you have the right to keep.                          │
└────────────────────────────────────────────────────────────────────────┘
```

- A sixth tab, **YouTube**, after Playlists.
- **Search** (Enter in the box) lists up to 20 results: thumbnail, title, channel, length, and
  **Download** (or **✓ In library** when a song with that video id is in the library, or **Queued** /
  **Downloading** when it's in the queue).
- **Paste links ▾** opens a box for links, one per line: videos, Shorts, playlists, channels. A playlist
  downloads whole; a channel takes its newest **50** videos (a number field, 1–500). Links that aren't
  YouTube videos, Shorts, playlists or channels are refused with "Use a youtube.com or youtu.be video,
  playlist or channel link".
- **Downloads** below the results, newest first, one running at a time: title, a line for **audio** and
  one for **video** (each queued / percent / ✓), size so far of total, time left; **Cancel** while queued
  or running, **Try again** when failed, cancelled or interrupted; finished ones show ✓ and can be
  cleared (**Clear finished**).
- Live streams and premieres are skipped. Members-only, private, removed and age-restricted videos fail
  with YouTube's own reason; there is no cookies option.
- The line "Download only what you have the right to keep." sits under the list.
- **First use:** opening the tab with the tools missing shows "Getting the download tools… 42%"
  (yt-dlp ~18 MB, FFmpeg ~90 MB); Search and Download wait until they're ready. If it fails: "Couldn't
  download the YouTube tools: <reason>" with **Try again**.

### 2.2 What's saved, and the library

- Under the music folder: `YouTube/<channel>/<title> [<id>].opus` (or `.m4a`) and, beside it,
  `<title> [<id>].video.webm` (or `.video.mp4`). Names are made safe for Windows (no `<>:"/\|?*`, no
  trailing dots or spaces, at most 150 characters before ` [<id>]`).
- Tags written by the app (lofty, as Edit… does):
  - **Title:** the video's title; when it reads `Artist - Title` (or `Artist – Title`), the part after
    the dash.
  - **Artist:** the part before that dash, else the channel name without YouTube's ` - Topic` suffix.
  - **Album:** the playlist's title when downloaded from a playlist, else `YouTube`.
  - **Cover:** the video's thumbnail (the largest available, as JPEG).
- The folder is rescanned when a download finishes, so the song appears in Songs, Albums, Artists and
  Genres; it plays, queues, edits and goes into playlists like any song.

### 2.3 Video in place of the cover

- When the playing song has a video file and **Settings → Appearance → Show videos** is on (the
  default), the video plays where the cover is: the now-playing cover in the panel and the cover in the
  full-window lyrics view. It is clipped to the cover's shape in each look (rounded, circular, record).
- It is **muted**; the sound is the audio file through the engine (so Lossless, the queue and media keys
  work as for any song). It follows the player: plays and pauses with it, jumps when seeking, and is
  nudged back when it drifts more than **0.25 s** from the song's position.
- With reduced motion, or Show videos off, the cover shows as before. A video that can't load falls back
  to the cover silently.

## 3. How it works

### 3.1 The tools (`desktop/src/youtube/tools.rs`)

- Kept in `<app cache dir>/tools/`. yt-dlp: the official `yt-dlp.exe` from the latest GitHub release,
  checked against that release's published `SHA2-256SUMS`. FFmpeg: an official release build (BtbN's
  GitHub `ffmpeg-master-latest-win64-gpl` zip or gyan.dev essentials, pinned by the plan with its
  checksum), `ffmpeg.exe` and `ffprobe.exe` extracted.
- Downloads go to `.part` files and are renamed only after the checksum matches (as the cutout model).
- yt-dlp updates itself (`yt-dlp -U`) at most once a day, before a download.
- JavaScript runtime for YouTube's checks: `node` on PATH (`--js-runtimes node`); without it, Deno is
  downloaded the same way.
- macOS: the tab says "Install yt-dlp and FFmpeg with Homebrew: brew install yt-dlp ffmpeg" and uses
  them from PATH.
- Events: `youtube-tools { state: "downloading" | "ready" | "failed", progress, error? }`.

### 3.2 Search

`yt-dlp --ignore-config --flat-playlist -J "ytsearch20:<words>"`, parsed as JSON: `id`, `title`,
`channel`, `duration`, the best thumbnail URL. The window's Content Security Policy allows images from
`https://i.ytimg.com` (images only).

### 3.3 Downloads (`desktop/src/youtube/jobs.rs`, `ytdlp.rs`)

- One worker thread, one job at a time, a persisted queue in `<config>/youtube/jobs.json` written
  atomically (temp + flush + rename). On start, jobs that were running become **interrupted**.
- A link that names a playlist or channel is expanded first (`--flat-playlist -J`) into one job per
  video (channel: the newest N), each remembering its album (playlist title) when from a playlist.
- Per job, two yt-dlp runs (`--ignore-config --no-playlist --newline --continue --no-overwrites`,
  machine-readable `--print` / `--progress-template` lines as in the crawler, `--js-runtimes node`,
  `--ffmpeg-location <tools>`):
  1. **Audio:** `-f bestaudio -x --audio-format best` (no re-encode: Opus → `.opus`, AAC → `.m4a`).
  2. **Video:** `-f bestvideo` (video only, up to 2160p, as-is), saved as `….video.<ext>`.
  3. **Thumbnail** and info (`--write-thumbnail --convert-thumbnails jpg --skip-download` folded into
     run 1), then the app writes the tags (§2.2) and deletes the thumbnail and info files.
- Live / upcoming videos are filtered (`--match-filters "!is_live & live_status !=? is_upcoming"`).
- **Cancel** stops yt-dlp and its FFmpeg (Windows: the process tree); partial files stay for **Try
  again**, which resumes them (`--continue`). Clearing a cancelled job deletes its partial files.
- A job whose audio succeeds but video fails is **done without video** ("No video: <reason>").
- Events: `youtube-jobs { jobs }` on every change (throttled to 4 per second during progress).
- Commands: `youtube_status`, `youtube_search(query)`, `youtube_add(links | ids, channel_limit)`,
  `youtube_cancel(id)`, `youtube_retry(id)`, `youtube_clear_finished()`, `youtube_retry_tools()`.

### 3.4 Opus in the engine

- `core` registers an Opus decoder with symphonia's codec registry used by the engine, and the library
  scan accepts `.opus`.
- Preferred: the pure-Rust `opus-decoder` crate (MIT/Apache-2.0; no C build tools on Windows or Mac).
  The plan's first step decodes a real YouTube Opus file with it and with FFmpeg and requires a close
  match (SNR ≥ 50 dB over the whole file); if it falls short, the plan switches to libopus compiled in.
- Opus is 48 kHz; Lossless (exclusive) opens the device at 48 kHz for it as for any file.

### 3.5 Videos in the library and the window

- The scan looks beside each audio file for `<stem>.video.webm` or `<stem>.video.mp4` and records it on
  the track (`video: Option<PathBuf>`, cached with the library).
- The window loads a video from `artwork://localhost/video/<track id>` (the app's own protocol), served
  with HTTP byte ranges (`Range` / `206 Partial Content`, `Accept-Ranges: bytes`) so `<video>` can seek
  through files of any size without reading them whole.
- `player.js` / `main.js` put a muted, `playsinline` `<video>` over the cover in `.np-cover` and
  `.lv-cover` when the current song has a video and Show videos is on; `html[data-video]` lets looks
  adjust. Sync: on `player-state` play/pause/seek; on `player-position`, if
  `|video.currentTime − positionMs/1000| > 0.25` set `currentTime`.
- Settings: `show_videos: bool` (default true) in `settings.json`, a switch in Appearance.

## 4. Errors

| Case | What the person gets |
|---|---|
| Tools can't be downloaded / checksum mismatch | "Couldn't download the YouTube tools: <reason>", Try again |
| Offline / YouTube unreachable during search | "Couldn't reach YouTube" under the search box |
| Unavailable, private, members-only, age-restricted | The job fails with YouTube's reason, Try again |
| Video stream fails, audio fine | Song added without video, "No video: <reason>" on the job |
| Disk full / can't write | The job fails with the reason; partial files are removed |
| App closed mid-download | Job shows Interrupted, Try again resumes |
| Link that isn't YouTube | Refused before queuing, with the message in §2.1 |
| Same video queued twice | The existing job is shown; no second job |
| Video file missing or won't play | The cover shows |

## 5. Testing

- **Rust:** URL checks (the crawler's accepted forms and refusals); tag naming (`Artist - Title`, en dash,
  ` - Topic`, playlist album); safe file names; the job queue with a fake yt-dlp script (order, one at a
  time, cancel, interrupted on restart, Try again, duplicate links, audio-ok-video-failed); progress line
  parsing; the video sidecar scan; byte-range responses (start, middle, end, invalid range → 416); the
  Opus decoder against FFmpeg's decode; the tools download (size/checksum, `.part` replaced).
- **UI (node --test):** pure helpers for the tab (result state: Download / ✓ In library / Queued; job
  line text; time left) and the video sync decision (seek or not).
- **Browser harness:** the tab with the mock (search results, paste links, a download's progress,
  cancel, failure, tools download); the video replacing the cover in every look, muted, following
  play/pause/seek; Show videos off; reduced motion; contrast and focus; 820 / 960 px.
- **Real app:** a test copy downloads the tools, searches, downloads one short Creative-Commons video
  (audio Opus + video), the song appears with tags and cover, plays through the engine with its video in
  the panel and the lyrics view, in sync after a seek.
