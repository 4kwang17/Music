# One egui app on every system: design

> **Done** (2026-11-06): phases 1–6. The person asked for phase 6 before running the Windows/Mac
> checklists (`docs/superpowers/checklists/`), which are still theirs to run.

Status: draft for the person's approval. It supersedes `2026-11-04-linux-egui-ui-design.md` (the Linux-only
egui UI), keeping that spec's measurements, phase 0 and phase 1 (the backend crate, done) as the record. Calls
marked **(my call)** were made by me, not the person.

## 1. Why

The app is a Tauri app drawn by WebKit (WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux). On the
person's Linux laptop WebKit is choppy and couldn't be made smooth with CSS (the Linux spec, §1: never past
60 fps on a 144 Hz screen, worst frames 58–150 ms, no NVIDIA GPU). An egui spike drew the same screens at
~142 fps. The Linux spec answered that with egui on Linux only.

The person has since made the app "a lightweight, music player focused app" (the Linux spec, §13) and now
decided:

| Question | Answer |
|---|---|
| Which systems get egui | **All three: Windows, macOS and Linux** |
| Animation | **None.** "no animation, just ui": nothing moves on its own |
| Looks | **Keep all nine** |
| The Tauri app | **Deleted**, "all in egui" |
| Installers | **None**, "just cargo build": everyone builds and runs it with `cargo` |
| Checking Windows and macOS | I make sure it compiles for them; **the person runs it on their Windows PC and Mac** at each milestone |
| If Korean/Japanese typing or the media controls fail on a system with no quick fix | **"Fix egui, whatever it takes"**: patch or fork egui/winit; no system stays on Tauri |
| Dropping an image file on a page's picture, which egui can't receive on Wayland | **Dropped on Wayland**: Change photo… does the job there |

So the result is one native app, the same code on every system, with no web engine and no animation.

## 2. Goals

1. **The same app on Windows, macOS and Linux**, built with `cargo build --release` / `cargo run --release`,
   no other tools (no Tauri CLI, no Node).
2. **Everything the app does today** (§5), with the README's keyboard shortcuts, on all three systems.
3. **All nine looks, light and dark, and the eleven accents**, each recognisable as itself (colours, shapes,
   frosted or solid panels, fonts, its drawn motifs), but still (§6).
4. **Nothing moves on its own** (§6.2). The window only redraws when something changed.
5. **Light and responsive.** On the person's Linux laptop (Intel GPU, 144 Hz), measured with the perf overlay
   (§9) **(my call on the numbers)**:
   - scrolling a 10,000-song list, typing in search, opening the lyrics view and dialogs: median frame at the
     screen's refresh rate, worst frame ≤ 33 ms, ≤ 5 hitches per 5 s;
   - idle (paused, nothing touched): no redraws, and the app's CPU under 1%;
   - playing, window shown: redraws only when the position or the lyric line changes (§6.2); CPU under 3%.
6. **The same files.** The same `settings.json`, library cache, playlists, aliases, lyrics cache and photos,
   in the folders the app uses today (`Paths::for_identifier("com.musicplayer.desktop")`). A person's
   settings, playlists and lyrics carry over when they switch from the Tauri app.

## 3. Non-goals and anti-goals

Non-goals:
- Installers, app bundles, signing, a `.desktop` file or any packaging. The README's "For friends" section and
  the installer instructions go.
- Animation of any kind, including ones the web UI has today (§6.2).
- Pixel-identical looks. Close enough that someone who knows the look recognises it.
- Dropping image files on the window under Wayland (person's call). It works on Windows, macOS and X11.
- An app identity beyond what `cargo build` gives **(my call)**: no `.app`, no `.desktop` file. On Windows,
  `build.rs` embeds the icon and a version resource naming it "Music Player". On macOS and Linux, Now Playing,
  MPRIS and the window list may show the program's name (`music-app`), and GNOME on Wayland may show a generic
  window icon.
- Full screen-reader support. egui's AccessKit output is turned on, but matching WebKit isn't a goal.
- Changes to the terminal player (`tui/`).
- New features.

Anti-goals (a failure even if it runs):
- Losing a feature or a shortcut the Tauri app has (§5) on any system.
- Korean or Japanese text that can't be typed (IME) or shows as boxes, on any system.
- A window that keeps redrawing while nothing changes (battery and fans).
- New logic in the UI that belongs in the backend. Anything that isn't drawing or input goes in `backend/`.
- Breaking the Tauri app before the switch (§8): until phase 6 it keeps working on all three systems.

## 4. Shape of the code

### 4.1 The backend crate: `backend/`, crate `music-backend` (done)

As built in phase 1 and slimmed in the lightweight change: library, playback, lyrics, playlists, photos,
settings, aliases, genres and the OS media controls, behind `Backend` methods (`src/api/`) and `Event`s
(`src/events.rs`). It doesn't depend on any UI. It changes only as §4.3 and §4.4 say.

### 4.2 The egui app (new): `app/`, crate and binary `music-app` **(my call on names)**

`music-player` is already the terminal player's name, so the egui app is `music-app`. It builds on Windows,
macOS and Linux.

- **Window:** eframe with the glow (OpenGL) renderer **(my call)**: it is what the spike's `gfx.rs` shaders are
  written for, and it runs on all three systems (WGL on Windows, OpenGL 4.1 on macOS, EGL/GLX on Linux, Wayland
  and X11). Phase 2 checks it on the person's Windows PC and Mac before anything else is built on it; if macOS
  OpenGL fails there, switch to eframe's wgpu renderer and port the shaders to WGSL.
- **Events:** the app gives the backend an `Events` that puts each `Event` on a channel and asks egui to
  repaint. The UI drains the channel at the start of each frame.
- **`gfx/`:** the spike's GPU layer, without its moving parts: Dual Kawase blur on half-resolution buffers for
  frosted panels, rounded cards drawn by an SDF shader (shadow, rim, inner shadow, sheen, glow), the cover
  backdrop (still, not drifting). Blurred results are cached and redrawn only when what's under them changes
  (the window resizes, the cover changes, the look changes).
- **`ui/`:** the screens (§5).
- **`looks/`:** the looks (§6).
- **Platform glue**, one place per job:

| Job | How |
|---|---|
| One instance | A second launch tells the first to show itself, then exits. A local socket (a Unix socket on Linux and macOS, a named pipe on Windows); the builder picks the crate |
| Window size (and position where the system allows it) | Saved in `settings.json`; Wayland doesn't allow position |
| File and folder pickers | `rfd` on all three (the XDG portal on Linux) |
| Dropping an image on a page's picture | egui's dropped files: Windows, macOS and X11; not Wayland (§3) |
| Media keys, Now Playing, the Windows media flyout, MPRIS | the backend's `media`, as today: the window's HWND on Windows from the raw window handle; `run_on_main` puts the closure on a channel the UI drains on the main thread and requests a repaint |
| Match system colour | egui's system theme, followed live on all three |
| The `system` language for names | the OS's UI language (`GetUserDefaultUILanguage` on Windows, the preferred languages on macOS, `LANGUAGE`/`LANG` on Linux) |
| Window icon and name | `icon.png` set as the window icon; on Windows also embedded by `build.rs` with a version resource ("Music Player"), so the media flyout and taskbar show it (§3) |
| No console window on Windows | `windows_subsystem = "windows"` in release |

- **When egui or winit falls short** (IME, media controls, anything §5 needs): the fix goes into our own patched
  egui/winit, pulled in with `[patch.crates-io]` from a fork, and is offered upstream. Whatever it costs, no
  system is left on the Tauri app (person's call).
- **Text:** system fonts. Windows: Segoe UI (and the looks' Bahnschrift, Cascadia Mono, …), Malgun Gothic
  (Korean), Yu Gothic (Japanese). macOS: SF Pro / Helvetica Neue, Apple SD Gothic Neo, Hiragino Sans.
  Linux: found through fontconfig, Noto Sans CJK always in the fallback list. A look's font that a system
  lacks maps to the nearest one there, chosen once per look **(my call)**.

### 4.3 Logic that lives in the web UI's JavaScript today **(my call)**

Some behaviour is in JavaScript with node tests in `desktop/ui-dev/tests/`: `groups.js` (Albums, Artists and
Genres groups, artist splitting, name keys), `aliases.js` (which name shows, the language, alias search
terms, sending shown names back through `set_shown_names`), `tracklist.js` (search matching, sort order, when
a list can be reordered), `sync.js` (tap to sync, building the LRC), `lyrics.js` (`sungIndex`),
`playlists.js` (moves, nudges, what can be reordered), `appearance.js` (old looks mapped to new ones),
`pictures.js` (a group's picture), `format.js`, `genres.js` and `editor.js`'s pure parts. `spin.js` (the
spinning cover) and `compat.test.mjs` (WebKit compatibility) have nothing to port.

It is ported to Rust in `backend/` (new modules beside the API it uses), with the node tests ported to Rust
tests case for case. The JavaScript is deleted with the rest of `desktop/` at the switch. Unlike the Linux
spec, there's no need for shared JSON test cases: only one UI is left.

### 4.4 The backend's Tauri-shaped edges

- `cover:` and `artwork:` addresses become direct calls: the UI asks the backend for a track's cover bytes or a
  photo's bytes and makes a texture, cached by track id / photo key and the photo version **(builder picks the
  cache)**. `http::Response` leaves the backend at the switch.
- `Paths::for_identifier` keeps giving the folders Tauri gave; its test against Tauri's resolver moves into
  `backend/` as fixed expected paths per system before `desktop/` is deleted.
- New settings (window size and position) are `Settings` fields with defaults, so older files still open.

### 4.5 The workspace

Until the switch: `core`, `tui`, `backend`, `desktop`, `app`. After it: `core`, `tui`, `backend`, `app`, and
`default-members` includes `app`. `[profile.release]` stays (strip, thin LTO).

## 5. What has to be built

Each item behaves as the Tauri app does today; when in doubt, its web UI (`desktop/ui/js/`) is the spec,
minus animation.

- **Window:** tab bar (Songs, Albums, Artists, Genres, Playlists), search, folder button, settings button; the
  player bar; the side pane with Up next and Lyrics tabs; toasts.
- **Songs:** the track list with sortable columns, multi-select (Ctrl/⌘, Shift, Ctrl+A), double-click / Enter
  to play the list as shown, the context menu (Play next, Add to queue, Add to playlist ▸, Edit…, Find lyrics…,
  Find genres…, Aliases…, …). Virtualised: thousands of songs.
- **Browse:** Albums, Artists, Genres, Playlists as cards with pictures or as a list (per-tab setting); each
  one's page with Play, Shuffle and ⋯; on a playlist's page, drag, Alt+↑/↓ to move and Delete to remove; Not
  found songs greyed out.
- **Photos:** Change photo… / Remove photo, and dropping an image on a page's picture.
- **Player:** play/pause, previous/next, seek, volume, shuffle, repeat, the lossless badge where shown, the
  cover.
- **Lyrics:** the side pane and the full lyrics view (L), the sung line marked; Retry, Settings and Find
  lyrics… links; the source line ("Lyrics: LRCLIB", "Timed on this PC", …).
- **Dialogs:** Settings (every section: appearance with look previews, character, language and aliases,
  sound, lyrics, library views, advanced), Edit (one and several songs, with its report), Find lyrics
  (results, preview, Also try, your own lyrics, open .lrc, Sync… with tap, undo and retap), Find genres, Edit
  aliases, name (new / rename playlist), confirm, report.
- **Everything the backend sends:** scan progress, lyrics progress, `.lrc` sweep counts, errors.
- **Input:** the README's keyboard table (⌘ for Ctrl on a Mac, ⌥ for Alt), wheel and touchpad scrolling,
  right-click menus, IME typing in every text field.

## 6. Looks

### 6.1 Each look

A look is data plus a few painters:
- **Tokens** for light and dark: colours, accent default, corner radii, spacing, fonts, shadows, and the
  material panels use (solid, frosted glass, …).
- **Painters** where tokens can't do it: Glass's glowing cover behind frosted panels, Vinyl's record, Neon's
  glow, Future's HUD lines, Studio's meters, DJ's decks, Blue Archive's sky and slanted tabs, Konosuba's guild
  and each character's colours and motifs. All drawn once, standing still.

The CSS in `desktop/ui/looks/*.css` and `styles.css` is the reference, in its resting state. Each look is
checked by screenshots of both apps at the same window size, side by side, in light and dark, with the
web UI's animations ignored **(my call on the check)**. Order: Glass (the person's look) and Material (the
default) first, then the other seven.

### 6.2 Nothing moves

Everything that animates in the web UI is drawn at rest instead **(my calls on each resting state)**:

| In the web UI | In the egui app |
|---|---|
| Spinning cover / record (`spin.js`, Vinyl) | still |
| The lyrics view growing out of the cover and shrinking back | opens and closes at once |
| The lyrics view's drifting cover backdrop | still |
| Lyric lines scaling and fading as they're sung; smooth scroll to the sung line | the sung line is marked at once; the list jumps to keep it in view |
| Glows, pulses, flickers, sweeps, scans, bubbles, turning circles (Neon, Studio, Future, Konosuba) | drawn at their brightest resting frame, or left out where there's no sensible still frame |
| The playing song's equaliser bars | still bars |
| Fades and slides of menus, toasts, dialogs and hover states | appear and change at once |
| egui's own: smooth wheel scrolling, the blinking text caret | off: scrolling moves at once; the caret is steady |

Hover and press colours stay, changing instantly. The window redraws only on input, on a backend event that
changes what's shown (the position every 200 ms while playing, a new lyric line, a scan, …), or on a resize.

## 7. Risks, and how each is settled early

| Risk | Settled by |
|---|---|
| The glow renderer or the blur shaders on macOS (deprecated OpenGL) or a Windows GPU driver | Phase 2: the shell with one frosted panel runs on the person's Windows PC and Mac before more is built; else wgpu (§4.2) |
| Korean/Japanese IME on Windows (TSF) and macOS in egui text fields | Phase 2: type Korean and Japanese into the search field on each system, composition shown, select, delete, paste. Linux passed in phase 0. A failure is fixed in patched egui/winit (§4.2) |
| Media controls needing the main thread (macOS) and the HWND (Windows) under eframe | Phase 2: media keys and Now Playing / the media flyout checked on each system. A failure is fixed the same way |
| Fonts missing a look's typeface or CJK glyphs on one system | Phase 2 for the UI font and CJK on all three; each look's fonts as it's built |
| A long song list in egui | Phase 2: scroll 10,000 rows at the goal 5 numbers |
| Effort of the nine looks | Tokens first, so most looks are mostly data; the biggest painters (Blue Archive, Konosuba, Studio, Vinyl) last |
| Porting the JavaScript logic changes behaviour | §4.3: every node test becomes a Rust test before the screen that uses it is built |

## 8. Order of work

Each phase is merged on its own. Until phase 6 the Tauri app keeps working on all three systems, so the person
always has a working player.

0. Done: the gates (IME on Linux, hitch tracing), removing video, the backend crate, the lightweight change.
1. **Port the JavaScript logic** (§4.3) into `backend/` with its tests. The Tauri app unchanged.
2. **egui shell on all three systems:** window, tabs, songs list, player bar, playback, search, keyboard,
   single instance, media controls, settings saved, Material look, one frosted panel. I run `cargo check` for
   Windows and macOS; the person runs it on their Windows PC and Mac and checks the phase-2 risks (§7) with a
   short checklist that is part of the phase. Phases 3–5 may go on while a phase-2 fix for Windows or macOS
   is in progress; phase 6 waits until every system passes.
3. **Now playing:** side pane, lyrics view, the Glass look.
4. **The rest of §5:** browse and pages, playlists, photos, dialogs.
5. **The other seven looks.** The person checks the app on Windows and Mac again.
6. **Switch:** delete `desktop/` (Tauri, `ui/`, `ui-dev/`, `gen/`, `capabilities/`, `tauri.conf.json`) and the
   Tauri dependencies; move the icon; `http` and the cover/artwork responses leave the backend (§4.4). The
   README: what it runs on, `cargo run --release -p music-app`, build prerequisites per system (Rust; the
   Microsoft C++ Build Tools on Windows; Xcode Command Line Tools on macOS; the Wayland/X11 and fontconfig
   development packages on Linux), no installers, no "For friends" section. Mark the Linux egui spec superseded.

## 9. Measuring

The spike's stats overlay (frame rate, median, worst, hitches, CPU, redraws per second) is built into
`music-app` behind `MUSIC_PERF=1`, with `--seconds N` to quit and print the numbers. Goal 5 is checked with
it on the Linux laptop at phases 2, 3 and 5.

## 10. Smaller calls **(my calls)**

- The egui app and the Tauri app shouldn't run at once on the same files before the switch: the egui app's
  single-instance socket is also checked by the Tauri app, which then shows the running egui window instead.
- Settings written by the egui app still open in the Tauri app (new fields only, with defaults).
- `Character`, `Look`, `Accent` and `ColorMode` ids stay as they are in `settings.json`.

## 11. Left to the builder

- Module layout inside `app/` beyond §4.2.
- The single-instance crate, the font-loading crate, and the texture cache.
- Whether egui's own widgets are styled or replaced per look.
- Test approach for the UI (egui_kittest or view-model tests), as long as behaviour that isn't drawing is
  tested in `backend/`.
