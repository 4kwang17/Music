# Lossless output: design

Status: agreed in conversation on 2026-10-21 (Sections 1 and 2: "Looks right").

## 1. Goal

The user asked: "in setting add lossless (it should occupy full sound out since it is lossless other sound
wont play)". A **Lossless** switch in Settings makes Music Player take the sound device for itself (WASAPI
exclusive mode on Windows) and send each song to it exactly as stored: its own sample rate, its own bit depth,
no Windows mixer, no resampling, no volume scaling. While it is on, other apps can't play sound.

Choices the user made:

| Question | Answer |
|---|---|
| Volume in lossless mode | Locked at 100%: the slider is greyed out; loudness is set on the speakers, amp or DAC |
| The device can't be taken (busy, or refuses the song's format) | Play normally through the shared output and say so |
| Platforms | Windows now; macOS (hog mode) is a later sub-project |
| Approach | A: a second output path (exclusive) beside today's shared rodio output, which stays as the fallback |

Success: with Lossless on, a 16-bit/44.1 kHz FLAC and a 24-bit/96 kHz FLAC each reach the device in their own
format with the samples unchanged, other apps go quiet, and pause, seek, next/previous, the queue, shuffle,
repeat, media keys and the Windows media flyout work as they do now.

Out of scope: macOS; choosing a device other than the default; resampling for formats a device refuses;
upsampling or DSP; the "TIDAL / Apple Music / Qobuz tuning" request (its own sub-project, next).

## 2. What the person sees

### 2.1 Settings

A new **Sound** section in the Settings dialog, above **Library views**, shown on Windows only:

- **Lossless (exclusive)** — a switch, off by default.
- Help text under it: "Plays songs exactly as they're stored, at their own sample rate and bit depth. Other
  apps can't play sound while Music Player has the speakers. Set the loudness on your speakers or DAC."

Turning it on or off takes effect at once: the current song reopens at the same position, still playing or
paused. The choice is saved in `settings.json` as `"lossless": true|false`; a missing or unreadable value
means `false`, and every other setting survives (the same lenient rule as `appearance`).

### 2.2 Volume

While Lossless is on, the volume slider is disabled, shows 100% and has the tooltip "Lossless plays at full
volume. Set the loudness on your speakers or DAC." Songs play unscaled, including when they fall back to the
shared output (2.4). The saved volume is kept and comes back when Lossless is turned off. Volume keys and the
media flyout's volume belong to Windows and still change the device's own volume.

### 2.3 The output badge

In the player bar, beside the times, a small badge says how the current song reaches the device:

| Badge | When |
|---|---|
| `Bit-perfect · 24-bit / 96 kHz` | Exclusive, and the samples reach the device unchanged (lossless files up to 24-bit, and float files) |
| `Exclusive · 44.1 kHz` | Exclusive, but the file is lossy (MP3, AAC/M4A, Ogg Vorbis): unmixed and at its own rate, but decoded |
| `Shared` | Lossless is on but this song fell back (2.4); the tooltip says why |

No badge while Lossless is off or nothing is loaded. The badge is text (screen readers read it) and uses the
look's muted color, so every look keeps its contrast.

### 2.4 Falling back

When the exclusive stream can't be opened for a song, that song plays through the shared output at 100%, the
badge says `Shared`, and a toast says why, once per song:

| Cause | Toast |
|---|---|
| Another app has the device exclusively | "Lossless is off for this song: another app is using the speakers exclusively." |
| Windows forbids exclusive use | "Lossless is off for this song: Windows doesn't allow apps to take the speakers. Turn on 'Allow applications to take exclusive control' in Sound settings." |
| The device can't play the song's format | "Lossless is off for this song: the speakers can't play 192 kHz." (the rate, or "24-bit" when it's the depth) |
| Anything else | "Lossless is off for this song: " + the system's message |

The next song tries exclusive again.

### 2.5 Between songs and other apps

- Consecutive songs in the same format play without a gap: the stream stays open and the next song's samples
  follow the last song's. When the format changes (44.1 → 96 kHz), the stream reopens and there is a short
  silence (tens of milliseconds).
- While a song is loaded, playing or paused, Music Player keeps the device; other apps are silent. When nothing
  is loaded (the end of the list, or after Stop), when Lossless is turned off, and when the app quits, the
  device is released and other apps play again.
- If the device goes away (unplugged, or Windows takes it back), playback stops with the error "The speakers
  stopped responding" and the next play opens the current default device.

## 3. How it works

### 3.1 Units

| Unit | File | Purpose |
|---|---|---|
| `Deck` trait | `core/src/deck.rs` | What the engine needs from "the thing playing the current song": play, pause, is_paused, position, try_seek, finished, set_volume |
| `SharedDeck` | `core/src/deck.rs` | Today's behavior: wraps a `rodio::Player` on `AudioOutput`'s mixer |
| `SourceFormat`, `DeviceFormat`, `choose_format` | `core/src/format.rs` | Pure: the file's rate/channels/bits/kind, and which device format to ask for |
| `to_device_bytes` | `core/src/format.rs` | Pure: f32 samples → the device format's integer or float bytes |
| `ExclusiveOutput` | `core/src/exclusive.rs` (Windows only) | Owns the WASAPI render thread and the open stream; takes the next song's samples; reports position, end, errors |
| `ExclusiveDeck` | `core/src/exclusive.rs` | A `Deck` for one song on `ExclusiveOutput` |
| `Device` trait | `core/src/exclusive.rs` | The few WASAPI calls `ExclusiveOutput` makes (is_supported, open, write, start/stop), so tests can use a fake device |

`Engine` holds `Arc<dyn Deck>` instead of `Arc<Player>`; every current use of `self.player` maps onto a `Deck`
method one to one. `Engine::set_lossless(bool)` switches mode and reopens the current song like
`rewrite_current` does. `Engine::state()` gains `output: OutputInfo { mode, format, reason }`
(`mode`: `"shared"`, `"exclusive"` or `"bitPerfect"`; `format`: e.g. `"24-bit / 96 kHz"`; `reason`: the
fallback cause, or null).

### 3.2 Decoding and the format

- The song is decoded with the same `rodio::Decoder` as today (so seeking, durations and supported files are
  unchanged). rodio 0.23 hands out `f32` samples.
- Bit depth isn't in rodio's API, so `load` reads it with Symphonia (already in the build through rodio):
  `codec_params.bits_per_sample` and the codec decide `SourceFormat { rate, channels, bits: Option<u32>,
  kind: Lossless | Float | Lossy }`.
- f32 holds every 16-bit and 24-bit integer exactly, so converting back with `round(x · 2^(bits−1))`, clamped,
  gives the stored samples. 32-bit integer files can't round-trip through f32: they play exclusive as 24-bit
  and the badge says `Exclusive`, not `Bit-perfect`.
- `choose_format(source, supports)` asks the device, in this order, for the song's rate and channel count with:
  1. lossless: its own depth in the tightest container (16 in 16; 24 in 24-in-32, then packed 24), then larger
     containers (16 in 24-in-32, 16 in 32; 24 in 32) — zero-padding keeps it bit-perfect;
  2. float: 32-bit float, then 24-in-32 (badge `Exclusive`);
  3. lossy: 24-in-32, then 32, then 16.
  None supported → fall back (2.4) with the rate (or depth) as the reason. It never changes the rate.
- Volume is never applied on the exclusive path (the deck's `set_volume` is a no-op there).

### 3.3 The render thread

`ExclusiveOutput` runs one thread that owns the WASAPI objects (they aren't `Send`), like `AudioOutput` does
today. It opens the default render device in `EventsExclusive` mode with the device's default period
(`get_device_period`), and on each buffer event fills the buffer from the current source, converted with
`to_device_bytes`; silence when paused or empty. The engine talks to it over a channel: load (source + format),
play, pause, seek (answered on a reply channel, with the engine's existing 500 ms timeout), release. It counts
frames written to report position and sets "finished" when the source ends, which `Engine::tick` reads as it
reads `Player::empty()` now. On a write or event error it stops, reports "The speakers stopped responding",
and releases the device.

While Lossless is on, the shared `AudioOutput` is closed so Music Player's own idle shared stream doesn't hold
the device; it is opened again only for a song that falls back, and closed when the next song plays exclusive.

### 3.4 Backend and UI

- `settings.rs`: `Settings.lossless: bool` with `#[serde(default, deserialize_with = "or_default")]`.
- `commands.rs`: `set_lossless(on: bool) -> Result<SettingsDto, String>`; it saves at once and reports a
  failure, like `set_appearance`. `SettingsDto` gains `lossless` and `losslessAvailable` (true on Windows).
- `backend.rs`: applies `lossless` to the engine at startup.
- UI: the Sound section in `settings.js`; the badge and the locked slider in `player.js`; toasts from the
  fallback reason in `main.js` (once per song); the mock (`ui-dev/mock-tauri.js`) gains `set_lossless`,
  `output` in the player state, and `?losslessFallback` to fake a fallback.
- README: a short "Lossless" paragraph under Settings.

## 4. Errors

| Situation | Result |
|---|---|
| Exclusive open fails (busy, forbidden, format) | Shared at 100%, badge `Shared`, toast once per song (2.4) |
| Device lost mid-song | Stop, error "The speakers stopped responding", device released |
| A song can't be decoded | As today: skipped with "Couldn't play …" |
| `set_lossless` can't save | The switch still applies; toast "Couldn't save the Lossless setting" |
| Unknown `lossless` value in settings.json | `false`; other settings kept |
| Not Windows | Section hidden; `lossless` ignored |

## 5. Testing

- **Unit (core):** `choose_format` over the matrix of source kinds × device answers (including "nothing
  supported"); `to_device_bytes` round-trips every 16-bit value and a sweep of 24-bit values exactly, in each
  container; `SourceFormat` read from generated 16-bit and 24-bit WAVs and an MP3.
- **Engine with a fake device:** the fake `Device` records the bytes written. A generated 24-bit/96 kHz WAV
  played through the engine in lossless mode arrives byte-identical to the file's data; two same-format songs
  arrive back to back with no silence between; a refused format falls back with the right reason; pause,
  seek, next and the end of the list behave as in shared mode; turning lossless off mid-song reopens it at the
  same position.
- **Settings:** `lossless` round-trips, and `"lossless": "yes"` reads as false with other settings kept.
- **UI (mock):** the switch, the locked slider at 100% and its tooltip, the badge in each mode, the fallback
  toast once per song, contrast of the badge in all ten looks.
- **Real device (ignored test, run by hand):** opens the default device exclusively and plays one second of a
  generated tone. It takes the speakers from every app for that second, so it is run only after asking the
  user, with their Music Player closed.

## 6. Risks

- Some USB DACs and Bluetooth devices refuse exclusive mode or certain formats; the fallback covers it.
- Event-driven exclusive mode has known driver quirks (the `wasapi` crate's `is_supported_exclusive_with_quirks`
  handles the common WAVEFORMATEX/EXTENSIBLE one); if a device glitches in event mode, polling mode is the
  fallback inside `ExclusiveOutput`.
- New dependency: `wasapi = "0.26"` (MIT, HEnquist/wasapi-rs), Windows-only (`[target.'cfg(windows)'.dependencies]`),
  and `symphonia` as a direct dependency at the version rodio already uses (0.5).
