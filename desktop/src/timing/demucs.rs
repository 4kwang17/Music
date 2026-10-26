//! The vocals of a song, separated by HTDemucs (`htdemucs.onnx`, its inner
//! network): the song in 7.8 s segments overlapping by a quarter, each one's
//! spectrogram made here and the vocals' put back together here, as the
//! HTDemucs wrapper (`apply_model`, `_spec`, `_ispec`, `_mask`) does it.

use std::path::Path;

use music_core::opus::open_source;
use ort::session::Session;
use ort::value::Tensor;
use rodio::Source;
use rustfft::num_complex::Complex;

use super::spectrum::{self, BINS};
use crate::audio16k::resample_to;

/// The rate HTDemucs works at, and the samples in one segment (7.8 s).
pub const RATE: usize = 44_100;
pub const SEGMENT: usize = 343_980;

/// The network: a segment's mix [1, 2, SEGMENT] and its spectrogram
/// [1, 4, 2048, 336] (complex as channels) in; the four sources' spectrogram
/// part [1, 4, 4, 2048, 336] and waveform part [1, 4, 2, SEGMENT] out. All
/// flat, row-major.
pub trait Net {
    fn run(&mut self, mix: &[f32], mag: &[f32]) -> Result<(Vec<f32>, Vec<f32>), String>;
}

/// Segments start this far apart: a quarter overlaps the next.
const STEP: usize = SEGMENT / 4 * 3;
/// The spectrogram frames of a segment, the sources, and where the vocals are.
const FRAMES: usize = 336;
const SOURCES: usize = 4;
const VOCALS: usize = 3;
/// Longer songs are not separated (memory).
const LONGEST_S: usize = 15 * 60;

/// HTDemucs (`htdemucs.onnx`) on the CPU.
pub struct Demucs {
    session: Session,
}

impl Demucs {
    pub fn load(model: &Path, threads: usize) -> Result<Demucs, String> {
        let failed = |e: &dyn std::fmt::Display| format!("Couldn't start the separation model: {e}");
        let environment = crate::model::onnx().map_err(|e| failed(&e))?;
        let session = Session::builder(&environment)
            .map_err(|e| failed(&e))?
            .with_intra_threads(threads)
            .map_err(|e| failed(&e))?
            // Background work: its threads below normal priority, and idle threads don't spin.
            .with_thread_manager(crate::model::LowPriority)
            .map_err(|e| failed(&e))?
            .with_intra_op_spinning(false)
            .map_err(|e| failed(&e))?
            .commit_from_file(model)
            .map_err(|e| failed(&e))?;
        Ok(Demucs { session })
    }
}

impl Net for Demucs {
    fn run(&mut self, mix: &[f32], mag: &[f32]) -> Result<(Vec<f32>, Vec<f32>), String> {
        let failed = |e: &dyn std::fmt::Display| format!("The separation model failed: {e}");
        let mix = Tensor::from_array(([1usize, 2, SEGMENT], mix.to_vec())).map_err(|e| failed(&e))?;
        let mag = Tensor::from_array(([1usize, 4, BINS, FRAMES], mag.to_vec())).map_err(|e| failed(&e))?;
        let outputs = self.session.run(ort::inputs!["mix" => mix, "mag" => mag]).map_err(|e| failed(&e))?;
        let (_, spec) = outputs["spec"].try_extract_tensor::<f32>().map_err(|e| failed(&e))?;
        let (_, wave) = outputs["wave"].try_extract_tensor::<f32>().map_err(|e| failed(&e))?;
        if spec.len() != SOURCES * 4 * BINS * FRAMES || wave.len() != SOURCES * 2 * SEGMENT {
            return Err(failed(&"an unexpected shape"));
        }
        Ok((spec.to_vec(), wave.to_vec()))
    }
}

/// The triangle each segment's output is weighed with (1 at its middle).
fn weights() -> Vec<f32> {
    let half = SEGMENT / 2;
    (0..SEGMENT).map(|i| if i < half { (i + 1) as f32 } else { (SEGMENT - i) as f32 } / half as f32).collect()
}

/// The vocals of a 44.1 kHz stereo song (each channel as long as the song).
pub fn vocals(net: &mut dyn Net, left: &[f32], right: &[f32]) -> Result<(Vec<f32>, Vec<f32>), String> {
    let n = left.len().min(right.len());
    if n == 0 {
        return Ok((Vec::new(), Vec::new()));
    }
    // Standardized by the mono mix, as `demucs.separate` does (silence stays as it is).
    let mono = |i: usize| (f64::from(left[i]) + f64::from(right[i])) / 2.0;
    let mean = (0..n).map(mono).sum::<f64>() / n as f64;
    let var = (0..n).map(|i| (mono(i) - mean).powi(2)).sum::<f64>() / (n.max(2) - 1) as f64;
    let (mean, std) = (mean as f32, if var > 1e-12 { var.sqrt() as f32 } else { 1.0 });
    let channels = [left, right];
    let weight = weights();
    let mut sums = [vec![0f32; n], vec![0f32; n]];
    let mut total = vec![0f32; n];
    let mut mix = vec![0f32; 2 * SEGMENT];
    let mut mag = vec![0f32; 4 * BINS * FRAMES];
    for offset in (0..n).step_by(STEP) {
        let length = SEGMENT.min(n - offset);
        // A short last segment is centred in its 7.8 s, with the song around it where there is song.
        let before = (SEGMENT - length) / 2;
        let start = offset as isize - before as isize;
        for (c, channel) in channels.iter().enumerate() {
            for i in 0..SEGMENT {
                let at = start + i as isize;
                mix[c * SEGMENT + i] = if at >= 0 && (at as usize) < n { (channel[at as usize] - mean) / std } else { 0.0 };
            }
            let z = spectrum::spec(&mix[c * SEGMENT..(c + 1) * SEGMENT]);
            for (t, frame) in z.iter().enumerate() {
                for (f, bin) in frame.iter().enumerate() {
                    mag[((c * 2) * BINS + f) * FRAMES + t] = bin.re;
                    mag[((c * 2 + 1) * BINS + f) * FRAMES + t] = bin.im;
                }
            }
        }
        let (spec, wave) = net.run(&mix, &mag)?;
        for c in 0..2 {
            let part = |k: usize, f: usize, t: usize| spec[(((VOCALS * 4) + c * 2 + k) * BINS + f) * FRAMES + t];
            let z: Vec<Vec<Complex<f32>>> =
                (0..FRAMES).map(|t| (0..BINS).map(|f| Complex::new(part(0, f, t), part(1, f, t))).collect()).collect();
            let from_spec = spectrum::ispec(&z, SEGMENT);
            let from_wave = &wave[(VOCALS * 2 + c) * SEGMENT..(VOCALS * 2 + c + 1) * SEGMENT];
            for j in 0..length {
                let value = from_wave[before + j] + from_spec[before + j];
                sums[c][offset + j] += weight[j] * value;
            }
        }
        for j in 0..length {
            total[offset + j] += weight[j];
        }
    }
    // In place: a long song's vocals take no more memory than the sums.
    for sum in &mut sums {
        sum.iter_mut().zip(&total).for_each(|(s, w)| *s = *s / w * std + mean);
    }
    drop(total);
    let [l, r] = sums;
    Ok((l, r))
}

/// The song at `path` as 44.1 kHz stereo (a mono song in both channels).
pub fn stereo_44k(path: &Path) -> Result<(Vec<f32>, Vec<f32>), String> {
    let source = open_source(path)?;
    let channels = usize::from(source.channels().get());
    let rate = source.sample_rate().get() as usize;
    let longest = LONGEST_S * rate;
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for (i, sample) in source.enumerate() {
        match i % channels {
            0 => left.push(sample),
            1 => right.push(sample),
            _ => {}
        }
        if left.len() > longest {
            return Err("The song is too long to time (over 15 minutes)".into());
        }
    }
    if channels == 1 {
        right = left.clone();
    }
    right.truncate(left.len());
    Ok((resample_to(left, rate, RATE)?, resample_to(right, rate, RATE)?))
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::*;
    use crate::timing::spectrum::BINS;

    const FRAMES: usize = 336;

    /// Puts the mix's own spectrogram in the vocals' slot (and, with `wave`,
    /// the mix in the vocals' waveform too): the vocals should be the mix.
    struct Echo {
        wave: bool,
        calls: Vec<Vec<f32>>,
    }

    impl Net for Echo {
        fn run(&mut self, mix: &[f32], mag: &[f32]) -> Result<(Vec<f32>, Vec<f32>), String> {
            self.calls.push(mix.to_vec());
            let per_source = 4 * BINS * FRAMES;
            let mut spec = vec![0f32; 4 * per_source];
            spec[3 * per_source..].copy_from_slice(mag);
            let mut wave = vec![0f32; 4 * 2 * SEGMENT];
            if self.wave {
                wave[3 * 2 * SEGMENT..].copy_from_slice(mix);
            }
            Ok((spec, wave))
        }
    }

    /// Tones (nothing at the top bin), different in each channel.
    fn tones(n: usize, shift: f32) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                0.4 * (2.0 * PI * (220.0 + shift) * t).sin() + 0.2 * (2.0 * PI * (2500.0 + shift) * t).sin() + 0.1
            })
            .collect()
    }

    /// The largest error away from the song's first and last 2048 samples
    /// (HTDemucs' padding loses those), and the share of samples within 1e-3.
    fn compare(got: &[f32], want: &[f32]) -> (f32, f32) {
        assert_eq!(got.len(), want.len());
        let inner = 2048..want.len() - 2048;
        let worst = inner.clone().map(|i| (got[i] - want[i]).abs()).fold(0.0, f32::max);
        let close = inner.clone().filter(|&i| (got[i] - want[i]).abs() < 1e-3).count() as f32 / inner.len() as f32;
        (worst, close)
    }

    #[test]
    fn a_fake_net_gives_the_mix_back() {
        let (left, right) = (tones(900_000, 0.0), tones(900_000, 37.0));
        let mut echo = Echo { wave: false, calls: Vec::new() };
        let (l, r) = vocals(&mut echo, &left, &right).unwrap();
        for (got, want) in [(&l, &left), (&r, &right)] {
            let (worst, close) = compare(got, want);
            // Segment edges are lossy too, but weigh little where segments overlap.
            assert!(worst < 0.02 && close > 0.95, "worst {worst}, within 1e-3: {close}");
        }
    }

    #[test]
    fn the_waveform_part_adds() {
        let (left, right) = (tones(400_000, 0.0), tones(400_000, 11.0));
        let mut echo = Echo { wave: true, calls: Vec::new() };
        let (l, _) = vocals(&mut echo, &left, &right).unwrap();
        let twice: Vec<f32> = left.iter().map(|s| s * 2.0 - 0.1).collect();
        // The mean is added back once: 2·(x − m) + m = 2x − m, with m ≈ 0.1.
        let (worst, close) = compare(&l, &twice);
        assert!(worst < 0.05 && close > 0.9, "worst {worst}, within 1e-3: {close}");
    }

    #[test]
    fn silence_stays_silent() {
        let zeros = vec![0f32; 100_000];
        let mut echo = Echo { wave: true, calls: Vec::new() };
        let (l, r) = vocals(&mut echo, &zeros, &zeros).unwrap();
        assert_eq!(l.len(), 100_000);
        assert!(l.iter().chain(&r).all(|s| *s == 0.0));
    }

    #[test]
    fn segments_overlap_by_a_quarter() {
        let (left, right) = (tones(900_000, 0.0), tones(900_000, 5.0));
        let mut echo = Echo { wave: false, calls: Vec::new() };
        vocals(&mut echo, &left, &right).unwrap();
        assert_eq!(echo.calls.len(), 900_000_usize.div_ceil(257_985));
        // The second segment starts at 257 985 (left channel, standardized).
        let (first, second) = (&echo.calls[0], &echo.calls[1]);
        assert!((second[0] - first[257_985]).abs() < 1e-6);
    }

    #[test]
    fn a_mono_song_goes_to_both_channels_at_44k() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("a.wav");
        music_core::testutil::write_wav(&song, 1.0, 440.0);
        let (l, r) = stereo_44k(&song).unwrap();
        assert_eq!(l, r);
        assert!((44_000..=44_200).contains(&l.len()), "{}", l.len());
    }
}
