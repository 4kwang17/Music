//! Shazam's audio signature: spectral peaks of 16 kHz audio in four bands,
//! in Shazam's binary format. A port of SongRec's `algorithm.rs` and
//! `signature_format.rs` (GPL-3.0).

use std::f32::consts::PI;

use base64::Engine;
use rustfft::FftPlanner;
use rustfft::num_complex::Complex;

/// The FFT's length, the step between FFTs, and the bins kept.
const WINDOW: usize = 2048;
const HOP: usize = 128;
const BINS: usize = WINDOW / 2 + 1;
/// How many past FFTs are kept.
const RING: usize = 256;

/// A spectral peak: the FFT it's in, its loudness and its (corrected) bin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peak {
    pub pass: u32,
    pub magnitude: u16,
    pub bin: u16,
}

/// A peak's corrected bin in Hz.
#[cfg(test)]
pub fn hz(bin: u16) -> f32 {
    f32::from(bin) * (16_000.0 / 2.0 / 1024.0 / 64.0)
}

/// The peaks of 16 kHz samples (in [-1, 1]), per band: 250–520 Hz,
/// 520–1450 Hz, 1450–3500 Hz and 3500–5500 Hz.
pub fn peaks(samples: &[f32]) -> [Vec<Peak>; 4] {
    let hann: Vec<f32> = (0..WINDOW).map(|i| 0.5 - 0.5 * (2.0 * PI * (i + 1) as f32 / 2049.0).cos()).collect();
    let fft = FftPlanner::<f32>::new().plan_fft_forward(WINDOW);
    let mut ring = vec![0f32; WINDOW];
    let mut ring_pos = 0;
    let mut ffts = vec![vec![0f32; BINS]; RING];
    let mut spread = vec![vec![0f32; BINS]; RING];
    let mut written = 0usize;
    let mut bands: [Vec<Peak>; 4] = Default::default();
    let at = |pos: usize, k: i64| (pos as i64 + k).rem_euclid(RING as i64) as usize;
    // ln(max(x, 1/64)), as SongRec's Python version and shazamio have it.
    let mag = |x: f32| x.max(1.0 / 64.0).ln() * 1477.3 + 6144.0;
    let mut buf = vec![Complex::new(0f32, 0f32); WINDOW];
    for chunk in samples.as_chunks::<HOP>().0 {
        for &s in chunk {
            ring[ring_pos] = (s * 32767.0).round().clamp(-32768.0, 32767.0);
            ring_pos = (ring_pos + 1) % WINDOW;
        }
        for (i, c) in buf.iter_mut().enumerate() {
            *c = Complex::new(ring[(ring_pos + i) % WINDOW] * hann[i], 0.0);
        }
        fft.process(&mut buf);
        let pos = written % RING;
        for (out, c) in ffts[pos].iter_mut().zip(&buf) {
            *out = ((c.re * c.re + c.im * c.im) / (1u32 << 17) as f32).max(1e-10);
        }
        // Spread each peak over its neighbours in frequency, then in time.
        let mut s = ffts[pos].clone();
        for i in 0..=BINS - 3 {
            s[i] = s[i].max(s[i + 1]).max(s[i + 2]);
        }
        for k in [1, 3, 6] {
            for (former, now) in spread[at(pos, -k)].iter_mut().zip(&s) {
                *former = former.max(*now);
            }
        }
        spread[pos] = s;
        written += 1;
        if written < 46 {
            continue;
        }
        let next = written % RING;
        let (a, b) = (&ffts[at(next, -46)], &spread[at(next, -49)]);
        for bin in 10..=1014 {
            if a[bin] < 1.0 / 64.0 || a[bin] < b[bin - 1] {
                continue;
            }
            let near = [-10i64, -7, -4, -3, 1, 2, 5, 8].iter().fold(0f32, |m, o| m.max(b[(bin as i64 + o) as usize]));
            if a[bin] <= near {
                continue;
            }
            let others = [-53i64, -45, 165, 172, 179, 186, 193, 200, 214, 221, 228, 235, 242, 249]
                .iter()
                .fold(near, |m, o| m.max(spread[at(next, *o)][bin - 1]));
            if a[bin] <= others {
                continue;
            }
            let (here, before, after) = (mag(a[bin]), mag(a[bin - 1]), mag(a[bin + 1]));
            let v1 = here * 2.0 - before - after;
            let v2 = (after - before) * 32.0 / v1;
            let corrected = bin as f32 * 64.0 + v2;
            let band = match (corrected * (16_000.0 / 2.0 / 1024.0 / 64.0)) as i32 {
                250..=519 => 0,
                520..=1449 => 1,
                1450..=3499 => 2,
                3500..=5500 => 3,
                _ => continue,
            };
            bands[band].push(Peak { pass: (written - 46) as u32, magnitude: here as u16, bin: corrected as u16 });
        }
    }
    bands
}

/// The signature of `samples` samples with these peaks, in Shazam's format.
pub fn encode(peaks: &[Vec<Peak>; 4], samples: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let put = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
    for v in [0xcafe_2580, 0, 0, 0x9411_9c00, 0, 0, 0, 3 << 27, 0, 0, samples as u32 + 3840, (15 << 19) + 0x40000] {
        put(&mut out, v);
    }
    put(&mut out, 0x4000_0000);
    put(&mut out, 0);
    for (band, peaks) in peaks.iter().enumerate().filter(|(_, p)| !p.is_empty()) {
        let mut bytes = Vec::new();
        let mut last = 0;
        for peak in peaks {
            if peak.pass - last >= 255 {
                bytes.push(0xff);
                bytes.extend_from_slice(&peak.pass.to_le_bytes());
                last = peak.pass;
            }
            bytes.push((peak.pass - last) as u8);
            bytes.extend_from_slice(&peak.magnitude.to_le_bytes());
            bytes.extend_from_slice(&peak.bin.to_le_bytes());
            last = peak.pass;
        }
        put(&mut out, 0x6003_0040 + band as u32);
        put(&mut out, bytes.len() as u32);
        out.extend_from_slice(&bytes);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    let size = (out.len() - 48) as u32;
    out[8..12].copy_from_slice(&size.to_le_bytes());
    out[52..56].copy_from_slice(&size.to_le_bytes());
    let crc = crc32fast::hash(&out[8..]);
    out[4..8].copy_from_slice(&crc.to_le_bytes());
    out
}

/// The signature as the data URI Shazam takes.
pub fn uri(bytes: &[u8]) -> String {
    format!("data:audio/vnd.shazam.sig;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 10 s of 1 kHz notes, one a second: a short fade in, then a decay.
    fn plucked() -> Vec<f32> {
        (0..160_000)
            .map(|i| {
                let t = (i % 16_000) as f32 / 16_000.0;
                let envelope = (t / 0.03).min(1.0) * (-t / 0.15).exp();
                0.5 * envelope * (2.0 * PI * 1000.0 * i as f32 / 16_000.0).sin()
            })
            .collect()
    }

    fn u32_at(bytes: &[u8], i: usize) -> u32 {
        u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())
    }

    #[test]
    fn a_tone_peaks_in_its_band() {
        let bands = peaks(&plucked());
        let near: Vec<&Peak> = bands[1].iter().filter(|p| (hz(p.bin) - 1000.0).abs() < 20.0).collect();
        assert!(near.len() >= 5, "a peak for most notes: {:?}", bands[1]);
        let loudest = bands.iter().flatten().max_by_key(|p| p.magnitude).unwrap();
        assert!((hz(loudest.bin) - 1000.0).abs() < 20.0, "the loudest is the tone: {loudest:?}");
    }

    #[test]
    fn silence_has_no_peaks() {
        assert!(peaks(&vec![0.0; 160_000]).iter().all(Vec::is_empty));
    }

    #[test]
    fn the_header_is_shazams() {
        let bands = peaks(&plucked());
        let bytes = encode(&bands, 160_000);
        let len = bytes.len() as u32;
        assert_eq!(len % 4, 0);
        assert_eq!(u32_at(&bytes, 0), 0xcafe_2580);
        assert_eq!(u32_at(&bytes, 1), crc32fast::hash(&bytes[8..]));
        assert_eq!(u32_at(&bytes, 2), len - 48);
        assert_eq!(u32_at(&bytes, 3), 0x9411_9c00);
        assert_eq!(u32_at(&bytes, 7), 3 << 27);
        assert_eq!(u32_at(&bytes, 10), 160_000 + 3840);
        assert_eq!(u32_at(&bytes, 11), (15 << 19) + 0x40000);
        assert_eq!(u32_at(&bytes, 12), 0x4000_0000);
        assert_eq!(u32_at(&bytes, 13), len - 48);
        let first = bands.iter().position(|b| !b.is_empty()).unwrap() as u32;
        assert_eq!(u32_at(&bytes, 14), 0x6003_0040 + first, "the first band with peaks");
    }

    #[test]
    fn long_gaps_are_marked() {
        let peak = |pass| Peak { pass, magnitude: 0x0102, bin: 0x0304 };
        let bands = [vec![peak(0), peak(300)], vec![], vec![], vec![]];
        let bytes = encode(&bands, 16_000);
        assert_eq!(u32_at(&bytes, 14), 0x6003_0040);
        assert_eq!(u32_at(&bytes, 15), 15);
        let mut want = vec![0, 2, 1, 4, 3, 0xff];
        want.extend_from_slice(&300u32.to_le_bytes());
        want.extend_from_slice(&[0, 2, 1, 4, 3, 0]);
        assert_eq!(&bytes[64..], &want[..]);
    }

    #[test]
    fn uri_prefix() {
        assert_eq!(uri(&[0xca, 0xfe]), "data:audio/vnd.shazam.sig;base64,yv4=");
    }
}
