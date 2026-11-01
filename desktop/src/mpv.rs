//! A song's video in mpv's own window, on Linux, following the song (the sound
//! is always the audio file, through the engine). mpv draws it with far less work
//! than the app's window, but can't sit inside that window on Wayland.

use std::path::PathBuf;

use music_core::{Library, TrackId};

/// How far the video may be from the song before anything is done, in seconds.
const IN_STEP_S: f64 = 0.1;
/// How far off a speed change still fixes; further than this, it seeks.
const JUMP_S: f64 = 1.0;
/// How much the speed changes per second off the song, up to `MAX_NUDGE`.
const NUDGE_PER_S: f64 = 0.2;
/// The most the speed changes: a video this little faster or slower doesn't show.
const MAX_NUDGE: f64 = 0.1;
/// How far off a video busy seeking may be before it's sent elsewhere: seeking
/// again for small drift would restart the seek each time and freeze the video.
const SEEKING_DRIFT_S: f64 = 2.5;
/// How far ahead of the song to aim before a video's seeks have been timed.
const FIRST_LEAD_S: f64 = 0.5;
/// The furthest ahead of the song to aim.
const MAX_LEAD_S: f64 = 5.0;
/// How long after a seek lands the speed gets to fix what's left, in ms.
const SETTLE_MS: f64 = 2000.0;

/// What mpv says about the video.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub time_s: Option<f64>,
    pub duration_s: Option<f64>,
    pub seeking: bool,
}

/// What to tell mpv.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub seek: Option<f64>,
    pub speed: f64,
    pub pause: bool,
}

/// Keeps one video with its song: small drift by playing a little faster or
/// slower, which doesn't show; large drift by seeking.
#[derive(Debug)]
pub struct Pacer {
    lead_s: f64,
    began_ms: Option<f64>,
    landed_ms: f64,
}

impl Default for Pacer {
    fn default() -> Self {
        Self { lead_s: FIRST_LEAD_S, began_ms: None, landed_ms: f64::NEG_INFINITY }
    }
}

impl Pacer {
    /// The step for a song at `at_s` in the video's time (before 0 and past the
    /// video's end, it rests on the video's first or last frame).
    pub fn step(&mut self, at_s: f64, playing: bool, seen: Seen, now_ms: f64) -> Step {
        if let (Some(began), false) = (self.began_ms, seen.seeking) {
            self.began_ms = None;
            self.landed_ms = now_ms;
            self.lead_s = ((now_ms - began) / 1000.0).min(MAX_LEAD_S);
        }
        let duration = seen.duration_s.unwrap_or(f64::INFINITY);
        let moving = playing && at_s >= 0.0 && at_s < duration;
        let rest = Step { seek: None, speed: 1.0, pause: !moving };
        let Some(time) = seen.time_s else { return rest };
        let target = at_s.clamp(0.0, duration);
        let off = target - time;

        if !moving {
            let allowed = if at_s >= duration { JUMP_S } else { IN_STEP_S };
            let seek = (off.abs() > allowed && !seen.seeking).then_some(target);
            return self.seeking(Step { seek, ..rest }, now_ms);
        }
        let busy = seen.seeking || now_ms - self.landed_ms < SETTLE_MS;
        if off.abs() > if busy { SEEKING_DRIFT_S } else { JUMP_S } {
            let seek = Some((target + self.lead_s).min(duration));
            return self.seeking(Step { seek, ..rest }, now_ms);
        }
        if seen.seeking || off.abs() <= IN_STEP_S {
            return rest;
        }
        let speed = 1.0 + (off * NUDGE_PER_S).clamp(-MAX_NUDGE, MAX_NUDGE);
        Step { speed: (speed * 100.0).round() / 100.0, ..rest }
    }

    /// Note when `step` starts a seek, to time it.
    fn seeking(&mut self, step: Step, now_ms: f64) -> Step {
        if step.seek.is_some() {
            self.began_ms = Some(now_ms);
        }
        step
    }
}

/// What the window should be doing: `file` at `at_s` in the video's time, or
/// closed with no `file`.
#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    pub file: Option<PathBuf>,
    pub at_s: f64,
    pub playing: bool,
}

/// The window for song `id` (none for no video) at `position_ms` in the song.
pub fn want_for(library: &Library, id: Option<TrackId>, playing: bool, position_ms: u64) -> Want {
    let track = id.and_then(|id| library.get(id)).filter(|track| track.video.is_some());
    Want {
        file: track.and_then(|track| track.video.clone()),
        at_s: (position_ms as f64 + track.map_or(0, |track| track.video_offset_ms) as f64) / 1000.0,
        playing,
    }
}

#[cfg(target_os = "linux")]
pub use window::{available, MpvVideo};
#[cfg(all(test, target_os = "linux"))]
use window::Follower;

/// Elsewhere the app's window plays videos.
#[cfg(not(target_os = "linux"))]
pub fn available() -> bool {
    false
}

#[cfg(not(target_os = "linux"))]
#[derive(Default)]
pub struct MpvVideo;

#[cfg(not(target_os = "linux"))]
impl MpvVideo {
    pub fn show(&self, _want: Want) {}
}

#[cfg(target_os = "linux")]
mod window {
    use std::io::{self, BufRead, BufReader, ErrorKind, Write};
    use std::os::fd::AsRawFd;
    use std::os::unix::net::UnixStream;
    use std::os::unix::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::{self, Sender};
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    use serde_json::{json, Value};

    use super::{Pacer, Seen, Want};

    /// How long to wait for mpv to answer; it answers late while opening a file.
    const REPLY_TIMEOUT: Duration = Duration::from_millis(300);

    const ARGS: &[&str] = &[
        "--no-config",
        "--terminal=no",
        "--idle=yes",
        "--force-window=yes",
        "--keep-open=always",
        "--aid=no",
        "--sid=no",
        "--hwdec=auto",
        "--vo=gpu-next,gpu,",
        "--load-scripts=no",
        "--osc=no",
        "--osd-level=0",
        "--osd-bar=no",
        "--title=Music Player video",
        "--autofit=1280x720",
        "--auto-window-resize=no",
        "--stop-screensaver=no",
        "--resume-playback=no",
    ];

    /// Whether mpv can be started.
    pub fn available() -> bool {
        static FOUND: OnceLock<bool> = OnceLock::new();
        *FOUND.get_or_init(|| {
            Command::new("mpv")
                .arg("--version")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        })
    }

    /// The window, run from its own thread so a slow mpv never holds up the app.
    #[derive(Default)]
    pub struct MpvVideo {
        wants: OnceLock<Sender<Want>>,
    }

    impl MpvVideo {
        pub fn show(&self, want: Want) {
            let wants = self.wants.get_or_init(|| {
                let (send, wants) = mpsc::channel::<Want>();
                std::thread::spawn(move || {
                    let mut follower = Follower::new(&[]);
                    while let Ok(mut want) = wants.recv() {
                        // Behind? Only the latest position matters.
                        while let Ok(newer) = wants.try_recv() {
                            want = newer;
                        }
                        follower.apply(&want);
                    }
                });
                send
            });
            let _ = wants.send(want);
        }
    }

    /// Keeps at most one mpv doing what's wanted.
    pub struct Follower {
        extra: &'static [&'static str],
        pub(super) player: Option<Player>,
        /// A video whose window was closed (or wouldn't open): it stays closed
        /// until something else is wanted.
        closed: Option<PathBuf>,
    }

    impl Follower {
        pub fn new(extra: &'static [&'static str]) -> Self {
            Self { extra, player: None, closed: None }
        }

        pub fn apply(&mut self, want: &Want) {
            let Some(file) = &want.file else {
                self.player = None;
                self.closed = None;
                return;
            };
            if self.closed.as_ref() == Some(file) {
                return;
            }
            self.closed = None;
            if self.player.as_mut().is_some_and(Player::ended) {
                let was = self.player.take().map(|player| player.file.clone());
                if was.as_ref() == Some(file) {
                    self.closed = Some(file.clone());
                    return;
                }
            }
            let done = match &mut self.player {
                Some(player) => player.follow(file, want),
                None => Player::start(self.extra).and_then(|mut player| {
                    let done = player.follow(file, want);
                    self.player = Some(player);
                    done
                }),
            };
            if done.is_err() {
                self.player = None;
                self.closed = Some(file.clone());
            }
        }
    }

    /// One running mpv, told what to do over a socket only it and the app have.
    pub struct Player {
        child: Child,
        socket: BufReader<UnixStream>,
        /// An answer read only partway when the wait ran out.
        partial: Vec<u8>,
        last_request: u64,
        file: PathBuf,
        pacer: Pacer,
        started: Instant,
    }

    impl Player {
        fn start(extra: &[&str]) -> io::Result<Self> {
            let (ours, theirs) = UnixStream::pair()?;
            ours.set_read_timeout(Some(REPLY_TIMEOUT))?;
            ours.set_write_timeout(Some(REPLY_TIMEOUT))?;
            let fd = theirs.as_raw_fd();
            let mut command = Command::new("mpv");
            command
                .args(ARGS)
                .arg(format!("--input-ipc-client=fd://{fd}"))
                .args(extra)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            // SAFETY: both calls are async-signal-safe and only touch this new
            // process: it gets a signal when the app's thread that started it
            // ends (that thread lives as long as the app, so no window outlives
            // the app, even after a crash) and keeps its end of the socket.
            unsafe {
                command.pre_exec(move || {
                    if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) != 0 || libc::fcntl(fd, libc::F_SETFD, 0) != 0 {
                        return Err(io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            let child = command.spawn()?;
            drop(theirs);
            Ok(Self {
                child,
                socket: BufReader::new(ours),
                partial: Vec::new(),
                last_request: 0,
                file: PathBuf::new(),
                pacer: Pacer::default(),
                started: Instant::now(),
            })
        }

        fn ended(&mut self) -> bool {
            !matches!(self.child.try_wait(), Ok(None))
        }

        fn follow(&mut self, file: &Path, want: &Want) -> io::Result<()> {
            if self.file != file {
                return self.load(file, want);
            }
            let seen = Seen {
                time_s: self.number("time-pos")?,
                duration_s: self.number("duration")?,
                seeking: self.get("seeking")?.and_then(|value| value.as_bool()).unwrap_or(false),
            };
            let now_ms = self.started.elapsed().as_secs_f64() * 1000.0;
            let step = self.pacer.step(want.at_s, want.playing, seen, now_ms);
            // Every time: this also undoes the keys pressed in mpv's window.
            self.send(json!(["set_property", "pause", step.pause]))?;
            self.send(json!(["set_property", "speed", step.speed]))?;
            if let Some(to) = step.seek {
                self.send(json!(["seek", to, "absolute+exact"]))?;
            }
            Ok(())
        }

        fn load(&mut self, file: &Path, want: &Want) -> io::Result<()> {
            self.file = file.to_path_buf();
            self.pacer = Pacer::default();
            self.send(json!(["set_property", "start", want.at_s.max(0.0).to_string()]))?;
            self.send(json!(["set_property", "pause", !want.playing || want.at_s < 0.0]))?;
            self.send(json!(["set_property", "speed", 1.0]))?;
            self.send(json!(["loadfile", file.to_string_lossy(), "replace"])).map(|_| ())
        }

        fn send(&mut self, command: Value) -> io::Result<u64> {
            self.last_request += 1;
            let mut line = json!({ "command": command, "request_id": self.last_request }).to_string();
            line.push('\n');
            self.socket.get_mut().write_all(line.as_bytes())?;
            Ok(self.last_request)
        }

        /// A property, or None while mpv doesn't have it or is slow to answer.
        fn get(&mut self, property: &str) -> io::Result<Option<Value>> {
            let request = self.send(json!(["get_property", property]))?;
            let deadline = Instant::now() + REPLY_TIMEOUT;
            while Instant::now() < deadline {
                match self.socket.read_until(b'\n', &mut self.partial) {
                    Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                    Ok(_) => {}
                    Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => return Ok(None),
                    Err(e) => return Err(e),
                }
                // Other answers and mpv's events go by here too.
                let line: Value = serde_json::from_slice(&self.partial).unwrap_or(Value::Null);
                self.partial.clear();
                if line["request_id"] == request {
                    return Ok(line.get("data").cloned());
                }
            }
            Ok(None)
        }

        pub(super) fn number(&mut self, property: &str) -> io::Result<Option<f64>> {
            Ok(self.get(property)?.and_then(|value| value.as_f64()))
        }

        #[cfg(test)]
        pub(super) fn quit(&mut self) -> io::Result<()> {
            self.send(json!(["quit"])).map(|_| ())
        }

        #[cfg(test)]
        pub(super) fn pid(&self) -> u32 {
            self.child.id()
        }
    }

    impl Drop for Player {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SONG: f64 = 30.0;

    fn at(time_s: f64) -> Seen {
        Seen { time_s: Some(time_s), duration_s: Some(100.0), seeking: false }
    }

    fn step(pacer: &mut Pacer, seen: Seen) -> Step {
        pacer.step(SONG, true, seen, 0.0)
    }

    #[test]
    fn a_video_in_step_plays_at_normal_speed() {
        assert_eq!(step(&mut Pacer::default(), at(SONG + 0.05)), Step { seek: None, speed: 1.0, pause: false });
    }

    #[test]
    fn a_video_a_little_behind_speeds_up_instead_of_seeking() {
        let step = step(&mut Pacer::default(), at(SONG - 0.25));
        assert_eq!(step.seek, None);
        assert_eq!(step.speed, 1.05);
    }

    #[test]
    fn a_video_a_little_ahead_slows_down_instead_of_seeking() {
        let step = step(&mut Pacer::default(), at(SONG + 0.25));
        assert_eq!(step.seek, None);
        assert_eq!(step.speed, 0.95);
    }

    #[test]
    fn the_speed_change_stays_too_small_to_notice() {
        assert_eq!(step(&mut Pacer::default(), at(SONG - 0.9)).speed, 1.1);
        assert_eq!(step(&mut Pacer::default(), at(SONG + 0.9)).speed, 0.9);
    }

    #[test]
    fn a_video_far_from_the_song_seeks_ahead_of_it() {
        assert_eq!(step(&mut Pacer::default(), at(SONG - 5.0)).seek, Some(SONG + FIRST_LEAD_S));
    }

    #[test]
    fn a_seek_never_aims_past_the_videos_end() {
        let seen = Seen { time_s: Some(10.0), duration_s: Some(30.2), seeking: false };
        assert_eq!(step(&mut Pacer::default(), seen).seek, Some(30.2));
    }

    #[test]
    fn a_video_still_seeking_is_left_alone_unless_the_song_jumped() {
        let mut pacer = Pacer::default();
        let near = Seen { time_s: Some(SONG - 2.0), duration_s: Some(100.0), seeking: true };
        assert_eq!(step(&mut pacer, near), Step { seek: None, speed: 1.0, pause: false });
        let far = Seen { time_s: Some(SONG - 20.0), duration_s: Some(100.0), seeking: true };
        assert!(step(&mut pacer, far).seek.is_some());
    }

    #[test]
    fn the_next_seek_aims_ahead_by_how_long_the_last_took() {
        let mut pacer = Pacer::default();
        assert!(pacer.step(SONG, true, at(0.0), 0.0).seek.is_some());
        pacer.step(SONG, true, Seen { seeking: true, ..at(SONG) }, 200.0);
        pacer.step(SONG, true, at(SONG), 800.0);
        let next = pacer.step(SONG, true, at(0.0), 10_000.0);
        assert_eq!(next.seek, Some(SONG + 0.8));
    }

    #[test]
    fn a_seek_that_landed_late_doesnt_seek_again_at_once() {
        let mut pacer = Pacer::default();
        pacer.step(SONG, true, at(0.0), 0.0);
        pacer.step(SONG, true, at(SONG - 2.0), 1000.0);
        let settling = pacer.step(SONG, true, at(SONG - 2.0), 1200.0);
        assert_eq!(settling.seek, None);
        assert_eq!(settling.speed, 1.1);
        assert!(pacer.step(SONG, true, at(SONG - 2.0), 3100.0).seek.is_some());
    }

    #[test]
    fn a_paused_song_pauses_the_video_at_its_exact_place() {
        let mut pacer = Pacer::default();
        assert_eq!(pacer.step(SONG, false, at(SONG), 0.0), Step { seek: None, speed: 1.0, pause: true });
        assert_eq!(pacer.step(SONG, false, at(SONG - 0.5), 0.0), Step { seek: Some(SONG), speed: 1.0, pause: true });
    }

    #[test]
    fn before_a_videos_start_it_waits_on_the_first_frame() {
        let step = Pacer::default().step(-3.0, true, at(0.0), 0.0);
        assert_eq!(step, Step { seek: None, speed: 1.0, pause: true });
    }

    #[test]
    fn past_a_videos_end_it_rests_on_the_last_frame() {
        let step = Pacer::default().step(120.0, true, at(100.0), 0.0);
        assert_eq!(step, Step { seek: None, speed: 1.0, pause: true });
    }

    #[test]
    fn past_a_videos_end_its_last_frame_needs_no_exact_seek() {
        let step = Pacer::default().step(120.0, true, at(99.5), 0.0);
        assert_eq!(step.seek, None);
    }

    #[test]
    fn a_video_not_loaded_yet_is_only_told_to_play() {
        let seen = Seen { time_s: None, duration_s: None, seeking: false };
        assert_eq!(step(&mut Pacer::default(), seen), Step { seek: None, speed: 1.0, pause: false });
    }

    fn library_with_video(offset_ms: i64) -> music_core::Library {
        music_core::Library {
            root: std::path::PathBuf::new(),
            tracks: vec![music_core::Track {
                id: 0,
                path: std::path::PathBuf::from("song.opus"),
                folder: String::new(),
                meta: music_core::TrackMeta::default(),
                video: Some(std::path::PathBuf::from("song.video.mp4")),
                video_offset_ms: offset_ms,
            }],
        }
    }

    #[test]
    fn a_want_finds_the_songs_video_and_its_offset() {
        let want = want_for(&library_with_video(-2000), Some(0), true, 5000);
        assert_eq!(want.file.as_deref(), Some(std::path::Path::new("song.video.mp4")));
        assert_eq!(want.at_s, 3.0);
        assert!(want.playing);
    }

    #[test]
    fn a_want_for_no_song_has_no_file() {
        assert_eq!(want_for(&library_with_video(0), None, true, 0).file, None);
        assert_eq!(want_for(&library_with_video(0), Some(9), true, 0).file, None);
    }

    /// Real mpv, no window: `cargo test -p music-desktop mpv:: -- --ignored`
    /// (needs mpv and ffmpeg).
    #[cfg(target_os = "linux")]
    mod real_mpv {
        use std::path::{Path, PathBuf};
        use std::process::Command;
        use std::thread::sleep;
        use std::time::{Duration, Instant};

        use super::super::*;

        fn make_video(dir: &Path, name: &str) -> PathBuf {
            let file = dir.join(name);
            let made = Command::new("ffmpeg")
                .args(["-v", "error", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=30:duration=90", "-g", "30"])
                .arg(&file)
                .status()
                .expect("ffmpeg");
            assert!(made.success());
            file
        }

        fn follower() -> Follower {
            Follower::new(&["--vo=null"])
        }

        /// Follow a song from `from_s` for `seconds`, as the player's position events do.
        fn follow(follower: &mut Follower, file: &Path, from_s: f64, seconds: f64) -> f64 {
            let began = Instant::now();
            let at = |began: Instant| from_s + began.elapsed().as_secs_f64();
            while began.elapsed().as_secs_f64() < seconds {
                follower.apply(&Want { file: Some(file.to_path_buf()), at_s: at(began), playing: true });
                sleep(Duration::from_millis(200));
            }
            at(began)
        }

        fn time(follower: &mut Follower) -> f64 {
            follower.player.as_mut().expect("mpv is running").number("time-pos").unwrap().expect("a time")
        }

        #[test]
        #[ignore]
        fn the_video_starts_at_the_song_and_stays_with_it() {
            let dir = tempfile::tempdir().unwrap();
            let file = make_video(dir.path(), "a.mp4");
            let mut follower = follower();
            let song = follow(&mut follower, &file, 20.0, 4.0);
            let off = (time(&mut follower) - song).abs();
            assert!(off < 0.4, "{off} s off the song");
        }

        #[test]
        #[ignore]
        fn the_video_follows_a_seek_in_the_song() {
            let dir = tempfile::tempdir().unwrap();
            let file = make_video(dir.path(), "a.mp4");
            let mut follower = follower();
            follow(&mut follower, &file, 5.0, 1.0);
            let song = follow(&mut follower, &file, 60.0, 3.0);
            let off = (time(&mut follower) - song).abs();
            assert!(off < 0.4, "{off} s off the song");
        }

        #[test]
        #[ignore]
        fn a_paused_song_stops_the_video() {
            let dir = tempfile::tempdir().unwrap();
            let file = make_video(dir.path(), "a.mp4");
            let mut follower = follower();
            let song = follow(&mut follower, &file, 10.0, 1.0);
            let want = Want { file: Some(file.clone()), at_s: song, playing: false };
            follower.apply(&want);
            sleep(Duration::from_millis(300));
            follower.apply(&want);
            sleep(Duration::from_millis(300));
            let before = time(&mut follower);
            sleep(Duration::from_millis(500));
            assert_eq!(time(&mut follower), before);
        }

        #[test]
        #[ignore]
        fn a_closed_window_stays_closed_until_another_video() {
            let dir = tempfile::tempdir().unwrap();
            let (one, two) = (make_video(dir.path(), "a.mp4"), make_video(dir.path(), "b.mp4"));
            let mut follower = follower();
            follow(&mut follower, &one, 0.0, 0.5);
            follower.player.as_mut().unwrap().quit().unwrap();
            sleep(Duration::from_millis(500));
            follow(&mut follower, &one, 1.0, 0.5);
            assert!(follower.player.is_none(), "the same song's video reopened");
            follow(&mut follower, &two, 0.0, 0.5);
            assert!(follower.player.is_some(), "the next song's video didn't open");
        }

        #[test]
        #[ignore]
        fn no_video_closes_mpv() {
            let dir = tempfile::tempdir().unwrap();
            let file = make_video(dir.path(), "a.mp4");
            let mut follower = follower();
            follow(&mut follower, &file, 0.0, 0.5);
            let pid = follower.player.as_ref().unwrap().pid();
            follower.apply(&Want { file: None, at_s: 0.0, playing: false });
            assert!(follower.player.is_none());
            assert!(!Path::new(&format!("/proc/{pid}/exe")).exists(), "mpv is still running");
        }
    }
}
