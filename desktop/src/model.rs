//! The cutout model: downloaded once into the app's cache folder and checked
//! against its pinned size and SHA-256 before use. The model is SkyTNT's
//! anime-segmentation ISNet (Hugging Face `skytnt/anime-seg`, Apache-2.0).

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use sha2::{Digest, Sha256};

/// Pinned to a commit: an update on `main` would fail the checksum below for good.
pub const MODEL_URL: &str =
    "https://huggingface.co/skytnt/anime-seg/resolve/493cb60893f47441b26ec4fb9a306bce9e342982/isnetis.onnx";
/// Pinned 2026-10-21 from the downloaded file.
pub const MODEL_SIZE: u64 = 176_069_933;
pub const MODEL_SHA256: &str = "f15622d853e8260172812b657053460e20806f04b9e05147d49af7bed31a6e99";

const FILE: &str = "isnetis.onnx";

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `file` is the model: the right size and SHA-256.
fn valid(file: &Path, size: u64, sha256: &str) -> bool {
    if fs::metadata(file).map(|m| m.len()).ok() != Some(size) {
        return false;
    }
    let Ok(mut reader) = File::open(file) else { return false };
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buffer[..n]),
            Err(_) => return false,
        }
    }
    hex(&hasher.finalize()) == sha256
}

/// The model's file in `dir`, downloading it from `url` first when it isn't
/// there (or isn't right). `progress(done, total)` follows the download. The
/// download goes to a `.part` file and only becomes the model once its size
/// and SHA-256 match.
pub fn ensure_model(
    dir: &Path,
    url: &str,
    size: u64,
    sha256: &str,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<PathBuf, String> {
    ensure_model_within(dir, url, size, sha256, progress, DOWNLOAD_BUDGET)
}

/// The file `name` in `dir`, downloaded from `url` first as `ensure_model`
/// does; `what` names it in messages ("the timing models").
pub fn ensure_file(
    dir: &Path,
    name: &str,
    what: &str,
    url: &str,
    size: u64,
    sha256: &str,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<PathBuf, String> {
    download(dir, name, what, url, size, sha256, progress, DOWNLOAD_BUDGET)
}

/// How long the whole download may take (176 MB at about 1 Mbit/s), so a
/// stalled connection ends in an error instead of waiting for ever. ureq has
/// no per-read timeout, only one for the whole body.
const DOWNLOAD_BUDGET: Duration = Duration::from_secs(30 * 60);

fn ensure_model_within(
    dir: &Path,
    url: &str,
    size: u64,
    sha256: &str,
    progress: &mut dyn FnMut(u64, u64),
    budget: Duration,
) -> Result<PathBuf, String> {
    download(dir, FILE, "the cutout model", url, size, sha256, progress, budget)
}

#[allow(clippy::too_many_arguments)]
fn download(
    dir: &Path,
    name: &str,
    what: &str,
    url: &str,
    size: u64,
    sha256: &str,
    progress: &mut dyn FnMut(u64, u64),
    budget: Duration,
) -> Result<PathBuf, String> {
    let file = dir.join(name);
    if valid(&file, size, sha256) {
        return Ok(file);
    }
    let failed = |e: &dyn std::fmt::Display| format!("Couldn't download {what}: {e}");
    fs::create_dir_all(dir).map_err(|e| failed(&e))?;
    let part = dir.join(format!("{name}.part"));
    let _ = fs::remove_file(&part);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_recv_body(Some(budget))
        .build()
        .into();
    let response = agent.get(url).call().map_err(|e| failed(&e))?;
    let mut reader = response.into_body().into_reader();
    let mut out = File::create(&part).map_err(|e| failed(&e))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 16];
    let mut done = 0u64;
    let copied: io::Result<()> = (|| {
        loop {
            let n = reader.read(&mut buffer)?;
            if n == 0 {
                return out.flush();
            }
            out.write_all(&buffer[..n])?;
            hasher.update(&buffer[..n]);
            done += n as u64;
            progress(done, size);
        }
    })();
    drop(out);
    if let Err(e) = copied {
        let _ = fs::remove_file(&part);
        return Err(failed(&e));
    }
    if done != size || hex(&hasher.finalize()) != sha256 {
        let _ = fs::remove_file(&part);
        let mut what = what.to_string();
        if let Some(first) = what.get(..1) {
            what.replace_range(..1, &first.to_uppercase());
        }
        return Err(format!("{what} didn't download correctly"));
    }
    fs::rename(&part, &file).map_err(|e| failed(&e))?;
    Ok(file)
}

/// The ONNX Runtime environment every model runs in: a process may have only
/// one, and it can't be made again once a model has let go of it, so it's kept
/// for the whole run. Nothing about the person's pictures or music leaves
/// the PC: no telemetry.
pub fn onnx() -> Result<ort::environment::Environment, String> {
    static ENVIRONMENT: OnceLock<ort::environment::Environment> = OnceLock::new();
    static STARTING: Mutex<()> = Mutex::new(());
    let _one_at_a_time = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(environment) = ENVIRONMENT.get() {
        return Ok(environment.clone());
    }
    let environment = ort::init().with_name("music-player").with_telemetry(false).build().map_err(|e| e.to_string())?;
    Ok(ENVIRONMENT.get_or_init(|| environment).clone())
}

/// Runs the calling thread below normal priority, so that long work in the
/// background (timing lyrics) doesn't get in the way of playing music.
pub fn lower_this_thread() {
    #[cfg(windows)]
    // SAFETY: the pseudo-handle of the current thread, valid for the call.
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

/// ONNX Runtime's worker threads for a session, below normal priority.
pub struct LowPriority;

impl ort::environment::ThreadManager for LowPriority {
    type Thread = std::thread::JoinHandle<()>;

    fn create(&self, work: impl FnOnce() + Send + 'static) -> ort::Result<Self::Thread> {
        std::thread::Builder::new()
            .name("model-worker".into())
            .spawn(move || {
                lower_this_thread();
                work();
            })
            .map_err(|e| ort::Error::new(e.to_string()))
    }

    fn join(thread: Self::Thread) -> ort::Result<()> {
        let _ = thread.join();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use sha2::{Digest, Sha256};

    use super::*;

    const BODY: &[u8] = b"pretend this is an onnx model";

    fn sha(bytes: &[u8]) -> String {
        Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
    }

    /// A one-file web server; returns its URL and how many requests it answered.
    fn serve(body: &'static [u8]) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/isnetis.onnx", listener.local_addr().unwrap());
        let count = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&count);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request);
                seen.fetch_add(1, Ordering::SeqCst);
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body);
            }
        });
        (url, count)
    }

    #[test]
    fn downloads_verifies_and_renames() {
        let dir = tempfile::tempdir().unwrap();
        let (url, _) = serve(BODY);
        let mut seen = 0;
        let file = ensure_model(dir.path(), &url, BODY.len() as u64, &sha(BODY), &mut |done, _| seen = done).unwrap();
        assert_eq!(fs::read(&file).unwrap(), BODY);
        assert_eq!(seen, BODY.len() as u64);
        assert!(!dir.path().join("isnetis.onnx.part").exists());
    }

    #[test]
    fn a_wrong_checksum_deletes_the_part() {
        let dir = tempfile::tempdir().unwrap();
        let (url, _) = serve(BODY);
        let wrong = "0".repeat(64);
        let error = ensure_model(dir.path(), &url, BODY.len() as u64, &wrong, &mut |_, _| {}).unwrap_err();
        assert_eq!(error, "The cutout model didn't download correctly");
        assert!(!dir.path().join("isnetis.onnx.part").exists());
        assert!(!dir.path().join("isnetis.onnx").exists());
    }

    #[test]
    fn a_valid_file_is_not_downloaded_again() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("isnetis.onnx"), BODY).unwrap();
        let (url, count) = serve(BODY);
        ensure_model(dir.path(), &url, BODY.len() as u64, &sha(BODY), &mut |_, _| {}).unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn the_model_url_is_pinned_to_a_commit() {
        // An update to the file on `main` would fail the pinned checksum for good.
        let commit = MODEL_URL.split("/resolve/").nth(1).and_then(|rest| rest.split('/').next()).unwrap();
        assert_eq!(commit.len(), 40, "{MODEL_URL}");
        assert!(commit.chars().all(|c| c.is_ascii_hexdigit()), "{MODEL_URL}");
    }

    #[test]
    fn a_stalled_download_gives_up() {
        let dir = tempfile::tempdir().unwrap();
        // Headers and half the body, then nothing (the connection stays open).
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/isnetis.onnx", listener.local_addr().unwrap());
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 2048];
            let _ = stream.read(&mut request);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", BODY.len());
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&BODY[..10]);
            thread::sleep(std::time::Duration::from_secs(20));
        });
        let started = std::time::Instant::now();
        let error = ensure_model_within(
            dir.path(),
            &url,
            BODY.len() as u64,
            &sha(BODY),
            &mut |_, _| {},
            Duration::from_millis(500),
        )
        .unwrap_err();
        assert!(error.starts_with("Couldn't download the cutout model"), "{error}");
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
        assert!(!dir.path().join("isnetis.onnx.part").exists());
    }

    #[test]
    fn a_leftover_part_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("isnetis.onnx.part"), b"half a file").unwrap();
        let (url, _) = serve(BODY);
        let file = ensure_model(dir.path(), &url, BODY.len() as u64, &sha(BODY), &mut |_, _| {}).unwrap();
        assert_eq!(fs::read(file).unwrap(), BODY);
    }

    #[test]
    fn any_file_downloads_under_its_own_name_and_errors() {
        let dir = tempfile::tempdir().unwrap();
        let (url, _) = serve(BODY);
        let file = ensure_file(dir.path(), "mms.onnx", "the timing models", &url, BODY.len() as u64, &sha(BODY), &mut |_, _| {}).unwrap();
        assert_eq!(file, dir.path().join("mms.onnx"));
        assert_eq!(fs::read(&file).unwrap(), BODY);
        let (url, _) = serve(BODY);
        let error = ensure_file(dir.path(), "x.onnx", "the timing models", &url, BODY.len() as u64, &sha(b"other"), &mut |_, _| {});
        assert_eq!(error, Err("The timing models didn't download correctly".into()));
    }

    #[test]
    fn every_model_shares_one_runtime_environment() {
        // ONNX Runtime allows one environment per process: the cutout and the
        // timing models must all be able to start, in any order.
        let first = onnx().unwrap();
        let second = onnx().unwrap();
        drop(first);
        assert!(onnx().is_ok(), "still there after a model let go of it");
        drop(second);
    }
}
