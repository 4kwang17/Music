//! Opening a song for playback: Opus files through their own decoder
//! (rodio's decoder can't take extra codecs), everything else through rodio.
//! The Opus decoder is libopus 1.3.1 translated to Rust (`unsafe-libopus`),
//! so no C toolchain is needed; it matches FFmpeg's decode of real YouTube
//! audio (70 dB SNR over a whole song).

use std::fs::File;
use std::num::NonZero;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use rodio::source::SeekError;
use rodio::{ChannelCount, Decoder, SampleRate, Source};
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::exclusive::BoxedSource;

/// Opus always decodes at 48 kHz.
const RATE: u32 = 48_000;
/// The longest Opus packet: 120 ms at 48 kHz.
const MAX_FRAME: usize = 5760;
/// Samples decoded and dropped before a seek target, so the decoder has
/// settled (the Opus spec asks for at least 80 ms).
const PREROLL: u64 = 3840;

/// A song ready to play: `.opus` files through [`OpusSource`], everything
/// else through rodio's decoder.
pub fn open_source(path: &Path) -> Result<BoxedSource, String> {
    let is_opus = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("opus"));
    if is_opus {
        return OpusSource::open(path).map(|source| Box::new(source) as BoxedSource);
    }
    let file = File::open(path).map_err(|e| e.to_string())?;
    Decoder::try_from(file).map(|decoder| Box::new(decoder) as BoxedSource).map_err(|e| e.to_string())
}

/// A libopus decoder; freed when dropped.
struct Handle(*mut unsafe_libopus::OpusDecoder);

// The decoder is only ever used by the source that owns it.
unsafe impl Send for Handle {}

impl Handle {
    fn new(channels: u16) -> Result<Self, String> {
        let mut error = 0i32;
        // SAFETY: plain constructor; the result is checked before use.
        let decoder = unsafe { unsafe_libopus::opus_decoder_create(RATE as i32, channels as i32, &mut error) };
        if error != 0 || decoder.is_null() {
            return Err(format!("the Opus decoder couldn't start ({error})"));
        }
        Ok(Handle(decoder))
    }

    /// Decode `packet` into `out` (interleaved); returns samples per channel.
    fn decode(&mut self, packet: &[u8], out: &mut [f32], channels: usize) -> Option<usize> {
        let frames = (out.len() / channels).min(MAX_FRAME) as i32;
        // SAFETY: `packet` and `out` are valid for the lengths passed.
        let n = unsafe {
            unsafe_libopus::opus_decode_float(self.0, packet.as_ptr(), packet.len() as i32, out.as_mut_ptr(), frames, 0)
        };
        (n >= 0).then_some(n as usize)
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: created by opus_decoder_create and freed once.
        unsafe { unsafe_libopus::opus_decoder_destroy(self.0) }
    }
}

/// An Ogg Opus file as a rodio source.
pub struct OpusSource {
    reader: Box<dyn FormatReader>,
    track: u32,
    decoder: Handle,
    channels: ChannelCount,
    /// Samples at the start that aren't part of the song (OpusHead).
    pre_skip: u64,
    /// The first packet's timestamp: sample 0 of the stream.
    origin: Option<u64>,
    /// After a seek, the timestamp the next sample should have.
    target: Option<u64>,
    /// Samples per channel still to drop.
    skip: u64,
    duration: Option<Duration>,
    decoded: Vec<f32>,
    buffer: Vec<f32>,
    at: usize,
}

impl OpusSource {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        hint.with_extension("opus");
        let probed = symphonia::default::get_probe()
            .format(&hint, stream, &FormatOptions::default(), &MetadataOptions::default())
            .map_err(|e| e.to_string())?;
        let track = probed.format.default_track().ok_or("the file has no audio")?.clone();
        let params = &track.codec_params;
        let channel_count = params.channels.map(|c| c.count() as u16).unwrap_or(2).clamp(1, 2);
        let head = params.extra_data.as_deref().unwrap_or_default();
        let pre_skip = if head.len() >= 12 { u16::from_le_bytes([head[10], head[11]]) as u64 } else { 0 };
        let duration = params
            .n_frames
            .map(|frames| Duration::from_secs_f64(frames.saturating_sub(pre_skip) as f64 / RATE as f64));
        let mut source = OpusSource {
            reader: probed.format,
            track: track.id,
            decoder: Handle::new(channel_count)?,
            channels: NonZero::new(channel_count).expect("1 or 2"),
            pre_skip,
            origin: None,
            target: None,
            skip: pre_skip,
            duration,
            decoded: vec![0.0; MAX_FRAME * channel_count as usize],
            buffer: Vec::new(),
            at: 0,
        };
        // Decode the first packet now: its timestamp is the stream's start,
        // which every seek counts from (a seek can come before any playing).
        source.refill();
        Ok(source)
    }

    /// Decode packets until some samples are ready; false at the end.
    fn refill(&mut self) -> bool {
        let channels = self.channels.get() as usize;
        loop {
            let Ok(packet) = self.reader.next_packet() else { return false };
            if packet.track_id() != self.track {
                continue;
            }
            let origin = *self.origin.get_or_insert(packet.ts);
            if let Some(target) = self.target.take() {
                self.skip = target.saturating_sub(packet.ts.max(origin));
            }
            let Some(frames) = self.decoder.decode(&packet.data, &mut self.decoded, channels) else { continue };
            let dropped = (self.skip as usize).min(frames);
            self.skip -= dropped as u64;
            if dropped == frames {
                continue;
            }
            self.buffer.clear();
            self.buffer.extend_from_slice(&self.decoded[dropped * channels..frames * channels]);
            self.at = 0;
            return true;
        }
    }
}

impl Iterator for OpusSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.at >= self.buffer.len() && !self.refill() {
            return None;
        }
        let sample = self.buffer[self.at];
        self.at += 1;
        Some(sample)
    }
}

impl Source for OpusSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        NonZero::new(RATE).expect("non-zero")
    }

    fn total_duration(&self) -> Option<Duration> {
        self.duration
    }

    fn try_seek(&mut self, position: Duration) -> Result<(), SeekError> {
        let origin = self.origin.unwrap_or(0);
        // Where the target is in the stream's own timestamps.
        let target = origin + self.pre_skip + (position.as_secs_f64() * RATE as f64) as u64;
        let from = target.saturating_sub(PREROLL).max(origin);
        self.reader
            .seek(SeekMode::Accurate, SeekTo::TimeStamp { ts: from, track_id: self.track })
            .map_err(|e| SeekError::Other(Arc::new(std::io::Error::other(e.to_string()))))?;
        // A fresh decoder: its state belonged to the old position.
        self.decoder = Handle::new(self.channels.get()).map_err(|e| SeekError::Other(Arc::new(std::io::Error::other(e))))?;
        self.target = Some(target);
        self.buffer.clear();
        self.at = 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use rodio::Source;

    use super::*;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
    }

    /// FFmpeg's decode of the fixture, as f32.
    fn reference() -> Vec<f32> {
        std::fs::read(fixture("sine-440.s16le"))
            .unwrap()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b) as f32 / 32768.0)
            .collect()
    }

    fn snr(ours: &[f32], reference: &[f32]) -> f64 {
        let (mut signal, mut noise) = (0f64, 0f64);
        for (a, b) in ours.iter().zip(reference) {
            signal += (*b as f64).powi(2);
            noise += (*a as f64 - *b as f64).powi(2);
        }
        10.0 * (signal / noise.max(1e-30)).log10()
    }

    #[test]
    fn opus_fixture_matches_the_reference() {
        let source = open_source(&fixture("sine-440.opus")).unwrap();
        assert_eq!(source.sample_rate().get(), 48_000);
        assert_eq!(source.channels().get(), 1);
        let ours: Vec<f32> = source.collect();
        let reference = reference();
        assert!((ours.len() as i64 - reference.len() as i64).abs() <= 960, "{} vs {}", ours.len(), reference.len());
        let value = snr(&ours, &reference);
        assert!(value >= 40.0, "SNR {value:.1} dB");
    }

    #[test]
    fn other_formats_still_open() {
        let dir = tempfile::tempdir().unwrap();
        let wav = dir.path().join("a.wav");
        crate::testutil::write_wav(&wav, 0.2, 440.0);
        let source = open_source(&wav).unwrap();
        assert_eq!(source.sample_rate().get(), 44_100);
        assert!(source.count() > 8000);
    }

    #[test]
    fn opus_is_a_library_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::copy(fixture("sine-440.opus"), dir.path().join("a.opus")).unwrap();
        let library = crate::scan(dir.path(), None, |_, _| {});
        assert_eq!(library.tracks.len(), 1);
        assert!(library.tracks[0].meta.duration_ms.unwrap_or(0) > 0);
    }

    #[test]
    fn opus_is_lossy_at_48k_for_lossless_output() {
        let format = crate::format::read_source_format(&fixture("sine-440.opus")).unwrap();
        assert_eq!((format.rate, format.channels, format.bits), (48_000, 1, None));
        assert_eq!(format.kind, crate::format::SourceKind::Lossy);
    }

    #[test]
    fn a_second_seek_after_a_reopen_lands_right() {
        // The engine seeks a reopened song before anything is decoded.
        let mut source = open_source(&fixture("sine-440.opus")).unwrap();
        source.try_seek(Duration::from_millis(600)).unwrap();
        // It plays a little, then the person drags back.
        let _: Vec<f32> = source.by_ref().take(2_000).collect();
        source.try_seek(Duration::from_millis(200)).unwrap();
        // A sine sounds the same 0.4 s on, so count what's left instead.
        let left = source.count() as i64;
        let expected = reference().len() as i64 - 9_600;
        assert!((left - expected).abs() <= 960, "{left} samples left, expected about {expected}");
    }

    #[test]
    fn opus_seek_lands_near_the_target() {
        let mut source = open_source(&fixture("sine-440.opus")).unwrap();
        source.try_seek(Duration::from_millis(500)).unwrap();
        let ours: Vec<f32> = source.take(4800).collect();
        let reference = &reference()[24_000..28_800];
        let value = snr(&ours, reference);
        assert!(value >= 30.0, "SNR {value:.1} dB");
    }
}
