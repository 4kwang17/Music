//! The timing pass: songs whose lyrics are plain are timed on this PC, one
//! at a time in the background, after the lyrics lookups are done; only a
//! timing sure enough to keep is stored.

use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use music_core::lyrics::{LyricLine, Lyrics};

use crate::lyrics::pass::{InFlight, Stat};
use crate::lyrics::{Clock, LyricsCache, TrackInfo};
use crate::recognize::PassIdle;

/// Each line's start (ms) for the lines of plain lyrics, `None` when the timing
/// isn't sure enough to keep; `Err` when the timer itself can't work (models).
pub type Time = Arc<dyn Fn(&Path, &[String]) -> Result<Option<Vec<u64>>, String> + Send + Sync>;

/// After the timer fails, the first pause and the longest.
const FIRST_PAUSE_MS: u64 = 10 * 60 * 1000;
const LONGEST_PAUSE_MS: u64 = 6 * 60 * 60 * 1000;
const LOOK_AGAIN: Duration = Duration::from_secs(30);

/// The lines of plain lyrics that get a time: not blank lines, nor lines
/// that are all brackets (`[Chorus]`), as Sync… has them.
pub fn lines_of(text: &str) -> Vec<String> {
    let bracketed = |l: &str| l.starts_with('[') && l.ends_with(']') && !l[1..l.len() - 1].contains(']');
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !bracketed(l)).map(str::to_string).collect()
}

/// A song being timed: its lines, and the lyrics and file they came from.
struct Job {
    track: TrackInfo,
    lines: Vec<String>,
    lyrics: Lyrics,
    stamp: Option<(u64, u64)>,
}

struct State {
    tracks: Vec<TrackInfo>,
    enabled: bool,
    paused_until_ms: u64,
    pause_ms: u64,
    generation: u64,
}

pub struct Parts {
    pub cache: Arc<Mutex<LyricsCache>>,
    pub time: Time,
    pub pass_idle: PassIdle,
    pub in_flight: Arc<InFlight>,
    pub clock: Arc<dyn Clock>,
    pub stat: Stat,
    pub on_timed: Box<dyn Fn(&Path) + Send + Sync>,
    /// Songs timed, of those that are or were plain, and still waiting.
    pub on_progress: Box<dyn Fn(usize, usize, usize) + Send + Sync>,
    /// Nothing to time for now (the models can be let go).
    pub on_idle: Box<dyn Fn() + Send + Sync>,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    parts: Parts,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn cache(&self) -> MutexGuard<'_, LyricsCache> {
        self.parts.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn counts(&self) -> (usize, usize, usize) {
        let paths: Vec<_> = self.state().tracks.iter().map(|t| t.path.clone()).collect();
        self.cache().timing_counts(&paths)
    }

    /// The next song to time, claimed; none while the pass should wait.
    fn next(&self) -> Option<Job> {
        let tracks = {
            let state = self.state();
            if !state.enabled || self.parts.clock.now_ms() < state.paused_until_ms {
                return None;
            }
            state.tracks.clone()
        };
        if !(self.parts.pass_idle)() {
            return None;
        }
        tracks.into_iter().find_map(|track| {
            // The cache first; the file is looked at only for songs waiting.
            if !self.cache().may_need_timing(&track.path) {
                return None;
            }
            let stamp = (self.parts.stat)(&track.path);
            let lyrics = {
                let cache = self.cache();
                if !cache.needs_timing(&track.path, stamp) {
                    return None;
                }
                cache.lyrics_now(&track.path)?
            };
            let Lyrics::Plain { text } = &lyrics else { return None };
            let lines = lines_of(text);
            self.parts.in_flight.begin(&track.path).then_some(Job { track, lines, lyrics, stamp })
        })
    }

    /// Note that the job's song couldn't be timed (unless its lyrics changed meanwhile).
    fn mark_failed(&self, job: &Job) {
        let mut cache = self.cache();
        if cache.lyrics_now(&job.track.path).as_ref() == Some(&job.lyrics) {
            cache.mark_timing_failed(&job.track.path, self.parts.clock.now_ms());
            let _ = cache.save();
        }
    }

    /// Time the song; false when the timer itself failed (nothing stored then).
    fn handle(&self, job: &Job) -> bool {
        let (t, lines) = (&job.track, &job.lines[..]);
        let answer = (self.parts.time)(&t.path, lines);
        let now = self.parts.clock.now_ms();
        let times = match answer {
            Ok(times) => times,
            Err(e) => {
                eprintln!("timing {}: {e}", t.path.display());
                return false;
            }
        };
        // Turned off meanwhile: nothing stored.
        if !self.state().enabled {
            return true;
        }
        match times.filter(|times| times.len() == lines.len() && !lines.is_empty()) {
            Some(times) => {
                let timed = lines.iter().zip(times).map(|(text, at_ms)| LyricLine { at_ms, text: text.clone() }).collect();
                let stored = {
                    let mut cache = self.cache();
                    let stored = cache.record_timed(&t.path, job.stamp, &job.lyrics, timed, now);
                    let _ = cache.save();
                    stored
                };
                if stored {
                    (self.parts.on_timed)(&t.path);
                }
            }
            None => self.mark_failed(job),
        }
        true
    }
}

/// The timing pass; starts disabled.
pub struct Timer {
    shared: Arc<Shared>,
}

impl Timer {
    pub fn start(parts: Parts) -> Timer {
        let state = State { tracks: Vec::new(), enabled: false, paused_until_ms: 0, pause_ms: FIRST_PAUSE_MS, generation: 0 };
        let shared = Arc::new(Shared { state: Mutex::new(state), wake: Condvar::new(), parts });
        let worker = Arc::clone(&shared);
        thread::Builder::new()
            .name("timing".into())
            .spawn(move || run(&worker))
            .expect("failed to start the timing thread");
        Timer { shared }
    }

    pub fn set_library(&self, tracks: Vec<TrackInfo>) {
        self.shared.state().tracks = tracks;
        self.poke();
    }

    pub fn set_enabled(&self, on: bool) {
        self.shared.state().enabled = on;
        self.poke();
    }

    pub fn poke(&self) {
        self.shared.state().generation += 1;
        self.shared.wake.notify_all();
    }

    /// Songs timed on this PC, of those that are or were plain, and still waiting.
    pub fn progress(&self) -> (usize, usize, usize) {
        self.shared.counts()
    }
}

fn run(shared: &Shared) {
    // Below normal, the pass makes way for music (Windows lets a starved
    // thread wait up to ~4 s on a busy PC: not in the tests, which wait 3 s).
    #[cfg(not(test))]
    crate::model::lower_this_thread();
    loop {
        let seen = shared.state().generation;
        let Some(job) = shared.next() else {
            (shared.parts.on_idle)();
            let state = shared.state();
            if state.generation == seen {
                let _ = shared.wake.wait_timeout(state, LOOK_AGAIN).unwrap_or_else(PoisonError::into_inner);
            }
            continue;
        };
        // A bug while timing one song marks that song and lets it go, instead
        // of stopping the pass with the song still claimed.
        let ok = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| shared.handle(&job))) {
            Ok(ok) => ok,
            Err(_) => {
                shared.mark_failed(&job);
                true
            }
        };
        shared.parts.in_flight.end(&job.track.path);
        {
            let mut state = shared.state();
            if ok {
                state.pause_ms = FIRST_PAUSE_MS;
            } else {
                state.paused_until_ms = shared.parts.clock.now_ms() + state.pause_ms;
                state.pause_ms = (state.pause_ms * 2).min(LONGEST_PAUSE_MS);
            }
        }
        let (timed, all, left) = shared.counts();
        (shared.parts.on_progress)(timed, all, left);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    use super::*;
    use crate::lyrics::testing::FakeClock;
    use crate::lyrics::{Source, file_stamp};

    type Script = Mutex<VecDeque<Result<Option<Vec<u64>>, String>>>;
    type During = Mutex<Option<Box<dyn Fn(&Mutex<LyricsCache>, &Path) + Send>>>;

    struct Setup {
        _dir: tempfile::TempDir,
        song: PathBuf,
        cache: Arc<Mutex<LyricsCache>>,
        script: Arc<Script>,
        asked: Arc<Mutex<Vec<Vec<String>>>>,
        idle: Arc<AtomicBool>,
        clock: Arc<FakeClock>,
        during: Arc<During>,
        idle_calls: Arc<Mutex<usize>>,
        in_flight: Arc<InFlight>,
        timer: Timer,
    }

    /// A song with plain lyrics (two lines and a blank one) and a timer for it.
    fn setup(lyrics: Lyrics, pinned: bool) -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("a.flac");
        fs::write(&song, b"x").unwrap();
        let cache = Arc::new(Mutex::new(LyricsCache::load(&dir.path().join("c.json"))));
        cache.lock().unwrap().record(&song, lyrics, Some(Source::Lrclib(1)), 0, pinned);
        let script: Arc<Script> = Arc::default();
        let asked: Arc<Mutex<Vec<Vec<String>>>> = Arc::default();
        let idle = Arc::new(AtomicBool::new(true));
        let clock = FakeClock::new();
        let (s, a, i) = (Arc::clone(&script), Arc::clone(&asked), Arc::clone(&idle));
        let during: Arc<During> = Arc::default();
        let idle_calls: Arc<Mutex<usize>> = Arc::default();
        let in_flight: Arc<InFlight> = Arc::default();
        let (d, c, ic) = (Arc::clone(&during), Arc::clone(&cache), Arc::clone(&idle_calls));
        let timer = Timer::start(Parts {
            cache: Arc::clone(&cache),
            time: Arc::new(move |path, lines| {
                a.lock().unwrap().push(lines.to_vec());
                if let Some(hook) = d.lock().unwrap().as_ref() {
                    hook(&c, path);
                }
                s.lock().unwrap().pop_front().unwrap_or(Ok(None))
            }),
            pass_idle: Arc::new(move || i.load(Ordering::SeqCst)),
            in_flight: Arc::clone(&in_flight),
            clock: clock.clone(),
            stat: Box::new(file_stamp),
            on_timed: Box::new(|_| {}),
            on_progress: Box::new(|_, _, _| {}),
            on_idle: Box::new(move || *ic.lock().unwrap() += 1),
        });
        let track = TrackInfo { path: song.clone(), title: "T".into(), artist: None, album: None, duration_ms: Some(100_000) };
        timer.set_library(vec![track]);
        Setup { _dir: dir, song, cache, script, asked, idle, clock, during, idle_calls, in_flight, timer }
    }

    fn plain() -> Lyrics {
        Lyrics::Plain { text: "first line\n\nsecond line".into() }
    }

    fn wait_for(what: &str, cond: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !cond() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn timing(s: &Setup) -> Option<crate::lyrics::cache::TimingTry> {
        s.cache.lock().unwrap().get(&s.song).and_then(|e| e.timing.clone())
    }

    #[test]
    fn a_sure_timing_makes_the_lyrics_synced() {
        let s = setup(plain(), false);
        s.script.lock().unwrap().push_back(Ok(Some(vec![1200, 5000])));
        s.timer.set_enabled(true);
        wait_for("the timing", || timing(&s).is_some());
        assert_eq!(*s.asked.lock().unwrap(), vec![vec!["first line".to_string(), "second line".to_string()]]);
        let cache = s.cache.lock().unwrap();
        let entry = cache.get(&s.song).unwrap();
        let Lyrics::Synced { lines } = &entry.lyrics else { panic!("{:?}", entry.lyrics) };
        assert_eq!(lines.iter().map(|l| (l.at_ms, l.text.as_str())).collect::<Vec<_>>(), vec![(1200, "first line"), (5000, "second line")]);
        assert_eq!(entry.source, Some(Source::Timed));
        drop(cache);
        assert_eq!(s.timer.progress(), (1, 1, 0));
    }

    #[test]
    fn an_unsure_timing_keeps_them_plain_and_isnt_tried_again() {
        let s = setup(plain(), false);
        s.timer.set_enabled(true);
        wait_for("the try", || timing(&s).is_some());
        assert_eq!(timing(&s).map(|t| t.ok), Some(false));
        assert_eq!(s.cache.lock().unwrap().get(&s.song).unwrap().lyrics, plain());
        s.timer.poke();
        thread::sleep(Duration::from_millis(50));
        assert_eq!(s.asked.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_broken_timer_pauses_and_marks_nothing() {
        let s = setup(plain(), false);
        s.script.lock().unwrap().push_back(Err("no models".into()));
        s.timer.set_enabled(true);
        wait_for("the try", || s.asked.lock().unwrap().len() == 1);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(timing(&s), None);
        s.clock.advance(Duration::from_secs(11 * 60));
        s.timer.poke();
        wait_for("the try after the pause", || s.asked.lock().unwrap().len() == 2);
    }

    #[test]
    fn nothing_while_off_or_while_the_lookups_run() {
        let s = setup(plain(), false);
        thread::sleep(Duration::from_millis(50));
        assert!(s.asked.lock().unwrap().is_empty(), "off");
        s.idle.store(false, Ordering::SeqCst);
        s.timer.set_enabled(true);
        thread::sleep(Duration::from_millis(50));
        assert!(s.asked.lock().unwrap().is_empty(), "the lookups first");
        s.idle.store(true, Ordering::SeqCst);
        s.timer.poke();
        wait_for("the try", || s.asked.lock().unwrap().len() == 1);
    }

    #[test]
    fn synced_or_chosen_lyrics_are_left_alone() {
        let synced = Lyrics::Synced { lines: vec![LyricLine { at_ms: 0, text: "a".into() }] };
        for (lyrics, pinned) in [(synced, false), (plain(), true)] {
            let s = setup(lyrics, pinned);
            s.timer.set_enabled(true);
            thread::sleep(Duration::from_millis(50));
            assert!(s.asked.lock().unwrap().is_empty());
        }
    }

    #[test]
    fn section_headers_and_blank_lines_get_no_time() {
        assert_eq!(lines_of("[Chorus]\nfirst\n\n  second  \n[00:12.00]\n(ooh)"), vec!["first", "second", "(ooh)"]);
    }

    #[test]
    fn the_engine_lets_go_when_there_is_nothing_to_time() {
        let s = setup(Lyrics::Synced { lines: vec![LyricLine { at_ms: 0, text: "a".into() }] }, false);
        s.timer.set_enabled(true);
        wait_for("an idle look", || *s.idle_calls.lock().unwrap() > 0);
    }

    #[test]
    fn a_timing_doesnt_land_on_lyrics_chosen_meanwhile() {
        let s = setup(plain(), false);
        s.script.lock().unwrap().push_back(Ok(Some(vec![1200, 5000])));
        // The person keeps their own lyrics while the song is being timed.
        *s.during.lock().unwrap() = Some(Box::new(|cache: &Mutex<LyricsCache>, song: &Path| {
            cache.lock().unwrap().record(song, Lyrics::Plain { text: "their own".into() }, Some(Source::Own), 1, true);
        }));
        s.timer.set_enabled(true);
        // Their own plain lyrics are then worth timing too (and found unsure here): so at least one try.
        wait_for("the try", || !s.asked.lock().unwrap().is_empty());
        wait_for("the end of the tries", || timing(&s).is_some());
        let cache = s.cache.lock().unwrap();
        assert_eq!(cache.get(&s.song).unwrap().lyrics, Lyrics::Plain { text: "their own".into() });
    }

    #[test]
    fn a_panic_releases_the_song_and_marks_it() {
        let s = setup(plain(), false);
        *s.during.lock().unwrap() = Some(Box::new(|_: &Mutex<LyricsCache>, _: &Path| panic!("a bug")));
        s.timer.set_enabled(true);
        wait_for("the mark", || timing(&s).is_some());
        assert_eq!(timing(&s).map(|t| t.ok), Some(false));
        wait_for("the song let go", || s.in_flight.begin(&s.song));
    }
}
