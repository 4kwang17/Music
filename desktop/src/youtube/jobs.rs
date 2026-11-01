//! The YouTube download queue: one download at a time, kept in
//! `<config>/youtube/jobs.json` so it survives closing the app. Each job gets
//! the video's audio first (so the song is playable early), then its video,
//! then the app tags the audio file and asks for a rescan. Gemini is asked what
//! the song is while the audio downloads, so it holds nothing up.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use music_core::TagEdit;
use serde::{Deserialize, Serialize};

use super::identify::{Identifier, Song};
use super::naming::{safe_folder, safe_name, tags_for};
use super::ytdlp::{CANCELLED, Found};

/// How far a download is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    pub downloaded: u64,
    pub total: Option<u64>,
    pub eta_s: Option<u64>,
}

/// Gets a video's streams into a folder (yt-dlp in the app, a fake in tests).
pub trait Downloader: Send + Sync {
    /// The audio, as `<stem>.<ext>` in `dir` with its thumbnail as `<stem>.jpg`.
    fn audio(&self, job: &Job, dir: &Path, cancel: &AtomicBool, on: &mut dyn FnMut(Progress)) -> Result<PathBuf, String>;
    /// The video, as `<stem>.video.<ext>` in `dir`.
    fn video(&self, job: &Job, dir: &Path, cancel: &AtomicBool, on: &mut dyn FnMut(Progress)) -> Result<PathBuf, String>;
}

/// What the queue tells the window.
pub trait JobsNotify: Send + Sync {
    /// The jobs changed (at most 4 times a second while downloading).
    fn jobs(&self, jobs: Vec<JobDto>);
    /// A song was added or got its video: rescan the library.
    fn finished(&self);
}

/// One stream of a job: "waiting" | "downloading" | "done" | "failed".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PartDto {
    pub state: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub eta_s: Option<u64>,
}

impl PartDto {
    fn waiting() -> Self {
        PartDto { state: "waiting".into(), ..PartDto::default() }
    }
}

/// A download, as kept in `jobs.json` and shown in the window. `status`:
/// "queued" | "running" | "done" | "failed" | "cancelled" | "interrupted".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub album: Option<String>,
    pub thumbnail: Option<String>,
    pub duration_s: Option<u64>,
    /// The file name without extension: `<title> [<id>]`.
    pub stem: String,
    /// The channel's folder under `YouTube/`.
    pub folder: String,
    pub status: String,
    pub audio: PartDto,
    pub video: PartDto,
    pub error: Option<String>,
    pub note: Option<String>,
}

pub type JobDto = Job;

#[derive(Default, Serialize, Deserialize)]
struct JobsFile {
    jobs: Vec<Job>,
}

static NEXT: AtomicU32 = AtomicU32::new(0);

fn new_id() -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{:016x}", (nanos as u64) ^ (NEXT.fetch_add(1, Ordering::Relaxed) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

/// The YouTube video id in a downloaded file's name (`<title> [<id>].<ext>`).
pub fn youtube_id(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    // A song's video: `<stem>.video.<ext>`.
    let stem = stem.strip_suffix(".video").unwrap_or(stem);
    let inside = stem.strip_suffix(']')?;
    let id = &inside[inside.rfind(" [")? + 2..];
    (id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).then(|| id.to_string())
}

/// Whether yt-dlp's reason means the disk is full.
fn disk_full(error: &str) -> bool {
    ["No space left", "Errno 28", "not enough space"].iter().any(|s| error.contains(s))
}

/// Remove what an unfinished download left in `dir` for `stem`: partial
/// files and thumbnails. Finished songs and videos stay.
fn remove_partials(dir: &Path, stem: &str) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(rest) = name.strip_prefix(stem) else { continue };
        let partial = rest.ends_with(".part")
            || rest.ends_with(".ytdl")
            || rest.ends_with(".temp")
            || rest.contains(".part-Frag")
            || matches!(rest, ".jpg" | ".webp" | ".png");
        if partial {
            let _ = fs::remove_file(entry.path());
        }
    }
}

struct State {
    jobs: Vec<Job>,
    /// The running job's id and its cancel flag.
    running: Option<(String, Arc<AtomicBool>)>,
    /// Off until the app knows its music folder (`Queue::open`).
    opened: bool,
    stopping: bool,
}

struct Shared {
    file: PathBuf,
    state: Mutex<State>,
    wake: Condvar,
    root: Box<dyn Fn() -> Option<PathBuf> + Send + Sync>,
    downloader: Arc<dyn Downloader>,
    identifier: Arc<dyn Identifier>,
    notify: Arc<dyn JobsNotify>,
    last_emit: Mutex<Option<Instant>>,
}

/// The download queue and its worker thread.
pub struct Queue {
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Save the jobs through a temporary file, flushed before it takes the
    /// file's place.
    fn save(&self, state: &State) {
        let Ok(bytes) = serde_json::to_vec_pretty(&JobsFile { jobs: state.jobs.clone() }) else { return };
        if let Some(dir) = self.file.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let temporary = self.file.with_extension("json.tmp");
        let written = (|| {
            let mut out = fs::File::create(&temporary)?;
            out.write_all(&bytes)?;
            out.sync_all()?;
            fs::rename(&temporary, &self.file)
        })();
        if let Err(e) = written {
            let _ = fs::remove_file(&temporary);
            eprintln!("youtube: couldn't save the downloads: {e}");
        }
    }

    /// Tell the window; while downloading (`force` false) at most every 250 ms.
    fn emit(&self, state: &State, force: bool) {
        let mut last = self.last_emit.lock().unwrap_or_else(|e| e.into_inner());
        if !force && last.is_some_and(|t| t.elapsed() < Duration::from_millis(250)) {
            return;
        }
        *last = Some(Instant::now());
        self.notify.jobs(state.jobs.clone());
    }

    /// Change job `id` (if it's still there), then save and tell the window.
    fn change(&self, id: &str, change: impl FnOnce(&mut Job)) {
        let mut state = self.lock();
        if state.stopping {
            return;
        }
        if let Some(job) = state.jobs.iter_mut().find(|j| j.id == id) {
            change(job);
        }
        self.save(&state);
        self.emit(&state, true);
    }

    /// Note progress (not saved; the window hears at most 4 times a second).
    fn progress(&self, id: &str, video: bool, progress: Progress) {
        let mut state = self.lock();
        if let Some(job) = state.jobs.iter_mut().find(|j| j.id == id) {
            let part = if video { &mut job.video } else { &mut job.audio };
            part.downloaded = progress.downloaded;
            part.total = progress.total;
            part.eta_s = progress.eta_s;
        }
        self.emit(&state, false);
    }

    fn work(&self) {
        loop {
            let (job, cancel) = {
                let mut state = self.lock();
                loop {
                    if state.stopping {
                        return;
                    }
                    if state.opened && state.jobs.iter().any(|j| j.status == "queued") {
                        break;
                    }
                    state = self.wake.wait(state).unwrap_or_else(|e| e.into_inner());
                }
                let cancel = Arc::new(AtomicBool::new(false));
                let job = state.jobs.iter_mut().find(|j| j.status == "queued").expect("checked");
                job.status = "running".into();
                job.error = None;
                job.note = None;
                let job = job.clone();
                state.running = Some((job.id.clone(), Arc::clone(&cancel)));
                self.save(&state);
                self.emit(&state, true);
                (job, cancel)
            };
            self.download(&job, &cancel);
            self.lock().running = None;
        }
    }

    /// One job: the audio (unless an earlier try finished it), the tags, the video.
    fn download(&self, job: &Job, cancel: &AtomicBool) {
        let Some(root) = (self.root)() else {
            self.change(&job.id, |j| {
                j.status = "failed".into();
                j.error = Some("Choose a music folder first".into());
            });
            return;
        };
        let dir = root.join("YouTube").join(&job.folder);
        if job.audio.state != "done" {
            self.change(&job.id, |j| j.audio = PartDto { state: "downloading".into(), ..PartDto::default() });
            let identifying = {
                let (identifier, job) = (Arc::clone(&self.identifier), job.clone());
                thread::spawn(move || identifier.identify(&job))
            };
            let audio = self.downloader.audio(job, &dir, cancel, &mut |p| self.progress(&job.id, false, p));
            match audio {
                Ok(audio) => {
                    let song = identifying.join().unwrap_or(None);
                    self.tag(job, &dir, &audio, song);
                    self.change(&job.id, |j| j.audio.state = "done".into());
                    self.notify.finished();
                }
                Err(error) => {
                    if disk_full(&error) {
                        remove_partials(&dir, &job.stem);
                    }
                    self.change(&job.id, |j| {
                        if error == CANCELLED {
                            j.status = "cancelled".into();
                            j.audio.state = "waiting".into();
                        } else {
                            j.status = "failed".into();
                            j.audio.state = "failed".into();
                            j.error = Some(error);
                        }
                    });
                    return;
                }
            }
        }
        self.change(&job.id, |j| j.video = PartDto { state: "downloading".into(), ..PartDto::default() });
        let video = self.downloader.video(job, &dir, cancel, &mut |p| self.progress(&job.id, true, p));
        self.change(&job.id, |j| match &video {
            Ok(_) => {
                j.video.state = "done".into();
                j.status = "done".into();
            }
            Err(error) if error == CANCELLED => {
                j.video.state = "waiting".into();
                j.status = "cancelled".into();
            }
            Err(error) => {
                j.video.state = "failed".into();
                j.note = Some(format!("No video: {error}"));
                j.status = "done".into();
            }
        });
        if video.is_ok() {
            self.notify.finished();
        }
    }

    /// Tag the audio (§2.2 of the spec) and give it the thumbnail as its cover.
    fn tag(&self, job: &Job, dir: &Path, audio: &Path, song: Option<Song>) {
        let (title, artist, album) = tags_for(&job.title, &job.channel, job.album.as_deref());
        let (title, artist) = song.map_or((title, artist), |song| (song.title, song.artist));
        let edit = TagEdit { title: Some(title), artist: Some(artist), album: Some(album), genre: None };
        if let Err(e) = music_core::write_tags(audio, &edit) {
            eprintln!("youtube: couldn't tag {}: {e:#}", audio.display());
        }
        let thumbnail = dir.join(format!("{}.jpg", job.stem));
        if let Ok(jpeg) = fs::read(&thumbnail)
            && let Err(e) = music_core::write_cover(audio, Some(&jpeg))
        {
            eprintln!("youtube: couldn't add the cover to {}: {e:#}", audio.display());
        }
        remove_partials(dir, &job.stem);
    }
}

impl Queue {
    /// Start the queue kept in `file`; downloads go to `<root>/YouTube/<channel>/`.
    /// Jobs that were running when the app closed show as interrupted.
    pub fn start(
        file: PathBuf,
        root: Box<dyn Fn() -> Option<PathBuf> + Send + Sync>,
        downloader: Arc<dyn Downloader>,
        identifier: Arc<dyn Identifier>,
        notify: Arc<dyn JobsNotify>,
    ) -> Self {
        let mut jobs = match fs::read(&file) {
            Ok(bytes) => match serde_json::from_slice::<JobsFile>(&bytes) {
                Ok(saved) => saved.jobs,
                Err(_) => {
                    // Kept aside rather than lost; the queue starts empty.
                    let _ = fs::rename(&file, file.with_extension("json.bad"));
                    Vec::new()
                }
            },
            Err(_) => Vec::new(),
        };
        for job in &mut jobs {
            if job.status == "running" {
                job.status = "interrupted".into();
            }
            for part in [&mut job.audio, &mut job.video] {
                if part.state == "downloading" {
                    part.state = "waiting".into();
                }
            }
        }
        let shared = Arc::new(Shared {
            file,
            state: Mutex::new(State { jobs, running: None, opened: false, stopping: false }),
            wake: Condvar::new(),
            root,
            downloader,
            identifier,
            notify,
            last_emit: Mutex::new(None),
        });
        let worker = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("youtube-downloads".into())
            .spawn(move || worker.work())
            .expect("the download thread starts");
        Queue { shared, worker: Mutex::new(Some(worker)) }
    }

    /// Start working through the queue, once `root` can tell the music folder:
    /// before that, every waiting job would fail for want of one.
    pub fn open(&self) {
        self.shared.lock().opened = true;
        self.shared.wake.notify_all();
    }

    /// Start nothing more until opened again; a download under way finishes.
    pub fn close(&self) {
        self.shared.lock().opened = false;
    }

    pub fn jobs(&self) -> Vec<JobDto> {
        self.shared.lock().jobs.clone()
    }

    /// Queue `found` (from one search pick or one link), all with `album`. A
    /// video already in the list isn't added again.
    pub fn add(&self, found: Vec<Found>, album: Option<String>) -> Vec<JobDto> {
        let mut state = self.shared.lock();
        let mut added = Vec::new();
        for video in found {
            if let Some(existing) = state.jobs.iter().find(|j| j.video_id == video.id) {
                added.push(existing.clone());
                continue;
            }
            let job = Job {
                id: new_id(),
                stem: safe_name(&video.title, &video.id),
                folder: safe_folder(&video.channel),
                video_id: video.id,
                title: video.title,
                channel: video.channel,
                album: album.clone(),
                thumbnail: video.thumbnail,
                duration_s: video.duration_s,
                status: "queued".into(),
                audio: PartDto::waiting(),
                video: PartDto::waiting(),
                error: None,
                note: None,
            };
            added.push(job.clone());
            state.jobs.push(job);
        }
        self.shared.save(&state);
        self.shared.emit(&state, true);
        self.shared.wake.notify_all();
        added
    }

    /// Stop job `id`: a queued one at once, a running one as soon as yt-dlp stops.
    pub fn cancel(&self, id: &str) -> Result<(), String> {
        let mut state = self.shared.lock();
        let running = state.running.as_ref().filter(|(r, _)| r == id).map(|(_, flag)| Arc::clone(flag));
        let job = state.jobs.iter_mut().find(|j| j.id == id).ok_or("That download is gone")?;
        match job.status.as_str() {
            "queued" => job.status = "cancelled".into(),
            "running" => {
                if let Some(flag) = running {
                    flag.store(true, Ordering::SeqCst);
                }
                return Ok(());
            }
            _ => return Err("This download has already stopped".into()),
        }
        self.shared.save(&state);
        self.shared.emit(&state, true);
        Ok(())
    }

    /// Try job `id` again; partial files are resumed.
    pub fn retry(&self, id: &str) -> Result<(), String> {
        let mut state = self.shared.lock();
        let job = state.jobs.iter_mut().find(|j| j.id == id).ok_or("That download is gone")?;
        if !matches!(job.status.as_str(), "failed" | "cancelled" | "interrupted") {
            return Err("This download is already in the queue".into());
        }
        job.status = "queued".into();
        job.error = None;
        if job.audio.state != "done" {
            job.audio = PartDto::waiting();
        }
        job.video = PartDto::waiting();
        self.shared.save(&state);
        self.shared.emit(&state, true);
        self.shared.wake.notify_all();
        Ok(())
    }

    /// Remove finished, failed and cancelled downloads from the list; partial
    /// files of failed and cancelled ones are deleted. Returns what's left.
    pub fn clear_finished(&self) -> Vec<JobDto> {
        let root = (self.shared.root)();
        let mut state = self.shared.lock();
        state.jobs.retain(|job| {
            let clear = matches!(job.status.as_str(), "done" | "failed" | "cancelled");
            if clear && job.status != "done"
                && let Some(root) = &root
            {
                remove_partials(&root.join("YouTube").join(&job.folder), &job.stem);
            }
            !clear
        });
        self.shared.save(&state);
        self.shared.emit(&state, true);
        state.jobs.clone()
    }
}

impl Queue {
    /// Stop the worker (the app is closing): a running download is stopped,
    /// yt-dlp and its FFmpeg with it, and stays "running" in the file, so
    /// the next start shows it as interrupted. Waits for the worker.
    pub fn stop(&self) {
        {
            let mut state = self.shared.lock();
            state.stopping = true;
            if let Some((_, flag)) = &state.running {
                flag.store(true, Ordering::SeqCst);
            }
        }
        self.shared.wake.notify_all();
        let worker = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(worker) = worker {
            let _ = worker.join();
        }
    }
}

impl Drop for Queue {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Receiver};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use super::*;
    use crate::youtube::ytdlp::Found;

    /// What the fake downloader does for a video.
    #[derive(Clone)]
    enum Plan {
        Ok,
        AudioFails(&'static str),
        VideoFails(&'static str),
        /// Waits on the gate before finishing the audio (or until cancelled).
        Slow,
    }

    struct Fake {
        plans: Mutex<HashMap<String, Plan>>,
        gate: Mutex<Option<Receiver<()>>>,
        order: Mutex<Vec<String>>,
    }

    /// Knows the song or not; `gate` holds its answer back until opened.
    #[derive(Default)]
    struct FakeIdentifier {
        song: Mutex<Option<Song>>,
        gate: Mutex<Option<Receiver<()>>>,
    }

    impl Identifier for FakeIdentifier {
        fn identify(&self, _job: &Job) -> Option<Song> {
            if let Some(gate) = self.gate.lock().unwrap().take() {
                let _ = gate.recv_timeout(Duration::from_secs(10));
            }
            self.song.lock().unwrap().clone()
        }
    }

    fn opus_fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/fixtures/sine-440.opus")
    }

    impl Downloader for Fake {
        fn audio(&self, job: &Job, dir: &Path, cancel: &AtomicBool, on: &mut dyn FnMut(Progress)) -> Result<PathBuf, String> {
            self.order.lock().unwrap().push(job.video_id.clone());
            let plan = self.plans.lock().unwrap().get(&job.video_id).cloned().unwrap_or(Plan::Ok);
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join(format!("{}.opus.part", job.stem)), b"partial").unwrap();
            on(Progress { downloaded: 50, total: Some(100), eta_s: Some(1) });
            match plan {
                Plan::AudioFails(reason) => return Err(reason.into()),
                Plan::Slow => {
                    let gate = self.gate.lock().unwrap().take();
                    let started = Instant::now();
                    loop {
                        if cancel.load(Ordering::SeqCst) {
                            return Err(crate::youtube::ytdlp::CANCELLED.into());
                        }
                        if gate.as_ref().is_some_and(|g| g.try_recv().is_ok()) || started.elapsed() > Duration::from_secs(10) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
                _ => {}
            }
            fs::remove_file(dir.join(format!("{}.opus.part", job.stem))).unwrap();
            let audio = dir.join(format!("{}.opus", job.stem));
            fs::copy(opus_fixture(), &audio).unwrap();
            fs::write(dir.join(format!("{}.jpg", job.stem)), music_core::testutil::jpeg(8, 8, [200, 0, 0])).unwrap();
            Ok(audio)
        }

        fn video(&self, job: &Job, dir: &Path, _cancel: &AtomicBool, on: &mut dyn FnMut(Progress)) -> Result<PathBuf, String> {
            let plan = self.plans.lock().unwrap().get(&job.video_id).cloned().unwrap_or(Plan::Ok);
            on(Progress { downloaded: 10, total: Some(20), eta_s: None });
            if let Plan::VideoFails(reason) = plan {
                return Err(reason.into());
            }
            let video = dir.join(format!("{}.video.webm", job.stem));
            fs::write(&video, b"webm").unwrap();
            Ok(video)
        }
    }

    #[derive(Default)]
    struct Heard {
        updates: Mutex<usize>,
        rescans: Mutex<usize>,
    }

    impl JobsNotify for Heard {
        fn jobs(&self, _jobs: Vec<JobDto>) {
            *self.updates.lock().unwrap() += 1;
        }
        fn finished(&self) {
            *self.rescans.lock().unwrap() += 1;
        }
    }

    struct Setup {
        _dir: tempfile::TempDir,
        music: PathBuf,
        state: PathBuf,
        fake: Arc<Fake>,
        identifier: Arc<FakeIdentifier>,
        heard: Arc<Heard>,
    }

    fn setup(plans: &[(&str, Plan)]) -> (Setup, Option<mpsc::Sender<()>>) {
        let dir = tempfile::tempdir().unwrap();
        let (open, gate) = mpsc::channel();
        let fake = Arc::new(Fake {
            plans: Mutex::new(plans.iter().map(|(id, plan)| (id.to_string(), plan.clone())).collect()),
            gate: Mutex::new(Some(gate)),
            order: Mutex::new(Vec::new()),
        });
        let setup = Setup {
            music: dir.path().join("music"),
            state: dir.path().join("config/youtube/jobs.json"),
            _dir: dir,
            fake,
            identifier: Arc::new(FakeIdentifier::default()),
            heard: Arc::new(Heard::default()),
        };
        (setup, Some(open))
    }

    fn start(s: &Setup) -> Queue {
        let music = s.music.clone();
        let queue = Queue::start(
            s.state.clone(),
            Box::new(move || Some(music.clone())),
            Arc::clone(&s.fake) as Arc<dyn Downloader>,
            Arc::clone(&s.identifier) as Arc<dyn Identifier>,
            Arc::clone(&s.heard) as Arc<dyn JobsNotify>,
        );
        queue.open();
        queue
    }

    fn found(id: &str, title: &str) -> Found {
        Found { id: id.into(), title: title.into(), channel: "Yorushika - Topic".into(), duration_s: Some(200), thumbnail: None }
    }

    fn until(queue: &Queue, what: impl Fn(&[JobDto]) -> bool) -> Vec<JobDto> {
        let started = Instant::now();
        loop {
            let jobs = queue.jobs();
            if what(&jobs) {
                return jobs;
            }
            assert!(started.elapsed() < Duration::from_secs(10), "timed out: {jobs:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn status_of<'a>(jobs: &'a [JobDto], id: &str) -> &'a str {
        jobs.iter().find(|j| j.video_id == id).map(|j| j.status.as_str()).unwrap_or("none")
    }

    #[test]
    fn jobs_run_one_at_a_time_in_order() {
        let (s, _) = setup(&[]);
        let queue = start(&s);
        queue.add(vec![found("aaaaaaaaaaa", "One"), found("bbbbbbbbbbb", "Two"), found("ccccccccccc", "Three")], None);
        until(&queue, |jobs| jobs.iter().all(|j| j.status == "done"));
        assert_eq!(*s.fake.order.lock().unwrap(), ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc"]);
    }

    #[test]
    fn audio_then_video_then_tags() {
        let (s, _) = setup(&[]);
        let queue = start(&s);
        queue.add(vec![found("aaaaaaaaaaa", "Yorushika - Haru (MV)")], Some("Plagiarism".into()));
        let jobs = until(&queue, |jobs| status_of(jobs, "aaaaaaaaaaa") == "done");
        assert_eq!((jobs[0].audio.state.as_str(), jobs[0].video.state.as_str()), ("done", "done"));
        let folder = s.music.join("YouTube").join("Yorushika - Topic");
        let audio = folder.join("Yorushika - Haru (MV) [aaaaaaaaaaa].opus");
        assert!(folder.join("Yorushika - Haru (MV) [aaaaaaaaaaa].video.webm").is_file());
        assert!(!folder.join("Yorushika - Haru (MV) [aaaaaaaaaaa].jpg").exists());
        let meta = music_core::read_meta(&audio);
        assert_eq!((meta.title.as_str(), meta.artist.as_deref(), meta.album.as_deref()), ("Haru (MV)", Some("Yorushika"), Some("Plagiarism")));
        assert!(music_core::find_cover(&audio).is_some());
        assert!(*s.heard.rescans.lock().unwrap() >= 1);
        assert!(*s.heard.updates.lock().unwrap() >= 3);
    }

    #[test]
    fn a_song_gemini_knows_names_the_file_keeping_its_album() {
        let (s, _) = setup(&[]);
        *s.identifier.song.lock().unwrap() = Some(Song { title: "晴る".into(), artist: "ヨルシカ".into() });
        let queue = start(&s);
        queue.add(vec![found("aaaaaaaaaaa", "Yorushika - Haru (MV)")], Some("Plagiarism".into()));
        until(&queue, |jobs| status_of(jobs, "aaaaaaaaaaa") == "done");
        let audio = s.music.join("YouTube/Yorushika - Topic/Yorushika - Haru (MV) [aaaaaaaaaaa].opus");
        let meta = music_core::read_meta(&audio);
        assert_eq!((meta.title.as_str(), meta.artist.as_deref(), meta.album.as_deref()), ("晴る", Some("ヨルシカ"), Some("Plagiarism")));
    }

    #[test]
    fn the_audio_downloads_while_gemini_is_asked_and_waits_for_its_answer() {
        let (s, _) = setup(&[]);
        let (answer, gate) = mpsc::channel();
        *s.identifier.gate.lock().unwrap() = Some(gate);
        *s.identifier.song.lock().unwrap() = Some(Song { title: "晴る".into(), artist: "ヨルシカ".into() });
        let queue = start(&s);
        queue.add(vec![found("aaaaaaaaaaa", "Yorushika - Haru (MV)")], None);
        let audio = s.music.join("YouTube/Yorushika - Topic/Yorushika - Haru (MV) [aaaaaaaaaaa].opus");
        // The download finishes though Gemini hasn't answered...
        let deadline = Instant::now() + Duration::from_secs(5);
        while !audio.is_file() {
            assert!(Instant::now() < deadline, "the audio waited for Gemini");
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(status_of(&queue.jobs(), "aaaaaaaaaaa"), "running");
        // ...and the tags use its answer when it comes.
        answer.send(()).unwrap();
        until(&queue, |jobs| status_of(jobs, "aaaaaaaaaaa") == "done");
        assert_eq!(music_core::read_meta(&audio).title, "晴る");
    }

    #[test]
    fn nothing_runs_until_the_queue_is_opened() {
        let (s, _) = setup(&[]);
        let queue = Queue::start(
            s.state.clone(),
            // A job that started now would fail with no music folder.
            Box::new(|| None),
            Arc::clone(&s.fake) as Arc<dyn Downloader>,
            Arc::clone(&s.identifier) as Arc<dyn Identifier>,
            Arc::clone(&s.heard) as Arc<dyn JobsNotify>,
        );
        queue.add(vec![found("aaaaaaaaaaa", "Haru")], None);
        thread::sleep(Duration::from_millis(100));
        assert_eq!(status_of(&queue.jobs(), "aaaaaaaaaaa"), "queued");
        queue.open();
        until(&queue, |jobs| status_of(jobs, "aaaaaaaaaaa") == "failed");
    }

    #[test]
    fn a_closed_queue_keeps_its_songs_waiting_until_it_opens_again() {
        let (s, _) = setup(&[]);
        let queue = Queue::start(
            s.state.clone(),
            // A job that started now would fail with no music folder.
            Box::new(|| None),
            Arc::clone(&s.fake) as Arc<dyn Downloader>,
            Arc::clone(&s.identifier) as Arc<dyn Identifier>,
            Arc::clone(&s.heard) as Arc<dyn JobsNotify>,
        );
        queue.open();
        queue.close();
        queue.add(vec![found("aaaaaaaaaaa", "Haru")], None);
        thread::sleep(Duration::from_millis(100));
        assert_eq!(status_of(&queue.jobs(), "aaaaaaaaaaa"), "queued");
        queue.open();
        until(&queue, |jobs| status_of(jobs, "aaaaaaaaaaa") == "failed");
    }

    #[test]
    fn video_failure_keeps_the_song() {
        let (s, _) = setup(&[("aaaaaaaaaaa", Plan::VideoFails("Requested format is not available"))]);
        let queue = start(&s);
        queue.add(vec![found("aaaaaaaaaaa", "Haru")], None);
        let jobs = until(&queue, |jobs| status_of(jobs, "aaaaaaaaaaa") == "done");
        assert_eq!(jobs[0].video.state, "failed");
        assert_eq!(jobs[0].note.as_deref(), Some("No video: Requested format is not available"));
        assert!(s.music.join("YouTube/Yorushika - Topic/Haru [aaaaaaaaaaa].opus").is_file());
    }

    #[test]
    fn a_failed_audio_fails_the_job() {
        let (s, _) = setup(&[("aaaaaaaaaaa", Plan::AudioFails("Private video"))]);
        let queue = start(&s);
        queue.add(vec![found("aaaaaaaaaaa", "Haru")], None);
        let jobs = until(&queue, |jobs| status_of(jobs, "aaaaaaaaaaa") == "failed");
        assert_eq!(jobs[0].error.as_deref(), Some("Private video"));
        assert_eq!(jobs[0].video.state, "waiting");
    }

    #[test]
    fn cancel_stops_the_running_job() {
        let (s, _gate) = setup(&[("aaaaaaaaaaa", Plan::Slow)]);
        let queue = start(&s);
        let added = queue.add(vec![found("aaaaaaaaaaa", "Haru"), found("bbbbbbbbbbb", "Next")], None);
        until(&queue, |jobs| status_of(jobs, "aaaaaaaaaaa") == "running");
        queue.cancel(&added[0].id).unwrap();
        let jobs = until(&queue, |jobs| status_of(jobs, "aaaaaaaaaaa") == "cancelled" && status_of(jobs, "bbbbbbbbbbb") == "done");
        assert!(jobs.iter().any(|j| j.video_id == "aaaaaaaaaaa"));
        // Cancelling a queued job works too, and a finished one can't be.
        assert!(queue.cancel(&added[1].id).is_err());
    }

    #[test]
    fn clear_finished_removes_done_failed_cancelled() {
        let (s, _gate) = setup(&[("bbbbbbbbbbb", Plan::AudioFails("Private video")), ("ccccccccccc", Plan::Slow)]);
        let queue = start(&s);
        let added = queue.add(vec![found("aaaaaaaaaaa", "One"), found("bbbbbbbbbbb", "Two"), found("ccccccccccc", "Three")], None);
        until(&queue, |jobs| status_of(jobs, "ccccccccccc") == "running");
        queue.cancel(&added[2].id).unwrap();
        until(&queue, |jobs| status_of(jobs, "ccccccccccc") == "cancelled");
        let partial = s.music.join("YouTube/Yorushika - Topic/Three [ccccccccccc].opus.part");
        assert!(partial.is_file());
        assert!(queue.clear_finished().is_empty());
        assert!(!partial.exists());
        // The finished song stays in the library folder.
        assert!(s.music.join("YouTube/Yorushika - Topic/One [aaaaaaaaaaa].opus").is_file());
    }

    #[test]
    fn running_jobs_become_interrupted_on_restart_and_try_again_resumes() {
        let (s, _gate) = setup(&[("aaaaaaaaaaa", Plan::Slow)]);
        let queue = start(&s);
        let added = queue.add(vec![found("aaaaaaaaaaa", "Haru")], None);
        until(&queue, |jobs| status_of(jobs, "aaaaaaaaaaa") == "running");
        // As if the app closed: a new queue reads the same file.
        drop(queue);
        s.fake.plans.lock().unwrap().insert("aaaaaaaaaaa".into(), Plan::Ok);
        let again = start(&s);
        assert_eq!(status_of(&again.jobs(), "aaaaaaaaaaa"), "interrupted");
        again.retry(&added[0].id).unwrap();
        until(&again, |jobs| status_of(jobs, "aaaaaaaaaaa") == "done");
    }

    #[test]
    fn stopping_the_queue_ends_the_running_download() {
        // The app closing: yt-dlp mustn't go on downloading with no window.
        let (s, _gate) = setup(&[("aaaaaaaaaaa", Plan::Slow)]);
        let queue = start(&s);
        queue.add(vec![found("aaaaaaaaaaa", "Haru")], None);
        until(&queue, |jobs| status_of(jobs, "aaaaaaaaaaa") == "running");
        let started = Instant::now();
        queue.stop();
        assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
        // The download really stopped: its partial file is left, not finished.
        assert!(s.music.join("YouTube/Yorushika - Topic/Haru [aaaaaaaaaaa].opus.part").is_file());
        assert!(!s.music.join("YouTube/Yorushika - Topic/Haru [aaaaaaaaaaa].opus").exists());
        let saved: serde_json::Value = serde_json::from_slice(&fs::read(&s.state).unwrap()).unwrap();
        assert_eq!(saved["jobs"][0]["status"], "running", "shown as interrupted next start");
    }

    #[test]
    fn the_same_video_twice_is_one_job() {
        let (s, _gate) = setup(&[("aaaaaaaaaaa", Plan::Slow)]);
        let queue = start(&s);
        let first = queue.add(vec![found("aaaaaaaaaaa", "Haru")], None);
        let second = queue.add(vec![found("aaaaaaaaaaa", "Haru")], None);
        assert_eq!(first[0].id, second[0].id);
        assert_eq!(queue.jobs().len(), 1);
    }

    #[test]
    fn a_damaged_jobs_file_is_set_aside() {
        let (s, _) = setup(&[]);
        fs::create_dir_all(s.state.parent().unwrap()).unwrap();
        fs::write(&s.state, b"{not json").unwrap();
        let queue = start(&s);
        assert!(queue.jobs().is_empty());
        assert!(s.state.with_extension("json.bad").is_file());
        queue.add(vec![found("aaaaaaaaaaa", "Haru")], None);
        until(&queue, |jobs| status_of(jobs, "aaaaaaaaaaa") == "done");
        let saved: serde_json::Value = serde_json::from_slice(&fs::read(&s.state).unwrap()).unwrap();
        assert_eq!(saved["jobs"][0]["videoId"], "aaaaaaaaaaa");
        assert!(!s.state.with_extension("json.tmp").exists());
    }

    #[test]
    fn a_full_disk_fails_the_job_and_removes_partials() {
        let (s, _) = setup(&[("aaaaaaaaaaa", Plan::AudioFails("[Errno 28] No space left on device"))]);
        let queue = start(&s);
        queue.add(vec![found("aaaaaaaaaaa", "Haru")], None);
        let jobs = until(&queue, |jobs| status_of(jobs, "aaaaaaaaaaa") == "failed");
        assert_eq!(jobs[0].error.as_deref(), Some("[Errno 28] No space left on device"));
        assert!(!s.music.join("YouTube/Yorushika - Topic/Haru [aaaaaaaaaaa].opus.part").exists());
    }

    #[test]
    fn youtube_ids_are_read_from_file_names() {
        assert_eq!(youtube_id(Path::new("x/Haru [aaaaaaaaaaa].opus")).as_deref(), Some("aaaaaaaaaaa"));
        assert_eq!(youtube_id(Path::new("x/Haru [short].opus")), None);
        assert_eq!(youtube_id(Path::new("x/Haru.mp3")), None);
        assert_eq!(youtube_id(Path::new("x/Haru [aaaaaaaaaaa].video.mp4")).as_deref(), Some("aaaaaaaaaaa"));
    }
}
