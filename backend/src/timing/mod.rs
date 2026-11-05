//! Timing plain lyrics on this PC: the known text is placed in the song's
//! audio by CTC forced alignment with the MMS speech model.

pub mod align;
pub mod audio;
pub mod demucs;
pub mod mms;
pub mod romanize;
pub mod spectrum;
pub mod timer;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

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
#[derive(Clone, Debug)]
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
/// (The app times through `Engine`; this is for measuring.)
#[cfg(test)]
#[allow(dead_code)]
pub fn time_lines(
    mms: &mut Mms,
    demucs: Option<&mut Demucs>,
    romanizer: &Romanizer,
    path: &Path,
    lines: &[String],
) -> Result<(Vec<LineTime>, Vec<Vec<usize>>), String> {
    match demucs {
        Some(net) => {
            let (left, right) = demucs::stereo_44k(path)?;
            time_audio(mms, Some(net), romanizer, left, right, lines)
        }
        None => {
            let samples = audio::samples_16k(path)?;
            time_samples(mms, romanizer, &samples, lines)
        }
    }
}

/// `time_lines` for a song already decoded (44.1 kHz stereo); with `demucs`
/// the vocals are separated first.
pub fn time_audio(
    mms: &mut Mms,
    demucs: Option<&mut Demucs>,
    romanizer: &Romanizer,
    left: Vec<f32>,
    right: Vec<f32>,
    lines: &[String],
) -> Result<(Vec<LineTime>, Vec<Vec<usize>>), String> {
    let samples = match demucs {
        Some(net) => {
            let (vocals_left, vocals_right) = demucs::vocals(net, &left, &right)?;
            // The mix isn't needed any more: let it go before the aligner runs.
            drop((left, right));
            vocals_16k(&vocals_left, &vocals_right)?
        }
        None => vocals_16k(&left, &right)?,
    };
    time_samples(mms, romanizer, &samples, lines)
}

/// `time_lines` for 16 kHz mono samples.
fn time_samples(mms: &mut Mms, romanizer: &Romanizer, samples: &[f32], lines: &[String]) -> Result<(Vec<LineTime>, Vec<Vec<usize>>), String> {
    let emissions = mms.emissions(samples)?;
    let letters: Vec<Vec<usize>> = lines.iter().map(|line| tokens(&romanizer.romanize(line), |c| mms.label(c))).collect();
    let mut times = align(&emissions, mms.blank(), mms.star(), &letters);
    fill_untimed(&mut times);
    Ok((times, letters))
}

/// A song's timing is kept when its lines' mean confidence (nats per letter,
/// lines with letters) is at least this: about half the songs, 81 % of their
/// lines within 0.5 s (spec §8).
const KEEP_MEAN: f32 = -2.4;
/// Lines are written a little before the voice starts: times found are moved
/// this much earlier (spec §7).
const LEAD_MS: u64 = 250;

/// Whether a song's timing is sure enough to keep.
pub fn kept(times: &[LineTime], letters: &[Vec<usize>]) -> bool {
    let sure: Vec<f32> =
        times.iter().zip(letters).filter(|(t, l)| t.frame.is_some() && !l.is_empty()).map(|(t, _)| t.confidence).collect();
    !sure.is_empty() && sure.iter().sum::<f32>() / sure.len() as f32 >= KEEP_MEAN
}

/// Each line's start in ms, moved a little earlier, never out of order.
pub fn starts_ms(times: &[LineTime]) -> Vec<u64> {
    let mut last = 0;
    times
        .iter()
        .map(|t| {
            let at = (t.frame.unwrap_or(0) as u64 * FRAME_MS).saturating_sub(LEAD_MS).max(last);
            last = at;
            at
        })
        .collect()
}

/// Checks (or downloads) the models: `ensure_models` in the app.
type Ensure = Box<dyn Fn(&mut dyn FnMut(u64, u64)) -> Result<Models, String> + Send + Sync>;

/// The timing models: checked once, loaded while there's timing to do, one
/// song timed at a time.
pub struct Engine {
    ensure: Ensure,
    verified: Mutex<Option<Models>>,
    threads: usize,
    loaded: Mutex<Option<(Mms, Demucs, Romanizer)>>,
    /// Time automatically is waiting for (or using) the engine: the pass makes way.
    wanted: AtomicUsize,
}

/// Held while the person's Time automatically wants the engine.
pub struct Wanted<'a>(&'a AtomicUsize);

impl Drop for Wanted<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Engine {
    pub fn new(models: PathBuf) -> Engine {
        Engine::with_ensure(Box::new(move |progress| ensure_models(&models, progress)))
    }

    pub fn with_ensure(ensure: Ensure) -> Engine {
        let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).max(1));
        Engine { ensure, verified: Mutex::new(None), threads, loaded: Mutex::new(None), wanted: AtomicUsize::new(0) }
    }

    /// The models, downloaded first if needed; checked once per run, one
    /// caller at a time (a second waits, then finds them checked).
    pub fn ensure(&self, progress: &mut dyn FnMut(u64, u64)) -> Result<Models, String> {
        let mut verified = self.verified.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(models) = verified.as_ref() {
            return Ok(models.clone());
        }
        let models = (self.ensure)(progress)?;
        *verified = Some(models.clone());
        Ok(models)
    }

    /// Let the loaded models go (nothing to time for now); not while in use.
    pub fn unload(&self) {
        if let Ok(mut loaded) = self.loaded.try_lock() {
            *loaded = None;
        }
    }

    /// The person wants the engine now: the background pass waits its turn.
    pub fn want(&self) -> Wanted<'_> {
        self.wanted.fetch_add(1, Ordering::SeqCst);
        Wanted(&self.wanted)
    }

    pub fn wanted(&self) -> bool {
        self.wanted.load(Ordering::SeqCst) > 0
    }

    /// The lines' starts in the song at `path` (ms), or `None` when the timing
    /// isn't sure enough to keep (or the song can't be read or is too long);
    /// `Err` when the models can't be had or run.
    pub fn time(&self, path: &Path, lines: &[String]) -> Result<Option<Vec<u64>>, String> {
        let mut loaded = self.loaded.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if loaded.is_none() {
            let found = self.ensure(&mut |_, _| {})?;
            let mms = Mms::load(&found.mms, &found.vocab, self.threads)?;
            let demucs = Demucs::load(&found.demucs, self.threads)?;
            *loaded = Some((mms, demucs, Romanizer::new()?));
        }
        let Some((mms, net, romanizer)) = loaded.as_mut() else { return Err("the timing models".into()) };
        let Ok((left, right)) = demucs::stereo_44k(path) else { return Ok(None) };
        // A song that fails once the models run is that song's problem: not timed.
        match time_audio(mms, Some(net), romanizer, left, right, lines) {
            Ok((times, letters)) => Ok(kept(&times, &letters).then(|| starts_ms(&times))),
            Err(e) => {
                eprintln!("timing {}: {e}", path.display());
                Ok(None)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::timing::align::LineTime;

    fn line(frame: usize, confidence: f32) -> LineTime {
        LineTime { frame: Some(frame), confidence }
    }

    #[test]
    fn kept_by_the_mean_confidence() {
        let letters = vec![vec![1], vec![2], vec![], vec![3]];
        let sure = [line(10, -2.0), line(60, -2.6), line(70, -9.0), line(120, -2.2)];
        assert!(kept(&sure, &letters), "mean -2.27, the line without letters left out");
        let unsure = [line(10, -2.0), line(60, -3.0), line(70, 0.0), line(120, -2.6)];
        assert!(!kept(&unsure, &letters), "mean -2.53");
        assert!(!kept(&[], &[]), "nothing to time");
    }

    #[test]
    fn starts_move_earlier_and_stay_in_order() {
        let times = [line(5, 0.0), line(50, 0.0), LineTime { frame: None, confidence: 0.0 }, line(49, 0.0)];
        assert_eq!(starts_ms(&times), vec![0, 750, 750, 750]);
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

    #[test]
    fn the_models_are_checked_once_and_one_at_a_time() {
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        let engine = Arc::new(Engine::with_ensure(Box::new(move |_| {
            counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(100));
            Ok(Models { vocab: "v".into(), mms: "m".into(), demucs: "d".into() })
        })));
        let other = Arc::clone(&engine);
        let racer = std::thread::spawn(move || other.ensure(&mut |_, _| {}).map(|m| m.mms));
        assert_eq!(engine.ensure(&mut |_, _| {}).unwrap().mms, PathBuf::from("m"));
        assert_eq!(racer.join().unwrap().unwrap(), PathBuf::from("m"));
        engine.ensure(&mut |_, _| {}).unwrap();
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn a_failed_check_is_tried_again_next_time() {
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        let engine = Engine::with_ensure(Box::new(move |_| {
            let n = counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if n == 0 { Err("offline".into()) } else { Ok(Models { vocab: "v".into(), mms: "m".into(), demucs: "d".into() }) }
        }));
        assert!(engine.ensure(&mut |_, _| {}).is_err());
        assert!(engine.ensure(&mut |_, _| {}).is_ok());
    }
}
