//! Audio fingerprints for Match videos: how strongly each of the 12 notes
//! sounds, ten times a second (chroma), and a comparison that tells the same
//! recording (and how far apart the two start) from another version of the
//! song or another song.

use std::path::Path;
use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

/// Fingerprints are taken at this rate, in mono.
const RATE: u32 = 11_025;
/// One frame every 0.1 s.
pub const FRAME_MS: i64 = 100;
const HOP: usize = 1_102;
const WINDOW: usize = 4_096;
const LOWEST_HZ: f32 = 55.0;
const HIGHEST_HZ: f32 = 5_000.0;
/// A window quieter than this (RMS) is silence: an all-zero frame.
const SILENCE: f32 = 1e-3;

/// Compared 10 s at a time, up to 30 pieces (five minutes of the video).
const PIECE: usize = 100;
const MAX_PIECES: usize = 30;
/// Offsets tried, in frames (video time − song time): −30 s to +90 s.
const EARLIEST: i64 = -300;
const LATEST: i64 = 900;
// Tuned on real audio (2026-10-22): a YouTube MV's Opus audio against the
// studio FLAC of the same recording fits 0.99–1.00 in 20 of 22 pieces; live
// recordings (played to a click, so they stay aligned with the studio ones)
// fit 0.30–0.85, medians 0.62–0.77; unrelated songs by the same band fit at
// most 0.47, medians at most 0.42.
/// A piece that fits this well is the same recording at that offset...
const SAME_SCORE: f32 = 0.92;
/// ...when this share of the pieces agree on the offset, within ±2 frames.
const SAME_SHARE: f32 = 0.6;
const SAME_SPREAD: i64 = 2;
/// Otherwise a median piece fitting this well is another version of the song.
const OTHER_SCORE: f32 = 0.55;

const MAGIC: &[u8; 4] = b"VMF1";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fingerprint {
    /// The 12 notes' strength (C = 0), L2-normalized to 0–255; all zero when silent.
    pub frames: Vec<[u8; 12]>,
}

impl Fingerprint {
    pub fn duration_ms(&self) -> u64 {
        self.frames.len() as u64 * FRAME_MS as u64
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(8 + self.frames.len() * 12);
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&(self.frames.len() as u32).to_le_bytes());
        for frame in &self.frames {
            bytes.extend_from_slice(frame);
        }
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Fingerprint> {
        let rest = bytes.strip_prefix(MAGIC)?;
        let count = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let data = &rest[4..];
        if data.len() != count * 12 {
            return None;
        }
        let frames = data.as_chunks::<12>().0.to_vec();
        Some(Fingerprint { frames })
    }
}

/// How a video's audio relates to a song.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The same recording; the video's time at the song's start.
    Same { offset_ms: i64 },
    /// The same song in another version; `score` is the median piece's fit × 1000.
    Other { score: u16 },
    None,
}

/// The fingerprint of 11 025 Hz mono samples: one frame per [`HOP`]
/// samples, each from a window centred on it.
pub fn from_samples(samples: &[f32]) -> Fingerprint {
    let fft: Arc<dyn Fft<f32>> = FftPlanner::new().plan_fft_forward(WINDOW);
    let hann: Vec<f32> = (0..WINDOW)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / WINDOW as f32).cos())
        .collect();
    // Which note each FFT bin in range belongs to.
    let notes: Vec<Option<usize>> = (0..WINDOW / 2)
        .map(|k| {
            let hz = k as f32 * RATE as f32 / WINDOW as f32;
            (LOWEST_HZ..=HIGHEST_HZ).contains(&hz).then(|| {
                let midi = (12.0 * (hz / 440.0).log2() + 69.0).round() as i64;
                midi.rem_euclid(12) as usize
            })
        })
        .collect();
    let mut buffer = vec![Complex::new(0.0, 0.0); WINDOW];
    let frames = (0..samples.len() / HOP)
        .map(|i| {
            let start = (i * HOP) as i64 + HOP as i64 / 2 - WINDOW as i64 / 2;
            let mut energy = 0.0;
            for (j, slot) in buffer.iter_mut().enumerate() {
                let at = start + j as i64;
                let x = if at >= 0 { samples.get(at as usize).copied().unwrap_or(0.0) } else { 0.0 };
                energy += x * x;
                *slot = Complex::new(x * hann[j], 0.0);
            }
            if (energy / WINDOW as f32).sqrt() < SILENCE {
                return [0; 12];
            }
            fft.process(&mut buffer);
            let mut chroma = [0f32; 12];
            for (k, note) in notes.iter().enumerate() {
                if let Some(note) = note {
                    chroma[*note] += buffer[k].norm_sqr();
                }
            }
            let chroma = chroma.map(f32::sqrt);
            let length = chroma.iter().map(|c| c * c).sum::<f32>().sqrt();
            if length <= 0.0 {
                return [0; 12];
            }
            chroma.map(|c| (c / length * 255.0).round() as u8)
        })
        .collect();
    Fingerprint { frames }
}

/// Decode `path` with the player's own decoders, mix it to mono at 11 025 Hz
/// and fingerprint it.
pub fn from_file(path: &Path) -> Result<Fingerprint, String> {
    let source = crate::opus::open_source(path)?;
    let channels = source.channels().get() as usize;
    let rate = source.sample_rate().get() as u64;
    let mut mono = Vec::new();
    // Each output sample is the average of the input frames in its span.
    let (mut sum, mut count, mut frames, mut channel, mut frame_sum) = (0f32, 0u32, 0u64, 0usize, 0f32);
    let mut boundary = rate / RATE as u64;
    for sample in source {
        frame_sum += sample;
        channel += 1;
        if channel < channels {
            continue;
        }
        sum += frame_sum / channels as f32;
        count += 1;
        channel = 0;
        frame_sum = 0.0;
        frames += 1;
        if frames >= boundary {
            mono.push(sum / count as f32);
            sum = 0.0;
            count = 0;
            boundary = (mono.len() as u64 + 1) * rate / RATE as u64;
        }
    }
    Ok(from_samples(&mono))
}

/// Frames as unit vectors around their own mean, so frames are compared by
/// which notes stand out (raw chroma is all positive: any two frames look
/// alike); `None` when silent.
fn centred(fingerprint: &Fingerprint) -> Vec<Option<[f32; 12]>> {
    fingerprint
        .frames
        .iter()
        .map(|frame| {
            if frame.iter().all(|&c| c == 0) {
                return None;
            }
            let mean = frame.iter().map(|&c| c as f32).sum::<f32>() / 12.0;
            let v = frame.map(|c| c as f32 - mean);
            let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
            (length > 0.0).then(|| v.map(|x| x / length))
        })
        .collect()
}

/// Compare a video's audio with a song: cut the video into 10 s pieces, find
/// where each fits the song best, and see whether they agree.
pub fn compare(video: &Fingerprint, song: &Fingerprint) -> Verdict {
    let fits = piece_fits(video, song);
    if fits.is_empty() {
        return Verdict::None;
    }
    let strong: Vec<i64> = fits.iter().filter(|(score, _)| *score >= SAME_SCORE).map(|&(_, o)| o).collect();
    if !strong.is_empty() {
        let offset = median(&strong);
        let agree = strong.iter().filter(|&&o| (o - offset).abs() <= SAME_SPREAD).count();
        if agree as f32 >= SAME_SHARE * fits.len() as f32 {
            return Verdict::Same { offset_ms: offset * FRAME_MS };
        }
    }
    let mut scores: Vec<f32> = fits.iter().map(|&(score, _)| score).collect();
    scores.sort_by(f32::total_cmp);
    let score = scores[scores.len() / 2];
    if score >= OTHER_SCORE {
        Verdict::Other { score: (score.clamp(0.0, 1.0) * 1000.0) as u16 }
    } else {
        Verdict::None
    }
}

/// Each sounding 10 s piece of the video: how well it fits the song at its
/// best offset (−1 to 1), and that offset in frames.
fn piece_fits(video: &Fingerprint, song: &Fingerprint) -> Vec<(f32, i64)> {
    let v = centred(video);
    let s = centred(song);
    let mut fits: Vec<(f32, i64)> = Vec::new();
    for (index, frames) in v.as_chunks::<PIECE>().0.iter().take(MAX_PIECES).enumerate() {
        let sounding = frames.iter().filter(|f| f.is_some()).count();
        if sounding * 2 < PIECE {
            continue;
        }
        let start = (index * PIECE) as i64;
        let mut best: Option<(f32, i64)> = None;
        for offset in EARLIEST..=LATEST {
            let first = start - offset;
            if first < 0 || first + PIECE as i64 > s.len() as i64 {
                continue;
            }
            let mut total = 0.0;
            for (a, b) in frames.iter().zip(&s[first as usize..first as usize + PIECE]) {
                if let (Some(a), Some(b)) = (a, b) {
                    total += a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
                }
            }
            let score = total / sounding as f32;
            if best.is_none_or(|(top, _)| score > top) {
                best = Some((score, offset));
            }
        }
        fits.extend(best);
    }
    fits
}

fn median(values: &[i64]) -> i64 {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted[sorted.len() / 2]
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: usize = 11_025;

    /// `count` chords of three sine pitches (MIDI 48–84), each 0.4–1.2 s
    /// long × `stretch`, from a fixed pseudo-random sequence: the same seed
    /// gives the same music, and a stretch plays it at another tempo.
    fn chords(seed: u64, count: usize, stretch: f32) -> Vec<f32> {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = move || {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) as f32 / (1u64 << 31) as f32
        };
        let mut out = Vec::new();
        for _ in 0..count {
            let length = ((0.4 + next() * 0.8) * stretch * RATE as f32) as usize;
            let pitches: Vec<f32> = (0..3)
                .map(|_| {
                    let midi = 48.0 + (next() * 37.0).floor();
                    440.0 * 2f32.powf((midi - 69.0) / 12.0)
                })
                .collect();
            let start = out.len();
            for i in 0..length {
                let t = (start + i) as f32 / RATE as f32;
                out.push(pitches.iter().map(|f| (t * f * std::f32::consts::TAU).sin() * 0.2).sum());
            }
        }
        out
    }

    #[test]
    fn the_same_audio_with_a_3_s_intro_is_the_same_recording_3_s_later() {
        let song = chords(1, 200, 1.0);
        let mut video = chords(99, 8, 1.0)[..3 * RATE].to_vec();
        video.extend_from_slice(&song);
        match compare(&from_samples(&video), &from_samples(&song)) {
            Verdict::Same { offset_ms } => assert!((offset_ms - 3000).abs() <= 100, "{offset_ms}"),
            verdict => panic!("{verdict:?}"),
        }
    }

    #[test]
    fn trimmed_at_both_ends_is_the_same_recording() {
        let song = chords(1, 200, 1.0);
        let video = &song[5 * RATE..song.len() - 5 * RATE];
        match compare(&from_samples(video), &from_samples(&song)) {
            Verdict::Same { offset_ms } => assert!((offset_ms + 5000).abs() <= 100, "{offset_ms}"),
            verdict => panic!("{verdict:?}"),
        }
    }

    #[test]
    fn a_different_chord_sequence_is_no_match() {
        let verdict = compare(&from_samples(&chords(2, 200, 1.0)), &from_samples(&chords(1, 200, 1.0)));
        assert_eq!(verdict, Verdict::None);
    }

    #[test]
    fn six_percent_slower_is_another_version() {
        let verdict = compare(&from_samples(&chords(1, 200, 1.06)), &from_samples(&chords(1, 200, 1.0)));
        assert!(matches!(verdict, Verdict::Other { .. }), "{verdict:?}");
    }

    #[test]
    fn silence_is_no_match() {
        let verdict = compare(&from_samples(&vec![0.0; 60 * RATE]), &from_samples(&chords(1, 200, 1.0)));
        assert_eq!(verdict, Verdict::None);
    }

    /// Real audio, for tuning: `VM_VIDEO` (a video's audio) against each of
    /// `VM_SONGS` (paths separated by `|`). Prints every piece's fit.
    #[test]
    #[ignore]
    fn real_pairs() {
        let video = from_file(Path::new(&std::env::var("VM_VIDEO").unwrap())).unwrap();
        for song_path in std::env::var("VM_SONGS").unwrap().split('|') {
            let started = std::time::Instant::now();
            let song = from_file(Path::new(song_path)).unwrap();
            let decoded = started.elapsed();
            let started = std::time::Instant::now();
            let verdict = compare(&video, &song);
            let compared = started.elapsed();
            let fits = piece_fits(&video, &song);
            let pieces: Vec<String> = fits.iter().map(|(score, offset)| format!("{score:.2}@{offset}")).collect();
            println!("{song_path}\n  {verdict:?} (decode {decoded:?}, compare {compared:?})\n  {}", pieces.join(" "));
        }
    }

    #[test]
    fn bytes_round_trip() {
        let fingerprint = from_samples(&chords(3, 20, 1.0));
        assert!(!fingerprint.frames.is_empty());
        assert_eq!(Fingerprint::from_bytes(&fingerprint.to_bytes()), Some(fingerprint));
        assert_eq!(Fingerprint::from_bytes(b"junk"), None);
    }

    #[test]
    fn a_wav_file_is_fingerprinted_at_ten_frames_a_second() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        crate::testutil::write_wav(&path, 4.0, 440.0);
        let fingerprint = from_file(&path).unwrap();
        assert!((38..=41).contains(&fingerprint.frames.len()), "{}", fingerprint.frames.len());
        assert_eq!(fingerprint.duration_ms(), fingerprint.frames.len() as u64 * FRAME_MS as u64);
        let middle = fingerprint.frames[fingerprint.frames.len() / 2];
        let strongest = (0..12).max_by_key(|&i| middle[i]).unwrap();
        assert_eq!(strongest, 9, "{middle:?}"); // A, with C = 0
    }
}
