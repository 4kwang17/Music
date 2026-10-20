//! Exclusive output: one thread feeds the sound device directly, in each
//! song's own format, with nothing mixed in.

#[cfg(windows)]
mod wasapi;
#[cfg(windows)]
pub use wasapi::wasapi_opener;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rodio::Source;

use crate::deck::Deck;
use crate::format::{
    Choice, DeviceFormat, Refusal, SourceFormat, choose_format, format_rate, to_device_bytes,
};

const STOPPED: &str = "The speakers stopped responding";

/// The calls the render thread makes on a sound device. A device lives on
/// that thread only, so it needn't be `Send`.
pub trait Device {
    /// Whether the device plays `format` exclusively; an error when it can't
    /// answer for any format (exclusive use forbidden, the device gone).
    fn supports(&mut self, format: &DeviceFormat) -> Result<bool, OpenError>;
    /// Open an exclusive stream in `format`.
    fn open(&mut self, format: &DeviceFormat) -> Result<(), OpenError>;
    /// Wait until the stream wants more; returns how many frames it takes now.
    fn wait(&mut self) -> Result<usize, String>;
    fn write(&mut self, bytes: &[u8]) -> Result<(), String>;
    /// Close the stream (dropping the device lets go of it entirely).
    fn close(&mut self);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// Another app has the device exclusively.
    Busy,
    /// The system doesn't allow exclusive use.
    Forbidden,
    /// The device refused the format after all.
    Unsupported,
    Other(String),
}

/// Opens the sound device; called on the render thread.
pub type DeviceOpener = Box<dyn FnMut() -> Result<Box<dyn Device>, OpenError> + Send>;

pub type BoxedSource = Box<dyn Source + Send>;

/// Why a song plays through the shared output instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fallback {
    Busy,
    Forbidden,
    Rate(u32),
    Depth(u32),
    Other(String),
}

impl Fallback {
    /// What to tell the person.
    pub fn message(&self) -> String {
        let why = match self {
            Fallback::Busy => "another app is using the speakers exclusively.".to_string(),
            Fallback::Forbidden => "Windows doesn't allow apps to take the speakers. Turn on \
                'Allow applications to take exclusive control' in Sound settings."
                .to_string(),
            Fallback::Rate(hz) => format!("the speakers can't play {}.", format_rate(*hz)),
            Fallback::Depth(bits) => format!("the speakers can't play {bits}-bit."),
            Fallback::Other(message) => message.clone(),
        };
        format!("Lossless is off for this song: {why}")
    }
}

impl From<OpenError> for Fallback {
    fn from(error: OpenError) -> Fallback {
        match error {
            OpenError::Busy => Fallback::Busy,
            OpenError::Forbidden => Fallback::Forbidden,
            OpenError::Unsupported => Fallback::Other("the speakers refused its format.".into()),
            OpenError::Other(message) => Fallback::Other(message),
        }
    }
}

impl From<Refusal> for Fallback {
    fn from(refusal: Refusal) -> Fallback {
        match refusal {
            Refusal::Rate(hz) => Fallback::Rate(hz),
            Refusal::Depth(bits) => Fallback::Depth(bits),
        }
    }
}

/// What a deck and the render thread both see.
struct Shared {
    paused: AtomicBool,
    finished: AtomicBool,
    /// Frames of the current song sent to the device.
    frames: AtomicU64,
    rate: u32,
    /// Set when the render thread moved on to the preloaded song.
    advanced: AtomicBool,
    failure: Mutex<Option<String>>,
}

enum Command {
    Load {
        source: BoxedSource,
        format: SourceFormat,
        shared: Arc<Shared>,
        reply: Sender<Result<Choice, Fallback>>,
    },
    Preload(BoxedSource),
    CancelPreload,
    Seek {
        to: Duration,
        reply: Sender<Result<(), String>>,
    },
    Release(Sender<()>),
    Quit,
}

/// The device, taken exclusively and fed by a thread of its own.
pub struct ExclusiveOutput {
    commands: Sender<Command>,
    /// The format of the song the open stream was opened for, if one is open.
    stream_source: Arc<Mutex<Option<SourceFormat>>>,
    thread: Option<JoinHandle<()>>,
}

impl ExclusiveOutput {
    pub fn new(open: DeviceOpener) -> ExclusiveOutput {
        let (commands, receiver) = mpsc::channel();
        let stream_source = Arc::new(Mutex::new(None));
        let shared_source = Arc::clone(&stream_source);
        // Built on the thread: a device never leaves it.
        let thread = thread::Builder::new()
            .name("audio-exclusive".into())
            .spawn(move || {
                let render = Render {
                    open,
                    device: None,
                    stream: None,
                    source: None,
                    next: None,
                    shared: None,
                    stream_source: shared_source,
                    upmix: false,
                    samples: Vec::new(),
                    bytes: Vec::new(),
                };
                render.run(receiver)
            })
            .ok();
        ExclusiveOutput { commands, stream_source, thread }
    }

    /// Make `source` the song on the device, opening the device or a stream
    /// in a new format as needed. The deck starts paused.
    pub fn load(
        &self,
        source: BoxedSource,
        format: SourceFormat,
    ) -> Result<(Arc<ExclusiveDeck>, Choice), Fallback> {
        let shared = Arc::new(Shared {
            paused: AtomicBool::new(true),
            finished: AtomicBool::new(false),
            frames: AtomicU64::new(0),
            rate: format.rate,
            advanced: AtomicBool::new(false),
            failure: Mutex::new(None),
        });
        let (reply, answer) = mpsc::channel();
        let gone = || Fallback::Other("the exclusive output stopped.".into());
        let load = Command::Load { source, format, shared: Arc::clone(&shared), reply };
        self.commands.send(load).map_err(|_| gone())?;
        let choice = answer.recv().map_err(|_| gone())??;
        let deck = ExclusiveDeck { shared, commands: self.commands.clone() };
        Ok((Arc::new(deck), choice))
    }

    /// Queue `source` to follow the current song without a gap. Only a song
    /// in the open stream's format can; returns whether it was queued.
    pub fn preload(&self, source: BoxedSource, format: SourceFormat) -> bool {
        let open = *self.stream_source.lock().unwrap_or_else(PoisonError::into_inner);
        open == Some(format) && self.commands.send(Command::Preload(source)).is_ok()
    }

    pub fn cancel_preload(&self) {
        let _ = self.commands.send(Command::CancelPreload);
    }

    /// Let go of the device, so other apps (and the shared output) can play.
    /// Returns once it is free.
    pub fn release(&self) {
        let (reply, done) = mpsc::channel();
        if self.commands.send(Command::Release(reply)).is_ok() {
            let _ = done.recv();
        }
    }
}

impl Drop for ExclusiveOutput {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A song on the exclusive output.
pub struct ExclusiveDeck {
    shared: Arc<Shared>,
    commands: Sender<Command>,
}

impl ExclusiveDeck {
    /// Whether the device moved on to the preloaded song since the last call.
    pub fn take_advanced(&self) -> bool {
        self.shared.advanced.swap(false, Ordering::SeqCst)
    }

    pub fn remaining(&self, duration: Duration) -> Duration {
        duration.saturating_sub(self.position())
    }
}

impl Deck for ExclusiveDeck {
    fn play(&self) {
        self.shared.paused.store(false, Ordering::SeqCst);
    }
    fn pause(&self) {
        self.shared.paused.store(true, Ordering::SeqCst);
    }
    fn is_paused(&self) -> bool {
        self.shared.paused.load(Ordering::SeqCst)
    }
    fn position(&self) -> Duration {
        let frames = self.shared.frames.load(Ordering::SeqCst);
        Duration::from_secs_f64(frames as f64 / self.shared.rate as f64)
    }
    fn try_seek(&self, to: Duration) -> Result<(), String> {
        let (reply, answer) = mpsc::channel();
        self.commands.send(Command::Seek { to, reply }).map_err(|_| STOPPED.to_string())?;
        answer.recv().map_err(|_| STOPPED.to_string())?
    }
    fn finished(&self) -> bool {
        self.shared.finished.load(Ordering::SeqCst)
    }
    /// Exclusive output plays every sample as it is.
    fn set_volume(&self, _volume: f32) {}
    fn failure(&self) -> Option<String> {
        self.shared.failure.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// The render thread's state.
struct Render {
    open: DeviceOpener,
    device: Option<Box<dyn Device>>,
    /// The open stream's format.
    stream: Option<DeviceFormat>,
    source: Option<BoxedSource>,
    next: Option<BoxedSource>,
    shared: Option<Arc<Shared>>,
    stream_source: Arc<Mutex<Option<SourceFormat>>>,
    /// A mono song on a stereo stream: each sample goes to both channels.
    upmix: bool,
    samples: Vec<f32>,
    bytes: Vec<u8>,
}

impl Render {
    fn run(mut self, commands: Receiver<Command>) {
        loop {
            let Some(format) = self.stream else {
                // Nothing to feed: wait for a command.
                match commands.recv() {
                    Ok(Command::Quit) | Err(_) => break,
                    Ok(command) => self.handle(command),
                }
                continue;
            };
            if !self.drain(&commands) {
                break;
            }
            let Some(device) = self.device.as_mut() else { continue };
            let frames = match device.wait() {
                Ok(frames) => frames,
                Err(_) => {
                    self.fail();
                    continue;
                }
            };
            // A pause, seek or preload sent while waiting counts for this buffer.
            if !self.drain(&commands) {
                break;
            }
            if self.stream != Some(format) {
                continue;
            }
            let ended = self.fill(frames, &format);
            let written = match self.device.as_mut() {
                Some(device) => device.write(&self.bytes),
                None => continue,
            };
            match (written, self.shared.as_ref()) {
                (Err(_), _) => self.fail(),
                // Finished once the song's last samples are on the device.
                (Ok(()), Some(shared)) if ended => shared.finished.store(true, Ordering::SeqCst),
                _ => {}
            }
        }
        self.close();
    }

    /// Handle every pending command; `false` on Quit.
    fn drain(&mut self, commands: &Receiver<Command>) -> bool {
        loop {
            match commands.try_recv() {
                Ok(Command::Quit) | Err(TryRecvError::Disconnected) => return false,
                Ok(command) => self.handle(command),
                Err(TryRecvError::Empty) => return true,
            }
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Load { source, format, shared, reply } => {
                let _ = reply.send(self.load(source, format, shared));
            }
            Command::Preload(source) => {
                // Too late once the song has ended: the engine starts the next one itself.
                if self.stream.is_some() && self.source.is_some() {
                    self.next = Some(source);
                }
            }
            Command::CancelPreload => self.next = None,
            Command::Seek { to, reply } => {
                let _ = reply.send(self.seek(to));
            }
            Command::Release(done) => {
                self.close();
                let _ = done.send(());
            }
            Command::Quit => {}
        }
    }

    fn load(
        &mut self,
        source: BoxedSource,
        format: SourceFormat,
        shared: Arc<Shared>,
    ) -> Result<Choice, Fallback> {
        self.source = None;
        self.next = None;
        self.shared = None;
        if self.device.is_none() {
            self.device = Some((self.open)()?);
        }
        let device = self.device.as_mut().expect("opened above");
        let mut cause = None;
        let chosen = choose_format(&format, |f| {
            device.supports(f).unwrap_or_else(|error| {
                cause.get_or_insert(error);
                false
            })
        });
        let choice = match chosen {
            Ok(choice) => choice,
            Err(refusal) => {
                // The shared output plays this song, so let go of the speakers.
                self.close();
                // Say why the device refused when it said, not just what it refused.
                return Err(cause.map_or_else(|| refusal.into(), Fallback::from));
            }
        };
        if self.stream != Some(choice.format) {
            if self.stream.take().is_some() {
                device.close();
            }
            if let Err(error) = device.open(&choice.format) {
                self.close();
                return Err(error.into());
            }
            self.stream = Some(choice.format);
        }
        *self.stream_source.lock().unwrap_or_else(PoisonError::into_inner) = Some(format);
        self.upmix = choice.format.channels > format.channels;
        self.source = Some(source);
        self.shared = Some(shared);
        Ok(choice)
    }

    fn seek(&mut self, to: Duration) -> Result<(), String> {
        let (Some(source), Some(shared)) = (self.source.as_mut(), self.shared.as_ref()) else {
            return Err("The song has ended".into());
        };
        source.try_seek(to).map_err(|e| e.to_string())?;
        let frames = (to.as_secs_f64() * shared.rate as f64).round() as u64;
        shared.frames.store(frames, Ordering::SeqCst);
        Ok(())
    }

    /// Put `frames` frames of the song (or silence) into `self.bytes`.
    /// Returns whether the song ended in them.
    fn fill(&mut self, frames: usize, format: &DeviceFormat) -> bool {
        let channels = format.channels as usize;
        let wanted = frames * channels;
        self.samples.clear();
        let mut ended = false;
        if let Some(shared) = self.shared.as_ref()
            && !shared.paused.load(Ordering::SeqCst)
        {
            // Where the current song's samples begin in this buffer.
            let mut song_start = 0;
            while self.samples.len() < wanted {
                match self.source.as_mut().and_then(|s| s.next()) {
                    Some(sample) => {
                        self.samples.push(sample);
                        if self.upmix {
                            self.samples.push(sample);
                        }
                    }
                    None => match self.next.take() {
                        Some(next) => {
                            self.source = Some(next);
                            shared.finished.store(false, Ordering::SeqCst);
                            shared.frames.store(0, Ordering::SeqCst);
                            shared.advanced.store(true, Ordering::SeqCst);
                            song_start = self.samples.len();
                        }
                        None => {
                            ended = self.source.take().is_some();
                            break;
                        }
                    },
                }
            }
            let played = (self.samples.len() - song_start) / channels;
            shared.frames.fetch_add(played as u64, Ordering::SeqCst);
        }
        self.samples.resize(wanted, 0.0);
        self.bytes.clear();
        to_device_bytes(&self.samples, format, &mut self.bytes);
        ended
    }

    /// The device stopped answering: end the song and let go.
    fn fail(&mut self) {
        if let Some(shared) = self.shared.as_ref() {
            *shared.failure.lock().unwrap_or_else(PoisonError::into_inner) = Some(STOPPED.into());
            shared.finished.store(true, Ordering::SeqCst);
        }
        self.close();
    }

    /// Close the stream and let go of the device.
    fn close(&mut self) {
        if let Some(mut device) = self.device.take()
            && self.stream.is_some()
        {
            device.close();
        }
        self.stream = None;
        self.source = None;
        self.next = None;
        *self.stream_source.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::path::Path;
    use std::thread;
    use std::time::Instant;

    use rodio::Decoder;

    use super::*;
    use crate::format::{SampleType, SourceKind, read_source_format};
    use crate::testutil::{FakeLog, fake_device, write_ramp_wav};

    fn every_format(_: &DeviceFormat) -> bool {
        true
    }

    fn below_192k(f: &DeviceFormat) -> bool {
        f.rate < 192_000
    }

    fn ramp(path: &Path, rate: u32, bits: u16, frames: usize, start: i32) -> Vec<i32> {
        write_ramp_wav(path, rate, bits, frames, start)
    }

    fn source(path: &Path) -> (BoxedSource, SourceFormat) {
        let decoder = Decoder::try_from(File::open(path).unwrap()).unwrap();
        (Box::new(decoder), read_source_format(path).unwrap())
    }

    /// `samples` as the device receives them in 24-in-32 containers.
    fn in_32(samples: &[i32], bits: u32) -> Vec<u8> {
        samples.iter().flat_map(|v| (v << (32 - bits)).to_le_bytes()).collect()
    }

    fn wait_for(what: &str, cond: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !cond() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn play(output: &ExclusiveOutput, path: &Path) -> Arc<ExclusiveDeck> {
        let (source, format) = source(path);
        let (deck, _) = output.load(source, format).unwrap();
        deck.play();
        deck
    }

    #[test]
    fn bytes_reach_the_device_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        let samples = ramp(&path, 96_000, 24, 3000, 1);
        let (open, log) = fake_device(every_format);
        let output = ExclusiveOutput::new(open);
        let (source, format) = source(&path);
        let (deck, choice) = output.load(source, format).unwrap();
        assert!(choice.bit_perfect);
        assert_eq!(choice.format.container_bits, 32);
        assert_eq!(choice.format.valid_bits, 24);
        assert!(deck.is_paused(), "a loaded song waits for play");
        deck.play();
        wait_for("the end", || deck.finished());
        let bytes = log.bytes();
        let want = in_32(&samples, 24);
        let first = bytes.iter().position(|&b| b != 0).unwrap() & !3; // 4-byte samples
        assert_eq!(bytes[first..first + want.len()], want[..]);
        assert!(bytes[first + want.len()..].iter().all(|&b| b == 0));
        assert_eq!(deck.failure(), None);
    }

    #[test]
    fn same_format_preload_follows_without_a_gap() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a.wav"), dir.path().join("b.wav"));
        let a_samples = ramp(&a, 96_000, 24, 3000, 1);
        let b_samples = ramp(&b, 96_000, 24, 2000, 5000);
        let (open, log) = fake_device(every_format);
        let output = ExclusiveOutput::new(open);
        log.hold(true);
        let deck = play(&output, &a);
        let (next, format) = source(&b);
        assert!(output.preload(next, format));
        log.hold(false);
        wait_for("the end of both", || deck.finished());
        let bytes = log.bytes();
        let mut want = in_32(&a_samples, 24);
        want.extend(in_32(&b_samples, 24));
        let first = bytes.iter().position(|&b| b != 0).unwrap() & !3; // 4-byte samples
        assert_eq!(bytes[first..first + want.len()], want[..]);
        assert!(deck.take_advanced());
        assert!(!deck.take_advanced(), "reported once");
        assert_eq!(log.opened().len(), 1);
    }

    #[test]
    fn a_new_format_reopens_the_stream() {
        let dir = tempfile::tempdir().unwrap();
        let [a, b, c] = ["a.wav", "b.wav", "c.wav"].map(|name| dir.path().join(name));
        ramp(&a, 44_100, 16, 1000, 1);
        ramp(&b, 96_000, 24, 1000, 1);
        ramp(&c, 44_100, 16, 1000, 1);
        let (open, log) = fake_device(every_format);
        let output = ExclusiveOutput::new(open);
        play(&output, &a);
        play(&output, &b);
        let rates: Vec<u32> = log.opened().iter().map(|f| f.rate).collect();
        assert_eq!(rates, [44_100, 96_000]);
        let (next, format) = source(&c);
        assert!(!output.preload(next, format), "44.1 kHz can't follow 96 kHz gaplessly");
        assert_eq!(log.open_count(), 1, "the device itself stays open");
    }

    #[test]
    fn refusals_become_fallbacks() {
        let dir = tempfile::tempdir().unwrap();
        let (hi, lo) = (dir.path().join("hi.wav"), dir.path().join("lo.wav"));
        ramp(&hi, 192_000, 24, 1000, 1);
        ramp(&lo, 44_100, 16, 1000, 1);
        let (open, log) = fake_device(below_192k);
        let output = ExclusiveOutput::new(open);
        let (s, f) = source(&hi);
        assert_eq!(output.load(s, f).err(), Some(Fallback::Rate(192_000)));
        log.fail_open(Some(OpenError::Busy));
        let (s, f) = source(&lo);
        assert_eq!(output.load(s, f).err(), Some(Fallback::Busy));

        let off = "Lossless is off for this song: ";
        assert_eq!(
            Fallback::Busy.message(),
            format!("{off}another app is using the speakers exclusively.")
        );
        assert_eq!(
            Fallback::Forbidden.message(),
            format!(
                "{off}Windows doesn't allow apps to take the speakers. Turn on 'Allow applications \
                 to take exclusive control' in Sound settings."
            )
        );
        let rate = Fallback::Rate(192_000).message();
        assert_eq!(rate, format!("{off}the speakers can't play 192 kHz."));
        assert_eq!(Fallback::Depth(24).message(), format!("{off}the speakers can't play 24-bit."));
        assert_eq!(Fallback::Other("Oops".into()).message(), format!("{off}Oops"));
    }

    #[test]
    fn a_forbidden_device_says_how_to_allow_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        ramp(&path, 44_100, 16, 1000, 1);
        let (open, log) = fake_device(every_format);
        log.refuse_formats(Some(OpenError::Forbidden));
        let output = ExclusiveOutput::new(open);
        let (s, f) = source(&path);
        assert_eq!(output.load(s, f).err(), Some(Fallback::Forbidden));
    }

    #[test]
    fn a_preload_after_the_end_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a.wav"), dir.path().join("b.wav"));
        ramp(&a, 44_100, 16, 10, 1);
        ramp(&b, 44_100, 16, 44_100, 1);
        let (open, _log) = fake_device(every_format);
        let output = ExclusiveOutput::new(open);
        let deck = play(&output, &a);
        wait_for("the end", || deck.finished());
        let (next, format) = source(&b);
        output.preload(next, format);
        thread::sleep(Duration::from_millis(30));
        assert!(!deck.take_advanced(), "the engine starts the next song itself");
        assert!(deck.finished());
    }

    #[test]
    fn a_fallback_lets_go_of_the_device() {
        let dir = tempfile::tempdir().unwrap();
        let (lo, hi) = (dir.path().join("lo.wav"), dir.path().join("hi.wav"));
        ramp(&lo, 44_100, 16, 1000, 1);
        ramp(&hi, 192_000, 24, 1000, 1);
        let (open, log) = fake_device(below_192k);
        let output = ExclusiveOutput::new(open);
        play(&output, &lo);
        let (s, f) = source(&hi);
        assert!(output.load(s, f).is_err());
        // The shared output plays the refused song, so the speakers must be free.
        assert!(!log.is_open());
    }

    fn stereo_only(f: &DeviceFormat) -> bool {
        f.channels == 2
    }

    #[test]
    fn mono_plays_on_both_channels_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mono.wav");
        let samples: Vec<i32> = (1..=3000).collect();
        crate::testutil::write_pcm_wav(&path, 44_100, 1, 16, &samples);
        let (open, log) = fake_device(stereo_only);
        let output = ExclusiveOutput::new(open);
        let deck = play(&output, &path);
        wait_for("the end", || deck.finished());
        let both = |&v: &i32| [v as i16, v as i16];
        let want: Vec<u8> = samples.iter().flat_map(both).flat_map(|v| v.to_le_bytes()).collect();
        let bytes = log.bytes();
        let first = bytes.iter().position(|&b| b != 0).unwrap() & !3;
        assert_eq!(bytes[first..first + want.len()], want[..]);
        assert_eq!(deck.position(), Duration::from_secs_f64(3000.0 / 44_100.0));
    }

    #[test]
    fn pause_writes_silence_and_holds_position() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("long.wav");
        ramp(&path, 44_100, 16, 44_100 * 20, 1);
        let (open, log) = fake_device(every_format);
        let output = ExclusiveOutput::new(open);
        let deck = play(&output, &path);
        wait_for("some playing", || deck.position() > Duration::from_millis(500));
        deck.pause();
        thread::sleep(Duration::from_millis(20)); // a buffer in flight still lands
        let (position, written) = (deck.position(), log.bytes().len());
        thread::sleep(Duration::from_millis(30));
        assert_eq!(deck.position(), position);
        let bytes = log.bytes();
        assert!(bytes.len() > written, "the device keeps getting buffers");
        assert!(bytes[written..].iter().all(|&b| b == 0));
        assert!(!deck.finished());
    }

    #[test]
    fn seek_moves_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("long.wav");
        ramp(&path, 44_100, 16, 44_100 * 20, 1);
        let (open, log) = fake_device(every_format);
        let output = ExclusiveOutput::new(open);
        let (s, f) = source(&path);
        let (deck, choice) = output.load(s, f).unwrap();
        assert_eq!((choice.format.container_bits, choice.format.sample), (16, SampleType::Int));
        deck.try_seek(Duration::from_secs(5)).unwrap();
        assert_eq!(deck.position(), Duration::from_secs(5));
        deck.play();
        wait_for("sound", || log.bytes().iter().any(|&b| b != 0));
        let bytes = log.bytes();
        let first = bytes.iter().position(|&b| b != 0).unwrap() & !3;
        let left = i16::from_le_bytes([bytes[first], bytes[first + 1]]);
        assert_eq!(left as i32, 1 + (44_100 * 5) % 30_000);
    }

    #[test]
    fn device_failure_ends_the_deck_with_a_message() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("long.wav");
        ramp(&path, 44_100, 16, 44_100 * 20, 1);
        let (open, log) = fake_device(every_format);
        let output = ExclusiveOutput::new(open);
        log.fail_after(4096);
        let deck = play(&output, &path);
        wait_for("the failure", || deck.finished());
        assert_eq!(deck.failure().as_deref(), Some("The speakers stopped responding"));
        assert!(!log.is_open());
        log.fail_after(usize::MAX);
        let deck = play(&output, &path);
        wait_for("sound again", || deck.position() > Duration::ZERO);
        assert_eq!(log.open_count(), 2);
        assert_eq!(deck.failure(), None);
    }

    #[test]
    fn release_and_drop_let_go_of_the_device() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        ramp(&path, 44_100, 16, 1000, 1);
        let (open, log) = fake_device(every_format);
        let output = ExclusiveOutput::new(open);
        play(&output, &path);
        assert!(log.is_open());
        output.release();
        assert!(!log.is_open(), "released before release() returns");
        play(&output, &path);
        drop(output);
        assert!(!log.is_open());
    }

    #[test]
    fn lossy_kind_is_never_bit_perfect() {
        let format =
            SourceFormat { rate: 44_100, channels: 2, bits: None, kind: SourceKind::Lossy };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        ramp(&path, 44_100, 16, 1000, 1);
        let (open, _log): (DeviceOpener, FakeLog) = fake_device(every_format);
        let output = ExclusiveOutput::new(open);
        let (s, _) = source(&path);
        let (_, choice) = output.load(s, format).unwrap();
        assert!(!choice.bit_perfect);
    }
}
