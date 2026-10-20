//! Test helpers: generated WAV files, ID3v2 tags and small PNG images.

use std::fs;
use std::num::NonZero;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use lofty::config::WriteOptions;
use lofty::picture::{MimeType, Picture};
/// The picture type `TestTags` takes, for crates that don't depend on lofty.
pub use lofty::picture::PictureType;
use lofty::prelude::*;
use lofty::tag::{Tag, TagType};

use crate::AudioOutput;
use crate::exclusive::{Device, DeviceOpener, OpenError};
use crate::format::DeviceFormat;

/// An output with no device behind it, drained about 80× faster than realtime.
pub fn virtual_output() -> AudioOutput {
    stallable_output().0
}

/// Like [`virtual_output`], but setting the flag stops the draining, the way
/// a disconnected device stops pulling audio.
pub fn stallable_output() -> (AudioOutput, Arc<AtomicBool>) {
    let (mixer, mut source) =
        rodio::mixer::mixer(NonZero::new(2).unwrap(), NonZero::new(44_100).unwrap());
    let stalled = Arc::new(AtomicBool::new(false));
    let flag = stalled.clone();
    thread::spawn(move || {
        loop {
            if !flag.load(Ordering::SeqCst) {
                for _ in 0..8192 {
                    source.next();
                }
            }
            thread::sleep(Duration::from_millis(1));
        }
    });
    (AudioOutput::from_mixer(mixer), stalled)
}

/// Write a 44.1 kHz mono 16-bit sine wave, creating parent directories.
pub fn write_wav(path: &Path, secs: f32, freq_hz: f32) {
    let rate = 44_100u32;
    let samples = (secs * rate as f32) as u32;
    let data_len = samples * 2;
    let mut bytes = Vec::with_capacity(44 + data_len as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * 2).to_le_bytes()); // byte rate
    bytes.extend_from_slice(&2u16.to_le_bytes()); // block align
    bytes.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..samples {
        let t = i as f32 / rate as f32;
        let v = (t * freq_hz * std::f32::consts::TAU).sin() * 0.2 * i16::MAX as f32;
        bytes.extend_from_slice(&(v as i16).to_le_bytes());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

/// Write integer PCM `samples` (interleaved, `bits` 16 or 24) as a WAV file.
pub fn write_pcm_wav(path: &Path, rate: u32, channels: u16, bits: u16, samples: &[i32]) {
    let width = bits as u32 / 8;
    let data_len = samples.len() as u32 * width;
    let mut bytes = Vec::with_capacity(44 + data_len as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * channels as u32 * width).to_le_bytes()); // byte rate
    bytes.extend_from_slice(&(channels * width as u16).to_le_bytes()); // block align
    bytes.extend_from_slice(&bits.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes()[..width as usize]);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

/// A stereo PCM WAV whose samples are all non-zero: frame i holds `start + i`
/// on the left and `-(start + i)` on the right, wrapping before 30000.
/// Returns the samples as written.
pub fn write_ramp_wav(path: &Path, rate: u32, bits: u16, frames: usize, start: i32) -> Vec<i32> {
    let samples: Vec<i32> = (0..frames)
        .flat_map(|i| {
            let v = start + (i as i32 % 30_000);
            [v, -v]
        })
        .collect();
    write_pcm_wav(path, rate, 2, bits, &samples);
    samples
}

/// Write a 44.1 kHz mono FLAC file whose audio is zero bytes, not real
/// frames: enough for reading and writing tags, not for playing. (The bytes
/// matter: lofty 0.25 truncates a file whose tags reach its very end.)
pub fn write_flac(path: &Path, secs: f32) {
    let rate = 44_100u64;
    let samples = (secs * rate as f32) as u64;
    let mut bytes = b"fLaC".to_vec();
    bytes.push(0x80); // the last metadata block; type 0 is STREAMINFO
    bytes.extend_from_slice(&34u32.to_be_bytes()[1..]);
    bytes.extend_from_slice(&4096u16.to_be_bytes()); // min block size
    bytes.extend_from_slice(&4096u16.to_be_bytes()); // max block size
    bytes.extend_from_slice(&[0; 6]); // min and max frame size: unknown
    // Sample rate (20 bits), channels - 1 (3), bits per sample - 1 (5), samples (36).
    let packed = (rate << 44) | (15 << 36) | samples;
    bytes.extend_from_slice(&packed.to_be_bytes());
    bytes.extend_from_slice(&[0; 16]); // MD5 of the audio: unknown
    bytes.extend_from_slice(&[0; 4096]);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
}

/// Save Vorbis comments (`key`, `value`) into the FLAC file at `path`.
pub fn tag_vorbis(path: &Path, comments: &[(&str, &str)]) {
    let mut vorbis = lofty::ogg::tag::VorbisComments::default();
    for (key, value) in comments {
        vorbis.push((*key).to_string(), (*value).to_string());
    }
    vorbis.save_to_path(path, WriteOptions::default()).unwrap();
}

#[derive(Default)]
pub struct TestTags {
    pub title: Option<&'static str>,
    pub artist: Option<&'static str>,
    pub album: Option<&'static str>,
    pub album_artist: Option<&'static str>,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub genre: Option<&'static str>,
    pub pictures: Vec<(PictureType, Vec<u8>)>,
    /// Unsynced lyrics (an ID3 `USLT` frame).
    pub lyrics: Option<&'static str>,
}

/// Save `tags` into the file at `path` as an ID3v2 tag.
pub fn tag(path: &Path, tags: &TestTags) {
    let mut tag = Tag::new(TagType::Id3v2);
    if let Some(v) = tags.title {
        tag.set_title(v.to_string());
    }
    if let Some(v) = tags.artist {
        tag.set_artist(v.to_string());
    }
    if let Some(v) = tags.album {
        tag.set_album(v.to_string());
    }
    if let Some(v) = tags.album_artist {
        tag.insert_text(ItemKey::AlbumArtist, v.to_string());
    }
    if let Some(n) = tags.track {
        tag.set_track(n);
    }
    if let Some(n) = tags.disc {
        tag.set_disk(n);
    }
    if let Some(v) = tags.genre {
        tag.set_genre(v.to_string());
    }
    if let Some(v) = tags.lyrics {
        tag.insert_text(ItemKey::UnsyncLyrics, v.to_string());
    }
    for (i, (kind, data)) in tags.pictures.iter().enumerate() {
        let mime = if data.starts_with(b"\x89PNG") {
            MimeType::Png
        } else {
            MimeType::Jpeg
        };
        // ID3v2 keeps one picture per description, so give each its own.
        let picture = Picture::unchecked(data.clone())
            .pic_type(*kind)
            .mime_type(mime)
            .description(format!("picture {i}"))
            .build();
        tag.push_picture(picture);
    }
    tag.save_to_path(path, WriteOptions::default()).unwrap();
}

/// A valid `width`×`height` single-colour JPEG.
pub fn jpeg(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let image = image::RgbImage::from_pixel(width, height, image::Rgb(rgb));
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 90)
        .encode_image(&image)
        .unwrap();
    bytes
}

/// A valid `size`×`size` single-colour PNG, encoded with stored (uncompressed) deflate blocks.
pub fn solid_png(size: u32, rgb: [u8; 3]) -> Vec<u8> {
    // Each scanline: filter type 0 (none), then the pixels.
    let row: Vec<u8> = std::iter::once(0)
        .chain(rgb.iter().copied().cycle().take(size as usize * 3))
        .collect();
    let raw = row.repeat(size as usize);

    let mut zlib = vec![0x78, 0x01];
    let mut blocks = raw.chunks(65_535).peekable();
    while let Some(block) = blocks.next() {
        zlib.push(blocks.peek().is_none() as u8); // BFINAL, BTYPE = stored
        let len = block.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&size.to_be_bytes());
    ihdr.extend_from_slice(&size.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB, no interlace

    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, data) in [(b"IHDR", ihdr), (b"IDAT", zlib), (b"IEND", Vec::new())] {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(&data);
        png.extend_from_slice(&body);
        png.extend_from_slice(&crc32(&body).to_be_bytes());
    }
    png
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { 0xEDB8_8320 ^ (crc >> 1) } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + byte as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

/// What a [`fake_device`] received, and switches to make it misbehave.
#[derive(Clone, Default)]
pub struct FakeLog(Arc<FakeState>);

#[derive(Default)]
struct FakeState {
    bytes: Mutex<Vec<u8>>,
    opened: Mutex<Vec<DeviceFormat>>,
    open_count: AtomicUsize,
    open: AtomicBool,
    held: AtomicBool,
    fail_open: Mutex<Option<OpenError>>,
    refuse_formats: Mutex<Option<OpenError>>,
    fail_after: Mutex<Option<usize>>,
}

impl FakeLog {
    /// Every byte written to the device, in order.
    pub fn bytes(&self) -> Vec<u8> {
        self.0.bytes.lock().unwrap().clone()
    }

    /// The formats streams were opened in, in order.
    pub fn opened(&self) -> Vec<DeviceFormat> {
        self.0.opened.lock().unwrap().clone()
    }

    /// How many times the device itself was opened.
    pub fn open_count(&self) -> usize {
        self.0.open_count.load(Ordering::SeqCst)
    }

    /// Whether a stream is open on it now.
    pub fn is_open(&self) -> bool {
        self.0.open.load(Ordering::SeqCst)
    }

    /// While held, the device asks for nothing (`wait` blocks).
    pub fn hold(&self, held: bool) {
        self.0.held.store(held, Ordering::SeqCst);
    }

    /// Make opening the device, or a stream on it, fail.
    pub fn fail_open(&self, error: Option<OpenError>) {
        *self.0.fail_open.lock().unwrap() = error;
    }

    /// Make every format question fail with `error`, as a device that forbids
    /// exclusive use does.
    pub fn refuse_formats(&self, error: Option<OpenError>) {
        *self.0.refuse_formats.lock().unwrap() = error;
    }

    /// Make writing fail once the device has received `bytes` bytes.
    pub fn fail_after(&self, bytes: usize) {
        *self.0.fail_after.lock().unwrap() = Some(bytes);
    }
}

/// A sound device that takes 4096 frames every millisecond, about 90× faster
/// than real time at 44.1 kHz, and remembers what it got.
pub struct FakeDevice {
    log: FakeLog,
    supports: fn(&DeviceFormat) -> bool,
}

impl Device for FakeDevice {
    fn supports(&mut self, format: &DeviceFormat) -> Result<bool, OpenError> {
        match self.log.0.refuse_formats.lock().unwrap().clone() {
            Some(error) => Err(error),
            None => Ok((self.supports)(format)),
        }
    }

    fn open(&mut self, format: &DeviceFormat) -> Result<(), OpenError> {
        if let Some(error) = self.log.0.fail_open.lock().unwrap().clone() {
            return Err(error);
        }
        self.log.0.opened.lock().unwrap().push(*format);
        self.log.0.open.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn wait(&mut self) -> Result<usize, String> {
        while self.log.0.held.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(1));
        }
        thread::sleep(Duration::from_millis(1));
        Ok(4096)
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut log = self.log.0.bytes.lock().unwrap();
        let limit = self.log.0.fail_after.lock().unwrap().unwrap_or(usize::MAX);
        if log.len().saturating_add(bytes.len()) > limit {
            return Err("the device went away".into());
        }
        log.extend_from_slice(bytes);
        Ok(())
    }

    fn close(&mut self) {
        self.log.0.open.store(false, Ordering::SeqCst);
    }
}

impl Drop for FakeDevice {
    fn drop(&mut self) {
        self.log.0.open.store(false, Ordering::SeqCst);
    }
}

/// An opener for a [`FakeDevice`] that takes the formats `supports` accepts.
pub fn fake_device(supports: fn(&DeviceFormat) -> bool) -> (DeviceOpener, FakeLog) {
    let log = FakeLog::default();
    let shared = log.clone();
    let open: DeviceOpener = Box::new(move || {
        shared.0.open_count.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = shared.0.fail_open.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(Box::new(FakeDevice { log: shared.clone(), supports }) as Box<dyn Device>)
    });
    (open, log)
}
