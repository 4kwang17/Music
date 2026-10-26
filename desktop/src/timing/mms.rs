//! The MMS forced-alignment model (wav2vec2, ONNX): 16 kHz audio into
//! log-probabilities per 20 ms frame, in 30 s windows.

use std::fs;
use std::path::Path;

use ort::session::Session;
use ort::value::Tensor;

use super::align::Emissions;

/// 30 s windows (16 kHz), each starting 28 s after the previous one: 2 s overlap.
const WINDOW: usize = 480_000;
const STEP: usize = 448_000;
/// Samples per 20 ms frame.
const HOP: usize = 320;
/// The shortest input the model's first convolution takes.
const MIN_SAMPLES: usize = 400;

/// The MMS model and its labels (`mms_vocab.json`).
pub struct Mms {
    session: Session,
    labels: Vec<String>,
}

impl Mms {
    pub fn load(model: &Path, vocab: &Path, threads: usize) -> Result<Mms, String> {
        let failed = |e: &dyn std::fmt::Display| format!("Couldn't start the timing model: {e}");
        let text = fs::read_to_string(vocab).map_err(|e| failed(&e))?;
        let vocab: serde_json::Value = serde_json::from_str(&text).map_err(|e| failed(&e))?;
        let labels: Vec<String> = vocab["labels"]
            .as_array()
            .map(|l| l.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        if !labels.iter().any(|l| l == "-") || !labels.iter().any(|l| l == "*") {
            return Err(failed(&"its labels have no blank or star"));
        }
        // Nothing about the person's music leaves the PC: no telemetry.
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
        Ok(Mms { session, labels })
    }

    pub fn blank(&self) -> usize {
        self.labels.iter().position(|l| l == "-").unwrap_or(0)
    }

    pub fn star(&self) -> usize {
        self.labels.iter().position(|l| l == "*").unwrap_or(self.labels.len() - 1)
    }

    /// The label index of a letter.
    pub fn label(&self, c: char) -> Option<usize> {
        let mut buffer = [0u8; 4];
        let letter: &str = c.encode_utf8(&mut buffer);
        self.labels.iter().position(|l| l == letter)
    }

    /// Log-probabilities for every 20 ms frame of `samples` (16 kHz mono).
    pub fn emissions(&mut self, samples: &[f32]) -> Result<Emissions, String> {
        let failed = |e: &dyn std::fmt::Display| format!("The timing model failed: {e}");
        let mut windows = Vec::new();
        let mut start = 0;
        loop {
            let end = (start + WINDOW).min(samples.len());
            let mut chunk = samples[start..end].to_vec();
            chunk.resize(chunk.len().max(MIN_SAMPLES), 0.0);
            normalize(&mut chunk);
            let tensor = Tensor::from_array(([1usize, chunk.len()], chunk)).map_err(|e| failed(&e))?;
            let outputs = self.session.run(ort::inputs![tensor]).map_err(|e| failed(&e))?;
            let (_, logits) = outputs[0].try_extract_tensor::<f32>().map_err(|e| failed(&e))?;
            let columns = self.labels.len() - 1;
            if logits.is_empty() || logits.len() % columns != 0 {
                return Err(failed(&"an unexpected shape"));
            }
            let rows: Vec<f32> = logits.chunks(columns).flat_map(with_star_log_softmax).collect();
            let frames = rows.len() / self.labels.len();
            windows.push((start / HOP, Emissions { frames, labels: self.labels.len(), logp: rows }));
            if end >= samples.len() {
                break;
            }
            start += STEP;
        }
        let total = windows.iter().map(|(first, e)| first + e.frames).max().unwrap_or(0);
        Ok(stitch(windows, total))
    }
}

/// Zero mean, unit variance (as the model was trained).
fn normalize(chunk: &mut [f32]) {
    let n = chunk.len() as f32;
    let mean = chunk.iter().sum::<f32>() / n;
    let var = chunk.iter().map(|s| (s - mean) * (s - mean)).sum::<f32>() / n;
    let scale = 1.0 / (var + 1e-7).sqrt();
    chunk.iter_mut().for_each(|s| *s = (*s - mean) * scale);
}

/// A frame's logits with a `*` (any sound) column of 0, as log-probabilities.
pub fn with_star_log_softmax(logits: &[f32]) -> Vec<f32> {
    let mut row = logits.to_vec();
    row.push(0.0);
    let max = row.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    let sum: f32 = row.iter().map(|v| (v - max).exp()).sum();
    let log_sum = max + sum.ln();
    row.iter().map(|v| v - log_sum).collect()
}

/// Overlapping windows (each with its first frame) as one song: every frame
/// from the window whose centre is nearest (the later one on a tie).
pub fn stitch(windows: Vec<(usize, Emissions)>, total_frames: usize) -> Emissions {
    let labels = windows.first().map_or(0, |(_, e)| e.labels);
    let mut logp = Vec::with_capacity(total_frames * labels);
    for t in 0..total_frames {
        let distance = |(first, e): &(usize, Emissions)| {
            let centre = *first as f32 + e.frames as f32 / 2.0;
            let covers = t >= *first && t < first + e.frames;
            (if covers { 0.0 } else { f32::INFINITY }, (t as f32 + 0.5 - centre).abs())
        };
        let Some((first, e)) =
            windows.iter().rev().min_by(|a, b| distance(a).partial_cmp(&distance(b)).unwrap_or(std::cmp::Ordering::Equal))
        else {
            break;
        };
        let row = t.saturating_sub(*first).min(e.frames.saturating_sub(1));
        logp.extend_from_slice(&e.logp[row * labels..(row + 1) * labels]);
    }
    Emissions { frames: logp.len() / labels.max(1), labels, logp }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timing::align::Emissions;

    fn constant(frames: usize, value: f32) -> Emissions {
        Emissions { frames, labels: 2, logp: vec![value; frames * 2] }
    }

    #[test]
    fn stitch_two_windows_takes_the_nearer_centre() {
        // Window A covers frames 0..10, window B 6..16: frames up to 7 are nearer A's centre (5) than B's (11).
        let e = stitch(vec![(0, constant(10, 1.0)), (6, constant(10, 2.0))], 16);
        let firsts: Vec<f32> = (0..16).map(|t| e.logp[t * 2]).collect();
        assert_eq!(firsts, [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0]);
    }

    #[test]
    fn stitch_one_short_window() {
        let e = stitch(vec![(0, constant(4, 3.0))], 4);
        assert_eq!((e.frames, e.labels, e.logp.len()), (4, 2, 8));
    }

    #[test]
    fn log_softmax_with_star() {
        let row = with_star_log_softmax(&[0.0, 0.0]);
        let third = (1.0f32 / 3.0).ln();
        assert!(row.iter().all(|v| (v - third).abs() < 1e-5), "{row:?}");
        assert_eq!(row.len(), 3);
    }
}
