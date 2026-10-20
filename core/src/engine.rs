//! Plays tracks through rodio in the order a [`PlayQueue`] decides.

use std::fs::File;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rodio::{Decoder, Player, Source};
use serde::Serialize;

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
}

const DEFAULT_VOLUME: f32 = 0.7;
/// Seeking is clamped this far before the end, so a seek never overshoots.
const END_MARGIN: Duration = Duration::from_millis(500);
/// How long a seek may wait for the audio thread before giving up.
const SEEK_TIMEOUT: Duration = Duration::from_millis(500);

pub struct Engine {
    library: Arc<Library>,
    queue: PlayQueue,
    /// A new player for every track instead of `Player::clear`, which waits
    /// for the audio thread and would hang if the device has gone away.
    player: Arc<Player>,
    volume: f32,
    duration: Option<Duration>,
    error: Option<String>,
    // Declared after `player` so the player is dropped before the device closes.
    output: AudioOutput,
}

impl Engine {
    pub fn new(library: Arc<Library>, output: AudioOutput) -> Engine {
        let player = Arc::new(Player::connect_new(output.mixer()));
        player.set_volume(DEFAULT_VOLUME);
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Engine {
            library,
            queue: PlayQueue::new(seed),
            player,
            volume: DEFAULT_VOLUME,
            duration: None,
            error: None,
            output,
        }
    }

    pub fn library(&self) -> &Arc<Library> {
        &self.library
    }

    pub fn current(&self) -> Option<TrackId> {
        self.queue.current()
    }

    pub fn is_paused(&self) -> bool {
        self.player.is_paused()
    }

    pub fn position(&self) -> Duration {
        if self.queue.current().is_some() {
            self.player.get_pos()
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
        let paused = self.player.is_paused();
        self.player.pause();
        let written = write();
        match self.load(id) {
            Ok(()) => {
                // Seek before playing, so the start of the song isn't heard.
                self.player.pause();
                self.seek(position);
                if !paused {
                    self.player.play();
                }
            }
            Err(message) => {
                self.error = Some(message);
                let next = self.queue.next();
                self.start(next);
            }
        }
        written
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
        if self.player.is_paused() {
            self.player.play();
        } else {
            self.player.pause();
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
        let player = Arc::clone(&self.player);
        let (done, result) = mpsc::channel();
        thread::spawn(move || {
            let _ = done.send(player.try_seek(to));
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
        self.player.set_volume(self.volume);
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
        if self.queue.current().is_none() || !self.player.empty() {
            return false;
        }
        let next = self.queue.advance();
        self.start(next);
        true
    }

    pub fn state(&self) -> PlayerState {
        let current = self.queue.current();
        PlayerState {
            current,
            playing: current.is_some() && !self.player.is_paused(),
            position_ms: self.position().as_millis() as u64,
            duration_ms: self.duration.map(|d| d.as_millis() as u64),
            volume: self.volume,
            shuffle: self.queue.shuffle(),
            repeat: self.queue.repeat(),
            queue: self.queue.queue(),
            up_next: self.queue.upcoming(UP_NEXT_LIMIT),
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
        let track = self
            .library
            .get(id)
            .ok_or_else(|| format!("Couldn't play track {id}: it is not in the library"))?;
        let name = track
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let source = File::open(&track.path)
            .map_err(|e| e.to_string())
            .and_then(|file| Decoder::try_from(file).map_err(|e| e.to_string()))
            .map_err(|e| format!("Couldn't play {name}: {e}"))?;

        self.duration = source
            .total_duration()
            .or(track.meta.duration_ms.map(Duration::from_millis));
        let player = self.new_player();
        player.append(source);
        self.player = player;
        Ok(())
    }

    /// Stop the audio and forget the current track (the queue position stays).
    fn halt(&mut self) {
        self.player = self.new_player();
        self.queue.stop();
        self.duration = None;
    }

    /// A fresh player on the output. Dropping the previous one stops its
    /// sound without waiting for the audio thread.
    fn new_player(&self) -> Arc<Player> {
        let player = Player::connect_new(self.output.mixer());
        player.set_volume(self.volume);
        Arc::new(player)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::thread;
    use std::time::Instant;

    use super::*;
    use crate::scan;
    use crate::testutil::{stallable_output, virtual_output, write_wav};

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
