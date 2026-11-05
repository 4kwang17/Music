# Native Linux UI (egui): design

Status: the person approved the direction on 2026-11-04 after the measurements below ("approved, mac and
windows can stay on webkit"), and this spec on 2026-11-05 ("approved"). Calls marked **(my call)** were made
by me, not the person.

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
| Which GPU draws on Linux | **Intel by default**, with a setting **Draw with the NVIDIA GPU** (applies after a restart) |
| How Windows and macOS are checked | I check that they compile; **the person runs the app on their Windows PC (and Mac)** before step 1 is merged |

## 2. Goals

1. **Smooth on this laptop, on the Intel GPU** (the default). Measured the same way as the spike (its stats
   overlay, 20 s runs, window in front) **(my call on the numbers)**:
   - With no video showing (lyrics view with the cover, lists, dialogs): median frame at the screen's refresh
     rate, worst frame ≤ 33 ms, ≤ 5 hitches per 5 s.
   - While a video shows (in the lyrics view's card, over the cover, or big): every video frame shown (60 of
     60) and the window ≥ 60 fps, worst frame ≤ 33 ms. The test measured 65–74 fps here on Intel.
   - With **Draw with the NVIDIA GPU** on: the no-video numbers hold while a video shows too (the test
     measured 122–131 fps).
2. **The video plays inside the window**, over the cover and as the big video, through libmpv's render API.
   mpv's separate window goes away.
3. **Everything the Linux app does today**, see §5 for the list, with the same keyboard shortcuts (README's
   table).
4. **All nine looks, light and dark, and the eleven accents**, recognisably the same as on Windows (§6).
5. **The same files.** It reads and writes the same `settings.json`, library cache, playlists, aliases, video
   links, lyrics cache, photos and look pictures, in the same folders
   (`~/.config/com.musicplayer.desktop/`, `~/.cache/com.musicplayer.desktop/`). A settings file written on
   Linux still opens on Windows and back.

## 3. Non-goals and anti-goals

Non-goals:
- egui on Windows or macOS.
- New features, or changes to the web UI. The web UI's behaviour is the spec for the egui one.
- Pixel-identical looks. Close enough that someone who knows the look recognises it.
- The phone page (`desktop/web/`): it stays HTML, served by the backend, unchanged.
- Full screen-reader support. egui's AccessKit output is turned on, but matching WebKit isn't a goal.

Anti-goals (a failure even if it runs):
- Breaking or changing the Windows/macOS app. Its tests and its behaviour must stay as they are.
- New logic in a UI. Anything that isn't drawing or input goes in the shared backend, so a fix lands in both.
  The logic that already lives in the web UI's JavaScript is the one exception (§4.3).
- Korean or Japanese text that can't be typed (IME) or shows as boxes.
- Smoothness that slips back below the goals as screens get added.
- An egui app that needs mpv to start: without libmpv, it plays music with no videos.

## 4. Shape of the code

### 4.1 The backend crate (new): `backend/`, crate `music-backend`

Everything in `desktop/src/` that isn't Tauri glue moves here: `AppState` and the modules (lyrics, timing,
recognize, youtube, host, genres, pictures, cutter, cutout, photos, playlists, settings, aliases, model,
textmatch, videolinks, lobby, audio16k, media). Its tests move with it. It must not depend on `tauri`.

The Tauri ties are replaced like this:

| Today | In the backend |
|---|---|
| `AppHandle::emit("name", payload)` | an `Events` trait the UI supplies: `fn send(&self, event: Event)`. `Event` is an enum with one variant per event name used today (`player-state`, `player-position`, `library-changed`, `lyrics-changed`, `youtube-jobs`, …), carrying the same payload types |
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
- **`video/`**: libmpv's render API into a texture, from the spike's `video.rs`, with the Wayland display passed
  in (needed for VA-API zero-copy: 6% CPU instead of 25%). libmpv is loaded at run time (dlopen), not linked;
  without it, videos are off and Settings says why. mpv is started with `profile=fast` on Intel and AMD
  integrated GPUs **(my call; measured: 29 → 60 video fps)**. The window is drawn by the Intel GPU unless
  Settings → **Draw with the NVIDIA GPU** is on (shown only when an NVIDIA GPU is present); then the app
  restarts itself with render offload (`__NV_PRIME_RENDER_OFFLOAD=1` and the NVIDIA EGL vendor file) and mpv
  decodes with nvdec. The setting is stored in `settings.json` and ignored by the Tauri app. The video follows
  the song as the spike's does (absolute seek when more than 1 s off, otherwise speed ±10%), replacing
  `mpv.rs` and `video.rs`'s Linux paths.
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
matching, sort order, the video filter, when a list can be reordered), `sync.js` (tap to sync, building the
LRC), `lyrics.js` (`sungIndex`, the strip's lines), `video.js` (seek lead, offsets) and `appearance.js` (old
looks mapped to new ones).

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

- **Window:** tab bar (Songs, Albums, Artists, Genres, Playlists, YouTube when video features are on), search,
  folder button, settings button; the player bar; the side pane with Up next and Lyrics tabs.
- **Songs:** the track list with sortable columns, multi-select (Ctrl, Shift, Ctrl+A), double-click / Enter to
  play the list as shown, the context menu (Play next, Add to queue, add to playlist, Edit…, Find lyrics…,
  Find genres…, …). Virtualised: the library has thousands of songs and scrolling must meet goal 1.
- **Browse:** Albums, Artists, Genres, Playlists as cards with pictures or as a list (per-tab setting), and each
  one's page with Play and Shuffle; on a playlist's page, Alt+↑/↓ to move and Delete to remove.
- **Player:** play/pause, previous/next, seek, volume, shuffle, repeat, the lossless badge where shown, and
  the cover with its video over it.
- **Lyrics:** the side pane and the full lyrics view (L), synced highlighting, the video strip under the big
  video.
- **Dialogs:** Settings (every section, including hosting, Gemini key, language for names, lyrics sources,
  timing, video features, show videos, looks with previews), Edit tags (one and several songs, with its
  report), Find lyrics (results, preview, own lyrics, open .lrc, tap to sync, auto timing progress), Find
  genres, aliases, name (new / rename playlist), confirm, report.
- **YouTube tab:** search, add, the download queue (cancel, retry, clear finished), tool status and retry.
- **Pictures:** the looks' galleries (add, remove, choose, cut-out status).
- **Everything else the backend sends:** scan progress, errors, model downloads, hosting status.

Input: the README's keyboard table, mouse wheel and touchpad scrolling, right-click menus, and IME typing in
every text field.

## 6. Looks

A look is data plus a few painters:
- **Tokens** for light and dark: colours, accent default, corner radii, spacing, fonts, shadows, and which
  material panels use (solid, frosted glass, …).
- **Backdrops and decorations** drawn by code where tokens can't do it (Glass's glowing cover, Vinyl's record,
  Neon's glow, the character pictures of Konosuba and Blue Archive, …), using `gfx/`.

The CSS in `desktop/ui/looks/*.css` and `styles.css` is the reference. Each look is checked by screenshots of
both apps at the same window size, side by side, in light and dark **(my call on the check)**. Order: Glass (the
person's look) and Material (the default) first, then the other seven.

## 7. Risks, and how each is settled early

| Risk | Settled by |
|---|---|
| Korean IME on GNOME Wayland (IBus) in egui text fields | Phase 0: type Korean and Japanese into an egui field with the composition shown, select, delete, and paste. If it fails, fix it in winit/egui or run under XWayland, before anything else is built |
| Small hitches egui still had (2–12 per 5 s) | Phase 0: trace them (cover texture uploads, text layout of new lines, mpv) and keep a frame-time check in every phase |
| A long song list in egui | Phase 2: scroll 10,000 rows at goal-1 numbers |
| Effort of the nine looks | Tokens first, so most looks are mostly data; the biggest looks (Blue Archive, Konosuba, Studio, Vinyl) last |
| Two UIs drifting apart | §4.1 and §4.3: no new logic in the UIs; the ported JavaScript logic shares its test cases with the Rust; any backend change is checked in both |

## 8. Order of work

Each phase leaves both apps working and is merged on its own.

0. **Gates (throwaway, in `spikes/`):** IME, hitch tracing, dlopen of libmpv.
1. **Backend crate:** §4.1. The Tauri app unchanged on all three systems; all tests pass. I run
   `cargo check` for the Windows and macOS targets; then the person builds and runs the Tauri app on their
   Windows PC (and Mac) and checks playback, media keys, lossless, lyrics, YouTube and hosting before it is
   merged. A short checklist for that run is part of the phase.
2. **egui shell:** window, tabs, songs list, player bar, playback, search, keyboard, single instance, MPRIS,
   settings saved, Material look.
3. **Now playing:** side pane, lyrics view, the video in the window, the Glass look. This is where goal 1 is
   checked for real.
4. **The rest of §5:** browse and pages, playlists, dialogs, YouTube, pictures.
5. **The other seven looks.**
6. **Switch:** the README says Linux runs `music-linux`; `mpv.rs`'s separate window is removed from the Linux
   Tauri build too, or left as the Tauri app's Linux fallback **(left to the builder)**.

## 9. Measuring

The spike's stats overlay (frame rate, median, worst, hitches, CPU) is built into `music-linux` behind
`MUSIC_PERF=1`, with `--seconds N` to quit and print the numbers. Goal 1 is checked with it on the Intel GPU
at phases 2, 3 and 5. `spikes/egui-test/measure-app.sh` (with its `perf-hook.patch`) measures the Tauri app for
comparison.

## 10. Smaller calls **(my calls)**

- New settings (`window size`, `draw with NVIDIA`) are fields of `Settings` with defaults, so the Tauri app
  reads and keeps them and old files still open.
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
