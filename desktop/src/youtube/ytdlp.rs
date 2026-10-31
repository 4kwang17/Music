//! Running yt-dlp: checking links, searching, listing a playlist's or channel's
//! videos, and downloading a video's audio and video streams, with progress read
//! from machine-readable lines (as in the person's youtube-crawl tool).

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::command;
use super::tools::Tools;

const BAD_LINK: &str = "Use a youtube.com or youtu.be video, playlist or channel link";
pub const CANCELLED: &str = "Cancelled";
const OFFLINE: &str = "Couldn't reach YouTube";
const HOSTS: [&str; 8] = [
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
    "youtu.be",
    "www.youtu.be",
    "youtube-nocookie.com",
    "www.youtube-nocookie.com",
];
const CHANNEL_TABS: [&str; 4] = ["videos", "shorts", "streams", "playlists"];

/// What a pasted link names.
#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    /// A video's 11-character id.
    Video(String),
    /// A playlist's id.
    Playlist(String),
    /// A channel's videos page.
    Channel(String),
}

fn is_video_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Read a pasted YouTube link: a video, Short, playlist or channel.
pub fn normalize_link(text: &str) -> Result<Link, String> {
    let bad = || BAD_LINK.to_string();
    let text = text.trim();
    if text.is_empty() || text.len() > 2048 || text.chars().any(char::is_control) {
        return Err(bad());
    }
    let lower = text.to_ascii_lowercase();
    let rest = match lower.find("://") {
        Some(at) if matches!(&lower[..at], "http" | "https") => &text[at + 3..],
        Some(_) => return Err(bad()),
        None => text,
    };
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..host_end].to_ascii_lowercase();
    let host = host.strip_suffix(":443").unwrap_or(&host);
    if host.contains('@') || !HOSTS.contains(&host) {
        return Err(bad());
    }
    let after = &rest[host_end..];
    let after = after.split('#').next().unwrap_or_default();
    let (path, query) = after.split_once('?').unwrap_or((after, ""));
    let param = |name: &str| query.split('&').find_map(|pair| pair.split_once('=').filter(|(k, _)| *k == name).map(|(_, v)| v));
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if host.ends_with("youtu.be") {
        return match segments.as_slice() {
            [id] if is_video_id(id) => Ok(Link::Video(id.to_string())),
            _ => Err(bad()),
        };
    }
    match segments.as_slice() {
        ["watch"] => param("v").filter(|id| is_video_id(id)).map(|id| Link::Video(id.into())).ok_or_else(bad),
        ["playlist"] => param("list")
            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
            .map(|id| Link::Playlist(id.into()))
            .ok_or_else(bad),
        ["shorts" | "live" | "embed", id] if is_video_id(id) => Ok(Link::Video(id.to_string())),
        [handle, rest @ ..] if handle.starts_with('@') && handle.len() > 1 => channel(&[handle], rest),
        [kind @ ("channel" | "c" | "user"), name, rest @ ..] => channel(&[kind, name], rest),
        _ => Err(bad()),
    }
}

/// A channel's page, its videos tab unless another tab was named.
fn channel(base: &[&str], rest: &[&str]) -> Result<Link, String> {
    let tab = match rest {
        [] => "videos",
        [tab] if CHANNEL_TABS.contains(tab) => tab,
        _ => return Err(BAD_LINK.to_string()),
    };
    Ok(Link::Channel(format!("https://www.youtube.com/{}/{tab}", base.join("/"))))
}

/// A video found by a search or in a playlist or channel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub duration_s: Option<u64>,
    pub thumbnail: Option<String>,
}

/// A video from yt-dlp's JSON; None for private, deleted and live ones (no length).
fn found_of(value: &Value) -> Option<Found> {
    let id = value["id"].as_str()?.to_string();
    let title = value["title"].as_str()?.to_string();
    if title == "[Private video]" || title == "[Deleted video]" {
        return None;
    }
    let duration = value["duration"].as_f64()?;
    let channel = value["channel"].as_str().or(value["uploader"].as_str()).unwrap_or_default().to_string();
    let thumbnail = value["thumbnails"]
        .as_array()
        .and_then(|list| list.iter().max_by_key(|t| t["width"].as_u64().unwrap_or(0)))
        .and_then(|t| t["url"].as_str())
        .or(value["thumbnail"].as_str())
        .map(str::to_string);
    Some(Found { id, title, channel, duration_s: Some(duration.round() as u64), thumbnail })
}

/// The options every run shares.
fn base(tools: &Tools) -> Command {
    let mut command = command(&tools.ytdlp);
    command.args(["--ignore-config", "--encoding", "utf-8"]);
    if let Some((name, path)) = &tools.js_runtime {
        command.arg("--js-runtimes").arg(format!("{name}:{}", path.display()));
    }
    if let Some(browser) = &tools.cookies_from {
        command.arg("--cookies-from-browser").arg(browser);
    }
    command.arg("--ffmpeg-location").arg(&tools.ffmpeg_dir);
    command
}

/// Why a run failed, in the person's words where it's the network.
fn reason(error: &str) -> String {
    let offline = ["urlopen error", "getaddrinfo", "Unable to download", "timed out", "Failed to resolve", "Connection"];
    if offline.iter().any(|o| error.contains(o)) { OFFLINE.to_string() } else { error.to_string() }
}

/// Run `command` to completion and read its JSON answer.
fn json(mut command: Command) -> Result<Value, String> {
    let output = command.stdin(Stdio::null()).output().map_err(|e| format!("Couldn't start yt-dlp: {e}"))?;
    let error = || {
        let text = String::from_utf8_lossy(&output.stderr).into_owned() + &String::from_utf8_lossy(&output.stdout);
        let last = text.lines().rev().find_map(|line| match parse_line(line) {
            Event::Error(error) => Some(error),
            _ => None,
        });
        reason(&last.unwrap_or_else(|| "yt-dlp stopped with an error".into()))
    };
    if !output.status.success() {
        return Err(error());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let start = text.find('{').ok_or_else(error)?;
    serde_json::from_str(text[start..].trim()).map_err(|_| error())
}

/// Search YouTube: up to 20 videos (live ones left out).
pub fn search(tools: &Tools, query: &str) -> Result<Vec<Found>, String> {
    let mut command = base(tools);
    command.args(["--flat-playlist", "-J"]).arg(format!("ytsearch20:{}", query.trim()));
    let value = json(command)?;
    Ok(value["entries"].as_array().map(|list| list.iter().filter_map(found_of).collect()).unwrap_or_default())
}

/// The videos a link names, and the album they belong to (a playlist's title).
/// A channel gives its newest `channel_limit` videos.
pub fn expand(tools: &Tools, link: &Link, channel_limit: u32) -> Result<(Vec<Found>, Option<String>), String> {
    let mut command = base(tools);
    match link {
        Link::Video(id) => {
            command.args(["-J", "--no-playlist"]).arg(format!("https://www.youtube.com/watch?v={id}"));
        }
        Link::Playlist(id) => {
            command.args(["--flat-playlist", "-J"]).arg(format!("https://www.youtube.com/playlist?list={id}"));
        }
        Link::Channel(url) => {
            command.args(["--flat-playlist", "-J", "--playlist-end"]).arg(channel_limit.to_string()).arg(url);
        }
    }
    let value = json(command)?;
    match value["entries"].as_array() {
        Some(entries) => {
            let album = matches!(link, Link::Playlist(_)).then(|| value["title"].as_str().map(str::to_string)).flatten();
            Ok((entries.iter().filter_map(found_of).collect(), album))
        }
        None => Ok((found_of(&value).into_iter().collect(), None)),
    }
}

/// What a download says as it goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Progress { downloaded: u64, total: Option<u64>, speed: Option<f64>, eta: Option<u64> },
    /// A finished file.
    File(PathBuf),
    /// yt-dlp's reason for failing (its `ERROR:` line, without the `[site] id:` part).
    Error(String),
    Log(String),
}

const PROGRESS: &str = "__YT_PROGRESS__";
const FILE: &str = "__YT_FILE__";

pub fn parse_line(line: &str) -> Event {
    let line = line.trim();
    if let Some(json) = line.strip_prefix(PROGRESS)
        && let Ok(value) = serde_json::from_str::<Value>(json)
    {
        return Event::Progress {
            downloaded: value["downloaded"].as_u64().unwrap_or(0),
            total: value["total"].as_u64().or(value["estimated"].as_f64().map(|e| e as u64)),
            speed: value["speed"].as_f64(),
            eta: value["eta"].as_u64(),
        };
    }
    if let Some(json) = line.strip_prefix(FILE)
        && let Ok(path) = serde_json::from_str::<String>(json)
    {
        return Event::File(PathBuf::from(path));
    }
    if let Some(error) = line.strip_prefix("ERROR:") {
        let error = error.trim();
        // "[youtube] <id>: Private video…" → "Private video…"
        let error = error
            .strip_prefix('[')
            .and_then(|rest| rest.split_once("] "))
            .and_then(|(_, rest)| rest.split_once(": "))
            .map(|(_, reason)| reason)
            .unwrap_or(error);
        return Event::Error(error.to_string());
    }
    Event::Log(line.to_string())
}

/// The options both downloads share.
fn download(tools: &Tools, format: &str) -> Command {
    let mut command = base(tools);
    command.args([
        "--no-playlist",
        "--newline",
        "--progress",
        "--continue",
        "--no-overwrites",
        "--no-simulate",
        "--retries",
        "10",
        "--fragment-retries",
        "10",
        "--socket-timeout",
        "30",
        "--concurrent-fragments",
        "4",
        "--match-filters",
        "!is_live & live_status !=? is_upcoming",
        "--progress-template",
        "download:__YT_PROGRESS__{\"downloaded\":%(progress.downloaded_bytes|null)j,\"total\":%(progress.total_bytes|null)j,\"estimated\":%(progress.total_bytes_estimate|null)j,\"speed\":%(progress.speed|null)j,\"eta\":%(progress.eta|null)j}",
        "--print",
        "after_move:__YT_FILE__%(filepath)j",
        "-f",
        format,
    ]);
    command
}

pub fn watch_url(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

/// yt-dlp's output template for `dir/stem` + `suffix`: a "%" in the folder
/// or the name is doubled, so "Top 10%(2024)" isn't read as a field.
fn output(dir: &Path, stem: &str, suffix: &str) -> OsString {
    let base = dir.join(stem);
    let mut template = match base.to_str() {
        Some(text) => OsString::from(text.replace('%', "%%")),
        None => base.into_os_string(),
    };
    template.push(suffix);
    template
}

/// Download video `id`'s best audio, as it is (Opus → `.opus`, AAC → `.m4a`),
/// with its thumbnail as `<stem>.jpg`, into `dir` as `<stem>.<ext>`.
pub fn audio_command(tools: &Tools, id: &str, dir: &Path, stem: &str) -> Command {
    let mut command = download(tools, "bestaudio");
    command
        .args(["-x", "--audio-format", "best", "--write-thumbnail", "--convert-thumbnails", "jpg", "-o"])
        .arg(output(dir, stem, ".%(ext)s"))
        .arg("--")
        .arg(watch_url(id));
    command
}

/// Download video `id`'s best video-only stream, as it is, into `dir` as
/// `<stem>.video.<ext>`.
pub fn video_command(tools: &Tools, id: &str, dir: &Path, stem: &str) -> Command {
    let mut command = download(tools, "bestvideo");
    command.arg("-o").arg(output(dir, stem, ".video.%(ext)s")).arg("--").arg(watch_url(id));
    command
}

/// Stop a run and whatever it started (FFmpeg).
fn stop(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        let _ = command(Path::new("taskkill"))
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Run a download, reporting its events, until it ends or `cancel` is set.
pub fn run(mut command: Command, cancel: &AtomicBool, on: &mut dyn FnMut(Event)) -> Result<(), String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Couldn't start yt-dlp: {e}"))?;
    let (send, lines) = mpsc::channel::<String>();
    let readers: Vec<Box<dyn Read + Send>> = vec![
        Box::new(child.stdout.take().expect("piped")),
        Box::new(child.stderr.take().expect("piped")),
    ];
    for reader in readers {
        let send = send.clone();
        thread::spawn(move || {
            for line in BufReader::new(reader).split(b'\n').map_while(Result::ok) {
                if send.send(String::from_utf8_lossy(&line).into_owned()).is_err() {
                    break;
                }
            }
        });
    }
    drop(send);
    let mut last_error = None;
    loop {
        if cancel.load(Ordering::SeqCst) {
            stop(&mut child);
            return Err(CANCELLED.to_string());
        }
        match lines.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => {
                let event = parse_line(&line);
                if let Event::Error(error) = &event {
                    last_error = Some(error.clone());
                }
                on(event);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(reason(&last_error.unwrap_or_else(|| "yt-dlp stopped with an error".into())))
    }
}

#[cfg(test)]
pub(crate) mod testutil {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::super::tools::Tools;

    /// A fake yt-dlp: logs its arguments to `args.log`, prints `stdout`, waits
    /// `sleep_s` seconds, then exits with `code`.
    pub fn fake_ytdlp(dir: &Path, stdout: &str, sleep_s: u32, code: i32) -> (Tools, PathBuf) {
        fs::create_dir_all(dir).unwrap();
        let out = dir.join("out.txt");
        fs::write(&out, stdout).unwrap();
        let log = dir.join("args.log");
        let script = if cfg!(windows) {
            let path = dir.join("yt-dlp.cmd");
            let wait = if sleep_s > 0 { format!("ping -n {} 127.0.0.1 >nul\r\n", sleep_s + 1) } else { String::new() };
            fs::write(
                &path,
                format!("@echo off\r\necho %* >> \"{}\"\r\ntype \"{}\"\r\n{wait}exit /b {code}\r\n", log.display(), out.display()),
            )
            .unwrap();
            path
        } else {
            let path = dir.join("yt-dlp");
            fs::write(
                &path,
                format!("#!/bin/sh\necho \"$@\" >> '{}'\ncat '{}'\nsleep {sleep_s}\nexit {code}\n", log.display(), out.display()),
            )
            .unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            }
            path
        };
        let tools = Tools { cookies_from: None,
            ytdlp: script,
            ffmpeg_dir: dir.join("ffmpeg"),
            js_runtime: Some(("node".into(), dir.join("node.exe"))),
        };
        (tools, log)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::testutil::fake_ytdlp;
    use super::*;

    const ID: &str = "dQw4w9WgXcQ";

    #[test]
    fn links_are_checked_and_read() {
        let video = |s: &str| normalize_link(s).unwrap();
        assert_eq!(video("https://www.youtube.com/watch?v=dQw4w9WgXcQ"), Link::Video(ID.into()));
        assert_eq!(video("youtu.be/dQw4w9WgXcQ"), Link::Video(ID.into()));
        assert_eq!(video("https://m.youtube.com/shorts/dQw4w9WgXcQ"), Link::Video(ID.into()));
        assert_eq!(video("https://www.youtube.com/live/dQw4w9WgXcQ"), Link::Video(ID.into()));
        assert_eq!(video("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ"), Link::Video(ID.into()));
        assert_eq!(video("https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RDAMVM"), Link::Video(ID.into()));
        assert_eq!(
            video("https://www.youtube.com/playlist?list=PLx0sYbCqOb8TBPRdmBHs5Iftvv9TPboYG"),
            Link::Playlist("PLx0sYbCqOb8TBPRdmBHs5Iftvv9TPboYG".into())
        );
        let channel = |s: &str| Link::Channel(s.to_string());
        assert_eq!(video("https://www.youtube.com/@Yorushika"), channel("https://www.youtube.com/@Yorushika/videos"));
        assert_eq!(video("www.youtube.com/@Yorushika/videos/"), channel("https://www.youtube.com/@Yorushika/videos"));
        assert_eq!(video("https://youtube.com/channel/UCRIgIJQWuBJ0Cv_VlU3USNA"), channel("https://www.youtube.com/channel/UCRIgIJQWuBJ0Cv_VlU3USNA/videos"));
        assert_eq!(video("https://www.youtube.com/c/Name"), channel("https://www.youtube.com/c/Name/videos"));
        for bad in ["https://example.com/watch?v=dQw4w9WgXcQ", "youtube.com/feed/history", "", "https://www.youtube.com/watch?v=short"] {
            assert_eq!(normalize_link(bad).unwrap_err(), "Use a youtube.com or youtu.be video, playlist or channel link", "{bad}");
        }
    }

    #[test]
    fn lines_become_events() {
        assert_eq!(
            parse_line(r#"__YT_PROGRESS__{"downloaded":1024,"total":4096,"estimated":null,"speed":512.5,"eta":6}"#),
            Event::Progress { downloaded: 1024, total: Some(4096), speed: Some(512.5), eta: Some(6) }
        );
        assert_eq!(
            parse_line(r#"__YT_PROGRESS__{"downloaded":10,"total":null,"estimated":5000,"speed":null,"eta":null}"#),
            Event::Progress { downloaded: 10, total: Some(5000), speed: None, eta: None }
        );
        assert_eq!(parse_line(r#"__YT_FILE__"C:\\music\\a [x].opus""#), Event::File(PathBuf::from(r"C:\music\a [x].opus")));
        assert_eq!(
            parse_line("ERROR: [youtube] dQw4w9WgXcQ: Private video. Sign in if you've been granted access to this video"),
            Event::Error("Private video. Sign in if you've been granted access to this video".into())
        );
        assert_eq!(parse_line("ERROR: Unable to download webpage"), Event::Error("Unable to download webpage".into()));
        assert_eq!(parse_line("[download] Destination: x"), Event::Log("[download] Destination: x".into()));
    }

    fn entry(id: &str, title: &str, duration: Option<f64>) -> String {
        let duration = duration.map(|d| d.to_string()).unwrap_or("null".into());
        format!(
            r#"{{"id":"{id}","title":"{title}","channel":"Chan","duration":{duration},"thumbnails":[{{"url":"https://i.ytimg.com/vi/{id}/default.jpg","width":120}},{{"url":"https://i.ytimg.com/vi/{id}/hq720.jpg","width":1280}}]}}"#
        )
    }

    #[test]
    fn search_lists_results_and_skips_live_ones() {
        let dir = tempfile::tempdir().unwrap();
        let json = format!(r#"{{"entries":[{},{}]}}"#, entry("aaaaaaaaaaa", "Haru", Some(271.0)), entry("bbbbbbbbbbb", "Live now", None));
        let (tools, log) = fake_ytdlp(dir.path(), &json, 0, 0);
        let found = search(&tools, "haru yorushika").unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0], Found {
            id: "aaaaaaaaaaa".into(),
            title: "Haru".into(),
            channel: "Chan".into(),
            duration_s: Some(271),
            thumbnail: Some("https://i.ytimg.com/vi/aaaaaaaaaaa/hq720.jpg".into()),
        });
        let args = fs::read_to_string(log).unwrap();
        assert!(args.contains("ytsearch20:haru yorushika") && args.contains("--flat-playlist") && args.contains("-J"), "{args}");
    }

    #[test]
    fn offline_search_cannot_reach_youtube() {
        let dir = tempfile::tempdir().unwrap();
        let (tools, _) = fake_ytdlp(
            dir.path(),
            "ERROR: [youtube:search] x: Unable to download API page: <urlopen error [Errno 11001] getaddrinfo failed> (caused by URLError)
",
            0,
            1,
        );
        assert_eq!(search(&tools, "haru").unwrap_err(), "Couldn't reach YouTube");
    }

    #[test]
    fn a_playlist_expands_without_private_or_deleted_videos() {
        let dir = tempfile::tempdir().unwrap();
        let json = format!(
            r#"{{"title":"Plagiarism","entries":[{},{},{},{}]}}"#,
            entry("aaaaaaaaaaa", "One", Some(200.0)),
            entry("ppppppppppp", "[Private video]", None),
            entry("ddddddddddd", "[Deleted video]", Some(1.0)),
            entry("bbbbbbbbbbb", "Two", Some(180.0)),
        );
        let (tools, log) = fake_ytdlp(dir.path(), &json, 0, 0);
        let (found, album) = expand(&tools, &Link::Playlist("PLx".into()), 50).unwrap();
        assert_eq!(found.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["aaaaaaaaaaa", "bbbbbbbbbbb"]);
        assert_eq!(album.as_deref(), Some("Plagiarism"));
        assert!(fs::read_to_string(log).unwrap().contains("https://www.youtube.com/playlist?list=PLx"));
    }

    #[test]
    fn a_channel_takes_its_newest_videos() {
        let dir = tempfile::tempdir().unwrap();
        let json = format!(r#"{{"title":"Chan - Videos","entries":[{}]}}"#, entry("aaaaaaaaaaa", "One", Some(200.0)));
        let (tools, log) = fake_ytdlp(dir.path(), &json, 0, 0);
        let (found, album) = expand(&tools, &Link::Channel("https://www.youtube.com/@Chan/videos".into()), 7).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(album, None);
        let args = fs::read_to_string(log).unwrap();
        assert!(args.contains("--playlist-end 7") && args.contains("https://www.youtube.com/@Chan/videos"), "{args}");
    }

    #[test]
    fn a_single_video_expands_to_itself() {
        let dir = tempfile::tempdir().unwrap();
        let json = r#"{"id":"aaaaaaaaaaa","title":"Haru","channel":"Chan","duration":271,"thumbnail":"https://i.ytimg.com/vi/aaaaaaaaaaa/maxresdefault.jpg"}"#;
        let (tools, _) = fake_ytdlp(dir.path(), json, 0, 0);
        let (found, album) = expand(&tools, &Link::Video("aaaaaaaaaaa".into()), 50).unwrap();
        assert_eq!(found[0].thumbnail.as_deref(), Some("https://i.ytimg.com/vi/aaaaaaaaaaa/maxresdefault.jpg"));
        assert_eq!(album, None);
    }

    #[test]
    fn download_commands_keep_the_original_streams() {
        let dir = tempfile::tempdir().unwrap();
        let (tools, _) = fake_ytdlp(dir.path(), "", 0, 0);
        let args = |c: std::process::Command| c.get_args().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>();
        let audio = args(audio_command(&tools, ID, dir.path(), "Haru [dQw4w9WgXcQ]"));
        for flag in ["--ignore-config", "--no-playlist", "--newline", "--continue", "--no-overwrites", "-x", "--write-thumbnail"] {
            assert!(audio.contains(&flag.to_string()), "{flag}: {audio:?}");
        }
        let pairs = |a: &[String], k: &str| a.windows(2).find(|w| w[0] == k).map(|w| w[1].clone());
        assert_eq!(pairs(&audio, "-f").as_deref(), Some("bestaudio"));
        assert_eq!(pairs(&audio, "--audio-format").as_deref(), Some("best"));
        assert_eq!(pairs(&audio, "--convert-thumbnails").as_deref(), Some("jpg"));
        assert!(pairs(&audio, "--js-runtimes").unwrap().starts_with("node:"));
        assert!(pairs(&audio, "--ffmpeg-location").is_some());
        assert!(pairs(&audio, "-o").unwrap().ends_with("Haru [dQw4w9WgXcQ].%(ext)s"));
        assert_eq!(audio.last().unwrap(), "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        let video = args(video_command(&tools, ID, dir.path(), "Haru [dQw4w9WgXcQ]"));
        assert_eq!(pairs(&video, "-f").as_deref(), Some("bestvideo"));
        assert!(pairs(&video, "-o").unwrap().ends_with("Haru [dQw4w9WgXcQ].video.%(ext)s"));
        assert!(!video.contains(&"-x".to_string()));
    }

    #[test]
    fn a_percent_in_a_name_is_kept_literally() {
        // yt-dlp reads "%(" in -o as a field; "Top 10%(2024)" must stay a name.
        let dir = tempfile::tempdir().unwrap();
        let (tools, _) = fake_ytdlp(dir.path(), "", 0, 0);
        let folder = dir.path().join("100% Hits");
        let args = |c: std::process::Command| c.get_args().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>();
        let pairs = |a: &[String], k: &str| a.windows(2).find(|w| w[0] == k).map(|w| w[1].clone());
        let audio = pairs(&args(audio_command(&tools, ID, &folder, "Top 10%(2024) [dQw4w9WgXcQ]")), "-o").unwrap();
        assert!(audio.ends_with("100%% Hits\\Top 10%%(2024) [dQw4w9WgXcQ].%(ext)s"), "{audio}");
        let video = pairs(&args(video_command(&tools, ID, &folder, "Top 10%(2024) [dQw4w9WgXcQ]")), "-o").unwrap();
        assert!(video.ends_with("Top 10%%(2024) [dQw4w9WgXcQ].video.%(ext)s"), "{video}");
    }

    #[test]
    fn a_run_reports_its_events() {
        let dir = tempfile::tempdir().unwrap();
        let out = "[youtube] x: Downloading\r\n__YT_PROGRESS__{\"downloaded\":5,\"total\":10,\"estimated\":null,\"speed\":1.0,\"eta\":5}\r\n__YT_FILE__\"C:\\\\a.opus\"\r\n";
        let (tools, _) = fake_ytdlp(dir.path(), out, 0, 0);
        let mut seen = Vec::new();
        run(super::super::command(&tools.ytdlp), &AtomicBool::new(false), &mut |e| seen.push(e)).unwrap();
        assert!(seen.contains(&Event::Progress { downloaded: 5, total: Some(10), speed: Some(1.0), eta: Some(5) }));
        assert!(seen.contains(&Event::File(PathBuf::from(r"C:\a.opus"))));
    }

    #[test]
    fn a_failed_run_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let (tools, _) = fake_ytdlp(dir.path(), "ERROR: [youtube] x: Video unavailable\r\n", 0, 1);
        let error = run(super::super::command(&tools.ytdlp), &AtomicBool::new(false), &mut |_| {}).unwrap_err();
        assert_eq!(error, "Video unavailable");
    }

    /// The real yt-dlp on a Creative Commons video (Big Buck Bunny, CC BY):
    /// set MUSIC_YT_TOOLS to a folder with yt-dlp.exe and ffmpeg.exe, run with --ignored.
    #[test]
    #[ignore]
    fn the_real_tool_searches_and_downloads() {
        let folder = PathBuf::from(std::env::var("MUSIC_YT_TOOLS").expect("MUSIC_YT_TOOLS"));
        let tools = Tools { cookies_from: None,
            ytdlp: folder.join("yt-dlp.exe"),
            ffmpeg_dir: folder.clone(),
            js_runtime: Some(("node".into(), PathBuf::from(r"C:\Program Files
odejs
ode.exe"))),
        };
        let found = search(&tools, "big buck bunny blender").unwrap();
        eprintln!("search: {} results, first {:?}", found.len(), found.first());
        assert!(!found.is_empty());
        let (videos, _) = expand(&tools, &normalize_link("https://www.youtube.com/watch?v=aqz-KE-bpKQ").unwrap(), 50).unwrap();
        eprintln!("video: {:?}", videos.first());
        let dir = tempfile::tempdir().unwrap();
        let stem = crate::youtube::naming::safe_name(&videos[0].title, &videos[0].id);
        let mut events = Vec::new();
        let started = Instant::now();
        run(audio_command(&tools, "aqz-KE-bpKQ", dir.path(), &stem), &AtomicBool::new(false), &mut |e| events.push(e)).unwrap();
        let progress = events.iter().filter(|e| matches!(e, Event::Progress { .. })).count();
        let files: Vec<_> = events.iter().filter_map(|e| if let Event::File(p) = e { Some(p.clone()) } else { None }).collect();
        eprintln!("audio in {:?}: {progress} progress events, files {files:?}", started.elapsed());
        let listing: Vec<_> = fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        eprintln!("folder: {listing:?}");
        assert!(progress > 0);
        assert!(files.iter().any(|f| f.extension().is_some_and(|e| e == "opus" || e == "m4a")));
        assert!(listing.iter().any(|n| n.ends_with(".jpg")));
        let mut events = Vec::new();
        run(video_command(&tools, "aqz-KE-bpKQ", dir.path(), &stem), &AtomicBool::new(false), &mut |e| events.push(e)).unwrap();
        let files: Vec<_> = events.iter().filter_map(|e| if let Event::File(p) = e { Some(p.clone()) } else { None }).collect();
        eprintln!("video files {files:?}");
        assert!(files.iter().any(|f| f.to_string_lossy().contains(".video.")));
    }

    #[test]
    fn cancel_stops_a_run() {
        let dir = tempfile::tempdir().unwrap();
        let (tools, _) = fake_ytdlp(dir.path(), "", 20, 0);
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancel);
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            flag.store(true, Ordering::SeqCst);
        });
        let started = Instant::now();
        let error = run(super::super::command(&tools.ytdlp), &cancel, &mut |_| {}).unwrap_err();
        assert_eq!(error, CANCELLED);
        assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
    }
}
