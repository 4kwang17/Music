//! Looks up the lyrics of every song in the library, one at a time, in the
//! background: the playing and next songs first.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use music_core::lyrics::Lyrics;

use super::cache::{Entry, LyricsCache, file_stamp};
use super::lrclib::{self, Clock, LookupError, Lrclib, Source, TrackInfo};

const BACKOFF_START: Duration = Duration::from_secs(30);
const BACKOFF_MAX: Duration = Duration::from_secs(10 * 60);
/// The cache is saved after this many results (and whenever the pass idles).
const SAVE_EVERY: usize = 20;

/// Finds one song's lyrics; LRCLIB in the app, scripted in tests.
pub trait Finder: Send + Sync {
    fn find(&self, t: &TrackInfo) -> Result<(Lyrics, Option<Source>), LookupError>;
}

impl Finder for Lrclib {
    fn find(&self, t: &TrackInfo) -> Result<(Lyrics, Option<Source>), LookupError> {
        lrclib::find(self, t)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    pub checked: usize,
    pub total: usize,
}

struct State {
    tracks: Vec<TrackInfo>,
    /// Songs to check before the rest, in order.
    priority: VecDeque<PathBuf>,
    /// The next library position to look at.
    cursor: usize,
    /// Songs that still need a check.
    pending: usize,
    enabled: bool,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    cache: Arc<Mutex<LyricsCache>>,
    clock: Arc<dyn Clock>,
    on_progress: Box<dyn Fn(Progress) + Send + Sync>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn cache(&self) -> MutexGuard<'_, LyricsCache> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn needs_check(&self, path: &Path) -> bool {
        self.cache().needs_check(path, file_stamp(path), self.clock.now_ms())
    }

    fn progress(&self, state: &State) -> Progress {
        Progress { checked: state.tracks.len() - state.pending, total: state.tracks.len() }
    }

    /// The next song to look up: a prioritized one, else the next in the library.
    fn next(&self, state: &mut State) -> Option<TrackInfo> {
        while let Some(path) = state.priority.pop_front() {
            if let Some(t) = state.tracks.iter().find(|t| t.path == path)
                && self.needs_check(&path)
            {
                return Some(t.clone());
            }
        }
        while state.cursor < state.tracks.len() {
            let t = &state.tracks[state.cursor];
            if self.needs_check(&t.path) {
                return Some(t.clone());
            }
            state.cursor += 1;
        }
        None
    }
}

/// The background pass; starts disabled.
pub struct LyricsPass {
    shared: Arc<Shared>,
}

impl LyricsPass {
    pub fn start(
        cache: Arc<Mutex<LyricsCache>>,
        finder: Arc<dyn Finder>,
        clock: Arc<dyn Clock>,
        on_progress: Box<dyn Fn(Progress) + Send + Sync>,
        on_found: Box<dyn Fn(&Path) + Send>,
    ) -> LyricsPass {
        let state = State {
            tracks: Vec::new(),
            priority: VecDeque::new(),
            cursor: 0,
            pending: 0,
            enabled: false,
        };
        let state = Mutex::new(state);
        let shared = Arc::new(Shared { state, wake: Condvar::new(), cache, clock, on_progress });
        let worker = Arc::clone(&shared);
        thread::Builder::new()
            .name("lyrics-pass".into())
            .spawn(move || run(&worker, finder.as_ref(), on_found.as_ref()))
            .expect("failed to start the lyrics thread");
        LyricsPass { shared }
    }

    /// Check these songs (from a new scan); found songs aren't asked about again.
    pub fn set_library(&self, tracks: Vec<TrackInfo>) {
        let mut state = self.shared.state();
        state.pending = tracks.iter().filter(|t| self.shared.needs_check(&t.path)).count();
        state.tracks = tracks;
        state.cursor = 0;
        (self.shared.on_progress)(self.shared.progress(&state));
        self.shared.wake.notify_all();
    }

    /// Check these songs next, in this order.
    pub fn prioritize(&self, paths: Vec<PathBuf>) {
        self.shared.state().priority = paths.into();
        self.shared.wake.notify_all();
    }

    pub fn set_enabled(&self, on: bool) {
        self.shared.state().enabled = on;
        self.shared.wake.notify_all();
    }

    pub fn progress(&self) -> Progress {
        self.shared.progress(&self.shared.state())
    }
}

fn run(shared: &Shared, finder: &dyn Finder, on_found: &dyn Fn(&Path)) {
    let mut backoff = BACKOFF_START;
    let mut unsaved = 0;
    loop {
        let track = {
            let mut state = shared.state();
            loop {
                if state.enabled
                    && let Some(t) = shared.next(&mut state)
                {
                    break t;
                }
                if unsaved > 0 {
                    unsaved = 0;
                    let _ = shared.cache().save();
                }
                state = shared.wake.wait(state).unwrap_or_else(PoisonError::into_inner);
            }
        };
        match finder.find(&track) {
            Ok((lyrics, source)) => {
                backoff = BACKOFF_START;
                let found = lyrics != Lyrics::None;
                if store(shared, &track.path, lyrics, source) {
                    unsaved += 1;
                    if found {
                        on_found(&track.path);
                    }
                }
                if unsaved >= SAVE_EVERY {
                    unsaved = 0;
                    let _ = shared.cache().save();
                }
            }
            Err(_) => {
                shared.clock.sleep(backoff);
                backoff = (backoff * 2).min(BACKOFF_MAX);
            }
        }
    }
}

/// Store a lookup's result unless the person chose lyrics meanwhile.
fn store(shared: &Shared, path: &Path, lyrics: Lyrics, source: Option<Source>) -> bool {
    let stamp = file_stamp(path).unwrap_or((0, 0));
    {
        let mut cache = shared.cache();
        if cache.get(path).is_some_and(|e| e.pinned) {
            return false;
        }
        let entry = Entry {
            mtime_ms: stamp.0,
            size: stamp.1,
            lyrics,
            source,
            pinned: false,
            checked_at_ms: shared.clock.now_ms(),
        };
        cache.put(path.to_path_buf(), entry);
    }
    let mut state = shared.state();
    state.pending = state.pending.saturating_sub(1);
    (shared.on_progress)(shared.progress(&state));
    true
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::mpsc;
    use std::time::Instant;

    use super::*;
    use crate::lyrics::testing::FakeClock;

    type Answer = Result<(Lyrics, Option<Source>), LookupError>;

    /// Answers in order (then "nothing found"); records the songs asked
    /// about. With a gate, each lookup waits for a token.
    #[derive(Default)]
    struct FakeFinder {
        answers: Mutex<Vec<Answer>>,
        calls: Mutex<Vec<PathBuf>>,
        gate: Option<Mutex<mpsc::Receiver<()>>>,
    }

    impl Finder for FakeFinder {
        fn find(&self, t: &TrackInfo) -> Answer {
            self.calls.lock().unwrap().push(t.path.clone());
            if let Some(gate) = &self.gate {
                let _ = gate.lock().unwrap().recv();
            }
            let mut answers = self.answers.lock().unwrap();
            if answers.is_empty() { Ok((Lyrics::None, None)) } else { answers.remove(0) }
        }
    }

    impl FakeFinder {
        fn calls(&self) -> Vec<PathBuf> {
            self.calls.lock().unwrap().clone()
        }
    }

    fn songs(dir: &Path, names: &[&str]) -> Vec<TrackInfo> {
        names
            .iter()
            .map(|name| {
                let path = dir.join(name);
                fs::write(&path, name.as_bytes()).unwrap();
                let title = name.to_string();
                TrackInfo { path, title, artist: None, album: None, duration_ms: None }
            })
            .collect()
    }

    struct Setup {
        pass: LyricsPass,
        finder: Arc<FakeFinder>,
        clock: Arc<FakeClock>,
        cache: Arc<Mutex<LyricsCache>>,
        found: Arc<Mutex<Vec<PathBuf>>>,
        progress: Arc<Mutex<Vec<(usize, usize)>>>,
    }

    fn setup(dir: &Path, finder: FakeFinder) -> Setup {
        let finder = Arc::new(finder);
        let clock = FakeClock::new();
        let cache = Arc::new(Mutex::new(LyricsCache::load(&dir.join("lyrics-cache.json"))));
        let found = Arc::new(Mutex::new(Vec::new()));
        let progress = Arc::new(Mutex::new(Vec::new()));
        let (f, p) = (Arc::clone(&found), Arc::clone(&progress));
        let pass = LyricsPass::start(
            Arc::clone(&cache),
            finder.clone(),
            clock.clone(),
            Box::new(move |pr: Progress| p.lock().unwrap().push((pr.checked, pr.total))),
            Box::new(move |path: &Path| f.lock().unwrap().push(path.to_path_buf())),
        );
        Setup { pass, finder, clock, cache, found, progress }
    }

    fn wait_for(what: &str, cond: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !cond() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn checks_every_song_once_and_reports_progress() {
        let dir = tempfile::tempdir().unwrap();
        let s = setup(dir.path(), FakeFinder::default());
        let tracks = songs(dir.path(), &["a", "b", "c"]);
        s.pass.set_library(tracks.clone());
        s.pass.set_enabled(true);
        wait_for("3 checks", || s.pass.progress().checked == 3);
        assert_eq!(s.finder.calls().len(), 3);
        assert_eq!(s.progress.lock().unwrap().last(), Some(&(3, 3)));
        s.pass.set_library(tracks);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(s.finder.calls().len(), 3, "already checked");
        assert!(dir.path().join("lyrics-cache.json").exists(), "saved when idle");
    }

    #[test]
    fn prioritized_songs_go_first() {
        let dir = tempfile::tempdir().unwrap();
        let s = setup(dir.path(), FakeFinder::default());
        let tracks = songs(dir.path(), &["a", "b", "c", "d"]);
        s.pass.set_library(tracks.clone());
        s.pass.prioritize(vec![tracks[2].path.clone(), tracks[3].path.clone()]);
        s.pass.set_enabled(true);
        wait_for("4 checks", || s.finder.calls().len() == 4);
        let order: Vec<PathBuf> = [2, 3, 0, 1].iter().map(|&i| tracks[i].path.clone()).collect();
        assert_eq!(s.finder.calls(), order);
    }

    #[test]
    fn turning_off_stops_requests() {
        let dir = tempfile::tempdir().unwrap();
        let (token, gate) = mpsc::channel();
        let finder = FakeFinder { gate: Some(Mutex::new(gate)), ..Default::default() };
        let s = setup(dir.path(), finder);
        s.pass.set_library(songs(dir.path(), &["a", "b", "c"]));
        s.pass.set_enabled(true);
        wait_for("the first lookup", || s.finder.calls().len() == 1);
        s.pass.set_enabled(false);
        token.send(()).unwrap();
        thread::sleep(Duration::from_millis(200));
        assert_eq!(s.finder.calls().len(), 1);
        s.pass.set_enabled(true);
        token.send(()).unwrap();
        token.send(()).unwrap();
        wait_for("the rest", || s.finder.calls().len() == 3);
    }

    #[test]
    fn errors_back_off_and_double_up_to_ten_minutes() {
        let dir = tempfile::tempdir().unwrap();
        let fail = || Err(LookupError::Network("down".into()));
        let mut answers: Vec<Answer> = (0..7).map(|_| fail()).collect();
        answers.push(Ok((Lyrics::None, None)));
        answers.push(fail());
        let finder = FakeFinder { answers: Mutex::new(answers), ..Default::default() };
        let s = setup(dir.path(), finder);
        s.pass.set_library(songs(dir.path(), &["a", "b"]));
        s.pass.set_enabled(true);
        wait_for("both checked", || s.pass.progress().checked == 2);
        let secs: Vec<u64> = s.clock.sleeps().iter().map(Duration::as_secs).collect();
        assert_eq!(secs, [30, 60, 120, 240, 480, 600, 600, 30]);
    }

    #[test]
    fn pinned_entries_are_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let s = setup(dir.path(), FakeFinder::default());
        let tracks = songs(dir.path(), &["a", "b"]);
        let pinned = Entry {
            mtime_ms: 0,
            size: 0,
            lyrics: Lyrics::None,
            source: None,
            pinned: true,
            checked_at_ms: 0,
        };
        s.cache.lock().unwrap().put(tracks[0].path.clone(), pinned.clone());
        s.pass.set_library(tracks.clone());
        s.pass.set_enabled(true);
        wait_for("one check", || s.pass.progress().checked == 2);
        assert_eq!(s.finder.calls(), vec![tracks[1].path.clone()]);
        assert_eq!(s.cache.lock().unwrap().get(&tracks[0].path), Some(&pinned));
    }

    #[test]
    fn found_lyrics_call_on_found() {
        let dir = tempfile::tempdir().unwrap();
        let answers = vec![Ok((Lyrics::Plain { text: "la".into() }, Some(Source::Lrclib(1))))];
        let finder = FakeFinder { answers: Mutex::new(answers), ..Default::default() };
        let s = setup(dir.path(), finder);
        let tracks = songs(dir.path(), &["a", "b"]);
        s.pass.set_library(tracks.clone());
        s.pass.set_enabled(true);
        wait_for("both checked", || s.pass.progress().checked == 2);
        assert_eq!(*s.found.lock().unwrap(), vec![tracks[0].path.clone()]);
        let entry = s.cache.lock().unwrap().get(&tracks[0].path).cloned().unwrap();
        assert_eq!((entry.source, entry.pinned), (Some(Source::Lrclib(1)), false));
        assert_eq!(entry.checked_at_ms, s.clock.now_ms());
    }
}
