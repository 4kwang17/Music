//! Plays tracks through rodio in the order a [`PlayQueue`] decides.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rodio::Source;
use serde::Serialize;

use crate::deck::{Deck, IdleDeck, SharedDeck};
use crate::exclusive::{BoxedSource, ExclusiveDeck, ExclusiveOutput, Fallback};
use crate::format::{Choice, SourceFormat, format_rate, read_source_format};
use crate::{AudioOutput, Jump, Library, PlayQueue, Repeat, TrackId, UpNext};

/// "Previous" restarts the current track once it has played this long.
pub const RESTART_THRESHOLD: Duration = Duration::from_secs(3);
pub const MAX_VOLUME: f32 = 1.5;
/// Context entries included in [`PlayerState::up_next`].
pub const UP_NEXT_LIMIT: usize = 50;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    pub current: Option<TrackId>,
    pub playing: bool,
    pub position_ms: u64,
    pub duration_ms: Option<u64>,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub queue: Vec<TrackId>,
    pub up_next: Vec<UpNext>,
    /// How the song reaches the device; `None` while Lossless is off or nothing is loaded.
    pub output: Option<OutputInfo>,
}

/// How the current song reaches the device while Lossless is on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputInfo {
    pub mode: OutputMode,
    /// "24-bit / 96 kHz" when bit-perfect, else the rate ("44.1 kHz").
    pub format: String,
    /// Why the song fell back to the shared output.
    pub reason: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OutputMode {
    /// Mixed by the system: the song couldn't take the device.
    Shared,
    /// Unmixed at its own rate, but decoded from a lossy file.
    Exclusive,
    /// Every sample reaches the device as stored.
    BitPerfect,
}

impl OutputInfo {
    fn exclusive(format: &SourceFormat, choice: &Choice) -> OutputInfo {
        let rate = format_rate(format.rate);
        match (choice.bit_perfect, format.bits) {
            (true, Some(bits)) => OutputInfo {
                mode: OutputMode::BitPerfect,
                format: format!("{bits}-bit / {rate}"),
                reason: None,
            },
            (true, None) => OutputInfo { mode: OutputMode::BitPerfect, format: rate, reason: None },
            (false, _) => OutputInfo { mode: OutputMode::Exclusive, format: rate, reason: None },
        }
    }
}

/// A song queued on the exclusive device to follow the current one.
struct Preloaded {
    id: TrackId,
    duration: Option<Duration>,
    /// Whether the device took it (a song in another format can't follow gaplessly).
    queued: bool,
}

/// Opens the shared output again after Lossless closed it.
pub type SharedOpener = Box<dyn Fn() -> anyhow::Result<AudioOutput> + Send>;

const DEFAULT_VOLUME: f32 = 0.7;
/// Seeking is clamped this far before the end, so a seek never overshoots.
const END_MARGIN: Duration = Duration::from_millis(500);
/// How long a seek may wait for the audio thread before giving up.
const SEEK_TIMEOUT: Duration = Duration::from_millis(500);
/// How long before a song's end the next one is queued on the exclusive device.
const PRELOAD_AHEAD: Duration = Duration::from_secs(3);

pub struct Engine {
    library: Arc<Library>,
    queue: PlayQueue,
    /// A new deck for every track instead of `Player::clear`, which waits
    /// for the audio thread and would hang if the device has gone away.
    deck: Arc<dyn Deck>,
    /// The same deck when it is on the exclusive output.
    exclusive_deck: Option<Arc<ExclusiveDeck>>,
    preloaded: Option<Preloaded>,
    volume: f32,
    duration: Option<Duration>,
    error: Option<String>,
    lossless: bool,
    info: Option<OutputInfo>,
    // Declared after the decks so they are dropped before the devices close.
    exclusive: Option<ExclusiveOutput>,
    /// The shared output; closed while Lossless has the device.
    output: Option<AudioOutput>,
    open_shared: Option<SharedOpener>,
}

impl Engine {
    pub fn new(library: Arc<Library>, output: AudioOutput) -> Engine {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Engine {
            library,
            queue: PlayQueue::new(seed),
            deck: Arc::new(IdleDeck),
            exclusive_deck: None,
            preloaded: None,
            volume: DEFAULT_VOLUME,
            duration: None,
            error: None,
            lossless: false,
            info: None,
            exclusive: None,
            output: Some(output),
            open_shared: None,
        }
    }

    /// Make Lossless possible: songs go to `exclusive` while it is on, and
    /// `open_shared` opens the shared output again when one falls back.
    pub fn with_exclusive(
        mut self,
        exclusive: ExclusiveOutput,
        open_shared: SharedOpener,
    ) -> Engine {
        self.exclusive = Some(exclusive);
        self.open_shared = Some(open_shared);
        self
    }

    pub fn lossless(&self) -> bool {
        self.lossless
    }

    /// Play songs exclusively and unscaled, or mixed as usual. The current
    /// song reopens where it was, still paused or playing.
    pub fn set_lossless(&mut self, on: bool) {
        if self.lossless == on {
            return;
        }
        self.lossless = on;
        if self.exclusive.is_none() {
            return;
        }
        match self.queue.current() {
            Some(id) => {
                let position = self.position();
                let paused = self.deck.is_paused();
                self.deck.pause();
                self.reopen(id, position, paused);
            }
            None if on => self.output = None,
            None => {}
        }
    }

    /// Lossless is on and there is an exclusive output to use.
    fn exclusive_on(&self) -> bool {
        self.lossless && self.exclusive.is_some()
    }

    pub fn library(&self) -> &Arc<Library> {
        &self.library
    }

    pub fn current(&self) -> Option<TrackId> {
        self.queue.current()
    }

    pub fn is_paused(&self) -> bool {
        self.deck.is_paused()
    }

    pub fn position(&self) -> Duration {
        if self.queue.current().is_some() {
            self.deck.position()
        } else {
            Duration::ZERO
        }
    }

    pub fn duration(&self) -> Option<Duration> {
        self.duration
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn shuffle(&self) -> bool {
        self.queue.shuffle()
    }

    pub fn repeat(&self) -> Repeat {
        self.queue.repeat()
    }

    /// Switch to a newly scanned library; track ids of the old one are meaningless now.
    pub fn set_library(&mut self, library: Arc<Library>) {
        self.halt();
        self.queue.clear();
        self.library = library;
    }

    /// Switch to a rescanned library without interrupting playback: songs are
    /// matched by their file, so the playing song, the list it plays from and
    /// Up next carry on under their new ids. Stops only when the playing
    /// song's file is gone.
    pub fn refresh_library(&mut self, library: Arc<Library>) {
        self.refresh_library_moving(library, &HashMap::new());
    }

    /// [`Engine::refresh_library`], where the songs in `moved` (old file →
    /// new file, and the new file's video offset in ms) carry on as their new
    /// file: Match videos replaces a YouTube copy with the person's own. A
    /// moved playing song goes on from the new file at its position minus the
    /// offset, paused or playing as it was.
    pub fn refresh_library_moving(&mut self, library: Arc<Library>, moved: &HashMap<PathBuf, (PathBuf, i64)>) {
        let by_path: HashMap<&Path, TrackId> = library.tracks.iter().map(|t| (t.path.as_path(), t.id)).collect();
        let old = Arc::clone(&self.library);
        let map = |id: TrackId| {
            let path = old.get(id)?.path.as_path();
            by_path.get(path).or_else(|| by_path.get(moved.get(path)?.0.as_path())).copied()
        };
        if self.queue.current().is_some_and(|current| map(current).is_none()) {
            drop(by_path);
            self.set_library(library);
            return;
        }
        // The playing song's new file, and where to go on in it.
        let current_move = self.queue.current().and_then(|id| old.get(id)).and_then(|t| moved.get(&t.path)).map(|&(_, offset)| {
            let position = self.position().as_millis() as i64 - offset;
            (Duration::from_millis(position.max(0) as u64), self.deck.is_paused())
        });
        self.queue.remap(&map);
        if let Some(preloaded) = self.preloaded.as_mut() {
            // The device has the old file queued: a moved song is preloaded anew.
            let was_moved = old.get(preloaded.id).is_some_and(|t| moved.contains_key(&t.path));
            match map(preloaded.id).filter(|_| !was_moved) {
                Some(id) => preloaded.id = id,
                None => {
                    if preloaded.queued
                        && let Some(exclusive) = &self.exclusive
                    {
                        exclusive.cancel_preload();
                    }
                    self.preloaded = None;
                }
            }
        }
        drop(by_path);
        self.library = library;
        if let (Some((position, paused)), Some(id)) = (current_move, self.queue.current()) {
            self.reopen(id, position, paused);
        }
    }

    /// Use updated metadata for the same tracks (same ids, same order)
    /// without interrupting playback, e.g. after tags were edited.
    pub fn swap_library(&mut self, library: Arc<Library>) {
        debug_assert_eq!(library.tracks.len(), self.library.tracks.len());
        self.library = library;
    }

    /// Run `write`, which rewrites the current track's file, then reopen the
    /// track where it was, still paused or playing. Rewriting tags can move
    /// the audio data, so the track is paused meanwhile: the decoder mustn't
    /// read a half-written file, nor go on with its old idea of the layout.
    pub fn rewrite_current<T>(&mut self, write: impl FnOnce() -> T) -> T {
        let Some(id) = self.queue.current() else {
            return write();
        };
        let position = self.position();
        let paused = self.deck.is_paused();
        self.deck.pause();
        let written = write();
        self.reopen(id, position, paused);
        written
    }

    /// Load `id` again at `position`, paused or playing.
    fn reopen(&mut self, id: TrackId, position: Duration, paused: bool) {
        match self.load_paused(id) {
            Ok(()) => {
                // Seek before playing, so the start of the song isn't heard.
                self.seek(position);
                if !paused {
                    self.deck.play();
                }
            }
            Err(message) => {
                self.error = Some(message);
                let next = self.queue.next();
                self.start(next);
            }
        }
    }

    /// Play `ids[start]`, with `ids` as the list playback continues through.
    pub fn play_context(&mut self, ids: Vec<TrackId>, start: usize) {
        let first = self.queue.set_context(ids, start);
        self.start(first);
    }

    /// Pause or resume. Returns `false` when nothing is loaded.
    pub fn toggle_play(&mut self) -> bool {
        if self.queue.current().is_none() {
            return false;
        }
        if self.deck.is_paused() {
            self.deck.play();
        } else {
            self.deck.pause();
        }
        true
    }

    #[allow(clippy::should_implement_trait)] // a player's "next", not an iterator
    pub fn next(&mut self) {
        let next = self.queue.next();
        self.start(next);
    }

    /// Restart the track if it has played for a while, else go back one.
    pub fn previous(&mut self) {
        if self.queue.current().is_some() && self.position() > RESTART_THRESHOLD {
            self.seek(Duration::ZERO);
            return;
        }
        let previous = self.queue.previous();
        self.start(previous);
    }

    pub fn stop(&mut self) {
        self.halt();
    }

    pub fn seek(&mut self, to: Duration) {
        if self.queue.current().is_none() {
            return;
        }
        let to = match self.duration {
            Some(d) => to.min(d.saturating_sub(END_MARGIN)),
            None => to,
        };
        // `try_seek` waits for the audio thread, which never answers once the
        // device is gone, so wait on another thread and give up after a while.
        let deck = Arc::clone(&self.deck);
        let (done, result) = mpsc::channel();
        thread::spawn(move || {
            let _ = done.send(deck.try_seek(to));
        });
        match result.recv_timeout(SEEK_TIMEOUT) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => self.error = Some(format!("Seek failed: {e}")),
            Err(_) => self.error = Some("Seek failed: the sound output isn't responding".into()),
        }
    }

    pub fn seek_by(&mut self, secs: i64) {
        let target = self.position().as_secs_f64() + secs as f64;
        self.seek(Duration::from_secs_f64(target.max(0.0)));
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, MAX_VOLUME);
        // Lossless plays every sample as it is, fallen-back songs included.
        if !self.exclusive_on() {
            self.deck.set_volume(self.volume);
        }
    }

    pub fn set_shuffle(&mut self, on: bool) {
        self.queue.set_shuffle(on);
    }

    pub fn set_repeat(&mut self, repeat: Repeat) {
        self.queue.set_repeat(repeat);
    }

    pub fn play_next(&mut self, ids: &[TrackId]) {
        self.queue.play_next(ids);
    }

    pub fn add_to_queue(&mut self, ids: &[TrackId]) {
        self.queue.add_to_queue(ids);
    }

    pub fn remove_from_queue(&mut self, index: usize) {
        self.queue.remove_from_queue(index);
    }

    pub fn clear_queue(&mut self) {
        self.queue.clear_queue();
    }

    pub fn jump(&mut self, to: Jump) {
        if let Some(track) = self.queue.jump(to) {
            self.start(Some(track));
        }
    }

    /// Call regularly: moves on when the current track has finished.
    /// Returns `true` if the current track changed.
    pub fn tick(&mut self) -> bool {
        if self.queue.current().is_none() {
            return false;
        }
        if let Some(deck) = self.exclusive_deck.clone() {
            if let Some(failure) = deck.failure() {
                self.error = Some(failure);
                self.halt();
                return true;
            }
            if deck.take_advanced() {
                let preloaded = self.preloaded.take();
                let next = self.queue.advance();
                match preloaded {
                    // The device is already playing it.
                    Some(p) if p.queued && Some(p.id) == next => self.duration = p.duration,
                    _ => self.start(next),
                }
                return true;
            }
            self.preload_next(&deck);
        }
        if !self.deck.finished() {
            return false;
        }
        let next = self.queue.advance();
        self.start(next);
        true
    }

    /// Near the end of an exclusive song, queue the next one on the device
    /// so it follows without a gap; drop it if the queue has changed since.
    fn preload_next(&mut self, deck: &ExclusiveDeck) {
        let Some(exclusive) = self.exclusive.as_ref() else { return };
        let next = self.queue.clone().advance();
        if let Some(p) = &self.preloaded {
            if Some(p.id) == next {
                return;
            }
            if p.queued {
                exclusive.cancel_preload();
            }
            self.preloaded = None;
        }
        let (Some(id), Some(duration)) = (next, self.duration) else { return };
        if deck.remaining(duration) > PRELOAD_AHEAD {
            return;
        }
        let Some(track) = self.library.get(id) else { return };
        // A song that can't be opened or follow gaplessly is remembered as not
        // queued: it plays (or fails) the usual way when this one ends.
        let mut preloaded = Preloaded { id, duration: None, queued: false };
        let opened = (open_track(&track.path), read_source_format(&track.path));
        if let (Ok(source), Ok(format)) = opened {
            preloaded.duration =
                source.total_duration().or(track.meta.duration_ms.map(Duration::from_millis));
            preloaded.queued = exclusive.preload(source, format);
        }
        self.preloaded = Some(preloaded);
    }

    pub fn state(&self) -> PlayerState {
        let current = self.queue.current();
        PlayerState {
            current,
            playing: current.is_some() && !self.deck.is_paused(),
            position_ms: self.position().as_millis() as u64,
            duration_ms: self.duration.map(|d| d.as_millis() as u64),
            volume: self.volume,
            shuffle: self.queue.shuffle(),
            repeat: self.queue.repeat(),
            queue: self.queue.queue(),
            up_next: self.queue.upcoming(UP_NEXT_LIMIT),
            output: current.and(self.info.clone()),
        }
    }

    /// The latest playback error, once.
    pub fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    /// Play `track`. If it cannot be played, move on with `next` (never
    /// `advance`, so Repeat One cannot loop on a broken file) until a track
    /// plays or as many tracks as the context and queue hold have failed.
    fn start(&mut self, mut track: Option<TrackId>) {
        let mut attempts = self.queue.context_len() + self.queue.queue().len();
        while let Some(id) = track {
            match self.load(id) {
                Ok(()) => return,
                Err(message) => self.error = Some(message),
            }
            if attempts <= 1 {
                break;
            }
            attempts -= 1;
            track = self.queue.next();
        }
        self.halt();
    }

    fn load(&mut self, id: TrackId) -> Result<(), String> {
        self.load_paused(id)?;
        self.deck.play();
        Ok(())
    }

    /// Load `id`, paused: exclusively while Lossless is on, else (or when
    /// the device refuses it) through the shared output.
    fn load_paused(&mut self, id: TrackId) -> Result<(), String> {
        let library = Arc::clone(&self.library);
        let track = library
            .get(id)
            .ok_or_else(|| format!("Couldn't play track {id}: it is not in the library"))?;
        let name = track
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let open = || open_track(&track.path).map_err(|e| format!("Couldn't play {name}: {e}"));
        let mut source = Some(open()?);
        let decoder = source.as_ref().expect("just opened");
        self.duration = decoder
            .total_duration()
            .or(track.meta.duration_ms.map(Duration::from_millis));
        self.exclusive_deck = None;
        if let Some(p) = self.preloaded.take()
            && p.queued
            && let Some(exclusive) = &self.exclusive
        {
            exclusive.cancel_preload();
        }

        let mut reason = None;
        if let Some(exclusive) = self.exclusive.as_ref().filter(|_| self.lossless) {
            let loaded = read_source_format(&track.path)
                .map_err(Fallback::Other)
                .and_then(|format| {
                    let source = source.take().expect("not yet used");
                    Ok((exclusive.load(source, format)?, format))
                });
            match loaded {
                Ok(((deck, choice), format)) => {
                    self.deck = deck.clone();
                    self.exclusive_deck = Some(deck);
                    self.info = Some(OutputInfo::exclusive(&format, &choice));
                    // Exclusive needs the device to itself.
                    self.output = None;
                    return Ok(());
                }
                Err(fallback) => {
                    let message = fallback.message();
                    self.error = Some(message.clone());
                    reason = Some(message);
                }
            }
        } else if let Some(exclusive) = &self.exclusive {
            exclusive.release();
        }

        // When the exclusive output took the first decoder, open the file again.
        let source = match source {
            Some(source) => source,
            None => open()?,
        };
        let rate = source.sample_rate().get();
        let volume = if self.exclusive_on() { 1.0 } else { self.volume };
        let output = self.shared_output()?;
        let deck = SharedDeck::new(output.mixer(), source, volume);
        deck.pause();
        self.deck = Arc::new(deck);
        self.info = self.exclusive_on().then(|| OutputInfo {
            mode: OutputMode::Shared,
            format: format_rate(rate),
            reason,
        });
        Ok(())
    }

    /// The shared output, opened again if Lossless closed it.
    fn shared_output(&mut self) -> Result<&AudioOutput, String> {
        if self.output.is_none() {
            let open = self.open_shared.as_ref().ok_or("There is no sound output")?;
            let output = open().map_err(|e| format!("Couldn't open the sound output: {e}"))?;
            self.output = Some(output);
        }
        Ok(self.output.as_ref().expect("opened above"))
    }

    /// Stop the audio and forget the current track (the queue position stays).
    fn halt(&mut self) {
        self.deck = Arc::new(IdleDeck);
        self.exclusive_deck = None;
        self.preloaded = None;
        self.info = None;
        // Nothing to play: other apps can have the speakers.
        if let Some(exclusive) = &self.exclusive {
            exclusive.release();
        }
        self.queue.stop();
        self.duration = None;
    }
}

fn open_track(path: &std::path::Path) -> Result<BoxedSource, String> {
    crate::opus::open_source(path)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::thread;
    use std::time::Instant;

    use super::*;
    use crate::scan;
    use crate::exclusive::{ExclusiveOutput, Fallback};
    use crate::format::DeviceFormat;
    use crate::testutil::{
        FakeLog, fake_device, stallable_output, virtual_output, write_ramp_wav, write_wav,
    };

    /// Untagged files sort by path, so ids follow the order of `files` when
    /// their names are alphabetical.
    fn library(dir: &Path, files: &[(&str, f32)]) -> Arc<Library> {
        for (name, secs) in files {
            if name.ends_with(".mp3") {
                fs::write(dir.join(name), b"not audio").unwrap();
            } else {
                write_wav(&dir.join(name), *secs, 440.0);
            }
        }
        Arc::new(scan(dir, None, |_, _| {}))
    }

    fn engine(library: Arc<Library>) -> Engine {
        Engine::new(library, virtual_output())
    }

    fn wait(e: &mut Engine, cond: impl Fn(&Engine) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !cond(e) {
            assert!(Instant::now() < deadline, "timed out waiting");
            e.tick();
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn every_format(_: &DeviceFormat) -> bool {
        true
    }

    fn below_192k(f: &DeviceFormat) -> bool {
        f.rate < 192_000
    }

    /// An engine with Lossless on, over a fake device and a virtual shared output.
    fn lossless_engine(
        library: Arc<Library>,
        supports: fn(&DeviceFormat) -> bool,
    ) -> (Engine, FakeLog) {
        let (open, log) = fake_device(supports);
        let mut e = Engine::new(library, virtual_output())
            .with_exclusive(ExclusiveOutput::new(open), Box::new(|| Ok(virtual_output())));
        e.set_lossless(true);
        (e, log)
    }

    /// Ramp files (see `write_ramp_wav`) named in alphabetical order: (rate, bits, frames, start).
    fn ramps(dir: &Path, files: &[(u32, u16, usize, i32)]) -> (Arc<Library>, Vec<Vec<i32>>) {
        let samples = files
            .iter()
            .enumerate()
            .map(|(i, &(rate, bits, frames, start))| {
                let name = format!("{}.wav", (b'a' + i as u8) as char);
                write_ramp_wav(&dir.join(name), rate, bits, frames, start)
            })
            .collect();
        (Arc::new(scan(dir, None, |_, _| {})), samples)
    }

    /// `samples` as a device receives them in 32-bit containers.
    fn in_32(samples: &[i32], bits: u32) -> Vec<u8> {
        samples.iter().flat_map(|v| (v << (32 - bits)).to_le_bytes()).collect()
    }

    /// The device's bytes from the first sound on, aligned to 4-byte samples.
    fn heard(log: &FakeLog) -> Vec<u8> {
        let bytes = log.bytes();
        let first = bytes.iter().position(|&b| b != 0).map_or(bytes.len(), |i| i & !3);
        bytes[first..].to_vec()
    }

    fn bit_perfect(format: &str) -> Option<OutputInfo> {
        Some(OutputInfo { mode: OutputMode::BitPerfect, format: format.into(), reason: None })
    }

    #[test]
    fn a_refreshed_library_keeps_the_song_playing() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("b.wav", 30.0), ("c.wav", 30.0)]));
        e.play_context(vec![0, 1], 0);
        wait(&mut e, |e| e.position() > Duration::from_millis(200));
        // A download adds a song that sorts first: every id moves up by one.
        let added = library(dir.path(), &[("a.wav", 1.0)]);
        assert_eq!(added.tracks.len(), 3);
        e.refresh_library(added);
        assert_eq!(e.current(), Some(1), "b.wav is now id 1");
        assert!(e.state().playing, "still playing");
        assert!(e.position() > Duration::from_millis(150), "not restarted: {:?}", e.position());
        e.next();
        assert_eq!(e.current(), Some(2), "c.wav follows");
    }

    /// a.wav moved to b.wav (Match videos), with the video 2 s ahead of b.
    fn moved_a_to_b(dir: &Path) -> HashMap<PathBuf, (PathBuf, i64)> {
        HashMap::from([(dir.join("a.wav"), (dir.join("b.wav"), 2000))])
    }

    #[test]
    fn a_moved_song_keeps_playing_from_its_new_file_at_position_minus_offset() {
        for paused in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let mut e = engine(library(dir.path(), &[("a.wav", 10.0), ("b.wav", 10.0)]));
            e.play_context(vec![0], 0);
            e.seek(Duration::from_secs(6));
            if paused {
                e.toggle_play();
            }
            fs::remove_file(dir.path().join("a.wav")).unwrap();
            let after = Arc::new(scan(dir.path(), None, |_, _| {}));
            e.refresh_library_moving(after, &moved_a_to_b(dir.path()));
            assert_eq!(e.current(), Some(0), "b.wav is id 0 now");
            let at = e.position().as_secs_f32();
            assert!((at - 4.0).abs() < 0.3, "{at}");
            assert_eq!(e.is_paused(), paused);
        }
    }

    #[test]
    fn queued_copies_of_a_moved_song_point_at_its_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("a.wav", 10.0), ("b.wav", 10.0), ("c.wav", 10.0)]));
        e.play_context(vec![2], 0);
        e.add_to_queue(&[0]);
        fs::remove_file(dir.path().join("a.wav")).unwrap();
        let after = Arc::new(scan(dir.path(), None, |_, _| {}));
        e.refresh_library_moving(after, &moved_a_to_b(dir.path()));
        assert_eq!(e.current(), Some(1), "c.wav is id 1 now");
        e.next();
        assert_eq!(e.current(), Some(0), "the queued a.wav plays as b.wav");
    }

    #[test]
    fn an_offset_larger_than_the_position_starts_the_new_file_at_zero() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("a.wav", 10.0), ("b.wav", 10.0)]));
        e.play_context(vec![0], 0);
        e.seek(Duration::from_secs(1));
        fs::remove_file(dir.path().join("a.wav")).unwrap();
        let after = Arc::new(scan(dir.path(), None, |_, _| {}));
        e.refresh_library_moving(after, &moved_a_to_b(dir.path()));
        assert_eq!(e.current(), Some(0));
        assert!(e.position() < Duration::from_millis(300), "{:?}", e.position());
    }

    #[test]
    fn a_refresh_without_the_playing_song_stops() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("b.wav", 30.0)]));
        e.play_context(vec![0], 0);
        fs::remove_file(dir.path().join("b.wav")).unwrap();
        e.refresh_library(library(dir.path(), &[("a.wav", 1.0)]));
        assert_eq!(e.current(), None);
    }

    #[test]
    fn lossless_plays_a_24_bit_file_bit_perfect() {
        let dir = tempfile::tempdir().unwrap();
        let (library, samples) = ramps(dir.path(), &[(96_000, 24, 3000, 1)]);
        let (mut e, log) = lossless_engine(library, every_format);
        e.play_context(vec![0], 0);
        assert_eq!(e.state().output, bit_perfect("24-bit / 96 kHz"));
        assert!(e.output.is_none(), "the shared output is closed");
        wait(&mut e, |e| e.current().is_none());
        assert!(heard(&log).starts_with(&in_32(&samples[0], 24)));
        assert!(!log.is_open(), "nothing loaded: the speakers are free");
        assert_eq!(e.state().output, None);
    }

    #[test]
    fn two_songs_of_one_format_play_without_a_gap() {
        let dir = tempfile::tempdir().unwrap();
        let (library, samples) =
            ramps(dir.path(), &[(96_000, 24, 3000, 1), (96_000, 24, 2000, 7000)]);
        let (mut e, log) = lossless_engine(library, every_format);
        log.hold(true);
        e.play_context(vec![0, 1], 0);
        e.tick(); // within PRELOAD_AHEAD of the end: B is queued on the device
        log.hold(false);
        wait(&mut e, |e| e.current() == Some(1));
        assert_eq!(e.state().output, bit_perfect("24-bit / 96 kHz"));
        wait(&mut e, |e| e.current().is_none());
        let mut both = in_32(&samples[0], 24);
        both.extend(in_32(&samples[1], 24));
        assert!(heard(&log).starts_with(&both));
        assert_eq!(log.opened().len(), 1);
    }

    #[test]
    fn switching_lossless_keeps_position_and_pause() {
        let dir = tempfile::tempdir().unwrap();
        let (library, _) = ramps(dir.path(), &[(44_100, 16, 44_100 * 30, 1)]);
        let (mut e, log) = lossless_engine(library, every_format);
        e.play_context(vec![0], 0);
        wait(&mut e, |e| e.position() > Duration::from_secs(2));
        e.toggle_play();
        let before = e.position();

        e.set_lossless(false);
        assert!(!e.lossless());
        assert!(e.is_paused());
        assert_eq!(e.state().output, None);
        assert!(!log.is_open(), "Lossless off lets go of the speakers");
        let close = |a: Duration, b: Duration| a.abs_diff(b) < Duration::from_millis(500);
        assert!(close(e.position(), before), "{before:?} → {:?}", e.position());

        let written = log.bytes().len();
        e.set_lossless(true);
        assert!(e.is_paused());
        assert!(close(e.position(), before), "{before:?} → {:?}", e.position());
        assert_eq!(e.state().output, bit_perfect("16-bit / 44.1 kHz"));
        thread::sleep(Duration::from_millis(30));
        assert!(log.bytes()[written..].iter().all(|&b| b == 0), "nothing sounds while paused");
    }

    #[test]
    fn preloaded_song_yields_to_a_queue_change() {
        let dir = tempfile::tempdir().unwrap();
        let (library, samples) = ramps(
            dir.path(),
            &[(44_100, 16, 3000, 1), (44_100, 16, 3000, 10_000), (44_100, 16, 3000, 20_000)],
        );
        let (mut e, log) = lossless_engine(library, every_format);
        log.hold(true);
        e.play_context(vec![0, 1], 0);
        e.tick(); // B is preloaded
        e.play_next(&[2]);
        e.tick(); // C now follows A
        log.hold(false);
        wait(&mut e, |e| e.current() == Some(2));
        wait(&mut e, |e| e.current() == Some(1));
        let in_16 =
            |s: &[i32]| s.iter().flat_map(|&v| (v as i16).to_le_bytes()).collect::<Vec<u8>>();
        let mut order = in_16(&samples[0]);
        order.extend(in_16(&samples[2]));
        let bytes = log.bytes();
        let first = bytes.iter().position(|&b| b != 0).unwrap() & !1;
        assert!(bytes[first..].starts_with(&order));
    }

    #[test]
    fn a_preloaded_song_that_moved_plays_from_its_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let (library, samples) = ramps(
            dir.path(),
            &[(44_100, 16, 3000, 1), (44_100, 16, 3000, 10_000), (44_100, 16, 3000, 20_000)],
        );
        let (mut e, log) = lossless_engine(library, every_format);
        log.hold(true);
        e.play_context(vec![0, 1], 0);
        e.tick(); // B is preloaded on the device
        // Match videos replaces B (a YouTube copy) with C.
        fs::remove_file(dir.path().join("b.wav")).unwrap();
        let moved = HashMap::from([(dir.path().join("b.wav"), (dir.path().join("c.wav"), 0))]);
        e.refresh_library_moving(Arc::new(scan(dir.path(), None, |_, _| {})), &moved);
        e.tick();
        log.hold(false);
        wait(&mut e, |e| e.current() == Some(1)); // c.wav, after a.wav
        let in_16 =
            |s: &[i32]| s.iter().flat_map(|&v| (v as i16).to_le_bytes()).collect::<Vec<u8>>();
        let mut order = in_16(&samples[0]);
        order.extend(in_16(&samples[2]));
        let bytes = log.bytes();
        let first = bytes.iter().position(|&b| b != 0).unwrap() & !1;
        assert!(bytes[first..].starts_with(&order), "C, not the moved B, follows A");
    }

    #[test]
    fn refused_song_falls_back_and_the_next_returns_to_exclusive() {
        let dir = tempfile::tempdir().unwrap();
        let (library, _) = ramps(
            dir.path(),
            &[(44_100, 16, 44_100, 1), (192_000, 24, 192_000, 1), (44_100, 16, 44_100, 1)],
        );
        let (mut e, log) = lossless_engine(library, below_192k);
        e.play_context(vec![0, 1, 2], 0);
        assert_eq!(e.state().output, bit_perfect("16-bit / 44.1 kHz"));

        e.next();
        let refused = Fallback::Rate(192_000).message();
        assert_eq!(e.take_error(), Some(refused.clone()));
        let shared = OutputInfo {
            mode: OutputMode::Shared,
            format: "192 kHz".into(),
            reason: Some(refused),
        };
        assert_eq!(e.state().output, Some(shared));
        assert!(!log.is_open(), "the shared output has the speakers");
        assert!(e.output.is_some());

        e.next();
        assert_eq!(e.take_error(), None);
        assert_eq!(e.state().output, bit_perfect("16-bit / 44.1 kHz"));
        assert!(e.output.is_none());
    }

    #[test]
    fn device_failure_stops_and_the_next_play_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let (library, _) = ramps(dir.path(), &[(44_100, 16, 44_100 * 20, 1)]);
        let (mut e, log) = lossless_engine(library, every_format);
        log.fail_after(4096);
        e.play_context(vec![0], 0);
        wait(&mut e, |e| e.current().is_none());
        assert_eq!(e.take_error().as_deref(), Some("The speakers stopped responding"));
        let _ = e.state(); // never hangs
        e.seek(Duration::from_secs(1));

        log.fail_after(usize::MAX);
        e.play_context(vec![0], 0);
        wait(&mut e, |e| e.position() > Duration::ZERO);
        assert_eq!(log.open_count(), 2);
    }

    #[test]
    fn lossless_ignores_volume_and_restores_it() {
        let dir = tempfile::tempdir().unwrap();
        let (library, samples) = ramps(dir.path(), &[(96_000, 24, 3000, 1)]);
        let (mut e, log) = lossless_engine(library, every_format);
        e.set_volume(0.2);
        e.play_context(vec![0], 0);
        e.set_volume(0.3);
        wait(&mut e, |e| e.current().is_none());
        assert!(heard(&log).starts_with(&in_32(&samples[0], 24)), "unscaled");

        e.set_lossless(false);
        assert_eq!(e.state().volume, 0.3);
        e.play_context(vec![0], 0);
        assert!(e.output.is_some());
        assert_eq!(e.state().output, None);
    }

    #[test]
    fn lossless_off_reports_no_output_info() {
        let dir = tempfile::tempdir().unwrap();
        let (library, _) = ramps(dir.path(), &[(44_100, 16, 44_100, 1)]);
        let (mut e, log) = lossless_engine(Arc::clone(&library), every_format);
        e.set_lossless(false);
        e.play_context(vec![0], 0);
        assert_eq!(e.state().output, None);
        assert!(log.opened().is_empty());

        // Without an exclusive output the switch is only remembered.
        let mut plain = engine(library);
        plain.set_lossless(true);
        assert!(plain.lossless());
        plain.play_context(vec![0], 0);
        assert_eq!(plain.state().output, None);
    }

    #[test]
    fn engine_is_send() {
        fn send<T: Send>() {}
        send::<Engine>();
    }

    #[test]
    fn play_context_starts_track() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("a.wav", 0.5), ("b.wav", 0.5), ("c.wav", 0.5)]));
        e.play_context(vec![0, 1, 2], 0);
        let s = e.state();
        assert_eq!((s.current, s.playing), (Some(0), true));
        assert!((450..=550).contains(&s.duration_ms.unwrap()));
    }

    #[test]
    fn tick_advances_at_track_end() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("a.wav", 0.5), ("b.wav", 0.5)]));
        e.play_context(vec![0, 1], 0);
        wait(&mut e, |e| e.current() == Some(1));
    }

    #[test]
    fn unplayable_skipped_with_error_once() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("broken.mp3", 0.0), ("ok.wav", 0.5)]));
        e.play_context(vec![0, 1], 0);
        assert_eq!(e.current(), Some(1));
        assert!(e.take_error().unwrap().contains("broken"));
        assert_eq!(e.take_error(), None);
    }

    #[test]
    fn all_unplayable_stops() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("broken1.mp3", 0.0), ("broken2.mp3", 0.0)]));
        e.set_repeat(Repeat::All);
        e.play_context(vec![0, 1], 0);
        assert_eq!(e.current(), None);
        assert!(e.take_error().is_some());
    }

    #[test]
    fn file_deleted_after_scan_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("a.wav", 0.5), ("b.wav", 0.5)]));
        fs::remove_file(dir.path().join("a.wav")).unwrap();
        e.play_context(vec![0, 1], 0);
        assert_eq!(e.current(), Some(1));
    }

    #[test]
    fn unicode_path_plays() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("음악/곡.wav", 0.5)]));
        e.play_context(vec![0], 0);
        assert!(e.state().playing);
    }

    #[test]
    fn previous_restarts_after_threshold() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("a.wav", 30.0)]));
        e.play_context(vec![0], 0);
        wait(&mut e, |e| e.position() > Duration::from_secs(4));
        let before = e.position();
        e.previous();
        assert_eq!(e.current(), Some(0));
        assert!(e.position() < before);
    }

    #[test]
    fn previous_goes_back_when_just_started() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("a.wav", 30.0), ("b.wav", 30.0)]));
        e.play_context(vec![0, 1], 1);
        e.previous();
        assert_eq!(e.current(), Some(0));
    }

    #[test]
    fn swap_library_keeps_playback() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("a.wav", 30.0), ("b.wav", 30.0)]));
        e.play_context(vec![0, 1], 0);
        wait(&mut e, |e| e.position() > Duration::from_secs(2));
        let before = e.position();

        let mut edited = (**e.library()).clone();
        edited.tracks[0].meta.title = "Renamed".into();
        e.swap_library(Arc::new(edited));

        let s = e.state();
        assert_eq!((s.current, s.playing), (Some(0), true));
        assert!(e.position() >= before);
        assert_eq!(e.library().tracks[0].meta.title, "Renamed");
    }

    #[test]
    fn rewrite_current_keeps_position_and_pause() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("a.wav", 30.0)]));
        e.play_context(vec![0], 0);
        wait(&mut e, |e| e.position() > Duration::from_secs(4));
        e.toggle_play();
        let before = e.position();

        e.rewrite_current(|| {});

        assert_eq!(e.current(), Some(0));
        assert!(e.is_paused());
        assert!(e.position() + Duration::from_millis(500) >= before);
        assert!(e.position() <= before + Duration::from_secs(1));
    }

    #[test]
    fn rewrite_current_plays_on_from_where_the_song_was() {
        // While lofty rewrites a whole file (an M4A whose tags grew), there is
        // no audio to read.
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("a.wav", 60.0), ("b.wav", 60.0)]));
        e.play_context(vec![0, 1], 0);
        wait(&mut e, |e| e.position() > Duration::from_secs(2));
        let before = e.position();
        let path = e.library().tracks[0].path.clone();
        let wav = fs::read(&path).unwrap();

        e.rewrite_current(|| {
            fs::write(&path, &wav[..44]).unwrap();
            thread::sleep(Duration::from_millis(200));
            fs::write(&path, &wav).unwrap();
        });

        assert_eq!(e.current(), Some(0));
        assert!(!e.is_paused());
        let after = e.position();
        assert!(after + Duration::from_millis(500) >= before, "{before:?} → {after:?}");
        assert!(after < before + Duration::from_secs(10), "{before:?} → {after:?}");
    }

    #[test]
    fn rewrite_current_without_a_track_just_writes() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("a.wav", 1.0)]));
        assert_eq!(e.rewrite_current(|| 7), 7);
        assert_eq!(e.current(), None);
    }

    #[test]
    fn seek_is_clamped_and_safe() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("a.wav", 30.0)]));
        e.play_context(vec![0], 0);
        e.seek_by(-10);
        assert!(e.position() < Duration::from_secs(5));
        e.seek_by(10_000);
        assert!(e.position() <= e.duration().unwrap());
    }

    #[test]
    fn volume_clamped() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[]));
        e.set_volume(2.0);
        assert_eq!(e.volume(), MAX_VOLUME);
        e.set_volume(-1.0);
        assert_eq!(e.volume(), 0.0);
    }

    #[test]
    fn set_library_stops_and_clears_queue() {
        let dir = tempfile::tempdir().unwrap();
        let mut e = engine(library(dir.path(), &[("a.wav", 0.5), ("b.wav", 0.5)]));
        e.play_context(vec![0], 0);
        e.add_to_queue(&[1]);
        e.set_library(Arc::new(Library::default()));
        let s = e.state();
        assert_eq!((s.current, s.queue.len()), (None, 0));
    }

    #[test]
    fn rapid_commands_keep_state_consistent() {
        let dir = tempfile::tempdir().unwrap();
        let files = [("a.wav", 0.3), ("b.wav", 0.3), ("c.wav", 0.3), ("d.wav", 0.3)];
        let n = files.len();
        let mut e = engine(library(dir.path(), &files));
        e.play_context((0..n as TrackId).collect(), 0);
        for i in 0..300 {
            match i % 7 {
                0 => e.next(),
                1 => e.previous(),
                2 => {
                    e.toggle_play();
                }
                3 => e.seek_by(7),
                4 => e.seek_by(-7),
                5 => e.add_to_queue(&[(i % n) as TrackId]),
                _ => e.jump(Jump::Queue(0)),
            }
            e.tick();
        }
        let s = e.state();
        assert!(s.current.is_none_or(|c| (c as usize) < n));
        assert!(!s.playing || s.current.is_some());
    }

    /// Run `f` on another thread; `None` if it has not returned within `timeout`.
    fn within<T: Send + 'static>(timeout: Duration, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(f());
        });
        rx.recv_timeout(timeout).ok()
    }

    /// An engine playing a long track whose output then stops pulling audio,
    /// as when headphones are unplugged.
    fn stalled_engine(dir: &Path) -> (Engine, Arc<std::sync::atomic::AtomicBool>) {
        let (output, stalled) = stallable_output();
        let mut e = Engine::new(library(dir, &[("a.wav", 30.0), ("b.wav", 30.0)]), output);
        e.play_context(vec![0, 1], 0);
        thread::sleep(Duration::from_millis(50));
        stalled.store(true, std::sync::atomic::Ordering::SeqCst);
        thread::sleep(Duration::from_millis(20));
        (e, stalled)
    }

    #[test]
    fn track_changes_do_not_block_when_output_stalls() {
        let dir = tempfile::tempdir().unwrap();
        let (mut e, _stalled) = stalled_engine(dir.path());
        let current = within(Duration::from_secs(2), move || {
            e.next();
            e.previous();
            e.stop();
            e.play_context(vec![1], 0);
            e.current()
        });
        assert_eq!(current, Some(Some(1)), "engine blocked on a stalled output");
    }

    #[test]
    fn seek_reports_an_error_instead_of_blocking_when_output_stalls() {
        let dir = tempfile::tempdir().unwrap();
        let (mut e, _stalled) = stalled_engine(dir.path());
        let error = within(Duration::from_secs(2), move || {
            e.seek(Duration::from_secs(5));
            e.take_error()
        });
        let error = error.expect("seek blocked on a stalled output");
        assert!(error.is_some_and(|m| m.starts_with("Seek failed")));
    }

    #[test]
    #[ignore = "needs an audio device"]
    fn plays_on_default_device() {
        let dir = tempfile::tempdir().unwrap();
        let output = AudioOutput::open_default().unwrap();
        let mut e = Engine::new(library(dir.path(), &[("a.wav", 2.0)]), output);
        e.play_context(vec![0], 0);
        thread::sleep(Duration::from_millis(400));
        assert!(e.position() > Duration::from_millis(150));
    }
}
