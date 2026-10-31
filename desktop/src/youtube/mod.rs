//! The YouTube tab: the download tools, running yt-dlp, and the download queue.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Condvar, Mutex};
use std::time::SystemTime;

use serde::Serialize;

pub mod identify;
pub mod jobs;
pub mod naming;
pub mod signin;
pub mod tools;
pub mod ytdlp;

use identify::Gemini;
use jobs::{Downloader, Job, JobsNotify, Progress, Queue};
use signin::SignIn;
use tools::{Sources, Tools};
use ytdlp::Event;

/// A command for one of the tools, without a console window flashing up
/// (the app is a windowed program).
pub fn command(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Where the tools stand, for the window: "missing" | "downloading" | "ready" | "failed".
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ToolsDto {
    pub state: String,
    /// 0–1 while downloading.
    pub progress: f64,
    pub error: Option<String>,
}

/// What the tools manager tells the window.
pub trait ToolsNotify: Send + Sync {
    fn tools(&self, status: ToolsDto);
}

/// Gets the tools once, for everyone who needs them.
pub struct ToolsManager {
    dir: PathBuf,
    sources: Sources,
    status: Mutex<(ToolsDto, Option<Tools>)>,
    ready: Condvar,
    notify: Arc<dyn ToolsNotify>,
}

impl ToolsManager {
    pub fn new(dir: PathBuf, sources: Sources, notify: Arc<dyn ToolsNotify>) -> Arc<Self> {
        let status = ToolsDto { state: "missing".into(), progress: 0.0, error: None };
        Arc::new(ToolsManager { dir, sources, status: Mutex::new((status, None)), ready: Condvar::new(), notify })
    }

    pub fn status(&self) -> ToolsDto {
        self.status.lock().unwrap_or_else(|e| e.into_inner()).0.clone()
    }

    /// Get the tools in the background unless they're ready or on their way.
    pub fn prepare(self: &Arc<Self>) {
        let state = self.status().state;
        if state == "missing" || state == "failed" {
            let me = Arc::clone(self);
            std::thread::spawn(move || {
                let _ = me.get();
            });
        }
    }

    fn set(&self, status: ToolsDto, tools: Option<Tools>) {
        let mut current = self.status.lock().unwrap_or_else(|e| e.into_inner());
        *current = (status.clone(), tools);
        drop(current);
        self.ready.notify_all();
        self.notify.tools(status);
    }

    /// The tools, downloading them first if needed (waiting when another
    /// caller is already doing it).
    pub fn get(&self) -> Result<Tools, String> {
        {
            let mut current = self.status.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                match current.0.state.as_str() {
                    "ready" => return Ok(current.1.clone().expect("ready means present")),
                    "downloading" => current = self.ready.wait(current).unwrap_or_else(|e| e.into_inner()),
                    _ => break,
                }
            }
            current.0 = ToolsDto { state: "downloading".into(), progress: 0.0, error: None };
        }
        self.notify.tools(self.status());
        let mut last = -1i64;
        let result = tools::ensure_tools(&self.dir, &self.sources, std::env::var_os("PATH"), &mut |done, total| {
            let percent = (done * 100).checked_div(total).unwrap_or(0) as i64;
            if percent != last {
                last = percent;
                self.notify.tools(ToolsDto { state: "downloading".into(), progress: percent as f64 / 100.0, error: None });
            }
        });
        match result {
            Ok(tools) => {
                self.set(ToolsDto { state: "ready".into(), progress: 1.0, error: None }, Some(tools.clone()));
                Ok(tools)
            }
            Err(error) => {
                self.set(ToolsDto { state: "failed".into(), progress: 0.0, error: Some(error.clone()) }, None);
                Err(error)
            }
        }
    }

    /// The tools, with yt-dlp brought up to date at most once a day.
    fn for_download(&self) -> Result<Tools, String> {
        let tools = self.get()?;
        if let Err(e) = tools::update_ytdlp(&tools, &self.dir.join("yt-dlp.updated"), SystemTime::now()) {
            eprintln!("youtube: {e}");
        }
        Ok(tools)
    }
}

/// The real downloader: yt-dlp.
struct YtDlp {
    tools: Arc<ToolsManager>,
    sign_in: Arc<SignIn>,
}

impl YtDlp {
    fn run(
        &self,
        id: &str,
        make: impl Fn(&Tools) -> Command,
        cancel: &AtomicBool,
        on: &mut dyn FnMut(Progress),
        wanted: impl Fn(&Path) -> bool,
    ) -> Result<PathBuf, String> {
        let tools = self.tools.for_download()?;
        let mut file = None;
        self.sign_in.attempt(&tools, &ytdlp::watch_url(id), |tools| {
            ytdlp::run(make(tools), cancel, &mut |event| match event {
                Event::Progress { downloaded, total, eta, .. } => on(Progress { downloaded, total, eta_s: eta }),
                Event::File(path) if wanted(&path) => file = Some(path),
                _ => {}
            })
        })?;
        file.ok_or_else(|| "yt-dlp didn't save a file".to_string())
    }
}

/// Whether `path` is a video download (`<stem>.video.<ext>`).
fn is_video_file(path: &Path) -> bool {
    path.file_stem().is_some_and(|s| s.to_string_lossy().ends_with(".video"))
}

impl Downloader for YtDlp {
    fn audio(&self, job: &Job, dir: &Path, cancel: &AtomicBool, on: &mut dyn FnMut(Progress)) -> Result<PathBuf, String> {
        self.run(&job.video_id, |tools| ytdlp::audio_command(tools, &job.video_id, dir, &job.stem), cancel, on, |p| !is_video_file(p))
    }

    fn video(&self, job: &Job, dir: &Path, cancel: &AtomicBool, on: &mut dyn FnMut(Progress)) -> Result<PathBuf, String> {
        self.run(&job.video_id, |tools| ytdlp::video_command(tools, &job.video_id, dir, &job.stem), cancel, on, is_video_file)
    }
}

/// The YouTube tab's backend: its tools and its download queue.
pub struct YouTube {
    pub tools: Arc<ToolsManager>,
    pub queue: Queue,
    pub sign_in: Arc<SignIn>,
}

impl YouTube {
    /// Tools in `tools_dir`, the queue in `jobs_file`, downloads under `root()`.
    pub fn start(
        tools_dir: PathBuf,
        sources: Sources,
        jobs_file: PathBuf,
        root: Box<dyn Fn() -> Option<PathBuf> + Send + Sync>,
        tools_notify: Arc<dyn ToolsNotify>,
        jobs_notify: Arc<dyn JobsNotify>,
        gemini_key: Box<dyn Fn() -> Option<String> + Send + Sync>,
    ) -> Self {
        let tools = ToolsManager::new(tools_dir, sources, tools_notify);
        let sign_in = Arc::new(SignIn::system());
        let downloader = Arc::new(YtDlp { tools: Arc::clone(&tools), sign_in: Arc::clone(&sign_in) });
        let identifier = Arc::new(Gemini::official(gemini_key));
        YouTube { queue: Queue::start(jobs_file, root, downloader, identifier, jobs_notify), tools, sign_in }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Heard(Mutex<Vec<String>>);

    impl ToolsNotify for Heard {
        fn tools(&self, status: ToolsDto) {
            self.0.lock().unwrap().push(status.state);
        }
    }

    #[test]
    fn unreachable_tools_fail_and_can_be_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        let nowhere = "http://127.0.0.1:9/x".to_string();
        let sources = Sources {
            build: Some(tools::WINDOWS),
            ytdlp_url: nowhere.clone(),
            ytdlp_sums_url: nowhere.clone(),
            ffmpeg_release_url: nowhere.clone(),
            deno_zip_url: nowhere.clone(),
            deno_sums_url: nowhere,
        };
        let heard = Arc::new(Heard::default());
        let manager = ToolsManager::new(dir.path().join("tools"), sources, Arc::clone(&heard) as Arc<dyn ToolsNotify>);
        assert_eq!(manager.status().state, "missing");
        let error = manager.get().unwrap_err();
        assert!(error.starts_with("Couldn't download the YouTube tools"), "{error}");
        assert_eq!(manager.status().state, "failed");
        assert_eq!(manager.status().error.as_deref(), Some(error.as_str()));
        // Tried again on the next ask.
        assert!(manager.get().is_err());
        let states = heard.0.lock().unwrap().clone();
        assert_eq!(states.iter().filter(|s| *s == "downloading").count(), 2, "{states:?}");
    }

    #[test]
    fn only_video_files_count_as_videos() {
        assert!(is_video_file(Path::new("a [x].video.webm")));
        assert!(!is_video_file(Path::new("a [x].opus")));
    }
}
