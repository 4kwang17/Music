# Native Linux UI (egui): design

> **Superseded** (2026-11-06) by `2026-11-05-egui-everywhere-design.md`: one egui app on every system;
> the Tauri app was deleted in phase 6. Kept for its measurements and reasoning.

Status: the person approved the direction on 2026-11-04 after the measurements below ("approved, mac and
windows can stay on webkit"), and this spec on 2026-11-05 ("approved"). Amended on 2026-11-05: the person
removed every video feature, YouTube included, from the app on all three systems (§12). Amended again on
2026-11-05: the person made the app a lightweight music player, removing timing lyrics on this PC, Shazam,
the looks' picture galleries and cut-outs, and the phone page (§13). Calls marked
**(my call)** were made by me, not the person.

## 1. Why

On Linux the app is drawn by WebKitGTK, and on the person's laptop it is choppy. The laptop has an Intel Arrow
Lake iGPU (which drives the 144 Hz screen) and an RTX 5070 Laptop. A throwaway test
(`spikes/egui-test/`) drew the two slowest screens in egui and measured both apps on the same song (a 4K60 AV1
video with synced lyrics), on the Intel GPU unless noted:

| Full lyrics view | Frame rate | Worst frame | Hitches per 5 s |
|---|---|---|---|
| App (WebKit), as used (video in mpv's window) | 15–46 fps | 150–233 ms | 20–31 |
| App, videos off | 24–54 fps | 81–141 ms | 18–50 |
| App, videos off, costly blurs removed by CSS | 31–58 fps | 58–78 ms | 17–64 |
| egui, every effect on | ~142 fps | 14–28 ms | 2–12 |

| Big 4K60 video, egui + libmpv | Window fps | Video frames/s | CPU |
|---|---|---|---|
| Intel, mpv default profile | 29 | 29 | 5% |
| Intel, mpv `profile=fast` | 65–74 | 60 | 8–11% |
| NVIDIA (render offload) | 122–131 | 60 | 9–12% |

WebKit never passes 60 fps on this screen, stays choppy even without its blurs, and cannot use the NVIDIA GPU
(with offload it fell back to drawing on the CPU: 87% of a core). CSS work can't close the gap, so the Linux UI
moves to egui.

The person decided:

| Question | Answer |
|---|---|
| Which systems | **Windows and macOS keep the Tauri/WebKit app.** Only Linux gets the egui UI |
| How Windows and macOS are checked | I check that they compile; **the person runs the app on their Windows PC (and Mac)** before step 1 is merged |
| Video | **Removed everywhere**: no video playback, no YouTube tab or downloads, on all three systems (§12) |

The video measurements above are kept as the record of why; with video gone, the egui app draws with the Intel
GPU only. The earlier choice of a **Draw with the NVIDIA GPU** setting existed for smooth video and is dropped
with it **(my call)**.

## 2. Goals

1. **Smooth on this laptop, on the Intel GPU.** Measured the same way as the spike (its stats overlay, 20 s
   runs, window in front) **(my call on the numbers)**: on every screen (lyrics view, lists, dialogs), median
   frame at the screen's refresh rate, worst frame ≤ 33 ms, ≤ 5 hitches per 5 s.
2. **No video.** Neither app plays videos, downloads from YouTube, or links videos to songs (§12).
3. **Everything the Linux app does today**, see §5 for the list, with the same keyboard shortcuts (README's
   table).
4. **All nine looks, light and dark, and the eleven accents**, recognisably the same as on Windows (§6).
5. **The same files.** It reads and writes the same `settings.json`, library cache, playlists, aliases,
   lyrics cache, photos and look pictures, in the same folders
   (`~/.config/com.musicplayer.desktop/`, `~/.cache/com.musicplayer.desktop/`). A settings file written on
   Linux still opens on Windows and back.

## 3. Non-goals and anti-goals

Non-goals:
- egui on Windows or macOS.
- New features, or changes to the web UI. The web UI's behaviour is the spec for the egui one.
- Pixel-identical looks. Close enough that someone who knows the look recognises it.
- Full screen-reader support. egui's AccessKit output is turned on, but matching WebKit isn't a goal.

Anti-goals (a failure even if it runs):
- Breaking or changing the Windows/macOS app. Its tests and its behaviour must stay as they are.
- New logic in a UI. Anything that isn't drawing or input goes in the shared backend, so a fix lands in both.
  The logic that already lives in the web UI's JavaScript is the one exception (§4.3).
- Korean or Japanese text that can't be typed (IME) or shows as boxes.
- Smoothness that slips back below the goals as screens get added.

## 4. Shape of the code

### 4.1 The backend crate (new): `backend/`, crate `music-backend`

Everything in `desktop/src/` that isn't Tauri glue moves here: `AppState` and the modules (lyrics, genres,
photos, playlists, settings, aliases, textmatch, media). The video and YouTube modules are gone by then (§12),
and timing, recognize, host, pictures, cutter, cutout, model, lobby and audio16k since (§13). Its tests move with it. It
must not depend on `tauri`.

The Tauri ties are replaced like this:

| Today | In the backend |
|---|---|
| `AppHandle::emit("name", payload)` | an `Events` trait the UI supplies: `fn send(&self, event: Event)`. `Event` is an enum with one variant per event name used today (`player-state`, `player-position`, `library-changed`, `lyrics-changed`, …), carrying the same payload types |
| `app.state::<AppState>()` | an `Arc<Backend>` (holding `AppState` and the `Events`) passed to whoever needs it |
| `#[tauri::command]` functions in `commands.rs` | methods on `Backend` with the same names, arguments and return types (the DTOs) |
| `tauri::http::Response` for the `cover:` / `artwork:` protocols and lobby | a plain `Reply { status, mime, headers, body }` |
| `app.path().app_config_dir()` / `app_cache_dir()` | `Paths::for_identifier("com.musicplayer.desktop")`, giving exactly the folders Tauri gives on each OS (tested against Tauri's resolver in the desktop crate) |
| File pickers (`tauri_plugin_dialog`) inside commands | the UI picks the file, then calls the backend with the path |
| `media.rs` taking the window from the app | the UI passes the window handle (Windows needs it; Linux doesn't) |

`desktop/` becomes thin: Tauri setup, one-line command wrappers, an `Events` that forwards each event to the
webview under its current name with the same JSON, and the protocol handlers wrapping `Reply`. The web UI
doesn't change at all.

This step comes first and ships alone (§8, phase 1): the Tauri app on all three systems, behaving exactly as
before.

### 4.2 The egui app (new): `linux/`, crate `music-linux`, binary `music-player` **(my call on names)**

Linux-only (a `compile_error!` elsewhere). eframe with the glow renderer, Wayland and X11. It calls `Backend`
directly and receives `Event`s on a channel; it repaints when one arrives and while something moves.

Parts:
- **`gfx/`**: the GPU layer from the spike, kept as the starting point: one paint callback per frame, Dual Kawase
  blur on half-resolution buffers, rounded cards drawn by an SDF shader (shadow, rim, inner shadow, sheen,
  glow), the drifting cover backdrop. Glass panes sample a blurred copy of what's behind them. Blurred results
  are cached and only redrawn when what's under them changes.
- **`ui/`**: the screens (§5), one module per web UI module where that fits.
- **`looks/`**: the looks (§6).
- **`app/`**: single instance (a Unix socket in `$XDG_RUNTIME_DIR`; a second launch asks the first to show
  itself and exits), window size remembered in `settings.json` (Wayland doesn't allow position), file pickers
  through `rfd` (the XDG portal), media keys and MPRIS through the backend's `media`.

Text: system fonts found through fontconfig. Noto Sans CJK (KR and JP) is always in the fallback list. The
looks' Windows fonts (Bahnschrift, Segoe UI, Cascadia Mono, …) map to the nearest installed Linux font, chosen
once per look **(my call)**.

### 4.3 Logic that lives in the web UI today **(my call)**

Some behaviour is in JavaScript, with node tests in `desktop/ui-dev/tests/`: `groups.js` (Albums, Artists and
Genres groups, artist splitting, name keys; also served to the phone page), `aliases.js` (which name shows,
the language, alias search terms; it sends shown names back through `set_shown_names`), `tracklist.js` (search
matching, sort order, when a list can be reordered), `sync.js` (tap to sync, building the
LRC), `lyrics.js` (`sungIndex`) and `appearance.js` (old looks mapped to new ones).

This is ported to Rust in the backend, for the egui app; the JavaScript stays as it is, so the web UI and the
phone page don't change. To keep the two in step, the test cases move into shared JSON files (under
`backend/tests/cases/`) that both the node tests and the Rust tests read. Changing the node tests to read them
is the only change on the web side. Moving this logic into the backend for both UIs instead would change the
Windows and macOS app and put a backend call on every search keystroke, which the person's "Windows and macOS
stay on WebKit" argues against.

### 4.4 The workspace

Members: `core`, `tui`, `backend`, `desktop`, `linux`. `desktop` still builds on Linux so the web UI can be
developed and its tests run there, but the Linux app people run is `music-linux` **(my call)**. A
`.desktop` file and icon are installed by a small `linux/install.sh` (to `~/.local`).

## 5. What has to be built (the Linux app today)

Each item behaves as the web UI does; when in doubt, the web UI's code (`desktop/ui/js/`) is the spec.

- **Window:** tab bar (Songs, Albums, Artists, Genres, Playlists), search,
  folder button, settings button; the player bar; the side pane with Up next and Lyrics tabs.
- **Songs:** the track list with sortable columns, multi-select (Ctrl, Shift, Ctrl+A), double-click / Enter to
  play the list as shown, the context menu (Play next, Add to queue, add to playlist, Edit…, Find lyrics…,
  Find genres…, …). Virtualised: the library has thousands of songs and scrolling must meet goal 1.
- **Browse:** Albums, Artists, Genres, Playlists as cards with pictures or as a list (per-tab setting), and each
  one's page with Play and Shuffle; on a playlist's page, Alt+↑/↓ to move and Delete to remove.
- **Player:** play/pause, previous/next, seek, volume, shuffle, repeat, the lossless badge where shown, and
  the cover.
- **Lyrics:** the side pane and the full lyrics view (L), synced highlighting.
- **Dialogs:** Settings (every section, including language for names, lyrics sources, looks
  with previews), Edit tags (one and several songs, with its
  report), Find lyrics (results, preview, own lyrics, open .lrc, tap to sync), Find
  genres, aliases, name (new / rename playlist), confirm, report.
- **Everything else the backend sends:** scan progress, errors.

Input: the README's keyboard table, mouse wheel and touchpad scrolling, right-click menus, and IME typing in
every text field.

## 6. Looks

A look is data plus a few painters:
- **Tokens** for light and dark: colours, accent default, corner radii, spacing, fonts, shadows, and which
  material panels use (solid, frosted glass, …).
- **Backdrops and decorations** drawn by code where tokens can't do it (Glass's glowing cover, Vinyl's record,
  Neon's glow, Konosuba's character effects, …), using `gfx/`.

The CSS in `desktop/ui/looks/*.css` and `styles.css` is the reference. Each look is checked by screenshots of
both apps at the same window size, side by side, in light and dark **(my call on the check)**. Order: Glass (the
person's look) and Material (the default) first, then the other seven.

## 7. Risks, and how each is settled early

| Risk | Settled by |
|---|---|
| Korean IME on GNOME Wayland (IBus) in egui text fields | Phase 0: type Korean and Japanese into an egui field with the composition shown, select, delete, and paste. If it fails, fix it in winit/egui or run under XWayland, before anything else is built |
| Small hitches egui still had (2–12 per 5 s) | Phase 0: traced (`spikes/egui-test/README.md`): single missed refreshes with nothing of ours busy, 3.9 per 5 s; the blur passes' first use costs 8–10 ms, so phase 3 warms them up. A frame-time check stays in every phase |
| A long song list in egui | Phase 2: scroll 10,000 rows at goal-1 numbers |
| Effort of the nine looks | Tokens first, so most looks are mostly data; the biggest looks (Blue Archive, Konosuba, Studio, Vinyl) last |
| Two UIs drifting apart | §4.1 and §4.3: no new logic in the UIs; the ported JavaScript logic shares its test cases with the Rust; any backend change is checked in both |

## 8. Order of work

Each phase leaves both apps working and is merged on its own.

0. **Gates (throwaway, in `spikes/`):** IME (passed), hitch tracing (done).
0b. **Remove the video features** from the app on all three systems (§12), so phase 1 moves less code.
1. **Backend crate:** §4.1. The Tauri app unchanged on all three systems; all tests pass. I run
   `cargo check` for the Windows and macOS targets; then the person builds and runs the Tauri app on their
   Windows PC (and Mac) and checks playback, media keys, lossless and lyrics before it is
   merged. A short checklist for that run is part of the phase.
2. **egui shell:** window, tabs, songs list, player bar, playback, search, keyboard, single instance, MPRIS,
   settings saved, Material look.
3. **Now playing:** side pane, lyrics view, the Glass look. This is where goal 1 is
   checked for real.
4. **The rest of §5:** browse and pages, playlists, dialogs.
5. **The other seven looks.**
6. **Switch:** the README says Linux runs `music-linux`.

## 9. Measuring

The spike's stats overlay (frame rate, median, worst, hitches, CPU) is built into `music-linux` behind
`MUSIC_PERF=1`, with `--seconds N` to quit and print the numbers. Goal 1 is checked with it on the Intel GPU
at phases 2, 3 and 5. `spikes/egui-test/measure-app.sh` (with its `perf-hook.patch`) measures the Tauri app for
comparison.

## 10. Smaller calls **(my calls)**

- New settings (`window size`) are fields of `Settings` with defaults, so the Tauri app reads and keeps them
  and old files still open.
- The egui app and the Linux Tauri app shouldn't run at once on the same files: the egui app's single-instance
  socket is checked by the Linux Tauri build too, which shows the running one instead.
- **Match system** colour follows GNOME's light/dark setting through the XDG settings portal, live. The
  `system` language for shown names reads `LANGUAGE`/`LANG`.

## 11. Left to the builder

- Module layout inside the crates, beyond §4.
- How `Event`s reach egui (channel type, repaint requests).
- Whether egui's own widgets are styled or replaced per look.
- Caching strategy for covers and pictures as textures.
- Test approach for the UI (egui_kittest or plain view-model tests), as long as backend behaviour is covered
  by the backend's tests.

## 12. Removing the video features (amendment, 2026-11-05)

The person decided: **all video goes, YouTube included, from the app on Windows, macOS and Linux**. It happens
before phase 1, so the backend that moves is smaller.

What goes:
- Songs' videos: over the cover, in the lyrics view, the big video and its lyrics strip, mpv's window on Linux,
  the `video/` addresses the window loads them from.
- The YouTube tab: search, downloads and their queue, the tools it fetches (yt-dlp and the rest), naming
  downloads with Gemini.
- Settings → Video features, Show videos, and the Gemini key.
- The Songs tab's With video / Without video filter.
- What's left of Match videos: the video links file's reader, `music-core`'s audio fingerprints and its
  "song moved to another file" playback hand-over.
- The README's video and YouTube sections; the web UI's video and YouTube tests and test clip.

What stays **(my calls)**:
- **Your files.** Songs downloaded from YouTube (under `music/YouTube/`) stay ordinary songs. Video files beside
  songs (`<song>.video.webm` / `.mp4`) stay on disk and are still never listed as songs. The download queue,
  video links and downloaded tools in the app's folders are left where they are, unread.
- **Old settings files open.** `videoFeatures`, `showVideos` and `geminiKey` in an existing `settings.json` are
  ignored and dropped at the next save; nothing else in the file changes.
- **The phone page** keeps streaming songs in byte ranges (the range parser moves from `video.rs` to `host/`).
  (Superseded: the phone page went too, §13.)

## 13. A lightweight music player (amendment, 2026-11-05)

The person asked for "a lightweight, music player focused app" and chose what goes: **timing lyrics on this
PC, Shazam recognition, the looks' picture galleries with their cut-outs, and the phone page**, on all three
systems. The looks (all nine), aliases and NetEase lyrics stay.

What goes:
- Timing plain lyrics on this PC: Settings → Time plain lyrics on this PC, Find lyrics… → Sync… → Time
  automatically, the MMS and Demucs models it downloaded (about 440 MB) and the Japanese dictionary built into
  the app for it (most of the app's size).
- Shazam: Settings → Recognize songs without lyrics, and the "recognized as" credit under lyrics.
- The picture galleries: Settings → Appearance → Lobby pictures / Pictures of <character>, the cut-out model,
  and the pictures drawn behind Blue Archive's and Konosuba's panels. Both looks, and Konosuba's characters
  (their colors and effects), stay.
- Settings → Phones & other devices, the web page it served (`desktop/web/`) and its server.
- ONNX Runtime, `lindera`, `rubato`, `rustfft`, `tiny_http` and the other crates only these used.

What stays **(my calls)**:
- **Lyrics already timed on this PC** stay synced and still say "Timed on this PC"; lyrics found under a name
  Shazam heard stay too. The lyrics cache's `recognized` and `timing` marks are ignored and dropped as each
  entry is next saved.
- **Old settings files open.** `lyricsRecognize`, `lyricsTiming`, `hostOn` and `hostAccess` are ignored and
  dropped at the next save.
- **Files left on disk, unread:** the downloaded models in the cache folder (`models/`) and the galleries'
  pictures in the config folder (`pictures/`). The README says where they are so they can be deleted.
