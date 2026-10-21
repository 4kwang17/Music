//! The cutout worker: one background thread that cuts added pictures out,
//! one at a time, loading the model the first time it's needed.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use image::ImageFormat;
use serde::Serialize;

use crate::cutout::{Segmenter, cut_out, is_transparent};
use crate::pictures::{Pictures, SLOTS};

/// Where a picture's cut stands.
#[derive(Clone, Debug, PartialEq)]
pub enum CutState {
    Ready,
    Cutting,
    Failed(String),
}

/// What the worker tells the window.
pub trait Notify: Send + Sync {
    /// A picture of `slot` finished (or failed) its cut.
    fn picture_changed(&self, slot: &str);
    /// The model's download or load: "downloading" (progress 0–1), "ready" or "failed".
    fn model(&self, state: &str, progress: f64, error: Option<&str>);
}

/// Makes the segmenter, downloading the model first if needed; gets a
/// `progress(done, total)` callback for the download.
pub type MakeSegmenter = Box<dyn FnMut(&mut dyn FnMut(u64, u64)) -> Result<Box<dyn Segmenter>, String> + Send>;

type Key = (String, String);

/// A gallery for the window (the spec's `Gallery`).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryDto {
    pub slot: String,
    pub chosen: Option<String>,
    pub items: Vec<ItemDto>,
    /// Raised by every change (pictures.rs); the window keeps the newest.
    pub revision: u64,
    /// Why some of the files just added weren't (one message each).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDto {
    pub id: String,
    /// Whether it shows its cutout (when there is one).
    pub cutout: bool,
    /// Whether it has been cut out.
    pub cut: bool,
    /// "ready", "cutting" or "failed".
    pub state: &'static str,
    pub error: Option<String>,
}

pub struct Cutter {
    pictures: Arc<Pictures>,
    states: Arc<Mutex<HashMap<Key, CutState>>>,
    jobs: Mutex<Sender<Key>>,
}

const INTERRUPTED: &str = "The cut was interrupted";

impl Cutter {
    /// Start the worker. Pictures whose cut was cut short (the app closed)
    /// show as failed, ready to try again.
    pub fn start(pictures: Arc<Pictures>, mut make: MakeSegmenter, notify: Arc<dyn Notify>) -> Self {
        let mut found = HashMap::new();
        for slot in SLOTS {
            for item in pictures.load(slot).map(|file| file.items).unwrap_or_default() {
                if item.pending {
                    found.insert((slot.to_string(), item.id), CutState::Failed(INTERRUPTED.into()));
                } else if let Some(reason) = item.failed {
                    found.insert((slot.to_string(), item.id), CutState::Failed(reason));
                }
            }
        }
        let states = Arc::new(Mutex::new(found));
        let (tx, rx) = mpsc::channel::<Key>();
        let (worker_pictures, worker_states) = (Arc::clone(&pictures), Arc::clone(&states));
        thread::spawn(move || {
            let mut segmenter: Option<Box<dyn Segmenter>> = None;
            for (slot, id) in rx {
                let set = |state: CutState| {
                    worker_states.lock().unwrap_or_else(|e| e.into_inner()).insert((slot.clone(), id.clone()), state);
                };
                let result = cut_one(&worker_pictures, &slot, &id, &mut segmenter, &mut make, notify.as_ref());
                match result {
                    Ok(()) => set(CutState::Ready),
                    Err(error) => {
                        // Kept with the picture, for after a restart; a picture
                        // removed meanwhile just goes.
                        if worker_pictures.set_failed(&slot, &id, &error).is_ok() {
                            set(CutState::Failed(error));
                        } else {
                            worker_states.lock().unwrap_or_else(|e| e.into_inner()).remove(&(slot.clone(), id.clone()));
                        }
                    }
                }
                notify.picture_changed(&slot);
            }
        });
        Cutter { pictures, states, jobs: Mutex::new(tx) }
    }

    /// Cut picture `id` of `slot` out in the background.
    pub fn queue(&self, slot: &str, id: &str) {
        let key = (slot.to_string(), id.to_string());
        let _ = self.pictures.set_pending(slot, id, true);
        self.states.lock().unwrap_or_else(|e| e.into_inner()).insert(key.clone(), CutState::Cutting);
        let _ = self.jobs.lock().unwrap_or_else(|e| e.into_inner()).send(key);
    }

    /// Forget what's known about picture `id`'s cut (it was removed).
    pub fn forget(&self, slot: &str, id: &str) {
        self.states.lock().unwrap_or_else(|e| e.into_inner()).remove(&(slot.to_string(), id.to_string()));
    }

    /// `slot`'s gallery as the window sees it.
    pub fn gallery(&self, slot: &str) -> Result<GalleryDto, String> {
        let file = self.pictures.load(slot)?;
        let items = file
            .items
            .into_iter()
            .map(|item| {
                let (state, error) = match self.state(slot, &item.id) {
                    CutState::Ready => ("ready", None),
                    CutState::Cutting => ("cutting", None),
                    CutState::Failed(error) => ("failed", Some(error)),
                };
                ItemDto { cut: self.pictures.has_cut(slot, &item.id), id: item.id, cutout: item.cutout, state, error }
            })
            .collect();
        Ok(GalleryDto { slot: slot.to_string(), chosen: file.chosen, items, revision: file.revision, skipped: Vec::new() })
    }

    /// Where picture `id`'s cut stands (ready when nothing is known).
    pub fn state(&self, slot: &str, id: &str) -> CutState {
        let states = self.states.lock().unwrap_or_else(|e| e.into_inner());
        states.get(&(slot.to_string(), id.to_string())).cloned().unwrap_or(CutState::Ready)
    }
}

/// Cut one picture: kept as is when already see-through, else cut out and shown cut.
fn cut_one(
    pictures: &Pictures,
    slot: &str,
    id: &str,
    segmenter: &mut Option<Box<dyn Segmenter>>,
    make: &mut MakeSegmenter,
    notify: &dyn Notify,
) -> Result<(), String> {
    if !pictures.load(slot)?.items.iter().any(|item| item.id == id) {
        return Err("That picture is gone".into());
    }
    let original = pictures.original_file(slot, id)?;
    let img = image::open(&original).map_err(|e| format!("Couldn't open that image: {e}"))?.to_rgba8();
    if is_transparent(&img) {
        pictures.set_pending(slot, id, false)?;
        return Ok(());
    }
    if segmenter.is_none() {
        let mut last = -1i64;
        let made = make(&mut |done, total| {
            let percent = (done * 100).checked_div(total).unwrap_or(0) as i64;
            if percent != last {
                last = percent;
                notify.model("downloading", percent as f64 / 100.0, None);
            }
        });
        match made {
            Ok(made) => {
                notify.model("ready", 1.0, None);
                *segmenter = Some(made);
            }
            Err(error) => {
                notify.model("failed", 0.0, Some(&error));
                return Err(error);
            }
        }
    }
    let cut = cut_out(&img, segmenter.as_mut().expect("made above").as_mut())?;
    let mut png = Cursor::new(Vec::new());
    cut.write_to(&mut png, ImageFormat::Png).map_err(|e| format!("Couldn't save the cutout: {e}"))?;
    pictures.save_cut(slot, id, &png.into_inner())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::sync::mpsc::{self, Receiver};
    use std::time::{Duration, Instant};

    use image::{GrayImage, ImageFormat, Luma, Rgba, RgbImage, RgbaImage};

    use super::*;
    use crate::cutout::Segmenter;
    use crate::pictures::Pictures;

    /// Keeps the middle of the picture; with a gate, waits for it first.
    struct Fake(Option<Receiver<()>>);

    impl Segmenter for Fake {
        fn mask(&mut self, _input: &RgbImage) -> Result<GrayImage, String> {
            if let Some(gate) = &self.0 {
                let _ = gate.recv();
            }
            Ok(GrayImage::from_fn(1024, 1024, |x, y| Luma([if (300..700).contains(&x) && (300..700).contains(&y) { 255 } else { 0 }])))
        }
    }

    #[derive(Default)]
    struct Heard(Mutex<Vec<String>>);

    impl Notify for Heard {
        fn picture_changed(&self, slot: &str) {
            self.0.lock().unwrap().push(format!("changed {slot}"));
        }
        fn model(&self, state: &str, _progress: f64, _error: Option<&str>) {
            self.0.lock().unwrap().push(format!("model {state}"));
        }
    }

    fn png(img: &RgbaImage) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        img.write_to(&mut bytes, ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    fn opaque() -> Vec<u8> {
        png(&RgbaImage::from_pixel(64, 64, Rgba([200, 40, 40, 255])))
    }

    fn see_through() -> Vec<u8> {
        png(&RgbaImage::from_fn(64, 64, |x, _| Rgba([200, 40, 40, if x < 32 { 0 } else { 255 }])))
    }

    fn until(what: impl Fn() -> bool) {
        let started = Instant::now();
        while !what() {
            assert!(started.elapsed() < Duration::from_secs(10), "timed out");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn start(pictures: &Arc<Pictures>, gate: Option<Receiver<()>>, heard: &Arc<Heard>) -> Cutter {
        let mut gate = Some(gate);
        let make: MakeSegmenter = Box::new(move |_progress| Ok(Box::new(Fake(gate.take().flatten())) as Box<dyn Segmenter>));
        Cutter::start(Arc::clone(pictures), make, Arc::clone(heard) as Arc<dyn Notify>)
    }

    #[test]
    fn worker_cuts_queued_pictures_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = Arc::new(Pictures::new(dir.path().join("pictures")));
        let heard = Arc::new(Heard::default());
        let cutter = start(&pictures, None, &heard);
        let a = pictures.add("aqua", &opaque()).unwrap();
        let b = pictures.add("aqua", &see_through()).unwrap();
        cutter.queue("aqua", &a);
        cutter.queue("aqua", &b);
        until(|| cutter.state("aqua", &a) == CutState::Ready && cutter.state("aqua", &b) == CutState::Ready);
        let file = pictures.load("aqua").unwrap();
        assert!(file.items[0].cutout && !file.items[0].pending);
        assert!(!file.items[1].cutout && !file.items[1].pending);
        assert!(pictures.shown_file("aqua", &a).unwrap().ends_with(format!("{a}-cut.png")));
        assert!(pictures.shown_file("aqua", &b).unwrap().ends_with(format!("{b}.png")));
        until(|| heard.0.lock().unwrap().iter().filter(|e| *e == "changed aqua").count() == 2);
    }

    #[test]
    fn removing_during_a_cut_keeps_the_gallery_consistent() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = Arc::new(Pictures::new(dir.path().join("pictures")));
        let heard = Arc::new(Heard::default());
        let (open, gate) = mpsc::channel();
        let cutter = start(&pictures, Some(gate), &heard);
        let a = pictures.add("megumin", &opaque()).unwrap();
        let b = pictures.add("megumin", &opaque()).unwrap();
        cutter.queue("megumin", &a);
        cutter.queue("megumin", &b);
        // The worker is inside a's cut; a goes away meanwhile.
        until(|| cutter.state("megumin", &a) == CutState::Cutting);
        std::thread::sleep(Duration::from_millis(100));
        pictures.remove("megumin", &a).unwrap();
        open.send(()).unwrap();
        open.send(()).unwrap();
        until(|| cutter.state("megumin", &b) == CutState::Ready);
        let file = pictures.load("megumin").unwrap();
        assert_eq!(file.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>(), std::slice::from_ref(&b));
        assert_eq!(file.chosen.as_deref(), Some(b.as_str()));
        assert!(!dir.path().join("pictures/megumin").join(format!("{a}-cut.png")).exists());
        assert!(!dir.path().join("pictures/megumin").join(format!("{a}.png")).exists());
        assert!(file.items[0].cutout);
    }

    #[test]
    fn an_interrupted_cut_shows_as_failed_on_start() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = Arc::new(Pictures::new(dir.path().join("pictures")));
        let a = pictures.add("darkness", &opaque()).unwrap();
        pictures.set_pending("darkness", &a, true).unwrap();
        let cutter = start(&pictures, None, &Arc::new(Heard::default()));
        assert_eq!(cutter.state("darkness", &a), CutState::Failed("The cut was interrupted".into()));
        // Try again cuts it.
        cutter.queue("darkness", &a);
        until(|| cutter.state("darkness", &a) == CutState::Ready);
        assert!(pictures.load("darkness").unwrap().items[0].cutout);
    }

    #[test]
    fn a_model_that_cant_load_fails_the_cut_and_is_tried_again_later() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = Arc::new(Pictures::new(dir.path().join("pictures")));
        let heard = Arc::new(Heard::default());
        let mut tries = 0;
        let make: MakeSegmenter = Box::new(move |_| {
            tries += 1;
            if tries == 1 { Err("Couldn't download the cutout model: offline".into()) } else { Ok(Box::new(Fake(None)) as Box<dyn Segmenter>) }
        });
        let cutter = Cutter::start(Arc::clone(&pictures), make, Arc::clone(&heard) as Arc<dyn Notify>);
        let a = pictures.add("aqua", &opaque()).unwrap();
        cutter.queue("aqua", &a);
        until(|| matches!(cutter.state("aqua", &a), CutState::Failed(_)));
        assert_eq!(cutter.state("aqua", &a), CutState::Failed("Couldn't download the cutout model: offline".into()));
        cutter.queue("aqua", &a);
        until(|| cutter.state("aqua", &a) == CutState::Ready);
        assert!(heard.0.lock().unwrap().iter().any(|e| e == "model failed"));
    }

    #[test]
    fn a_failed_cut_keeps_its_reason_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let pictures = Arc::new(Pictures::new(dir.path().join("pictures")));
        let heard = Arc::new(Heard::default());
        let make: MakeSegmenter = Box::new(|_| Err("Couldn't download the cutout model: offline".into()));
        let cutter = Cutter::start(Arc::clone(&pictures), make, Arc::clone(&heard) as Arc<dyn Notify>);
        let a = pictures.add("aqua", &opaque()).unwrap();
        cutter.queue("aqua", &a);
        until(|| matches!(cutter.state("aqua", &a), CutState::Failed(_)));
        drop(cutter);
        let again = start(&pictures, None, &heard);
        assert_eq!(again.state("aqua", &a), CutState::Failed("Couldn't download the cutout model: offline".into()));
    }
}
