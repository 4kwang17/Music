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

/// The song at `path` in mono at 16 kHz.
pub fn samples_16k(path: &Path) -> Result<Vec<f32>, String> {
    let source = open_source(path)?;
    let channels = usize::from(source.channels().get());
    let rate = source.sample_rate().get() as usize;
    let interleaved: Vec<f32> = source.collect();
    let mono: Vec<f32> = interleaved.chunks(channels).map(|frame| frame.iter().sum::<f32>() / frame.len() as f32).collect();
    if rate == RATE || mono.is_empty() {
        return Ok(mono);
    }
    let failed = |e: &dyn std::fmt::Display| format!("Couldn't resample the song: {e}");
    let mut resampler = Fft::<f32>::new(rate, RATE, 1024, 1, FixedSync::Input).map_err(|e| failed(&e))?;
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
}
