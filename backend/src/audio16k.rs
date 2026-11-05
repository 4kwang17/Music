//! A song's audio as recognizers hear it: mono, 16 kHz.

use std::path::Path;

use music_core::opus::open_source;
use rodio::Source;
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};

/// Samples per second.
pub const RATE: usize = 16_000;

/// How long a snippet is, and how long a song must be for three of them.
const SNIPPET: usize = 10 * RATE;
const THREE_SNIPPETS: usize = 20 * RATE;
/// The most of a song whose length isn't known that is decoded, in seconds.
const LONGEST_DECODED_S: usize = 30 * 60;

/// Up to `frames` frames of `source`, mixed to mono as they're decoded.
fn mono(source: impl Iterator<Item = f32>, channels: usize, frames: usize) -> Vec<f32> {
    let mut out = Vec::new();
    let (mut sum, mut taken) = (0f32, 0);
    for sample in source {
        sum += sample;
        taken += 1;
        if taken == channels {
            out.push(sum / channels as f32);
            (sum, taken) = (0.0, 0);
            if out.len() >= frames {
                break;
            }
        }
    }
    out
}

/// The song at `path` in mono at 16 kHz (at most its first 30 minutes).
#[cfg(test)]
pub fn samples_16k(path: &Path) -> Result<Vec<f32>, String> {
    let source = open_source(path)?;
    let channels = usize::from(source.channels().get());
    let rate = source.sample_rate().get() as usize;
    resample(mono(source, channels, LONGEST_DECODED_S * rate), rate)
}

/// The snippets of the song at `path` (see `snippets`), each as its start
/// in seconds and its 16 kHz mono samples. Only the snippets are kept as the
/// song is decoded, so a long file costs no more memory than a short one.
pub fn snippets_16k(path: &Path, duration_ms: Option<u64>) -> Result<Vec<(f64, Vec<f32>)>, String> {
    let source = open_source(path)?;
    let channels = usize::from(source.channels().get());
    let rate = source.sample_rate().get() as usize;
    let Some(ms) = duration_ms.or_else(|| source.total_duration().map(|d| d.as_millis() as u64)) else {
        return Ok(windows_of(&resample(mono(source, channels, LONGEST_DECODED_S * rate), rate)?));
    };
    let ranges = snippets((ms * RATE as u64 / 1000) as usize);
    let native = |i: usize| i * rate / RATE;
    let end = ranges.last().map_or(0, |r| native(r.1));
    let mut windows: Vec<Vec<f32>> = vec![Vec::new(); ranges.len()];
    let (mut frame, mut sum, mut taken) = (0usize, 0f32, 0);
    for sample in source {
        sum += sample;
        taken += 1;
        if taken < channels {
            continue;
        }
        let value = sum / channels as f32;
        (sum, taken) = (0.0, 0);
        for (window, (a, b)) in windows.iter_mut().zip(&ranges) {
            if (native(*a)..native(*b)).contains(&frame) {
                window.push(value);
            }
        }
        frame += 1;
        if frame >= end {
            break;
        }
    }
    ranges
        .iter()
        .zip(windows)
        .filter(|(_, window)| !window.is_empty())
        .map(|((a, _), window)| Ok((*a as f64 / RATE as f64, resample(window, rate)?)))
        .collect()
}

/// The snippets of 16 kHz samples already in memory.
pub fn windows_of(samples: &[f32]) -> Vec<(f64, Vec<f32>)> {
    snippets(samples.len()).into_iter().map(|(a, b)| (a as f64 / RATE as f64, samples[a..b].to_vec())).collect()
}

/// Mono samples at `rate` resampled to 16 kHz.
fn resample(mono: Vec<f32>, rate: usize) -> Result<Vec<f32>, String> {
    resample_to(mono, rate, RATE)
}

/// One channel's samples at `from` resampled to `to` Hz.
pub fn resample_to(mono: Vec<f32>, from: usize, to: usize) -> Result<Vec<f32>, String> {
    if from == to || mono.is_empty() {
        return Ok(mono);
    }
    let failed = |e: &dyn std::fmt::Display| format!("Couldn't resample the song: {e}");
    let mut resampler = Fft::<f32>::new(from, to, 1024, 1, FixedSync::Input).map_err(|e| failed(&e))?;
    let needed = resampler.process_all_needed_output_len(mono.len());
    let mut out = vec![0f32; needed];
    let input = InterleavedSlice::new(&mono, 1, mono.len()).map_err(|e| failed(&e))?;
    let mut output = InterleavedSlice::new_mut(&mut out, 1, needed).map_err(|e| failed(&e))?;
    let (_, produced) = resampler.process_all_into_buffer(&input, &mut output, mono.len(), None).map_err(|e| failed(&e))?;
    out.truncate(produced);
    Ok(out)
}

/// The sample ranges to recognize in a song of `len` samples: 10 s centred
/// at a quarter, half and three quarters of it; a song under 20 s gets its
/// middle 10 s (or all of it, under 10 s).
pub fn snippets(len: usize) -> Vec<(usize, usize)> {
    let around = |centre: usize| {
        let start = centre.saturating_sub(SNIPPET / 2).min(len.saturating_sub(SNIPPET));
        (start, (start + SNIPPET).min(len))
    };
    if len < THREE_SNIPPETS {
        return vec![around(len / 2)];
    }
    [len / 4, len / 2, len * 3 / 4].into_iter().map(around).collect()
}

#[cfg(test)]
mod tests {
    use music_core::testutil::write_wav;

    use super::*;

    #[test]
    fn a_44k_song_becomes_16k_mono() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("a.wav");
        write_wav(&song, 1.0, 440.0);
        let samples = samples_16k(&song).unwrap();
        assert!((15_900..=16_100).contains(&samples.len()), "{}", samples.len());
        let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.1, "the tone survives: {peak}");
    }

    #[test]
    fn snippets_at_quarters() {
        let s = 16_000;
        assert_eq!(snippets(s * 200), vec![(s * 45, s * 55), (s * 95, s * 105), (s * 145, s * 155)]);
    }

    #[test]
    fn a_short_song_has_one() {
        assert_eq!(snippets(16_000 * 15), vec![(40_000, 200_000)]);
        assert_eq!(snippets(16_000 * 8), vec![(0, 128_000)]);
    }

    #[test]
    fn a_25_s_song_has_three_that_overlap() {
        assert_eq!(snippets(16_000 * 25), vec![(20_000, 180_000), (120_000, 280_000), (220_000, 380_000)]);
    }

    #[test]
    fn only_the_snippets_are_decoded() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("a.wav");
        write_wav(&song, 60.0, 440.0);
        for duration in [Some(60_000), None] {
            let windows = snippets_16k(&song, duration).unwrap();
            let starts: Vec<f64> = windows.iter().map(|(at, _)| *at).collect();
            assert_eq!(starts, vec![10.0, 25.0, 40.0], "{duration:?}");
            for (_, samples) in &windows {
                assert!((159_000..=161_000).contains(&samples.len()), "{}", samples.len());
                assert!(samples.iter().fold(0f32, |m, s| m.max(s.abs())) > 0.1);
            }
        }
    }

    #[test]
    fn windows_of_samples_in_memory() {
        let windows = windows_of(&vec![0.5; 16_000 * 200]);
        assert_eq!(windows.iter().map(|(at, w)| (*at, w.len())).collect::<Vec<_>>(), vec![(45.0, 160_000), (95.0, 160_000), (145.0, 160_000)]);
    }
}
