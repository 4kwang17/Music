//! A song's audio as the MMS model hears it: mono, 16 kHz.

use std::path::Path;

use music_core::opus::open_source;
use rodio::Source;
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};

/// What the model hears.
pub const RATE: usize = 16_000;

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
}
