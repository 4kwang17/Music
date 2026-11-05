//! Looks up the lyrics of every song in the library, one at a time, in the
//! background: the playing and next songs first.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use music_core::lyrics::Lyrics;

use super::cache::{LyricsCache, file_stamp};
use super::find::Tried;
use super::lrclib::{Clock, LookupError, Source, TrackInfo};

const BACKOFF_START: Duration = Duration::from_secs(30);
const BACKOFF_MAX: Duration = Duration::from_secs(10 * 60);
/// The cache is saved after this many results (and whenever the pass idles).
const SAVE_EVERY: usize = 20;

/// Finds one song's lyrics; LRCLIB and NetEase in the app, scripted in
/// tests. `tried`: how much of the lookup the song still needs.
pub trait Finder: Send + Sync {
    fn find(&self, t: &TrackInfo, tried: Tried) -> Result<(Lyrics, Option<Source>), LookupError>;
}

/// A file's modification time and size; injectable for tests.
pub type Stat = Box<dyn Fn(&Path) -> Option<(u64, u64)> + Send + Sync>;

/// Songs being looked up right now, by the pass or by the app for the song
/// on screen, so the same song isn't fetched twice at once.
#[derive(Default)]
pub struct InFlight {
    paths: Mutex<HashSet<PathBuf>>,
    done: Condvar,
}

impl InFlight {
    /// Claim `path`; false when someone is already fetching it.
    pub fn begin(&self, path: &Path) -> bool {
        self.paths.lock().unwrap_or_else(PoisonError::into_inner).insert(path.to_path_buf())
    }

    pub fn end(&self, path: &Path) {
        self.paths.lock().unwrap_or_else(PoisonError::into_inner).remove(path);
        self.done.notify_all();
    }

    /// Wait until nobody is fetching `path` (true), or `timeout` passes (false).
    pub fn wait(&self, path: &Path, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut paths = self.paths.lock().unwrap_or_else(PoisonError::into_inner);
        while paths.contains(path) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            paths = self.done.wait_timeout(paths, left).unwrap_or_else(PoisonError::into_inner).0;
        }
        true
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
    stat: Stat,
    in_flight: Arc<InFlight>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn cache(&self) -> MutexGuard<'_, LyricsCache> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn needs_check(&self, path: &Path) -> bool {
        self.cache().needs_check(path, (self.stat)(path), self.clock.now_ms())
    }

    fn progress(&self, state: &State) -> Progress {
        Progress { checked: state.tracks.len() - state.pending, total: state.tracks.len() }
    }

    /// The next song to consider: a prioritized one, else the next in the
    /// library. Whether it needs a look-up is checked without the lock held.
    fn candidate(state: &mut State) -> Option<TrackInfo> {
        while let Some(path) = state.priority.pop_front() {
            if let Some(t) = state.tracks.iter().find(|t| t.path == path) {
                return Some(t.clone());
            }
        }
        let t = state.tracks.get(state.cursor)?.clone();
        state.cursor += 1;
        Some(t)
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
        Self::start_with_stat(cache, finder, clock, on_progress, on_found, Box::new(file_stamp))
    }

    pub fn start_with_stat(
        cache: Arc<Mutex<LyricsCache>>,
        finder: Arc<dyn Finder>,
        clock: Arc<dyn Clock>,
        on_progress: Box<dyn Fn(Progress) + Send + Sync>,
        on_found: Box<dyn Fn(&Path) + Send>,
        stat: Stat,
    ) -> LyricsPass {
        let state = State {
            tracks: Vec::new(),
            priority: VecDeque::new(),
            cursor: 0,
            pending: 0,
            enabled: false,
        };
        let state = Mutex::new(state);
        let in_flight = Arc::new(InFlight::default());
        let wake = Condvar::new();
        let shared = Arc::new(Shared { state, wake, cache, clock, on_progress, stat, in_flight });
        let worker = Arc::clone(&shared);
        thread::Builder::new()
            .name("lyrics-pass".into())
            .spawn(move || run(&worker, finder.as_ref(), on_found.as_ref()))
            .expect("failed to start the lyrics thread");
        LyricsPass { shared }
    }

    /// Check these songs (from a new scan); found songs aren't asked about again.
    pub fn set_library(&self, tracks: Vec<TrackInfo>) {
        // Every file is looked at here, so not while holding the lock.
        let pending = tracks.iter().filter(|t| self.shared.needs_check(&t.path)).count();
        let mut state = self.shared.state();
        state.pending = pending;
        state.tracks = tracks;
        state.cursor = 0;
        (self.shared.on_progress)(self.shared.progress(&state));
        self.shared.wake.notify_all();
    }

    /// Songs whose tags were edited: look them up with their new tags.
    pub fn update_tracks(&self, edited: Vec<TrackInfo>) {
        let newly = edited.iter().filter(|t| self.shared.needs_check(&t.path)).count();
        let mut state = self.shared.state();
        for t in edited {
            if let Some(known) = state.tracks.iter_mut().find(|k| k.path == t.path) {
                *known = t;
            }
        }
        state.pending = (state.pending + newly).min(state.tracks.len());
        (self.shared.on_progress)(self.shared.progress(&state));
        self.shared.wake.notify_all();
    }

    /// Look these songs up again if nothing was found for them (unless the
    /// person chose that); returns how many of them are now waiting for a
    /// look-up, also those put back before and not looked up yet.
    pub fn recheck(&self, paths: Vec<PathBuf>) -> usize {
        let now = self.shared.clock.now_ms();
        // Every file is looked at here, so not while holding a lock.
        let stamped: Vec<_> = paths.into_iter().map(|p| {
            let stamp = (self.shared.stat)(&p);
            (p, stamp)
        }).collect();
        let (back, waiting) = {
            let mut cache = self.shared.cache();
            let back: Vec<PathBuf> =
                stamped.iter().filter(|(p, stamp)| cache.put_back(p, *stamp, now)).map(|(p, _)| p.clone()).collect();
            let waiting = stamped.iter().filter(|(p, s)| cache.tried_before(p, *s) && cache.needs_check(p, *s, now)).count();
            (back, waiting)
        };
        let count = back.len();
        let mut state = self.shared.state();
        state.pending = (state.pending + count).min(state.tracks.len());
        state.priority.extend(back);
        // Priorities are replaced as songs play: walk the library again too.
        state.cursor = 0;
        (self.shared.on_progress)(self.shared.progress(&state));
        self.shared.wake.notify_all();
        waiting
    }

    /// Walk the whole library again (after what needs a check changed, e.g.
    /// NetEase's switch going on).
    pub fn refresh(&self) {
        let tracks = self.shared.state().tracks.clone();
        self.set_library(tracks);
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

    /// Whether the pass is off or has walked the whole library (songs it
    /// skipped, taken by the app meanwhile, don't hold it up), asked from elsewhere.
    pub fn idle(&self) -> crate::recognize::PassIdle {
        let shared = Arc::clone(&self.shared);
        Arc::new(move || {
            let state = shared.state();
            !state.enabled || (state.cursor >= state.tracks.len() && state.priority.is_empty())
        })
    }

    /// Songs being fetched now; the app claims a song here before fetching it itself.
    pub fn in_flight(&self) -> &Arc<InFlight> {
        &self.shared.in_flight
    }

    /// What the pass knows about the song at `path`.
    #[cfg(test)]
    pub fn track(&self, path: &Path) -> Option<TrackInfo> {
        self.shared.state().tracks.iter().find(|t| t.path == path).cloned()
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
                    && let Some(t) = Shared::candidate(&mut state)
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
        // Already known, or being fetched by the app for the song on screen.
        if !shared.needs_check(&track.path) || !shared.in_flight.begin(&track.path) {
            continue;
        }
        // Lookups may have been turned off meanwhile: no request then.
        if !shared.state().enabled {
            shared.in_flight.end(&track.path);
            shared.state().priority.push_front(track.path);
            continue;
        }
        let tried = shared.cache().tried(&track.path, (shared.stat)(&track.path));
        let answer = finder.find(&track, tried);
        match answer {
            Ok((lyrics, source)) => {
                backoff = BACKOFF_START;
                if store(shared, &track.path, lyrics, source) {
                    unsaved += 1;
                    shared.in_flight.end(&track.path);
                    on_found(&track.path);
                } else {
                    shared.in_flight.end(&track.path);
                }
                if unsaved >= SAVE_EVERY {
                    unsaved = 0;
                    let _ = shared.cache().save();
                }
            }
            Err(_) => {
                shared.in_flight.end(&track.path);
                // Try this song again first, after a pause.
                shared.state().priority.push_front(track.path.clone());
                shared.clock.sleep(backoff);
                backoff = (backoff * 2).min(BACKOFF_MAX);
            }
        }
    }
}

/// Store a lookup's result unless the person chose lyrics meanwhile.
fn store(shared: &Shared, path: &Path, lyrics: Lyrics, source: Option<Source>) -> bool {
    let now = shared.clock.now_ms();
    if !shared.cache().record(path, lyrics, source, now, false) {
        return false;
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
    use crate::lyrics::cache::Entry;
    use crate::lyrics::testing::FakeClock;

    type Answer = Result<(Lyrics, Option<Source>), LookupError>;

    /// Answers in order (then "nothing found"); records the songs asked
    /// about. With a gate, each lookup waits for a token.
    #[derive(Default)]
    struct FakeFinder {
        answers: Mutex<Vec<Answer>>,
        calls: Mutex<Vec<PathBuf>>,
        agains: Mutex<Vec<bool>>,
        gate: Option<Mutex<mpsc::Receiver<()>>>,
    }

    impl Finder for FakeFinder {
        fn find(&self, t: &TrackInfo, tried: Tried) -> Answer {
            self.calls.lock().unwrap().push(t.path.clone());
            self.agains.lock().unwrap().push(tried == Tried::Again);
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
        setup_with(dir, finder, Box::new(file_stamp))
    }

    fn setup_with(dir: &Path, finder: FakeFinder, stat: Stat) -> Setup {
        let finder = Arc::new(finder);
        let clock = FakeClock::new();
        let cache = Arc::new(Mutex::new(LyricsCache::load(&dir.join("lyrics-cache.json"))));
        let found = Arc::new(Mutex::new(Vec::new()));
        let progress = Arc::new(Mutex::new(Vec::new()));
        let (f, p) = (Arc::clone(&found), Arc::clone(&progress));
        let pass = LyricsPass::start_with_stat(
            Arc::clone(&cache),
            finder.clone(),
            clock.clone(),
            Box::new(move |pr: Progress| p.lock().unwrap().push((pr.checked, pr.total))),
            Box::new(move |path: &Path| f.lock().unwrap().push(path.to_path_buf())),
            stat,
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
    fn songs_the_app_is_fetching_are_left_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let s = setup(dir.path(), FakeFinder::default());
        let tracks = songs(dir.path(), &["a", "b", "c"]);
        assert!(s.pass.in_flight().begin(&tracks[1].path));
        s.pass.set_library(tracks.clone());
        s.pass.set_enabled(true);
        wait_for("a and c", || s.finder.calls().len() == 2);
        assert_eq!(s.finder.calls(), vec![tracks[0].path.clone(), tracks[2].path.clone()]);
        // The app stores its answer, then lets go: the pass has nothing left to do.
        s.cache.lock().unwrap().record(&tracks[1].path, Lyrics::None, None, 0, false);
        s.pass.in_flight().end(&tracks[1].path);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(s.finder.calls().len(), 2);
    }

    #[test]
    fn in_flight_waits_for_the_other_fetch() {
        let flight = Arc::new(InFlight::default());
        let path = PathBuf::from("a.flac");
        assert!(flight.begin(&path));
        assert!(!flight.begin(&path), "already being fetched");
        let other = Arc::clone(&flight);
        let p = path.clone();
        let ender = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            other.end(&p);
        });
        let started = Instant::now();
        assert!(flight.wait(&path, Duration::from_secs(3)));
        assert!(started.elapsed() >= Duration::from_millis(40));
        ender.join().unwrap();
        assert!(flight.begin(&path), "free again");
    }

    #[test]
    fn checking_files_does_not_hold_up_the_player() {
        let dir = tempfile::tempdir().unwrap();
        let slow_stat: Stat = Box::new(|path: &Path| {
            thread::sleep(Duration::from_millis(100));
            file_stamp(path)
        });
        let s = setup_with(dir.path(), FakeFinder::default(), slow_stat);
        let tracks = songs(dir.path(), &["a", "b", "c", "d", "e"]);
        let pass = Arc::new(s.pass);
        let busy = Arc::clone(&pass);
        let scan = thread::spawn(move || busy.set_library(tracks));
        thread::sleep(Duration::from_millis(30));
        let started = Instant::now();
        pass.prioritize(Vec::new()); // what every play, pause and seek does
        let _ = pass.progress();
        assert!(started.elapsed() < Duration::from_millis(80), "{:?}", started.elapsed());
        scan.join().unwrap();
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
            finder: crate::lyrics::cache::FINDER_VERSION,
            lrc: None,
            recognized: None,
            timing: None,
        };
        s.cache.lock().unwrap().put(tracks[0].path.clone(), pinned.clone());
        s.pass.set_library(tracks.clone());
        s.pass.set_enabled(true);
        wait_for("one check", || s.pass.progress().checked == 2);
        assert_eq!(s.finder.calls(), vec![tracks[1].path.clone()]);
        assert_eq!(s.cache.lock().unwrap().get(&tracks[0].path), Some(&pinned));
    }

    #[test]
    fn every_stored_result_calls_on_found() {
        let dir = tempfile::tempdir().unwrap();
        let answers = vec![Ok((Lyrics::Plain { text: "la".into() }, Some(Source::Lrclib(1))))];
        let finder = FakeFinder { answers: Mutex::new(answers), ..Default::default() };
        let s = setup(dir.path(), finder);
        let tracks = songs(dir.path(), &["a", "b"]);
        s.pass.set_library(tracks.clone());
        s.pass.set_enabled(true);
        wait_for("both checked", || s.pass.progress().checked == 2);
        // "none" too: a tab showing "Couldn't reach…" then shows "No lyrics found".
        let both = vec![tracks[0].path.clone(), tracks[1].path.clone()];
        assert_eq!(*s.found.lock().unwrap(), both);
        let entry = s.cache.lock().unwrap().get(&tracks[0].path).cloned().unwrap();
        assert_eq!((entry.source, entry.pinned), (Some(Source::Lrclib(1)), false));
        assert_eq!(entry.checked_at_ms, s.clock.now_ms());
    }

    #[test]
    fn a_song_cached_as_none_is_looked_up_again_with_again() {
        let dir = tempfile::tempdir().unwrap();
        let s = setup(dir.path(), FakeFinder::default());
        let tracks = songs(dir.path(), &["a", "b"]);
        s.cache.lock().unwrap().record(&tracks[0].path, Lyrics::None, None, s.clock.now_ms(), false);
        s.clock.advance(Duration::from_secs(31 * 24 * 60 * 60));
        s.pass.set_library(tracks.clone());
        s.pass.set_enabled(true);
        wait_for("both checked", || s.finder.calls().len() == 2);
        assert_eq!(s.finder.calls(), vec![tracks[0].path.clone(), tracks[1].path.clone()]);
        assert_eq!(*s.finder.agains.lock().unwrap(), [true, false]);
    }

    #[test]
    fn look_again_rechecks_only_unpinned_none() {
        let dir = tempfile::tempdir().unwrap();
        let plain = Ok((Lyrics::Plain { text: "la".into() }, Some(Source::Lrclib(1))));
        let answers = vec![Ok((Lyrics::None, None)), plain, Ok((Lyrics::None, None))];
        let finder = FakeFinder { answers: Mutex::new(answers), ..Default::default() };
        let s = setup(dir.path(), finder);
        let tracks = songs(dir.path(), &["a", "b", "c"]);
        s.pass.set_library(tracks.clone());
        s.pass.set_enabled(true);
        wait_for("3 checks", || s.pass.progress().checked == 3);
        s.cache.lock().unwrap().record(&tracks[2].path, Lyrics::None, None, s.clock.now_ms(), true);
        s.pass.set_enabled(false);

        let paths: Vec<PathBuf> = tracks.iter().map(|t| t.path.clone()).collect();
        assert_eq!(s.pass.recheck(paths), 1);
        assert_eq!(s.pass.progress(), Progress { checked: 2, total: 3 });
        s.pass.set_enabled(true);
        wait_for("a again", || s.finder.calls().len() == 4);
        assert_eq!(s.finder.calls()[3], tracks[0].path);
        assert!(s.finder.agains.lock().unwrap()[3]);
        wait_for("all checked", || s.pass.progress().checked == 3);
    }

    #[test]
    fn look_again_twice_counts_once() {
        let dir = tempfile::tempdir().unwrap();
        let s = setup(dir.path(), FakeFinder::default());
        let tracks = songs(dir.path(), &["a", "b", "c"]);
        s.pass.set_library(tracks.clone());
        s.pass.set_enabled(true);
        wait_for("3 checks", || s.pass.progress().checked == 3);
        s.pass.set_enabled(false);
        let paths: Vec<PathBuf> = tracks.iter().map(|t| t.path.clone()).collect();
        assert_eq!(s.pass.recheck(paths.clone()), 3);
        assert_eq!(s.pass.recheck(paths), 3, "all three are still waiting");
        assert_eq!(s.pass.progress(), Progress { checked: 0, total: 3 }, "and counted once");
    }

    #[test]
    fn turning_netease_on_looks_again_at_what_it_owes() {
        let dir = tempfile::tempdir().unwrap();
        let s = setup(dir.path(), FakeFinder::default());
        let tracks = songs(dir.path(), &["a"]);
        {
            let mut cache = s.cache.lock().unwrap();
            cache.set_netease(false);
            cache.record(&tracks[0].path, Lyrics::None, None, s.clock.now_ms(), false);
        }
        s.pass.set_library(tracks.clone());
        s.pass.set_enabled(true);
        thread::sleep(Duration::from_millis(50));
        assert!(s.finder.calls().is_empty(), "nothing to do while NetEase is off");
        s.cache.lock().unwrap().set_netease(true);
        s.pass.refresh();
        wait_for("a for NetEase", || s.finder.calls().len() == 1);
    }

    #[test]
    fn idle_once_the_walk_is_done_even_if_a_song_was_taken_elsewhere() {
        let dir = tempfile::tempdir().unwrap();
        let s = setup(dir.path(), FakeFinder::default());
        let tracks = songs(dir.path(), &["a", "b"]);
        // The app is fetching b itself (the song on screen), and never stores it here.
        assert!(s.pass.in_flight().begin(&tracks[1].path));
        let idle = s.pass.idle();
        s.pass.set_library(tracks.clone());
        s.pass.set_enabled(true);
        wait_for("a's lookup", || s.finder.calls() == vec![tracks[0].path.clone()]);
        wait_for("the walk's end", || idle());
        assert_eq!(s.pass.progress().checked, 1, "b still counts as unchecked");
    }
}
