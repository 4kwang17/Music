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
use mms::Mms;
use romanize::Romanizer;

/// The timing models, pinned to a commit of `Mes51/potlyrics-align` (sizes and SHA-256 checked).
const MODELS_URL: &str = "https://huggingface.co/Mes51/potlyrics-align/resolve/c30e0817def29f3689809105a268ead3450a17d9";
const MMS_FILE: (&str, u64, &str) = ("mms.onnx", 356_188_094, "63937a0ba6b7bd1e3145b4b13696491a08855ec8f67b61465a22a8866aaa2421");
const VOCAB_FILE: (&str, u64, &str) = ("mms_vocab.json", 179, "237adeefdbf28ffa58e144642b9393cc6db4bb770839a46611b852e19c43d1fa");
/// Milliseconds per model frame.
pub const FRAME_MS: u64 = 20;

/// The MMS model and its labels in `dir`, downloaded first if needed;
/// `progress(done, total)` follows both downloads together.
pub fn ensure_models(dir: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<(PathBuf, PathBuf), String> {
    let total = MMS_FILE.1 + VOCAB_FILE.1;
    let vocab = crate::model::ensure_file(dir, VOCAB_FILE.0, "the timing models", &format!("{MODELS_URL}/{}", VOCAB_FILE.0), VOCAB_FILE.1, VOCAB_FILE.2, &mut |done, _| progress(done, total))?;
    let model = crate::model::ensure_file(dir, MMS_FILE.0, "the timing models", &format!("{MODELS_URL}/{}", MMS_FILE.0), MMS_FILE.1, MMS_FILE.2, &mut |done, _| progress(VOCAB_FILE.1 + done, total))?;
    Ok((model, vocab))
}

/// A line's letters as model labels (letters the model doesn't know are skipped).
pub fn tokens(romanized: &str, label: impl Fn(char) -> Option<usize>) -> Vec<usize> {
    romanized.chars().filter_map(label).collect()
}

/// When each of `lines` starts in the song at `path` (frames of 20 ms, lines
/// without letters taking the next line's), with the alignment's line
/// confidences and the letters it placed.
pub fn time_lines(mms: &mut Mms, romanizer: &Romanizer, path: &Path, lines: &[String]) -> Result<(Vec<LineTime>, Vec<Vec<usize>>), String> {
    let samples = audio::samples_16k(path)?;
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
}
