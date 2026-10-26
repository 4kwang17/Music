//! Timing plain lyrics on this PC: the known text is placed in the song's
//! audio by CTC forced alignment with the MMS speech model.

pub mod align;
pub mod audio;
pub mod demucs;
pub mod mms;
pub mod romanize;
pub mod spectrum;

use std::path::{Path, PathBuf};

use align::{LineTime, align, fill_untimed};
use demucs::Demucs;
use mms::Mms;
use romanize::Romanizer;

/// The timing models, pinned to a commit of `Mes51/potlyrics-align` (sizes and SHA-256 checked).
const MODELS_URL: &str = "https://huggingface.co/Mes51/potlyrics-align/resolve/c30e0817def29f3689809105a268ead3450a17d9";
/// Name, size and SHA-256 of each: the labels, the aligner, the vocal separation.
const MODEL_FILES: [(&str, u64, &str); 3] = [
    ("mms_vocab.json", 179, "237adeefdbf28ffa58e144642b9393cc6db4bb770839a46611b852e19c43d1fa"),
    ("mms.onnx", 356_188_094, "63937a0ba6b7bd1e3145b4b13696491a08855ec8f67b61465a22a8866aaa2421"),
    ("htdemucs.onnx", 85_126_406, "bcb958a7d78ee82a393cc7de7c97e2a48788c0366905a8094ec335101130216e"),
];
/// Milliseconds per model frame.
pub const FRAME_MS: u64 = 20;

/// Where the timing models are.
pub struct Models {
    pub vocab: PathBuf,
    pub mms: PathBuf,
    pub demucs: PathBuf,
}

/// The timing models in `dir`, downloaded first if needed; `progress(done,
/// total)` follows the downloads together.
pub fn ensure_models(dir: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<Models, String> {
    let total: u64 = MODEL_FILES.iter().map(|f| f.1).sum();
    let mut before = 0;
    let mut paths = Vec::new();
    for (name, size, sha) in MODEL_FILES {
        let url = format!("{MODELS_URL}/{name}");
        paths.push(crate::model::ensure_file(dir, name, "the timing models", &url, size, sha, &mut |done, _| progress(before + done, total))?);
        before += size;
    }
    let [vocab, mms, demucs]: [PathBuf; 3] = paths.try_into().map_err(|_| "the timing models".to_string())?;
    Ok(Models { vocab, mms, demucs })
}

/// Separated vocals (44.1 kHz stereo) as the aligner hears them: mono, 16 kHz.
pub fn vocals_16k(left: &[f32], right: &[f32]) -> Result<Vec<f32>, String> {
    let mono: Vec<f32> = left.iter().zip(right).map(|(l, r)| (l + r) / 2.0).collect();
    crate::audio16k::resample_to(mono, demucs::RATE, audio::RATE)
}

/// A line's letters as model labels (letters the model doesn't know are skipped).
pub fn tokens(romanized: &str, label: impl Fn(char) -> Option<usize>) -> Vec<usize> {
    romanized.chars().filter_map(label).collect()
}

/// When each of `lines` starts in the song at `path` (frames of 20 ms, lines
/// without letters taking the next line's), with the alignment's line
/// confidences and the letters it placed.
/// With `demucs`, the aligner hears the separated vocals; without it, the mix.
pub fn time_lines(
    mms: &mut Mms,
    demucs: Option<&mut Demucs>,
    romanizer: &Romanizer,
    path: &Path,
    lines: &[String],
) -> Result<(Vec<LineTime>, Vec<Vec<usize>>), String> {
    let samples = match demucs {
        Some(net) => {
            let (left, right) = demucs::stereo_44k(path)?;
            let (left, right) = demucs::vocals(net, &left, &right)?;
            vocals_16k(&left, &right)?
        }
        None => audio::samples_16k(path)?,
    };
    let emissions = mms.emissions(&samples)?;
    let letters: Vec<Vec<usize>> = lines.iter().map(|line| tokens(&romanizer.romanize(line), |c| mms.label(c))).collect();
    let mut times = align(&emissions, mms.blank(), mms.star(), &letters);
    fill_untimed(&mut times);
    Ok((times, letters))
}

/// Frames (20 ms) a line must last before the next one, or it counts as squeezed.
const SQUEEZED_FRAMES: usize = 15;

/// Whether a song's timing is sure enough to keep: at least `share` of its
/// timed lines above `line_threshold`, and at most `squeeze_share` of them
/// squeezed (under 0.3 s before the next line).
pub fn confident(times: &[LineTime], lines: &[Vec<usize>], line_threshold: f32, share: f32, squeeze_share: f32) -> bool {
    let timed: Vec<&LineTime> = times.iter().zip(lines).filter(|(t, line)| t.frame.is_some() && !line.is_empty()).map(|(t, _)| t).collect();
    if timed.is_empty() {
        return false;
    }
    let sure = timed.iter().filter(|t| t.confidence >= line_threshold).count();
    let squeezed = timed
        .windows(2)
        .filter(|pair| pair[1].frame.unwrap_or(0).saturating_sub(pair[0].frame.unwrap_or(0)) < SQUEEZED_FRAMES)
        .count();
    sure as f32 >= share * timed.len() as f32 && squeezed as f32 <= squeeze_share * timed.len() as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timing::align::LineTime;

    fn line(frame: usize, confidence: f32) -> LineTime {
        LineTime { frame: Some(frame), confidence }
    }

    #[test]
    fn confidence_rule() {
        let lines = vec![vec![1], vec![2], vec![3], vec![4]];
        let good = [line(10, -0.5), line(60, -0.8), line(120, -0.4), line(200, -0.9)];
        assert!(confident(&good, &lines, -1.5, 0.85, 0.10));
        let unsure = [line(10, -0.5), line(60, -3.0), line(120, -4.0), line(200, -0.9)];
        assert!(!confident(&unsure, &lines, -1.5, 0.85, 0.10), "half the lines unsure");
        let squeezed = [line(10, -0.5), line(12, -0.5), line(14, -0.5), line(200, -0.5)];
        assert!(!confident(&squeezed, &lines, -1.5, 0.85, 0.10), "lines 0.04 s apart");
        assert!(!confident(&[], &[], -1.5, 0.85, 0.10), "nothing to time");
    }

    #[test]
    fn tokens_skip_unknown_letters() {
        let label = |c: char| "-abc".find(c);
        assert_eq!(tokens("abxc", label), [1, 2, 3]);
    }

    #[test]
    fn models_include_htdemucs() {
        let names: Vec<&str> = MODEL_FILES.iter().map(|f| f.0).collect();
        assert_eq!(names, vec!["mms_vocab.json", "mms.onnx", "htdemucs.onnx"]);
        assert_eq!(MODEL_FILES[2].1, 85_126_406);
        assert_eq!(MODEL_FILES[2].2, "bcb958a7d78ee82a393cc7de7c97e2a48788c0366905a8094ec335101130216e");
    }

    #[test]
    fn vocals_go_to_16k_mono() {
        let left: Vec<f32> = (0..44_100).map(|i| (i as f32 * 0.05).sin()).collect();
        let right = vec![0.0; 44_100];
        let mono = vocals_16k(&left, &right).unwrap();
        assert!((15_980..=16_020).contains(&mono.len()), "{}", mono.len());
        let peak = mono.iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!((0.4..0.6).contains(&peak), "half of each channel: {peak}");
    }
}
