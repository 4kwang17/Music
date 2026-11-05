//! The STFT and iSTFT as HTDemucs computes them outside its network: torch's
//! `stft`/`istft` (centred, reflect padding, periodic Hann, normalized) with
//! HTDemucs' own padding around them (`_spec`, `_ispec`).

use rustfft::FftPlanner;
use rustfft::num_complex::Complex;

pub const NFFT: usize = 4096;
pub const HOP: usize = 1024;
/// The bins HTDemucs keeps (the last of the 2049 is dropped).
pub const BINS: usize = NFFT / 2;

/// The periodic Hann window torch uses.
fn hann() -> Vec<f32> {
    (0..NFFT).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / NFFT as f32).cos()).collect()
}

/// `x` with `left` and `right` samples mirrored in at its ends (not repeating
/// the end samples), as torch's and numpy's "reflect".
fn reflect(x: &[f32], left: usize, right: usize) -> Vec<f32> {
    let n = x.len() as isize;
    let at = |i: isize| {
        let period = 2 * (n - 1).max(1);
        let i = i.rem_euclid(period);
        x[if i < n { i } else { period - i } as usize]
    };
    (-(left as isize)..n + right as isize).map(at).collect()
}

/// torch `stft(n_fft=4096, hop=1024, periodic Hann, center=True, reflect,
/// normalized=True)`: frames of the 2049 one-sided bins.
pub fn stft(x: &[f32]) -> Vec<Vec<Complex<f32>>> {
    let window = hann();
    let padded = reflect(x, NFFT / 2, NFFT / 2);
    let fft = FftPlanner::<f32>::new().plan_fft_forward(NFFT);
    let scale = 1.0 / (NFFT as f32).sqrt();
    let count = 1 + (padded.len() - NFFT) / HOP;
    let mut buf = vec![Complex::new(0.0, 0.0); NFFT];
    (0..count)
        .map(|t| {
            for (i, c) in buf.iter_mut().enumerate() {
                *c = Complex::new(padded[t * HOP + i] * window[i], 0.0);
            }
            fft.process(&mut buf);
            buf[..=NFFT / 2].iter().map(|c| c * scale).collect()
        })
        .collect()
}

/// torch `istft` with the same settings, `length` samples long.
pub fn istft(frames: &[Vec<Complex<f32>>], length: usize) -> Vec<f32> {
    let window = hann();
    let ifft = FftPlanner::<f32>::new().plan_fft_inverse(NFFT);
    // normalized: × sqrt(n_fft); the inverse FFT's own 1/n.
    let scale = (NFFT as f32).sqrt() / NFFT as f32;
    let total = NFFT + HOP * frames.len().saturating_sub(1);
    let (mut out, mut envelope) = (vec![0f32; total], vec![0f32; total]);
    let mut buf = vec![Complex::new(0.0, 0.0); NFFT];
    for (t, frame) in frames.iter().enumerate() {
        for k in 0..NFFT {
            buf[k] = if k <= NFFT / 2 { frame[k] } else { frame[NFFT - k].conj() };
        }
        ifft.process(&mut buf);
        for i in 0..NFFT {
            out[t * HOP + i] += buf[i].re * scale * window[i];
            envelope[t * HOP + i] += window[i] * window[i];
        }
    }
    (0..length)
        .map(|i| {
            let at = i + NFFT / 2;
            match (out.get(at), envelope.get(at)) {
                (Some(v), Some(e)) if *e > 1e-11 => v / e,
                _ => 0.0,
            }
        })
        .collect()
}

/// HTDemucs' padding around the STFT (a quarter-and-a-half hop).
const PAD: usize = HOP / 2 * 3;

/// HTDemucs `_spec` of one channel: `ceil(len / 1024)` frames of 2048 bins.
pub fn spec(x: &[f32]) -> Vec<Vec<Complex<f32>>> {
    let frames = x.len().div_ceil(HOP);
    let padded = reflect(x, PAD, PAD + frames * HOP - x.len());
    stft(&padded).into_iter().skip(2).take(frames).map(|mut f| {
        f.truncate(BINS);
        f
    }).collect()
}

/// HTDemucs `_ispec` of one channel, `length` samples long.
pub fn ispec(z: &[Vec<Complex<f32>>], length: usize) -> Vec<f32> {
    let empty = vec![Complex::new(0.0, 0.0); BINS + 1];
    let mut frames = vec![empty.clone(), empty.clone()];
    for f in z {
        let mut full = f.clone();
        full.push(Complex::new(0.0, 0.0));
        frames.push(full);
    }
    frames.extend([empty.clone(), empty]);
    let long = istft(&frames, HOP * length.div_ceil(HOP) + 2 * PAD);
    long[PAD..PAD + length].to_vec()
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::*;

    /// Deterministic noise in [-1, 1].
    fn noise(n: usize) -> Vec<f32> {
        let mut state = 0x2545_f491_u32;
        (0..n)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as f32 / u32::MAX as f32 * 2.0 - 1.0
            })
            .collect()
    }

    fn worst(a: &[f32], b: &[f32]) -> f32 {
        assert_eq!(a.len(), b.len());
        a.iter().zip(b).map(|(x, y)| (x - y).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn stft_and_istft_round_trip() {
        let x = noise(20_000);
        let frames = stft(&x);
        assert_eq!(frames.len(), 1 + 20_000 / HOP);
        assert_eq!(frames[0].len(), NFFT / 2 + 1);
        assert!(worst(&istft(&frames, x.len()), &x) < 1e-4);
    }

    #[test]
    fn spec_and_ispec_round_trip() {
        // Nothing at the top bin (HTDemucs drops it); its padding zeroes the
        // frames at the ends, so only the first and last 1536 samples are lossy.
        let x: Vec<f32> = (0..343_980)
            .map(|i| {
                let t = i as f32 / 44_100.0;
                0.5 * (2.0 * PI * 440.0 * t).sin() + 0.3 * (2.0 * PI * 3100.0 * t).sin() + 0.1 * (2.0 * PI * 9000.0 * t).sin()
            })
            .collect();
        let z = spec(&x);
        assert_eq!((z.len(), z[0].len()), (336, BINS));
        let y = ispec(&z, x.len());
        assert_eq!(y.len(), x.len());
        let inner = PAD..x.len() - 2 * PAD;
        assert!(worst(&y[inner.clone()], &x[inner]) < 1e-4);
    }

    #[test]
    fn a_sine_lands_in_its_bin_at_torch_scale() {
        // Exactly bin 93: 93 · 44100 / 4096 Hz.
        let hz = 93.0 * 44_100.0 / NFFT as f32;
        let x: Vec<f32> = (0..44_100).map(|i| (2.0 * PI * hz * i as f32 / 44_100.0).sin()).collect();
        let frame = &stft(&x)[20];
        let loudest = (0..frame.len()).max_by(|&a, &b| frame[a].norm().total_cmp(&frame[b].norm())).unwrap();
        assert_eq!(loudest, 93);
        // Half the amplitude times the window's sum (2048), over sqrt(4096).
        assert!((frame[93].norm() - 16.0).abs() < 0.32, "{}", frame[93].norm());
    }
}
