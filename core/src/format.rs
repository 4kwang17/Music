//! The formats lossless output deals in: what a file holds, what to ask the
//! sound device for, and turning decoded samples into the device's bytes.

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::CodecType;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// How a file stores its sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    /// Integer samples, kept exactly (WAV, FLAC).
    Lossless,
    /// Floating-point samples (float WAV).
    Float,
    /// Decoded from a compressed approximation (MP3, AAC, Vorbis).
    Lossy,
}

/// What a file holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceFormat {
    pub rate: u32,
    pub channels: u16,
    /// Bits per sample, when the file has a fixed depth.
    pub bits: Option<u32>,
    pub kind: SourceKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleType {
    Int,
    Float,
}

/// A format to ask the sound device for. Integer samples sit in the top
/// `valid_bits` of a `container_bits` slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceFormat {
    pub rate: u32,
    pub channels: u16,
    pub container_bits: u16,
    pub valid_bits: u16,
    pub sample: SampleType,
}

/// The format the device agreed to, and whether the samples reach it unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub format: DeviceFormat,
    pub bit_perfect: bool,
}

/// Why no format would do: the device can't play this rate, or this depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Rate(u32),
    Depth(u32),
}

/// Probe `path`'s first track without decoding it.
pub fn read_source_format(path: &Path) -> Result<SourceFormat, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(extension);
    }
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let probed = symphonia::default::get_probe()
        .format(&hint, stream, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| e.to_string())?;
    let track = probed.format.default_track().ok_or("the file has no audio")?;
    let params = &track.codec_params;
    let rate = params.sample_rate.ok_or("the file has no sample rate")?;
    let channels = params.channels.map(|c| c.count() as u16).ok_or("the file has no channels")?;
    let kind = kind_of(params.codec);
    let bits = match kind {
        SourceKind::Lossy => None,
        _ => params.bits_per_sample,
    };
    Ok(SourceFormat { rate, channels, bits, kind })
}

fn kind_of(codec: CodecType) -> SourceKind {
    use symphonia::core::codecs::*;
    match codec {
        CODEC_TYPE_FLAC => SourceKind::Lossless,
        CODEC_TYPE_PCM_F32LE | CODEC_TYPE_PCM_F32LE_PLANAR | CODEC_TYPE_PCM_F32BE
        | CODEC_TYPE_PCM_F32BE_PLANAR | CODEC_TYPE_PCM_F64LE | CODEC_TYPE_PCM_F64LE_PLANAR
        | CODEC_TYPE_PCM_F64BE | CODEC_TYPE_PCM_F64BE_PLANAR => SourceKind::Float,
        CODEC_TYPE_PCM_S32LE | CODEC_TYPE_PCM_S32LE_PLANAR | CODEC_TYPE_PCM_S32BE
        | CODEC_TYPE_PCM_S32BE_PLANAR | CODEC_TYPE_PCM_S24LE | CODEC_TYPE_PCM_S24LE_PLANAR
        | CODEC_TYPE_PCM_S24BE | CODEC_TYPE_PCM_S24BE_PLANAR | CODEC_TYPE_PCM_S16LE
        | CODEC_TYPE_PCM_S16LE_PLANAR | CODEC_TYPE_PCM_S16BE | CODEC_TYPE_PCM_S16BE_PLANAR
        | CODEC_TYPE_PCM_S8 | CODEC_TYPE_PCM_S8_PLANAR | CODEC_TYPE_PCM_U32LE
        | CODEC_TYPE_PCM_U32LE_PLANAR | CODEC_TYPE_PCM_U32BE | CODEC_TYPE_PCM_U32BE_PLANAR
        | CODEC_TYPE_PCM_U24LE | CODEC_TYPE_PCM_U24LE_PLANAR | CODEC_TYPE_PCM_U24BE
        | CODEC_TYPE_PCM_U24BE_PLANAR | CODEC_TYPE_PCM_U16LE | CODEC_TYPE_PCM_U16LE_PLANAR
        | CODEC_TYPE_PCM_U16BE | CODEC_TYPE_PCM_U16BE_PLANAR | CODEC_TYPE_PCM_U8
        | CODEC_TYPE_PCM_U8_PLANAR => SourceKind::Lossless,
        _ => SourceKind::Lossy,
    }
}

/// The formats to try for `source`, best first: container bits, valid bits,
/// sample type, and whether the samples arrive unchanged.
fn candidates(source: &SourceFormat) -> Vec<(u16, u16, SampleType, bool)> {
    use SampleType::{Float, Int};
    match (source.kind, source.bits) {
        // f32 holds every integer up to 24 bits; zero padding keeps them exact.
        (SourceKind::Lossless, Some(bits)) if bits <= 16 => {
            vec![(16, 16, Int, true), (32, 24, Int, true), (24, 24, Int, true), (32, 32, Int, true)]
        }
        (SourceKind::Lossless, Some(bits)) if bits <= 24 => {
            vec![(32, 24, Int, true), (24, 24, Int, true), (32, 32, Int, true)]
        }
        (SourceKind::Lossless, _) => vec![(32, 24, Int, false), (32, 32, Int, false)],
        (SourceKind::Float, bits) => {
            vec![(32, 32, Float, matches!(bits, Some(32) | None)), (32, 24, Int, false)]
        }
        (SourceKind::Lossy, _) => {
            vec![(32, 24, Int, false), (32, 32, Int, false), (16, 16, Int, false)]
        }
    }
}

/// The first format the device `supports` for `source`, at the source's own
/// rate; it never asks for another rate. Mono may go to both channels of a
/// stereo stream, sample for sample, when the device takes only stereo.
pub fn choose_format(
    source: &SourceFormat,
    mut supports: impl FnMut(&DeviceFormat) -> bool,
) -> Result<Choice, Refusal> {
    let channels: &[u16] = if source.channels == 1 { &[1, 2] } else { &[source.channels] };
    let format = |channels, container_bits, valid_bits, sample| DeviceFormat {
        rate: source.rate,
        channels,
        container_bits,
        valid_bits,
        sample,
    };
    for &channels in channels {
        for (container, valid, sample, bit_perfect) in candidates(source) {
            let format = format(channels, container, valid, sample);
            if supports(&format) {
                return Ok(Choice { format, bit_perfect });
            }
        }
    }
    // The rate works at some depth, just not one that keeps these samples.
    let at_rate: Vec<DeviceFormat> = channels
        .iter()
        .flat_map(|&c| [format(c, 16, 16, SampleType::Int), format(c, 32, 24, SampleType::Int)])
        .collect();
    match source.bits {
        Some(bits) if at_rate.iter().any(&mut supports) => Err(Refusal::Depth(bits)),
        _ => Err(Refusal::Rate(source.rate)),
    }
}

/// Append `samples` (full scale is ±1.0) to `out` in the device's `format`.
pub fn to_device_bytes(samples: &[f32], format: &DeviceFormat, out: &mut Vec<u8>) {
    if format.sample == SampleType::Float {
        out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        return;
    }
    let scale = (1i64 << (format.valid_bits - 1)) as f64;
    let shift = format.container_bits - format.valid_bits;
    for &sample in samples {
        let value = (sample as f64 * scale).round().clamp(-scale, scale - 1.0) as i64;
        let bytes = ((value << shift) as i32).to_le_bytes();
        match format.container_bits {
            16 => out.extend_from_slice(&bytes[..2]),
            24 => out.extend_from_slice(&bytes[..3]),
            _ => out.extend_from_slice(&bytes),
        }
    }
}

/// `44100` → "44.1 kHz", `96000` → "96 kHz".
pub fn format_rate(hz: u32) -> String {
    let khz = hz as f64 / 1000.0;
    if hz.is_multiple_of(1000) { format!("{khz:.0} kHz") } else { format!("{khz:.1} kHz") }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::write_pcm_wav;

    const LOSSLESS_16: SourceFormat =
        SourceFormat { rate: 44_100, channels: 2, bits: Some(16), kind: SourceKind::Lossless };
    const LOSSLESS_24: SourceFormat =
        SourceFormat { rate: 96_000, channels: 2, bits: Some(24), kind: SourceKind::Lossless };

    fn int(source: &SourceFormat, container_bits: u16, valid_bits: u16) -> DeviceFormat {
        DeviceFormat {
            rate: source.rate,
            channels: source.channels,
            container_bits,
            valid_bits,
            sample: SampleType::Int,
        }
    }

    fn float(source: &SourceFormat) -> DeviceFormat {
        DeviceFormat { sample: SampleType::Float, ..int(source, 32, 32) }
    }

    /// The format chosen when the device takes only `only`.
    fn chosen(source: &SourceFormat, only: DeviceFormat) -> Result<Choice, Refusal> {
        choose_format(source, |f| *f == only)
    }

    /// Every format asked for, in order, when the device takes nothing (the
    /// candidates, then the probes that tell a rate refusal from a depth one).
    fn asked(source: &SourceFormat) -> Vec<DeviceFormat> {
        let mut asked = Vec::new();
        let _ = choose_format(source, |f| {
            asked.push(*f);
            false
        });
        asked
    }

    #[test]
    fn reads_depth_rate_and_kind() {
        let dir = tempfile::tempdir().unwrap();
        let p16 = dir.path().join("a.wav");
        write_pcm_wav(&p16, 44_100, 2, 16, &[1, -1, 2, -2]);
        let p24 = dir.path().join("b.wav");
        write_pcm_wav(&p24, 96_000, 2, 24, &[8_388_607, -8_388_608]);
        assert_eq!(read_source_format(&p16).unwrap(), LOSSLESS_16);
        assert_eq!(read_source_format(&p24).unwrap(), LOSSLESS_24);
    }

    #[test]
    fn a_file_that_isnt_audio_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.mp3");
        std::fs::write(&path, b"not audio").unwrap();
        assert!(read_source_format(&path).is_err());
    }

    #[test]
    fn chooses_the_tightest_container_then_larger_ones() {
        let s = &LOSSLESS_24;
        for (container, valid) in [(32, 24), (24, 24), (32, 32)] {
            let format = int(s, container, valid);
            assert_eq!(chosen(s, format), Ok(Choice { format, bit_perfect: true }));
        }
        assert_eq!(asked(s)[..3], [int(s, 32, 24), int(s, 24, 24), int(s, 32, 32)]);

        let s = &LOSSLESS_16;
        for (container, valid) in [(16, 16), (32, 24), (24, 24), (32, 32)] {
            let format = int(s, container, valid);
            assert_eq!(chosen(s, format), Ok(Choice { format, bit_perfect: true }));
        }
        assert_eq!(asked(s)[0], int(s, 16, 16));
        assert_eq!(asked(s)[1], int(s, 32, 24));
    }

    #[test]
    fn lossy_and_float_choices() {
        let lossy = SourceFormat { rate: 44_100, channels: 2, bits: None, kind: SourceKind::Lossy };
        let order = [int(&lossy, 32, 24), int(&lossy, 32, 32), int(&lossy, 16, 16)];
        assert_eq!(asked(&lossy)[..3], order);
        for format in order {
            assert_eq!(chosen(&lossy, format), Ok(Choice { format, bit_perfect: false }));
        }

        let f32_source =
            SourceFormat { rate: 48_000, channels: 2, bits: Some(32), kind: SourceKind::Float };
        assert_eq!(asked(&f32_source)[..2], [float(&f32_source), int(&f32_source, 32, 24)]);
        let format = float(&f32_source);
        assert_eq!(chosen(&f32_source, format), Ok(Choice { format, bit_perfect: true }));
        let format = int(&f32_source, 32, 24);
        assert_eq!(chosen(&f32_source, format), Ok(Choice { format, bit_perfect: false }));

        // f32 can't hold every 32-bit integer
        let int32 = SourceFormat { bits: Some(32), ..LOSSLESS_24 };
        assert_eq!(asked(&int32)[0], int(&int32, 32, 24));
        let format = int(&int32, 32, 24);
        assert_eq!(chosen(&int32, format), Ok(Choice { format, bit_perfect: false }));
    }

    #[test]
    fn mono_goes_to_both_channels_when_the_device_wants_stereo() {
        let mono = SourceFormat { channels: 1, ..LOSSLESS_16 };
        let stereo = DeviceFormat { channels: 2, ..int(&mono, 16, 16) };
        assert_eq!(chosen(&mono, stereo), Ok(Choice { format: stereo, bit_perfect: true }));
        let own = int(&mono, 16, 16);
        assert_eq!(chosen(&mono, own), Ok(Choice { format: own, bit_perfect: true }), "own first");
    }

    #[test]
    fn refuses_with_the_reason() {
        let hi_res = SourceFormat { rate: 192_000, ..LOSSLESS_24 };
        assert_eq!(choose_format(&hi_res, |_| false), Err(Refusal::Rate(192_000)));

        // The rate works, but only at 16-bit
        let only_16 = int(&LOSSLESS_24, 16, 16);
        assert_eq!(chosen(&LOSSLESS_24, only_16), Err(Refusal::Depth(24)));

        let mut every_ask = Vec::new();
        let _ = choose_format(&hi_res, |f| {
            every_ask.push(*f);
            false
        });
        let _ = choose_format(&LOSSLESS_24, |f| {
            every_ask.push(*f);
            *f == only_16
        });
        let same_rate = |f: &DeviceFormat| f.rate == 192_000 || f.rate == 96_000;
        assert!(every_ask.iter().all(|f| f.channels == 2 && same_rate(f)));
        assert!(every_ask.iter().filter(|f| f.rate == 192_000).count() > 0);
    }

    /// A `bits`-bit sample as rodio hands it out: value / 2^(bits - 1).
    fn from_int(value: i32, bits: u32) -> f32 {
        value as f32 / (1i64 << (bits - 1)) as f32
    }

    /// What the device should receive for `value`, a `bits`-bit sample.
    fn expected(value: i32, bits: u32, format: &DeviceFormat) -> Vec<u8> {
        match (format.sample, format.container_bits) {
            (SampleType::Float, _) => from_int(value, bits).to_le_bytes().to_vec(),
            (SampleType::Int, 16) => (value as i16).to_le_bytes().to_vec(),
            (SampleType::Int, 24) => (value << (24 - bits)).to_le_bytes()[..3].to_vec(),
            (SampleType::Int, _) => (value << (32 - bits)).to_le_bytes().to_vec(),
        }
    }

    fn round_trip(bits: u32, values: &[i32], format: &DeviceFormat) {
        let samples: Vec<f32> = values.iter().map(|&v| from_int(v, bits)).collect();
        let mut out = Vec::new();
        to_device_bytes(&samples, format, &mut out);
        let want: Vec<u8> = values.iter().flat_map(|&v| expected(v, bits, format)).collect();
        assert_eq!(out, want, "{bits}-bit into {format:?}");
    }

    #[test]
    fn integers_round_trip_exactly() {
        let s16: Vec<i32> = (i16::MIN as i32..=i16::MAX as i32).collect();
        let mut s24: Vec<i32> = (-8_388_608..=8_388_607).step_by(7).collect();
        s24.extend([-8_388_608, 8_388_607, 0, 1, -1]);
        let s = &LOSSLESS_16;
        for (container, valid) in [(16, 16), (24, 24), (32, 24), (32, 32)] {
            round_trip(16, &s16, &int(s, container, valid));
        }
        for (container, valid) in [(24, 24), (32, 24), (32, 32)] {
            round_trip(24, &s24, &int(s, container, valid));
        }
        round_trip(24, &s24, &float(s));
    }

    #[test]
    fn full_scale_is_clamped() {
        let mut out = Vec::new();
        to_device_bytes(&[1.0, -1.0, 2.0], &int(&LOSSLESS_16, 16, 16), &mut out);
        let want: Vec<u8> =
            [i16::MAX, i16::MIN, i16::MAX].iter().flat_map(|v| v.to_le_bytes()).collect();
        assert_eq!(out, want);
    }

    #[test]
    fn rates_read_like_people_say_them() {
        assert_eq!(format_rate(44_100), "44.1 kHz");
        assert_eq!(format_rate(96_000), "96 kHz");
        assert_eq!(format_rate(88_200), "88.2 kHz");
    }
}
