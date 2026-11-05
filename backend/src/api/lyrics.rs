//! Lyrics: a song's lyrics, Find lyrics…, timing, and the lyrics settings.

use std::sync::Arc;
use std::time::Duration;

use music_core::TrackId;
use music_core::lyrics::{LyricLine, Lyrics, parse_lrc};
use serde::{Deserialize, Serialize};

use super::settings::{SettingsDto, settings_dto};
use super::update_settings;
use crate::backend::{self, Backend, lock};
use crate::events::{Event, LyricsChanged, TimingModel};
use crate::lyrics::names::Names;
use crate::lyrics::netease::{Netease, NeteaseSong, clean_credits};
use crate::lyrics::Lrclib;
use crate::lyrics::{self, Clock, Found, Source, SystemClock, file_stamp, to_lyrics};

const UNREACHABLE: &str = "Couldn't reach the lyrics service";
const GONE: &str = "That song is no longer in the library";
/// How long to wait for the background pass's answer for the song on screen.
const IN_FLIGHT_WAIT: Duration = Duration::from_secs(20);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineDto {
    pub at_ms: u64,
    pub text: String,
}

/// A song's lyrics as the UI shows them.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsDto {
    pub track_id: TrackId,
    /// "synced", "plain", "instrumental", "none", "unreachable" or "off".
    pub state: &'static str,
    pub lines: Vec<LineDto>,
    pub text: String,
    /// "file", "lrclib" or "own".
    pub source: Option<&'static str>,
    /// The name Shazam heard the song as, when its lyrics were found under it ("LOCO — ITZY").
    pub recognized: Option<String>,
}

pub fn lyrics_dto(track_id: TrackId, lyrics: &Lyrics, source: Option<&Source>) -> LyricsDto {
    let mut dto = state_dto(track_id, "none");
    dto.source = source.map(|s| match s {
        Source::File => "file",
        Source::Lrclib(_) => "lrclib",
        Source::Own => "own",
        Source::Netease(_) => "netease",
        Source::Timed => "timed",
    });
    match lyrics {
        Lyrics::Synced { lines } => {
            dto.state = "synced";
            let line = |l: &LyricLine| LineDto { at_ms: l.at_ms, text: l.text.clone() };
            dto.lines = lines.iter().map(line).collect();
        }
        Lyrics::Plain { text } => {
            dto.state = "plain";
            dto.text = text.clone();
        }
        Lyrics::Instrumental => dto.state = "instrumental",
        Lyrics::None => dto.source = None,
    }
    dto
}

/// Lyrics that couldn't be shown: `state` is "unreachable" or "off".
pub fn state_dto(track_id: TrackId, state: &'static str) -> LyricsDto {
    LyricsDto { track_id, state, lines: Vec::new(), text: String::new(), source: None, recognized: None }
}

/// "LOCO — ITZY": the name Shazam heard the song as, when lyrics were found under it.
pub fn recognized_credit(entry: &lyrics::cache::Entry) -> Option<String> {
    let heard = entry.recognized.as_ref().filter(|h| h.credited)?;
    let title = heard.title.as_deref().filter(|_| entry.lyrics != Lyrics::None && entry.source != Some(Source::Own))?;
    Some(match heard.artist.as_deref() {
        Some(artist) => format!("{title} — {artist}"),
        None => title.to_string(),
    })
}

/// Find lyrics…'s queries: the name Shazam heard first, then the song's other names.
pub fn queries_with(heard: Option<&lyrics::cache::Recognition>, others: Vec<(String, Option<String>)>) -> Vec<QueryDto> {
    let heard = heard.and_then(|h| h.title.clone().map(|title| (title, h.artist.clone())));
    let key = |(title, artist): &(String, Option<String>)| (title.to_lowercase(), artist.as_deref().map(str::to_lowercase));
    let first = heard.clone().into_iter();
    let others = others.into_iter().filter(|q| heard.as_ref().is_none_or(|h| key(h) != key(q)));
    first.chain(others).map(|(title, artist)| QueryDto { title, artist }).collect()
}

/// An LRCLIB search result for Find lyrics.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundDto {
    pub id: u64,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub synced: bool,
    /// The first lines, without times (empty for NetEase until previewed).
    pub preview: Vec<String>,
    /// "lrclib" or "netease".
    pub source: &'static str,
}

pub fn found_dto(found: &Found) -> FoundDto {
    let lyrics = to_lyrics(found);
    let preview = preview_lines(&lyrics);
    FoundDto {
        id: found.id,
        title: found.title.clone(),
        artist: found.artist.clone(),
        album: found.album.clone(),
        duration_ms: found.duration_s.map(|s| (s * 1000.0).round() as u64),
        synced: matches!(lyrics, Lyrics::Synced { .. }),
        preview,
        source: "lrclib",
    }
}

/// A NetEase search result for Find lyrics…; its lyrics come with `lyrics_preview`.
pub fn netease_dto(song: NeteaseSong) -> FoundDto {
    FoundDto {
        id: song.id,
        title: song.name,
        artist: song.artists.join(", "),
        album: None,
        duration_ms: song.duration_ms,
        synced: false,
        preview: Vec::new(),
        source: "netease",
    }
}

/// The first lines of lyrics, without times.
fn preview_lines(lyrics: &Lyrics) -> Vec<String> {
    match lyrics {
        Lyrics::Synced { lines } => lines.iter().map(|l| l.text.clone()).take(6).collect(),
        Lyrics::Plain { text } => text.lines().map(str::to_string).take(6).collect(),
        Lyrics::Instrumental => vec!["Instrumental".to_string()],
        Lyrics::None => Vec::new(),
    }
}

/// What Find lyrics… chose: a result from LRCLIB or NetEase.
#[derive(Clone, Debug, Deserialize)]
pub struct Choice {
    pub source: String,
    pub id: u64,
}

/// The lyrics a choice stands for (none for "No lyrics for this song").
pub fn chosen_lyrics(lrclib: &Lrclib, netease: &Netease, choice: Option<Choice>) -> Result<(Lyrics, Option<Source>), String> {
    let Some(choice) = choice else { return Ok((Lyrics::None, None)) };
    if choice.source == "netease" {
        let lrc = netease.lyric(choice.id).map_err(|_| UNREACHABLE.to_string())?;
        let lyrics = parse_lrc(&clean_credits(&lrc.unwrap_or_default()));
        if lyrics == Lyrics::None {
            return Err("Those lyrics are no longer on NetEase".into());
        }
        return Ok((lyrics, Some(Source::Netease(choice.id))));
    }
    let found = lrclib
        .get_by_id(choice.id)
        .map_err(|_| UNREACHABLE.to_string())?
        .ok_or("Those lyrics are no longer on LRCLIB")?;
    Ok((to_lyrics(&found), Some(Source::Lrclib(choice.id))))
}

/// Results closest to the song's length first (those without a length last).
pub fn closest_first(results: &mut [FoundDto], duration_ms: Option<u64>) {
    let Some(want) = duration_ms else { return };
    results.sort_by_key(|r| r.duration_ms.map_or(u64::MAX, |have| have.abs_diff(want)));
}

/// One of a song's other names, for Find lyrics…'s Also try.
#[derive(Serialize)]
pub struct QueryDto {
    pub title: String,
    pub artist: Option<String>,
}

/// What Time automatically says when it isn't sure.
pub const UNSURE_TIMING: &str = "Couldn't time these lyrics confidently";

impl Backend {
    /// The first lines of a Find lyrics… result whose lyrics weren't in the search. Blocks.
    pub fn lyrics_preview(&self, source: String, id: u64) -> Result<Vec<String>, String> {
        let choice = Choice { source, id };
        Ok(preview_lines(&chosen_lyrics(&self.lyrics.client, &self.lyrics.netease, Some(choice))?.0))
    }

    /// The song's lyrics: from the cache, else looked up now (unless lookups are off). Blocks.
    pub fn get_lyrics(&self, track_id: TrackId) -> Result<LyricsDto, String> {
        let state = self;
        let track = backend::track_info(state, track_id).ok_or(GONE)?;
        let stamp = file_stamp(&track.path);
        let (cached, needs_check) = {
            let cache = lock(&state.lyrics.cache);
            let now = SystemClock.now_ms();
            (cache.current(&track.path, stamp).cloned(), cache.needs_check(&track.path, stamp, now))
        };
        let shown = |entry: Option<&lyrics::cache::Entry>, otherwise| match entry {
            Some(e) => LyricsDto { recognized: recognized_credit(e), ..lyrics_dto(track_id, &e.lyrics, e.source.as_ref()) },
            None => state_dto(track_id, otherwise),
        };
        if cached.is_some() && !needs_check {
            return Ok(shown(cached.as_ref(), "none"));
        }
        if !lock(&state.settings).lyrics_online {
            // Lookups are off, but lyrics on the PC itself (tags, .lrc beside the song) still show.
            let own_names = cached.is_none().then_some((track.title.as_str(), track.artist.as_deref()));
            if let Some((lyrics, source)) = lyrics::sidecar::local(&track.path, own_names) {
                let mut cache = lock(&state.lyrics.cache);
                cache.record(&track.path, lyrics, Some(source), SystemClock.now_ms(), false);
                let _ = cache.save();
                return Ok(shown(cache.current(&track.path, file_stamp(&track.path)), "off"));
            }
            return Ok(shown(cached.as_ref(), "off"));
        }
        let client = &state.lyrics.client;
        let flight = state.lyrics.pass.in_flight();
        let book = state.lyrics.aliases.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        let netease = state.lyrics.netease_on.load(std::sync::atomic::Ordering::Relaxed).then(|| Arc::clone(&state.lyrics.netease));
        let lookup = &track;
        let fetched = (|| {
            // The background pass is fetching this song already: use its answer.
            if !flight.begin(&lookup.path) {
                flight.wait(&lookup.path, IN_FLIGHT_WAIT);
                return Ok(());
            }
            let tried = lock(&state.lyrics.cache).tried(&lookup.path, file_stamp(&lookup.path));
            let found = lyrics::find(client, netease.as_deref(), lookup, &book, tried);
            if let Ok((found, source)) = &found {
                let mut cache = lock(&state.lyrics.cache);
                cache.record(&lookup.path, found.clone(), source.clone(), SystemClock.now_ms(), false);
                let _ = cache.save();
            }
            flight.end(&lookup.path);
            found.map(|_| ())
        })();
        let cache = lock(&state.lyrics.cache);
        match (fetched, cache.current(&track.path, file_stamp(&track.path))) {
            (_, Some(entry)) => Ok(shown(Some(entry), "none")),
            (Ok(()), None) | (Err(_), None) => Ok(shown(cached.as_ref(), "unreachable")),
        }
    }

    /// Search LRCLIB (and NetEase when on) for Find lyrics, closest to `duration_ms` first. Blocks.
    pub fn search_lyrics(&self, title: String, artist: Option<String>, duration_ms: Option<u64>) -> Result<Vec<FoundDto>, String> {
        if !lock(&self.settings).lyrics_online {
            return Err("Lyrics lookup is off".into());
        }
        let netease = self.lyrics.netease_on.load(std::sync::atomic::Ordering::Relaxed).then(|| Arc::clone(&self.lyrics.netease));
        let search = || {
            let found = lyrics::search_or_text(&self.lyrics.client, &title, artist.as_deref())?;
            // NetEase after LRCLIB; it failing leaves LRCLIB's results.
            let text = artist.as_deref().map_or(title.clone(), |artist| format!("{artist} {title}"));
            let more = netease.map(|n| n.search(&text).unwrap_or_default()).unwrap_or_default();
            Ok::<_, lyrics::LookupError>((found, more))
        };
        let (found, more) = search().map_err(|_| UNREACHABLE.to_string())?;
        let mut results: Vec<FoundDto> = found.iter().map(found_dto).collect();
        closest_first(&mut results, duration_ms);
        let mut from_netease: Vec<FoundDto> = more.into_iter().map(netease_dto).collect();
        closest_first(&mut from_netease, duration_ms);
        results.extend(from_netease);
        Ok(results)
    }

    /// The song's other names to search Find lyrics… with (names.rs).
    pub fn lyrics_queries(&self, track_id: TrackId) -> Result<Vec<QueryDto>, String> {
        let track = backend::track_info(self, track_id).ok_or(GONE)?;
        let book = self.lyrics.aliases.read().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        let names = Names::of(&track.title, track.artist.as_deref(), &book);
        let heard = lock(&self.lyrics.cache).recognized(&track.path, file_stamp(&track.path)).cloned();
        Ok(queries_with(heard.as_ref(), names.other_names()))
    }

    /// Keep the person's own lyrics (pasted, or from a .lrc file) for the song.
    pub fn own_lyrics(&self, track_id: TrackId, text: String) -> Result<LyricsDto, String> {
        let dto = backend::keep_own_lyrics(self, track_id, &text)?;
        self.send(Event::LyricsChanged(LyricsChanged { track_id }));
        Ok(dto)
    }

    /// Keep these lyrics for the song (or none, with `choice` null); never
    /// replaced by automatic lookups. Blocks.
    pub fn choose_lyrics(&self, track_id: TrackId, choice: Option<Choice>) -> Result<LyricsDto, String> {
        let track = backend::track_info(self, track_id).ok_or(GONE)?;
        let (chosen, source) = chosen_lyrics(&self.lyrics.client, &self.lyrics.netease, choice)?;
        let dto = lyrics_dto(track_id, &chosen, source.as_ref());
        {
            let mut cache = lock(&self.lyrics.cache);
            cache.record(&track.path, chosen, source, SystemClock.now_ms(), true);
            let _ = cache.save();
        }
        self.send(Event::LyricsChanged(LyricsChanged { track_id }));
        Ok(dto)
    }

    /// Look lyrics up online, or not. Saved at once.
    pub fn set_lyrics_online(&self, on: bool) -> Result<SettingsDto, String> {
        update_settings(self, |settings| settings.lyrics_online = on);
        self.lyrics.pass.set_enabled(on);
        self.lyrics.recognizer.set_enabled(on && lock(&self.settings).lyrics_recognize);
        if on && lock(&self.settings).lyrics_timing {
            backend::start_timing(self);
        } else {
            self.lyrics.timer.set_enabled(false);
        }
        let saved = backend::save_settings_now(self);
        saved.map_err(|_| "Couldn't save the Lyrics setting".to_string())?;
        Ok(settings_dto(self))
    }

    /// Look up every song without lyrics again (not ones the person chose
    /// "No lyrics" for); returns how many. Blocks.
    pub fn look_again_lyrics(&self) -> usize {
        let paths = backend::loaded_library(self).tracks.iter().map(|t| t.path.clone()).collect();
        self.lyrics.pass.recheck(paths)
    }

    /// Save lyrics as `.lrc` files beside the songs, or not. Saved at once;
    /// turning it on writes the missing files in the background.
    pub fn set_lyrics_files(&self, on: bool) -> Result<SettingsDto, String> {
        update_settings(self, |settings| settings.lyrics_files = on);
        self.lyrics.sidecars.set_enabled(on);
        if on {
            self.lyrics.sweep.restart();
        }
        let saved = backend::save_settings_now(self);
        saved.map_err(|_| "Couldn't save the Lyrics setting".to_string())?;
        Ok(settings_dto(self))
    }

    /// Time plain lyrics on this PC, or not. Saved at once; turning it on
    /// downloads the models first (`timing-model` events).
    pub fn set_lyrics_timing(&self, on: bool) -> Result<SettingsDto, String> {
        update_settings(self, |settings| settings.lyrics_timing = on);
        if on && lock(&self.settings).lyrics_online {
            backend::start_timing(self);
        } else {
            self.lyrics.timer.set_enabled(false);
        }
        let saved = backend::save_settings_now(self);
        saved.map_err(|_| "Couldn't save the Lyrics setting".to_string())?;
        Ok(settings_dto(self))
    }

    /// Find lyrics… → Sync… → Time automatically: each line's start in the song
    /// (ms), timed now (the models downloaded first if needed). Blocks.
    pub fn time_lyrics(&self, track_id: TrackId, lines: Vec<String>) -> Result<Vec<u64>, String> {
        let track = backend::track_info(self, track_id).ok_or(GONE)?;
        let engine = &self.lyrics.engine;
        // The background pass makes way until this is done.
        let _wanted = engine.want();
        let models = engine.ensure(&mut |done, total| {
            let event = TimingModel { state: "downloading", progress: done as f64 / total.max(1) as f64, error: None };
            if done == total || done % (8 << 20) < 65_536 {
                self.send(Event::TimingModel(event));
            }
        });
        let (state, error) = match &models {
            Ok(_) => ("ready", None),
            Err(e) => ("failed", Some(e.clone())),
        };
        self.send(Event::TimingModel(TimingModel { state, progress: 1.0, error }));
        models?;
        match engine.time(&track.path, &lines)? {
            Some(times) => Ok(times),
            None => Err(UNSURE_TIMING.to_string()),
        }
    }

    /// Recognize songs still without lyrics with Shazam, or not. Saved at once.
    pub fn set_lyrics_recognize(&self, on: bool) -> Result<SettingsDto, String> {
        update_settings(self, |settings| settings.lyrics_recognize = on);
        self.lyrics.recognizer.set_enabled(on && lock(&self.settings).lyrics_online);
        let saved = backend::save_settings_now(self);
        saved.map_err(|_| "Couldn't save the Lyrics setting".to_string())?;
        Ok(settings_dto(self))
    }

    /// Look synced lyrics up on NetEase too, or not. Saved at once.
    pub fn set_lyrics_netease(&self, on: bool) -> Result<SettingsDto, String> {
        update_settings(self, |settings| settings.lyrics_netease = on);
        self.lyrics.netease_on.store(on, std::sync::atomic::Ordering::Relaxed);
        lock(&self.lyrics.cache).set_netease(on);
        // Songs it skipped while off are owed a NetEase check now.
        if on {
            self.lyrics.pass.refresh();
        }
        let saved = backend::save_settings_now(self);
        saved.map_err(|_| "Couldn't save the Lyrics setting".to_string())?;
        Ok(settings_dto(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyrics_dto_maps_each_state() {
        let lines = vec![LyricLine { at_ms: 1500, text: "사랑".into() }];
        let dto = lyrics_dto(3, &Lyrics::Synced { lines }, Some(&Source::Lrclib(9)));
        let v = serde_json::to_value(dto).unwrap();
        assert_eq!(v["trackId"], 3);
        assert_eq!(v["state"], "synced");
        assert_eq!(v["lines"][0]["atMs"], 1500);
        assert_eq!(v["lines"][0]["text"], "사랑");
        assert_eq!(v["source"], "lrclib");

        let plain = lyrics_dto(3, &Lyrics::Plain { text: "la".into() }, Some(&Source::File));
        assert_eq!((plain.state, plain.text.as_str(), plain.source), ("plain", "la", Some("file")));
        assert_eq!(lyrics_dto(3, &Lyrics::Instrumental, None).state, "instrumental");
        let none = lyrics_dto(3, &Lyrics::None, None);
        assert_eq!((none.state, none.source), ("none", None));
        assert_eq!(state_dto(3, "unreachable").state, "unreachable");
    }

    #[test]
    fn found_dto_previews_six_lines() {
        let synced: String = (0..9).map(|i| format!("[00:0{i}.00]line {i}\n")).collect();
        let found = Found {
            id: 5,
            title: "Song".into(),
            artist: "Artist".into(),
            album: None,
            duration_s: Some(201.4),
            synced: Some(synced),
            plain: None,
            instrumental: false,
        };
        let dto = found_dto(&found);
        assert_eq!((dto.id, dto.duration_ms, dto.synced), (5, Some(201_400), true));
        assert_eq!(dto.preview, (0..6).map(|i| format!("line {i}")).collect::<Vec<_>>());
    }

    #[test]
    fn search_results_closest_length_first() {
        let at = |id, duration_s: Option<u64>| FoundDto {
            id,
            title: String::new(),
            artist: String::new(),
            album: None,
            duration_ms: duration_s.map(|s| s * 1000),
            synced: false,
            preview: Vec::new(),
            source: "lrclib",
        };
        let mut results = vec![at(1, Some(300)), at(2, None), at(3, Some(201)), at(4, Some(199))];
        closest_first(&mut results, Some(200_000));
        let ids: Vec<u64> = results.iter().map(|r| r.id).collect();
        assert_eq!(ids, [3, 4, 1, 2]);
    }

    #[test]
    fn lyrics_dto_maps_netease() {
        let dto = lyrics_dto(3, &Lyrics::Plain { text: "a".into() }, Some(&Source::Netease(5)));
        assert_eq!(dto.source, Some("netease"));
    }

    #[test]
    fn a_netease_choice_is_its_synced_lyrics() {
        use crate::lyrics::netease::Netease;
        use crate::lyrics::testing::{FakeClock, fake_server};
        let lyric = serde_json::json!({ "lrc": { "lyric": "[00:00.00] 作词 : X\n[00:05.00]first\n[00:09.00]second" }, "code": 200 });
        let (url, requests) = fake_server(vec![(200, lyric.to_string()), (200, r#"{"code":200}"#.into())]);
        let lrclib = crate::lyrics::Lrclib::new("http://127.0.0.1:9", FakeClock::new());
        let netease = Netease::new(&url, FakeClock::new());
        let choice = Choice { source: "netease".into(), id: 77 };
        let (lyrics, source) = chosen_lyrics(&lrclib, &netease, Some(choice.clone())).unwrap();
        assert_eq!(source, Some(Source::Netease(77)));
        let Lyrics::Synced { lines } = lyrics else { panic!("synced") };
        assert_eq!(lines.len(), 2, "credits dropped");
        assert!(requests.lock().unwrap()[0].contains("id=77"));
        assert_eq!(chosen_lyrics(&lrclib, &netease, Some(choice)), Err("Those lyrics are no longer on NetEase".into()));
        assert_eq!(chosen_lyrics(&lrclib, &netease, None), Ok((Lyrics::None, None)));
    }

    fn heard_entry(lyrics: Lyrics, source: Option<Source>) -> crate::lyrics::cache::Entry {
        crate::lyrics::cache::Entry {
            mtime_ms: 1,
            size: 2,
            lyrics,
            source,
            pinned: false,
            checked_at_ms: 0,
            finder: 3,
            lrc: None,
            recognized: Some(crate::lyrics::cache::Recognition { title: Some("LOCO".into()), artist: Some("ITZY".into()), at_ms: 0, fitted: true, credited: true }),
            timing: None,
        }
    }

    #[test]
    fn the_credit_names_what_shazam_heard() {
        let found = heard_entry(Lyrics::Plain { text: "a".into() }, Some(Source::Lrclib(1)));
        assert_eq!(recognized_credit(&found).as_deref(), Some("LOCO — ITZY"));
        assert_eq!(recognized_credit(&heard_entry(Lyrics::None, None)), None, "nothing found under it");
        let own = heard_entry(Lyrics::Plain { text: "a".into() }, Some(Source::Own));
        assert_eq!(recognized_credit(&own), None, "the person's own lyrics");
        let mut other = found.clone();
        other.recognized.as_mut().unwrap().credited = false;
        assert_eq!(recognized_credit(&other), None, "lyrics from elsewhere since");
        let nothing = crate::lyrics::cache::Entry { recognized: None, ..found };
        assert_eq!(recognized_credit(&nothing), None);
    }

    #[test]
    fn find_lyrics_tries_the_recognized_name_first() {
        let heard = heard_entry(Lyrics::None, None).recognized.unwrap();
        let others = vec![("Loco".to_string(), None), ("loco".to_string(), Some("itzy".to_string()))];
        let queries = queries_with(Some(&heard), others);
        let names: Vec<(String, Option<String>)> = queries.into_iter().map(|q| (q.title, q.artist)).collect();
        assert_eq!(names, vec![("LOCO".into(), Some("ITZY".into())), ("Loco".into(), None)]);
        assert_eq!(queries_with(None, vec![("A".into(), None)]).len(), 1);
    }
}
