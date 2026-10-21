//! The YouTube tools, downloaded on first use into the app's cache folder:
//! yt-dlp (kept up to date), FFmpeg (for remuxing and thumbnails), and Deno
//! only when Node.js isn't installed (YouTube's JavaScript checks). Each
//! download goes to a `.part` file and only takes its place once its
//! published SHA-256 matches.
#![allow(dead_code)] // TEMP: the download queue (Task 5) uses these

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use super::command;

/// Where the tools are.
#[derive(Clone, Debug)]
pub struct Tools {
    pub ytdlp: PathBuf,
    /// The folder holding `ffmpeg` and `ffprobe` (yt-dlp's `--ffmpeg-location`).
    pub ffmpeg_dir: PathBuf,
    /// The JavaScript runtime for YouTube's checks: ("node" | "deno", its path).
    pub js_runtime: Option<(String, PathBuf)>,
}

/// Where the tools come from.
pub struct Sources {
    pub ytdlp_url: String,
    pub ytdlp_sums_url: String,
    /// BtbN's FFmpeg "latest" release, as GitHub's API lists it.
    pub ffmpeg_release_url: String,
    pub deno_zip_url: String,
    pub deno_sums_url: String,
}

impl Sources {
    pub fn official() -> Self {
        Sources {
            ytdlp_url: "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe".into(),
            ytdlp_sums_url: "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS".into(),
            ffmpeg_release_url: "https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/tags/latest".into(),
            deno_zip_url: "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip"
                .into(),
            deno_sums_url:
                "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip.sha256sum"
                    .into(),
        }
    }
}

const YTDLP: &str = "yt-dlp.exe";
/// The FFmpeg build: a release line (not nightly), LGPL, with shared libraries
/// (the smallest download, ~80 MB): `ffmpeg-n<version>-latest-win64-lgpl-shared-<version>.zip`.
const FFMPEG_PREFIX: &str = "ffmpeg-n";
const FFMPEG_MIDDLE: &str = "-latest-win64-lgpl-shared-";
/// Rough sizes, so one percentage can cover all the downloads.
const ESTIMATES: [u64; 3] = [18_000_000, 80_000_000, 43_000_000];

fn failed(error: impl std::fmt::Display) -> String {
    format!("Couldn't download the YouTube tools: {error}")
}

/// `name` on the PATH given (`node.exe` on Windows).
fn on_path(path_env: Option<&OsString>, name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    std::env::split_paths(path_env?).map(|dir| dir.join(&file)).find(|candidate| candidate.is_file())
}

/// The SHA-256 a sums file gives for `name`: on the line naming it, or the
/// only one in a single-file sums file. Lowercase hex.
pub fn sum_for(text: &str, name: &str) -> Option<String> {
    let hex = |token: &str| {
        let token = token.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        (token.len() == 64 && token.chars().all(|c| c.is_ascii_hexdigit())).then(|| token.to_ascii_lowercase())
    };
    let names = |line: &str| line.split_whitespace().any(|t| t.trim_start_matches('*') == name);
    match text.lines().find(|line| names(line)) {
        Some(line) => line.split_whitespace().find_map(hex),
        None => text.split_whitespace().find_map(hex),
    }
}

/// Downloads with progress over all of them.
struct Meter<'a> {
    before: u64,
    total: u64,
    progress: &'a mut dyn FnMut(u64, u64),
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_recv_body(Some(Duration::from_secs(30 * 60)))
        .build()
        .into()
}

fn text(url: &str) -> Result<String, String> {
    let response = agent().get(url).call().map_err(failed)?;
    response.into_body().read_to_string().map_err(failed)
}

/// Download `url` to `target` through `<target>.part`, kept only when its
/// SHA-256 is `sum`.
fn fetch(url: &str, target: &Path, sum: &str, meter: &mut Meter) -> Result<(), String> {
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let part = target.with_file_name(format!("{name}.part"));
    let _ = fs::remove_file(&part);
    let response = agent().get(url).call().map_err(failed)?;
    let mut reader = response.into_body().into_reader();
    let mut out = File::create(&part).map_err(failed)?;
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
            (meter.progress)(meter.before + done, meter.total.max(meter.before + done));
        }
    })();
    drop(out);
    if let Err(e) = copied {
        let _ = fs::remove_file(&part);
        return Err(failed(e));
    }
    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != sum {
        let _ = fs::remove_file(&part);
        return Err(failed(format!("{name} didn't download correctly")));
    }
    meter.before += done;
    fs::rename(&part, target).map_err(failed)
}

/// Unpack the files `keep` picks (by path inside the zip, giving the name to
/// save under) into `folder`, through `<folder>.part`.
fn unzip(zip: &Path, folder: &Path, keep: impl Fn(&Path) -> Option<String>) -> Result<(), String> {
    let part = folder.with_file_name(format!("{}.part", folder.file_name().unwrap_or_default().to_string_lossy()));
    let _ = fs::remove_dir_all(&part);
    fs::create_dir_all(&part).map_err(failed)?;
    let mut archive = zip::ZipArchive::new(File::open(zip).map_err(failed)?).map_err(failed)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(failed)?;
        let Some(inside) = entry.enclosed_name() else { continue };
        if !entry.is_file() {
            continue;
        }
        let Some(name) = keep(&inside) else { continue };
        let mut out = File::create(part.join(name)).map_err(failed)?;
        io::copy(&mut entry, &mut out).map_err(failed)?;
    }
    let _ = fs::remove_dir_all(folder);
    fs::rename(&part, folder).map_err(failed)
}

/// The newest FFmpeg release-line build and its sum, from the release listing.
fn ffmpeg_asset(release_url: &str) -> Result<(String, String), String> {
    let listing: serde_json::Value = serde_json::from_str(&text(release_url)?).map_err(failed)?;
    let assets = listing["assets"].as_array().ok_or_else(|| failed("no FFmpeg release found"))?;
    let url_of = |name: &str| {
        assets.iter().find(|a| a["name"] == name).and_then(|a| a["browser_download_url"].as_str()).map(str::to_string)
    };
    let version = |name: &str| -> Option<Vec<u32>> {
        let rest = name.strip_prefix(FFMPEG_PREFIX)?;
        let (version, tail) = rest.split_once(FFMPEG_MIDDLE)?;
        tail.ends_with(".zip").then(|| version.split('.').filter_map(|n| n.parse().ok()).collect())
    };
    let name = assets
        .iter()
        .filter_map(|a| a["name"].as_str())
        .filter_map(|name| version(name).map(|v| (v, name.to_string())))
        .max()
        .map(|(_, name)| name)
        .ok_or_else(|| failed("no FFmpeg build found"))?;
    let sums = text(&url_of("checksums.sha256").ok_or_else(|| failed("no FFmpeg checksums found"))?)?;
    let sum = sum_for(&sums, &name).ok_or_else(|| failed(format!("no checksum for {name}")))?;
    Ok((url_of(&name).expect("listed"), sum))
}

/// The tools in `dir`, downloading whatever is missing. `path_env` is the PATH
/// to look for Node.js on (the real one in the app).
pub fn ensure_tools(
    dir: &Path,
    sources: &Sources,
    path_env: Option<OsString>,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<Tools, String> {
    if !cfg!(windows) {
        return from_path(path_env);
    }
    fs::create_dir_all(dir).map_err(failed)?;
    let ytdlp = dir.join(YTDLP);
    let ffmpeg_dir = dir.join("ffmpeg");
    let deno = dir.join("deno").join("deno.exe");
    let node = on_path(path_env.as_ref(), "node");
    let need = [
        !ytdlp.is_file(),
        !(ffmpeg_dir.join("ffmpeg.exe").is_file() && ffmpeg_dir.join("ffprobe.exe").is_file()),
        node.is_none() && !deno.is_file(),
    ];
    let total = need.iter().zip(ESTIMATES).filter(|(n, _)| **n).map(|(_, e)| e).sum();
    let mut meter = Meter { before: 0, total, progress };
    if need[0] {
        let sum = sum_for(&text(&sources.ytdlp_sums_url)?, YTDLP).ok_or_else(|| failed("no checksum for yt-dlp"))?;
        fetch(&sources.ytdlp_url, &ytdlp, &sum, &mut meter)?;
    }
    if need[1] {
        let (url, sum) = ffmpeg_asset(&sources.ffmpeg_release_url)?;
        let zip = dir.join("ffmpeg.zip");
        fetch(&url, &zip, &sum, &mut meter)?;
        // Everything in its bin folder: the programs and their libraries.
        let unpacked = unzip(&zip, &ffmpeg_dir, |inside| {
            let parent = inside.parent()?.file_name()?;
            let name = inside.file_name()?.to_string_lossy().into_owned();
            (parent == "bin").then_some(name)
        });
        let _ = fs::remove_file(&zip);
        unpacked?;
    }
    if need[2] {
        let sum = sum_for(&text(&sources.deno_sums_url)?, "deno-x86_64-pc-windows-msvc.zip")
            .ok_or_else(|| failed("no checksum for Deno"))?;
        let zip = dir.join("deno.zip");
        fetch(&sources.deno_zip_url, &zip, &sum, &mut meter)?;
        let unpacked = unzip(&zip, &dir.join("deno"), |inside| {
            (inside.file_name()? == "deno.exe").then(|| "deno.exe".to_string())
        });
        let _ = fs::remove_file(&zip);
        unpacked?;
    }
    let js_runtime = match node {
        Some(node) => Some(("node".to_string(), node)),
        None => Some(("deno".to_string(), deno)),
    };
    Ok(Tools { ytdlp, ffmpeg_dir, js_runtime })
}

/// macOS and Linux: the tools installed with the system's package manager.
fn from_path(path_env: Option<OsString>) -> Result<Tools, String> {
    let missing = || "Install yt-dlp and FFmpeg with Homebrew: brew install yt-dlp ffmpeg".to_string();
    let ytdlp = on_path(path_env.as_ref(), "yt-dlp").ok_or_else(missing)?;
    let ffmpeg = on_path(path_env.as_ref(), "ffmpeg").ok_or_else(missing)?;
    let js_runtime = ["node", "deno"]
        .into_iter()
        .find_map(|name| on_path(path_env.as_ref(), name).map(|path| (name.to_string(), path)));
    Ok(Tools { ytdlp, ffmpeg_dir: ffmpeg.parent().unwrap_or(Path::new("")).to_path_buf(), js_runtime })
}

/// Let yt-dlp update itself, at most once a day (YouTube changes often). The
/// time is noted before trying, so a failing update isn't retried at once;
/// yt-dlp keeps its old self when an update fails. True when it ran.
pub fn update_ytdlp(tools: &Tools, stamp: &Path, now: SystemTime) -> Result<bool, String> {
    let secs = |t: SystemTime| t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let last: u64 = fs::read_to_string(stamp).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
    if secs(now).saturating_sub(last) < 24 * 3600 {
        return Ok(false);
    }
    if let Some(dir) = stamp.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(stamp, secs(now).to_string());
    let output = command(&tools.ytdlp).arg("-U").output().map_err(|e| format!("yt-dlp couldn't update: {e}"))?;
    if output.status.success() {
        Ok(true)
    } else {
        Err(format!("yt-dlp couldn't update: {}", String::from_utf8_lossy(&output.stderr).trim()))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::ffi::OsString;
    use std::fs;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, SystemTime};

    use sha2::{Digest, Sha256};

    use super::*;

    fn sha(bytes: &[u8]) -> String {
        Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
    }

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(&mut out);
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, body) in files {
            zip.start_file(*name, options).unwrap();
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap();
        out.into_inner()
    }

    /// A small web server: path → body. Returns its base URL and a request counter.
    fn serve(files: HashMap<String, Vec<u8>>) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let count = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&count);
        let files = Arc::new(Mutex::new(files));
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut request = [0u8; 4096];
                let n = stream.read(&mut request).unwrap_or(0);
                let line = String::from_utf8_lossy(&request[..n]).lines().next().unwrap_or_default().to_string();
                let path = line.split_whitespace().nth(1).unwrap_or("/").to_string();
                seen.fetch_add(1, Ordering::SeqCst);
                let body = files.lock().unwrap().get(&path).cloned();
                let reply = match body {
                    Some(body) => {
                        let mut reply = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).into_bytes();
                        reply.extend(body);
                        reply
                    }
                    None => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
                };
                let _ = stream.write_all(&reply);
            }
        });
        (base, count)
    }

    struct Fixture {
        sources: Sources,
        count: Arc<AtomicUsize>,
    }

    /// Fake yt-dlp, FFmpeg and Deno releases; `break_sum` publishes a wrong yt-dlp sum.
    fn fixture(break_sum: bool) -> Fixture {
        let ytdlp = b"fake yt-dlp".to_vec();
        let ffmpeg = zip_of(&[
            ("ffmpeg-n9.0-latest-win64-lgpl-shared-9.0/bin/ffmpeg.exe", b"ffmpeg"),
            ("ffmpeg-n9.0-latest-win64-lgpl-shared-9.0/bin/ffprobe.exe", b"ffprobe"),
            ("ffmpeg-n9.0-latest-win64-lgpl-shared-9.0/bin/avcodec-62.dll", b"dll"),
            ("ffmpeg-n9.0-latest-win64-lgpl-shared-9.0/doc/readme.txt", b"doc"),
        ]);
        let deno = zip_of(&[("deno.exe", b"deno")]);
        let mut files = HashMap::new();
        let ytdlp_sum = if break_sum { "0".repeat(64) } else { sha(&ytdlp) };
        files.insert("/SHA2-256SUMS".into(), format!("{}  yt-dlp\n{ytdlp_sum}  yt-dlp.exe\n", "1".repeat(64)).into_bytes());
        files.insert("/checksums.sha256".into(), format!("{}  ffmpeg-n9.0-latest-win64-lgpl-shared-9.0.zip\n", sha(&ffmpeg)).into_bytes());
        files.insert("/deno.zip.sha256sum".into(), format!("\r\nAlgorithm : SHA256\r\nHash      : {}\r\n", sha(&deno).to_uppercase()).into_bytes());
        files.insert("/yt-dlp.exe".into(), ytdlp);
        files.insert("/ffmpeg-n9.0-latest-win64-lgpl-shared-9.0.zip".into(), ffmpeg);
        files.insert("/deno.zip".into(), deno);
        let (base, count) = serve(files.clone());
        let release = format!(
            r#"{{"assets":[{{"name":"ffmpeg-n8.1-latest-win64-lgpl-shared-8.1.zip","browser_download_url":"{base}/old.zip"}},
                {{"name":"ffmpeg-n9.0-latest-win64-lgpl-shared-9.0.zip","browser_download_url":"{base}/ffmpeg-n9.0-latest-win64-lgpl-shared-9.0.zip"}},
                {{"name":"ffmpeg-n9.0-latest-win64-gpl-9.0.zip","browser_download_url":"{base}/gpl.zip"}},
                {{"name":"checksums.sha256","browser_download_url":"{base}/checksums.sha256"}}]}}"#
        );
        // The release listing names the server's own address, so it's served by a second server.
        let (release_base, _) = serve(HashMap::from([("/release".to_string(), release.into_bytes())]));
        Fixture {
            sources: Sources {
                ytdlp_url: format!("{base}/yt-dlp.exe"),
                ytdlp_sums_url: format!("{base}/SHA2-256SUMS"),
                ffmpeg_release_url: format!("{release_base}/release"),
                deno_zip_url: format!("{base}/deno.zip"),
                deno_sums_url: format!("{base}/deno.zip.sha256sum"),
            },
            count,
        }
    }

    /// A PATH holding a `node` executable, or nothing.
    fn path_with_node(dir: &Path, node: bool) -> OsString {
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        if node {
            fs::write(bin.join(if cfg!(windows) { "node.exe" } else { "node" }), b"node").unwrap();
        }
        bin.into_os_string()
    }

    #[test]
    fn downloads_checks_and_extracts() {
        let dir = tempfile::tempdir().unwrap();
        let fx = fixture(false);
        let mut seen = 0;
        let tools = ensure_tools(&dir.path().join("tools"), &fx.sources, Some(path_with_node(dir.path(), true)), &mut |done, _| seen = seen.max(done)).unwrap();
        assert_eq!(fs::read(&tools.ytdlp).unwrap(), b"fake yt-dlp");
        assert_eq!(fs::read(tools.ffmpeg_dir.join("ffmpeg.exe")).unwrap(), b"ffmpeg");
        assert!(tools.ffmpeg_dir.join("ffprobe.exe").is_file());
        assert!(tools.ffmpeg_dir.join("avcodec-62.dll").is_file());
        assert!(!tools.ffmpeg_dir.join("readme.txt").exists());
        assert_eq!(tools.js_runtime.as_ref().map(|(name, _)| name.as_str()), Some("node"));
        assert!(seen > 0);
    }

    #[test]
    fn a_wrong_sum_fails_and_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let fx = fixture(true);
        let tools_dir = dir.path().join("tools");
        let error = ensure_tools(&tools_dir, &fx.sources, Some(path_with_node(dir.path(), true)), &mut |_, _| {}).unwrap_err();
        assert_eq!(error, "Couldn't download the YouTube tools: yt-dlp.exe didn't download correctly");
        assert!(!tools_dir.join("yt-dlp.exe").exists());
        assert!(!tools_dir.join("yt-dlp.exe.part").exists());
    }

    #[test]
    fn present_tools_are_not_downloaded_again() {
        let dir = tempfile::tempdir().unwrap();
        let fx = fixture(false);
        let tools_dir = dir.path().join("tools");
        let path = Some(path_with_node(dir.path(), true));
        ensure_tools(&tools_dir, &fx.sources, path.clone(), &mut |_, _| {}).unwrap();
        let before = fx.count.load(Ordering::SeqCst);
        ensure_tools(&tools_dir, &fx.sources, path, &mut |_, _| {}).unwrap();
        assert_eq!(fx.count.load(Ordering::SeqCst), before);
    }

    #[test]
    fn a_leftover_part_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let fx = fixture(false);
        let tools_dir = dir.path().join("tools");
        fs::create_dir_all(tools_dir.join("ffmpeg.part")).unwrap();
        fs::write(tools_dir.join("ffmpeg.part/junk.exe"), b"half").unwrap();
        fs::write(tools_dir.join("yt-dlp.exe.part"), b"half").unwrap();
        let tools = ensure_tools(&tools_dir, &fx.sources, Some(path_with_node(dir.path(), true)), &mut |_, _| {}).unwrap();
        assert_eq!(fs::read(&tools.ytdlp).unwrap(), b"fake yt-dlp");
        assert!(!tools.ffmpeg_dir.join("junk.exe").exists());
    }

    #[test]
    fn without_node_deno_is_fetched() {
        let dir = tempfile::tempdir().unwrap();
        let fx = fixture(false);
        let tools = ensure_tools(&dir.path().join("tools"), &fx.sources, Some(path_with_node(dir.path(), false)), &mut |_, _| {}).unwrap();
        let (name, path) = tools.js_runtime.unwrap();
        assert_eq!(name, "deno");
        assert_eq!(fs::read(path).unwrap(), b"deno");
    }

    #[test]
    fn sums_are_found_in_each_format() {
        let h = "a".repeat(64);
        assert_eq!(sum_for(&format!("{}  yt-dlp\n{h}  yt-dlp.exe\n", "b".repeat(64)), "yt-dlp.exe").as_deref(), Some(h.as_str()));
        assert_eq!(sum_for(&format!("\r\nAlgorithm : SHA256\r\nHash      : {}\r\n", h.to_uppercase()), "deno.zip").as_deref(), Some(h.as_str()));
        assert_eq!(sum_for("nothing here", "x"), None);
    }

    /// The real releases (about 95 MB): run with --ignored to check the
    /// listing and checksum formats haven't changed.
    #[test]
    #[ignore]
    fn the_official_tools_download() {
        let dir = tempfile::tempdir().unwrap();
        let tools = ensure_tools(&dir.path().join("tools"), &Sources::official(), std::env::var_os("PATH"), &mut |_, _| {}).unwrap();
        let version = command(&tools.ytdlp).arg("--version").output().unwrap();
        assert!(version.status.success());
        let ffmpeg = command(&tools.ffmpeg_dir.join("ffmpeg.exe")).arg("-version").output().unwrap();
        assert!(ffmpeg.status.success());
        eprintln!("yt-dlp {} / {}", String::from_utf8_lossy(&version.stdout).trim(), String::from_utf8_lossy(&ffmpeg.stdout).lines().next().unwrap_or(""));
        eprintln!("js runtime {:?}", tools.js_runtime);
    }

    /// A fake yt-dlp that logs each run and exits with `code`.
    fn fake_ytdlp(dir: &Path, code: i32) -> (Tools, std::path::PathBuf) {
        let log = dir.join("runs.log");
        let script = if cfg!(windows) {
            let path = dir.join("yt-dlp.cmd");
            fs::write(&path, format!("@echo off\r\necho %* >> \"{}\"\r\nexit /b {code}\r\n", log.display())).unwrap();
            path
        } else {
            let path = dir.join("yt-dlp");
            fs::write(&path, format!("#!/bin/sh\necho \"$@\" >> '{}'\nexit {code}\n", log.display())).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            }
            path
        };
        (Tools { ytdlp: script, ffmpeg_dir: dir.to_path_buf(), js_runtime: None }, log)
    }

    #[test]
    fn update_runs_at_most_once_a_day() {
        let dir = tempfile::tempdir().unwrap();
        let (tools, log) = fake_ytdlp(dir.path(), 0);
        let stamp = dir.path().join("updated");
        let now = SystemTime::now();
        assert!(update_ytdlp(&tools, &stamp, now).unwrap());
        assert!(!update_ytdlp(&tools, &stamp, now + Duration::from_secs(3600)).unwrap());
        assert!(update_ytdlp(&tools, &stamp, now + Duration::from_secs(25 * 3600)).unwrap());
        let runs = fs::read_to_string(log).unwrap();
        assert_eq!(runs.lines().count(), 2, "{runs}");
        assert!(runs.contains("-U"));
    }

    #[test]
    fn a_failed_update_keeps_the_old_tool() {
        let dir = tempfile::tempdir().unwrap();
        let (tools, _) = fake_ytdlp(dir.path(), 1);
        let before = fs::read(&tools.ytdlp).unwrap();
        let stamp = dir.path().join("updated");
        assert!(update_ytdlp(&tools, &stamp, SystemTime::now()).is_err());
        assert_eq!(fs::read(&tools.ytdlp).unwrap(), before);
        // Not tried again straight away.
        assert!(!update_ytdlp(&tools, &stamp, SystemTime::now()).unwrap());
    }
}
