//! Recognizing songs from their audio (Shazam): songs still without lyrics
//! after the lookups are recognized once, in the background, and their
//! lyrics looked up under the name Shazam gives.

pub mod fit;
pub mod shazam;
pub mod signature;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use music_core::lyrics::Lyrics;

use crate::lyrics::cache::Recognition;
use crate::lyrics::names::{clean_title, compare_text, credited_artists};
use crate::lyrics::pass::{InFlight, Stat};
use crate::lyrics::{Clock, Finder, LookupError, LyricsCache, TrackInfo, Tried};
use shazam::{Hit, Match, Recognized};

/// What a song is, from its audio: the song and its `(file s, original s)` pairs.
pub type Recognize = Arc<dyn Fn(&TrackInfo) -> Result<Recognized, LookupError> + Send + Sync>;
/// Whether the lyrics pass has nothing left to look up.
pub type PassIdle = Arc<dyn Fn() -> bool + Send + Sync>;

/// How long to wait after Shazam (or a lyrics service) fails, at first and at most.
const FIRST_PAUSE_MS: u64 = 10 * 60 * 1000;
const LONGEST_PAUSE_MS: u64 = 6 * 60 * 60 * 1000;
/// How often a waiting worker looks again on its own.
const LOOK_AGAIN: Duration = Duration::from_secs(30);
/// A name shorter than this (in letters) says too little to vouch for a lone snippet.
const SHORTEST_NAME: usize = 3;

/// Whether the song's own title, artist or file name contains the hit's title
/// or one of its artists: a lone snippet is taken for the song only then (an
/// unknown song is now and then heard as some other song).
fn named_like(hit: &Hit, t: &TrackInfo) -> bool {
    let squeezed = |text: &str| compare_text(text).replace(' ', "");
    let file = t.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let own = squeezed(&format!("{} {} {file}", t.title, t.artist.as_deref().unwrap_or("")));
    let names = std::iter::once(clean_title(&hit.title)).chain(credited_artists(&hit.artist));
    names.map(|name| squeezed(&name)).any(|name| name.chars().count() >= SHORTEST_NAME && own.contains(&name))
}

struct State {
    tracks: Vec<TrackInfo>,
    enabled: bool,
    /// No requests before this time (after a failure), and the next pause.
    paused_until_ms: u64,
    pause_ms: u64,
    /// Bumped by every change (library, switch, poke): a worker about to wait looks again.
    generation: u64,
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    cache: Arc<Mutex<LyricsCache>>,
    finder: Arc<dyn Finder>,
    recognize: Recognize,
    pass_idle: PassIdle,
    in_flight: Arc<InFlight>,
    clock: Arc<dyn Clock>,
    stat: Stat,
    on_found: Box<dyn Fn(&Path) + Send + Sync>,
    on_progress: Box<dyn Fn(usize, usize) + Send + Sync>,
    /// What Shazam heard, kept while the lyrics lookup under it failed (no new request then).
    heard: Mutex<HashMap<PathBuf, Match>>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn cache(&self) -> MutexGuard<'_, LyricsCache> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn counts(&self) -> (usize, usize) {
        let paths: Vec<PathBuf> = self.state().tracks.iter().map(|t| t.path.clone()).collect();
        self.cache().recognized_counts(&paths)
    }

    /// The next song to recognize, claimed; none while the worker should wait.
    fn next(&self) -> Option<TrackInfo> {
        let tracks = {
            let state = self.state();
            if !state.enabled || self.clock.now_ms() < state.paused_until_ms {
                return None;
            }
            state.tracks.clone()
        };
        if !(self.pass_idle)() {
            return None;
        }
        let now = self.clock.now_ms();
        tracks.into_iter().find(|t| {
            // The file is looked at without the cache held.
            let stamp = (self.stat)(&t.path);
            let wanted = self.cache().to_recognize(&t.path, stamp, now);
            wanted && self.in_flight.begin(&t.path)
        })
    }

    /// Recognize `t` and look its lyrics up under the name heard; false when a
    /// service failed (nothing is stored then).
    fn handle(&self, t: &TrackInfo) -> bool {
        let now = self.clock.now_ms();
        let kept = self.heard.lock().unwrap_or_else(PoisonError::into_inner).remove(&t.path);
        let answer = match kept {
            Some(found) => Ok(Some(found)),
            None => (self.recognize)(t),
        };
        let answer = answer.map(|found| found.filter(|(hit, pairs)| pairs.len() >= 2 || named_like(hit, t)));
        let (hit, pairs) = match answer {
            Ok(Some(found)) => found,
            Ok(None) => {
                let nothing = Recognition { title: None, artist: None, at_ms: now, fitted: false, credited: false };
                let mut cache = self.cache();
                cache.mark_recognized(&t.path, nothing);
                let _ = cache.save();
                return true;
            }
            Err(e) => {
                eprintln!("recognizing {}: {e}", t.path.display());
                return false;
            }
        };
        let keep = |hit: Hit, pairs: Vec<(f64, f64)>| {
            self.heard.lock().unwrap_or_else(PoisonError::into_inner).insert(t.path.clone(), (hit, pairs));
        };
        // A switch turned off meanwhile: no lookup, nothing stored.
        if !self.state().enabled {
            keep(hit, pairs);
            return true;
        }
        let heard = TrackInfo { path: t.path.clone(), title: hit.title.clone(), artist: Some(hit.artist.clone()), album: None, duration_ms: None };
        let (lyrics, source) = match self.finder.find(&heard, Tried::Fresh) {
            Ok(found) => found,
            Err(e) => {
                eprintln!("lyrics for {} (recognized): {e}", t.path.display());
                keep(hit, pairs);
                return false;
            }
        };
        let timing = fit::fit(&pairs);
        let lyrics = fit::to_file(lyrics, timing, t.duration_ms);
        let fitted = timing.is_some() && matches!(lyrics, Lyrics::Synced { .. });
        let found = lyrics != Lyrics::None;
        let mark = Recognition { title: Some(hit.title), artist: Some(hit.artist), at_ms: now, fitted, credited: found };
        {
            let mut cache = self.cache();
            cache.record_recognized(&t.path, lyrics, source, mark, now);
            let _ = cache.save();
        }
        if found {
            (self.on_found)(&t.path);
        }
        true
    }
}

/// The background recognizer; starts disabled.
pub struct Recognizer {
    shared: Arc<Shared>,
}

/// What the recognizer works with.
pub struct Parts {
    pub cache: Arc<Mutex<LyricsCache>>,
    pub finder: Arc<dyn Finder>,
    pub recognize: Recognize,
    pub pass_idle: PassIdle,
    pub in_flight: Arc<InFlight>,
    pub clock: Arc<dyn Clock>,
    pub stat: Stat,
    pub on_found: Box<dyn Fn(&Path) + Send + Sync>,
    pub on_progress: Box<dyn Fn(usize, usize) + Send + Sync>,
}

impl Recognizer {
    pub fn start(parts: Parts) -> Recognizer {
        let state = State { tracks: Vec::new(), enabled: false, paused_until_ms: 0, pause_ms: FIRST_PAUSE_MS, generation: 0 };
        let shared = Arc::new(Shared {
            state: Mutex::new(state),
            wake: Condvar::new(),
            cache: parts.cache,
            finder: parts.finder,
            recognize: parts.recognize,
            pass_idle: parts.pass_idle,
            in_flight: parts.in_flight,
            clock: parts.clock,
            stat: parts.stat,
            on_found: parts.on_found,
            on_progress: parts.on_progress,
            heard: Mutex::default(),
        });
        let worker = Arc::clone(&shared);
        thread::Builder::new()
            .name("recognize".into())
            .spawn(move || run(&worker))
            .expect("failed to start the recognizing thread");
        Recognizer { shared }
    }

    pub fn set_library(&self, tracks: Vec<TrackInfo>) {
        self.shared.state().tracks = tracks;
        self.poke();
    }

    pub fn set_enabled(&self, on: bool) {
        self.shared.state().enabled = on;
        self.poke();
    }

    /// Look for work now (the lyrics pass finished, say).
    pub fn poke(&self) {
        self.shared.state().generation += 1;
        self.shared.wake.notify_all();
    }

    /// Songs Shazam named, and songs it was asked about.
    pub fn progress(&self) -> (usize, usize) {
        self.shared.counts()
    }
}

fn run(shared: &Shared) {
    loop {
        let seen = shared.state().generation;
        let Some(t) = shared.next() else {
            let state = shared.state();
            // A change since `next` looked: look again at once.
            if state.generation == seen {
                let _ = shared.wake.wait_timeout(state, LOOK_AGAIN).unwrap_or_else(PoisonError::into_inner);
            }
            continue;
        };
        let ok = shared.handle(&t);
        shared.in_flight.end(&t.path);
        {
            let mut state = shared.state();
            if ok {
                state.pause_ms = FIRST_PAUSE_MS;
            } else {
                state.paused_until_ms = shared.clock.now_ms() + state.pause_ms;
                state.pause_ms = (state.pause_ms * 2).min(LONGEST_PAUSE_MS);
            }
        }
        let (named, asked) = shared.counts();
        (shared.on_progress)(named, asked);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::fs;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    use music_core::lyrics::LyricLine;

    use super::*;
    use crate::lyrics::testing::FakeClock;
    use crate::lyrics::{Source, file_stamp};

    const DAY_MS: u64 = 24 * 60 * 60 * 1000;

    /// The title, artist and length a lookup was asked with.
    type Asked = (String, Option<String>, Option<u64>);

    /// Answers with the lyrics of the original (a line at 20 s and one at 60 s).
    #[derive(Default)]
    struct FakeFinder {
        asked: Mutex<Vec<Asked>>,
        /// Lookups that fail (the service busy) before the rest answer.
        failures: Mutex<usize>,
    }

    impl Finder for FakeFinder {
        fn find(&self, t: &TrackInfo, _: Tried) -> Result<(Lyrics, Option<Source>), LookupError> {
            self.asked.lock().unwrap().push((t.title.clone(), t.artist.clone(), t.duration_ms));
            let mut failures = self.failures.lock().unwrap();
            if *failures > 0 {
                *failures -= 1;
                return Err(LookupError::Server(503));
            }
            let line = |s: u64, text: &str| LyricLine { at_ms: s * 1000, text: text.into() };
            Ok((Lyrics::Synced { lines: vec![line(20, "one"), line(60, "two")] }, Some(Source::Lrclib(4))))
        }
    }

    type Script = Mutex<VecDeque<Result<Recognized, LookupError>>>;

    struct Setup {
        _dir: tempfile::TempDir,
        song: PathBuf,
        cache: Arc<Mutex<LyricsCache>>,
        finder: Arc<FakeFinder>,
        script: Arc<Script>,
        calls: Arc<Mutex<usize>>,
        idle: Arc<AtomicBool>,
        clock: Arc<FakeClock>,
        recognizer: Recognizer,
    }

    fn loco() -> Hit {
        Hit { title: "LOCO".into(), artist: "ITZY".into(), offset_s: 0.0 }
    }

    /// A song the lookups found nothing for, and a recognizer for it.
    fn setup(pinned: bool) -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("rip.opus");
        fs::write(&song, b"x").unwrap();
        let cache = Arc::new(Mutex::new(LyricsCache::load(&dir.path().join("c.json"))));
        cache.lock().unwrap().record(&song, Lyrics::None, None, 0, pinned);
        let finder = Arc::new(FakeFinder::default());
        let script: Arc<Script> = Arc::default();
        let calls = Arc::new(Mutex::new(0));
        let idle = Arc::new(AtomicBool::new(true));
        let clock = FakeClock::new();
        let (s, c) = (Arc::clone(&script), Arc::clone(&calls));
        let recognize: Recognize = Arc::new(move |_| {
            *c.lock().unwrap() += 1;
            s.lock().unwrap().pop_front().unwrap_or(Ok(None))
        });
        let i = Arc::clone(&idle);
        let recognizer = Recognizer::start(Parts {
            cache: Arc::clone(&cache),
            finder: finder.clone(),
            recognize,
            pass_idle: Arc::new(move || i.load(Ordering::SeqCst)),
            in_flight: Arc::default(),
            clock: clock.clone(),
            stat: Box::new(file_stamp),
            on_found: Box::new(|_| {}),
            on_progress: Box::new(|_, _| {}),
        });
        let track = TrackInfo { path: song.clone(), title: "【MMD】LOCO".into(), artist: Some("someone".into()), album: None, duration_ms: Some(100_000) };
        recognizer.set_library(vec![track]);
        Setup { _dir: dir, song, cache, finder, script, calls, idle, clock, recognizer }
    }

    fn wait_for(what: &str, cond: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !cond() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn calls(s: &Setup) -> usize {
        *s.calls.lock().unwrap()
    }

    #[test]
    fn a_recognized_song_gets_lyrics_under_its_name() {
        let s = setup(false);
        s.script.lock().unwrap().push_back(Ok(Some((loco(), vec![(10.0, 15.0), (50.0, 55.0), (90.0, 95.0)]))));
        s.recognizer.set_enabled(true);
        wait_for("the lookup", || s.cache.lock().unwrap().recognized(&s.song, file_stamp(&s.song)).is_some());
        assert_eq!(*s.finder.asked.lock().unwrap(), vec![("LOCO".into(), Some("ITZY".into()), None)]);
        let cache = s.cache.lock().unwrap();
        let entry = cache.get(&s.song).unwrap();
        let Lyrics::Synced { lines } = &entry.lyrics else { panic!("{:?}", entry.lyrics) };
        assert_eq!(lines.iter().map(|l| l.at_ms).collect::<Vec<_>>(), vec![15_000, 55_000], "5 s earlier in the file");
        let heard = entry.recognized.clone().unwrap();
        assert_eq!((heard.title.as_deref(), heard.fitted), (Some("LOCO"), true));
        drop(cache);
        assert_eq!(s.recognizer.progress(), (1, 1));
    }

    #[test]
    fn not_recognized_waits_30_days() {
        let s = setup(false);
        s.recognizer.set_enabled(true);
        wait_for("the first try", || calls(&s) == 1);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(s.recognizer.progress(), (0, 1));
        s.clock.advance(Duration::from_millis(29 * DAY_MS));
        s.recognizer.poke();
        thread::sleep(Duration::from_millis(50));
        assert_eq!(calls(&s), 1);
        s.clock.advance(Duration::from_millis(2 * DAY_MS));
        s.recognizer.poke();
        wait_for("the second try", || calls(&s) == 2);
    }

    #[test]
    fn pinned_songs_are_skipped() {
        let s = setup(true);
        s.recognizer.set_enabled(true);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(calls(&s), 0);
    }

    #[test]
    fn songs_with_lyrics_are_skipped() {
        let s = setup(false);
        s.cache.lock().unwrap().record(&s.song, Lyrics::Plain { text: "w".into() }, None, 0, false);
        s.recognizer.set_enabled(true);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(calls(&s), 0);
    }

    #[test]
    fn an_error_pauses_and_marks_nothing() {
        let s = setup(false);
        s.script.lock().unwrap().push_back(Err(LookupError::Server(429)));
        s.recognizer.set_enabled(true);
        wait_for("the try", || calls(&s) == 1);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(s.cache.lock().unwrap().get(&s.song).unwrap().recognized, None);
        s.clock.advance(Duration::from_secs(9 * 60));
        s.recognizer.poke();
        thread::sleep(Duration::from_millis(50));
        assert_eq!(calls(&s), 1, "paused");
        s.clock.advance(Duration::from_secs(2 * 60));
        s.recognizer.poke();
        wait_for("the try after the pause", || calls(&s) == 2);
    }

    #[test]
    fn it_waits_for_the_lyrics_pass() {
        let s = setup(false);
        s.idle.store(false, Ordering::SeqCst);
        s.recognizer.set_enabled(true);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(calls(&s), 0);
        s.idle.store(true, Ordering::SeqCst);
        s.recognizer.poke();
        wait_for("the try", || calls(&s) == 1);
    }

    #[test]
    fn disabled_does_nothing() {
        let s = setup(false);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(calls(&s), 0);
    }

    fn marker(s: &Setup) -> Option<Recognition> {
        s.cache.lock().unwrap().get(&s.song).and_then(|e| e.recognized.clone())
    }

    #[test]
    fn a_lone_snippet_must_resemble_the_song() {
        let s = setup(false);
        let other = Hit { title: "The Funeral".into(), artist: "Band of Horses".into(), offset_s: 30.0 };
        s.script.lock().unwrap().push_back(Ok(Some((other, vec![(45.0, 30.0)]))));
        s.recognizer.set_enabled(true);
        wait_for("the marker", || marker(&s).is_some());
        assert_eq!(marker(&s).unwrap().title, None, "not taken as what the song is");
        assert!(s.finder.asked.lock().unwrap().is_empty());
    }

    #[test]
    fn a_lone_snippet_named_like_the_song_counts() {
        let s = setup(false);
        s.script.lock().unwrap().push_back(Ok(Some((loco(), vec![(45.0, 50.0)]))));
        s.recognizer.set_enabled(true);
        wait_for("the marker", || marker(&s).is_some());
        assert_eq!(marker(&s).unwrap().title.as_deref(), Some("LOCO"), "【MMD】LOCO names it");
    }

    #[test]
    fn a_lyrics_error_keeps_what_shazam_heard() {
        let s = setup(false);
        *s.finder.failures.lock().unwrap() = 1;
        s.script.lock().unwrap().push_back(Ok(Some((loco(), vec![(10.0, 15.0), (50.0, 55.0)]))));
        s.recognizer.set_enabled(true);
        wait_for("the failed lookup", || s.finder.asked.lock().unwrap().len() == 1);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(marker(&s), None, "nothing stored yet");
        s.clock.advance(Duration::from_secs(11 * 60));
        s.recognizer.poke();
        wait_for("the second lookup", || marker(&s).is_some());
        assert_eq!(calls(&s), 1, "Shazam was asked once");
        assert_eq!(s.finder.asked.lock().unwrap().len(), 2);
    }
}
