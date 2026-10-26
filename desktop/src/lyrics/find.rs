//! Finding a song's lyrics: in its file, on LRCLIB under the names it may go
//! by (names.rs), then on NetEase when LRCLIB has nothing synced.

use music_core::lyrics::{Lyrics, parse_lrc, read_embedded};

use super::lrclib::{Found, LookupError, Lrclib, Source, TrackInfo, to_lyrics};
use super::names::{Names, is_instrumental};
use super::netease::{Netease, NeteaseSong, clean_credits};
use super::sidecar::{self, Lrc};
use crate::aliases::AliasBook;

/// A NetEase song matching the title or the artist, not both, must be this close in length.
const ONE_NAME_GAP_S: f64 = 0.5;
/// NetEase's lyrics for songs without vocals: "pure music, enjoy".
const PURE_MUSIC: &str = "纯音乐，请欣赏";
/// How far a match's length may be from the song's.
const LENGTH_TOLERANCE_S: f64 = 3.0;
/// A result within the length counts when its title or artist is this close.
const GOOD_NAME: f64 = 0.5;
/// A result of another length counts when its title and artist are this close.
const OFF_LENGTH_TITLE: f64 = 0.8;
const OFF_LENGTH_ARTIST: f64 = 0.5;

/// How far a result's length is from the song's, in seconds: 0 when the song
/// has no length, infinite when the result has none.
fn length_gap(found: &Found, duration_ms: Option<u64>) -> f64 {
    match (duration_ms.map(|ms| ms as f64 / 1000.0), found.duration_s) {
        (Some(want), Some(have)) => (want - have).abs(),
        (Some(_), None) => f64::INFINITY,
        (None, _) => 0.0,
    }
}

/// A search's good pick, and its closest off-length one (with its gap in seconds).
type Picks = (Option<Found>, Option<(f64, Found)>);

/// The best of a search's results: a good one (within 3 s and named alike:
/// synced first, then the closest length), and the closest off-length one
/// whose names match well.
fn pick(results: Vec<Found>, names: &Names, duration_ms: Option<u64>) -> Picks {
    let synced = |f: &Found| matches!(to_lyrics(f), Lyrics::Synced { .. });
    let (mut good, mut off) = (Vec::<(f64, Found)>::new(), Vec::<(f64, Found)>::new());
    // The song's own title has vocals (find returns earlier otherwise): an
    // "(Off Vocal)" entry never stands in for it.
    let usable = |f: &Found| to_lyrics(f) != Lyrics::None && !is_instrumental(&f.title);
    for found in results.into_iter().filter(usable) {
        let gap = length_gap(&found, duration_ms);
        let (title, artist) = (names.title_match(&found.title), names.artist_match(&found.artist));
        if gap <= LENGTH_TOLERANCE_S && (title >= GOOD_NAME || artist >= GOOD_NAME) {
            good.push((gap, found));
        } else if title >= OFF_LENGTH_TITLE && artist >= OFF_LENGTH_ARTIST && !found.instrumental {
            // Another version's "instrumental" says nothing about this one.
            off.push((gap, found));
        }
    }
    let good = good
        .into_iter()
        .min_by(|(gap_a, a), (gap_b, b)| synced(b).cmp(&synced(a)).then(gap_a.total_cmp(gap_b)))
        .map(|(_, f)| f);
    (good, off.into_iter().min_by(|(a, _), (b, _)| a.total_cmp(b)))
}

/// Lyrics from a version of another length: their words, without times.
pub fn without_times(lyrics: Lyrics) -> Lyrics {
    match lyrics {
        Lyrics::Synced { lines } => {
            let text = lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
            Lyrics::Plain { text }
        }
        other => other,
    }
}

/// How much of the lookup a song still needs (cache.rs `tried`).
#[derive(Clone, Debug, PartialEq)]
pub enum Tried {
    /// Never looked up with these tags: everything.
    Fresh,
    /// Looked up before and nothing found: skip what was asked then (the
    /// exact match and the as-tagged search), then NetEase.
    Again,
    /// The current LRCLIB lookup already ran and found `kept` (none or
    /// plain): only NetEase, keeping `kept` when it has nothing synced.
    LrclibDone { kept: Lyrics, source: Option<Source> },
}

/// A song's lyrics: from its file; instrumental for a title without vocals;
/// else LRCLIB by exact match and by searches under other names (names.rs),
/// stopping at the first good result; then, when that found nothing synced
/// and `netease` is given (the switch is on), NetEase. `(None, None)` when
/// nothing is found. NetEase failing never fails the lookup.
pub fn find(
    lrclib: &Lrclib,
    netease: Option<&Netease>,
    t: &TrackInfo,
    book: &AliasBook,
    tried: Tried,
) -> Result<(Lyrics, Option<Source>), LookupError> {
    if let Some(lyrics) = read_embedded(&t.path) {
        return Ok((lyrics, Some(Source::File)));
    }
    // Beside the song: someone else's `.lrc` always; the app's own only on a
    // first lookup (another PC) and while it still names the song (not after
    // a tag edit), since here it's a copy of the cache.
    match sidecar::read(&t.path) {
        Lrc::Theirs { lyrics, .. } if lyrics != Lyrics::None => return Ok((lyrics, Some(Source::File))),
        Lrc::Ours(text)
            if tried == Tried::Fresh
                && sidecar::names_match(&text, &t.title, t.artist.as_deref())
                && parse_lrc(&text) != Lyrics::None =>
        {
            return Ok((parse_lrc(&text), Some(Source::File)));
        }
        _ => {}
    }
    if is_instrumental(&t.title) {
        return Ok((Lyrics::Instrumental, None));
    }
    let names = Names::of(&t.title, t.artist.as_deref(), book);
    let found = match tried {
        Tried::LrclibDone { kept, source } => (kept, source),
        Tried::Fresh => from_lrclib(lrclib, t, &names, false)?,
        Tried::Again => from_lrclib(lrclib, t, &names, true)?,
    };
    if matches!(found.0, Lyrics::Synced { .. } | Lyrics::Instrumental) {
        return Ok(found);
    }
    match netease.and_then(|netease| from_netease(netease, &names, t.duration_ms)) {
        Some((lyrics, id)) => Ok((lyrics, Some(Source::Netease(id)))),
        None => Ok(found),
    }
}

/// LRCLIB's part. `again` skips the exact match and the as-tagged search.
fn from_lrclib(client: &Lrclib, t: &TrackInfo, names: &Names, again: bool) -> Result<(Lyrics, Option<Source>), LookupError> {
    let found = |f: Found| Ok((to_lyrics(&f), Some(Source::Lrclib(f.id))));
    if !again
        && t.duration_ms.is_some()
        && let Some(f) = client.get(t)?
        && to_lyrics(&f) != Lyrics::None
    {
        return found(f);
    }
    let mut off_length: Option<(f64, Found)> = None;
    for query in names.searches().into_iter().skip(usize::from(again)) {
        let (good, off) = pick(client.search(&query)?, names, t.duration_ms);
        if let Some(f) = good {
            return found(f);
        }
        if let Some((gap, f)) = off
            && off_length.as_ref().is_none_or(|(best, _)| gap < *best)
        {
            off_length = Some((gap, f));
        }
    }
    match off_length {
        Some((_, f)) => Ok((without_times(to_lyrics(&f)), Some(Source::Lrclib(f.id)))),
        None => Ok((Lyrics::None, None)),
    }
}

/// NetEase's part: synced lyrics of a song named and timed like this one,
/// with its id; at most two searches and one lyrics fetch. Any error: none.
fn from_netease(netease: &Netease, names: &Names, duration_ms: Option<u64>) -> Option<(Lyrics, u64)> {
    let first = names.text_query();
    let aliased = names.aliased_text().filter(|text| *text != first);
    for text in std::iter::once(first).chain(aliased) {
        let Some(song) = pick_song(netease.search(&text).ok()?, names, duration_ms) else { continue };
        let lrc = netease.lyric(song.id).ok()??;
        return match parse_lrc(&clean_credits(&lrc)) {
            // NetEase's "pure music, enjoy" placeholder for songs without vocals.
            Lyrics::Synced { lines } if lines.iter().all(|l| l.text.contains(PURE_MUSIC) || l.text.trim().is_empty()) => {
                Some((Lyrics::Instrumental, song.id))
            }
            lyrics @ Lyrics::Synced { .. } => Some((lyrics, song.id)),
            _ => None,
        };
    }
    None
}

/// The NetEase song to fetch: within 3 s and named alike (never one whose
/// title says it has no vocals). A matching title comes before a matching
/// artist only (free-text search also finds the artist's other songs), then
/// the closest length.
fn pick_song(songs: Vec<NeteaseSong>, names: &Names, duration_ms: Option<u64>) -> Option<NeteaseSong> {
    let want_s = duration_ms.map(|ms| ms as f64 / 1000.0);
    let gap = |song: &NeteaseSong| match (want_s, song.duration_ms) {
        (Some(want), Some(have)) => (want - have as f64 / 1000.0).abs(),
        (Some(_), None) => f64::INFINITY,
        (None, _) => 0.0,
    };
    songs
        .into_iter()
        .filter(|song| !is_instrumental(&song.name) && gap(song) <= LENGTH_TOLERANCE_S)
        .filter(|song| {
            // Free-text search also finds the artist's other songs and other artists' songs of the
            // same name: a match on one name only must also be the same length.
            let title = names.title_match(&song.name) >= GOOD_NAME;
            let artist = names.artist_match(&song.artists.join(", ")) >= GOOD_NAME;
            (title && artist) || ((title || artist) && gap(song) <= ONE_NAME_GAP_S)
        })
        .min_by(|a, b| {
            let titled = |song: &NeteaseSong| names.title_match(&song.name) >= GOOD_NAME;
            titled(b).cmp(&titled(a)).then(gap(a).total_cmp(&gap(b)))
        })
}

#[cfg(test)]
mod tests {
    use music_core::testutil::{TestTags, tag, write_wav};

    use super::*;
    use crate::lyrics::testing::{FakeClock, fake_server, hit, instrumental, list, named, named_track, track, yorushika_book};

    #[test]
    fn find_prefers_file_lyrics() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.wav");
        write_wav(&path, 0.2, 440.0);
        tag(&path, &TestTags { lyrics: Some("from file"), ..Default::default() });
        let (url, requests) = fake_server(vec![]);
        let client = Lrclib::new(&url, FakeClock::new());
        let t = TrackInfo { path, ..track("Song", Some(200_000)) };
        let found = find(&client, None, &t, &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(found, (Lyrics::Plain { text: "from file".into() }, Some(Source::File)));
        assert!(requests.lock().unwrap().is_empty());
    }

    #[test]
    fn find_falls_back_to_search_within_3_s_preferring_synced() {
        let (a, b, c) = (hit(1, 200.0, false), hit(2, 201.0, true), hit(3, 260.0, true));
        let results = format!("[{a},{b},{c}]");
        let (url, requests) = fake_server(vec![(404, "{}".into()), (200, results)]);
        let client = Lrclib::new(&url, FakeClock::new());
        let (lyrics, source) = find(&client, None, &track("Song", Some(200_000)), &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(source, Some(Source::Lrclib(2)));
        assert!(matches!(lyrics, Lyrics::Synced { .. }));
        assert!(requests.lock().unwrap()[1].starts_with("GET /api/search?"));
    }

    #[test]
    fn find_retries_with_a_cleaned_title() {
        let found = format!("[{}]", hit(9, 200.0, true));
        let answers = vec![(404, "{}".into()), (200, "[]".into()), (200, found)];
        let (url, requests) = fake_server(answers);
        let client = Lrclib::new(&url, FakeClock::new());
        let (_, source) = find(&client, None, &track("Song (feat. X)", Some(200_000)), &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(source, Some(Source::Lrclib(9)));
        assert!(requests.lock().unwrap()[2].contains("track_name=Song&"));
    }

    #[test]
    fn find_nothing_and_instrumental() {
        let (url, _) = fake_server(vec![(404, "{}".into()), (200, "[]".into()), (200, "[]".into())]);
        let client = Lrclib::new(&url, FakeClock::new());
        assert_eq!(find(&client, None, &track("Song", Some(200_000)), &AliasBook::default(), Tried::Fresh), Ok((Lyrics::None, None)));

        let quiet = r#"{"id":4,"trackName":"Song","artistName":"Artist","albumName":null,
            "duration":200,
            "instrumental":true,"plainLyrics":null,"syncedLyrics":null}"#;
        let (url, _) = fake_server(vec![(200, quiet.into())]);
        let client = Lrclib::new(&url, FakeClock::new());
        let found = find(&client, None, &track("Song", Some(200_000)), &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(found, (Lyrics::Instrumental, Some(Source::Lrclib(4))));
    }

    #[test]
    fn a_miss_as_tagged_then_a_hit_with_the_first_artist() {
        let t = named_track("Transparent Palette", "Aqu3ra, Hatsune Miku", 180_000);
        let hit = named(5, "Transparent Palette", "Aqu3ra", 180.0, false);
        let (url, requests) = fake_server(vec![(404, "{}".into()), list(&[]), list(&[hit])]);
        let (lyrics, source) = find(&Lrclib::new(&url, FakeClock::new()), None, &t, &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(source, Some(Source::Lrclib(5)));
        assert_eq!(lyrics, Lyrics::Plain { text: "A\nB".into() });
        let third = requests.lock().unwrap()[2].clone();
        assert!(third.contains("artist_name=Aqu3ra") && !third.contains("Hatsune"), "{third}");
    }

    #[test]
    fn a_hit_through_an_alias() {
        let t = named_track("10. 설국", "Yorushika", 288_000);
        let hit = named(6, "雪国", "ヨルシカ", 288.0, true);
        let answers = vec![(404, "{}".into()), list(&[]), list(&[]), list(&[hit])];
        let (url, requests) = fake_server(answers);
        let (lyrics, source) = find(&Lrclib::new(&url, FakeClock::new()), None, &t, &yorushika_book(), Tried::Fresh).unwrap();
        assert_eq!(source, Some(Source::Lrclib(6)));
        assert!(matches!(lyrics, Lyrics::Synced { .. }));
        let fourth = requests.lock().unwrap()[3].clone();
        assert!(fourth.contains("track_name=%E9%9B%AA%E5%9B%BD"), "{fourth}"); // 雪国
    }

    #[test]
    fn a_hit_only_by_free_text() {
        let t = named_track("UIKOUSEN", "Shigure Ui", 266_000);
        let hit = named(7, "UIKOUSEN", "Ui Shigure", 265.0, false);
        let (url, requests) = fake_server(vec![(404, "{}".into()), list(&[]), list(&[hit])]);
        let (_, source) = find(&Lrclib::new(&url, FakeClock::new()), None, &t, &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(source, Some(Source::Lrclib(7)));
        let third = requests.lock().unwrap()[2].clone();
        assert!(third.starts_with("GET /api/search?q="), "{third}");
    }

    #[test]
    fn off_length_name_match_is_kept_as_plain() {
        let t = named_track("Love is War", "Supercell", 188_000);
        let results =
            [named(3, "Love is War", "ryo (supercell)", 238.0, true), named(2, "Love is War", "supercell", 236.0, true)];
        let (url, _) = fake_server(vec![(404, "{}".into()), list(&results), list(&results)]);
        let found = find(&Lrclib::new(&url, FakeClock::new()), None, &t, &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(found, (Lyrics::Plain { text: "A\nB".into() }, Some(Source::Lrclib(2))));
    }

    #[test]
    fn a_good_pick_beats_an_earlier_off_length_one() {
        let t = named_track("Song (Live)", "Artist", 200_000);
        let off = named(1, "Song", "Artist", 260.0, true);
        let good = named(2, "Song", "Artist", 200.0, false);
        let (url, requests) = fake_server(vec![(404, "{}".into()), list(&[off]), list(&[good])]);
        let found = find(&Lrclib::new(&url, FakeClock::new()), None, &t, &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(found, (Lyrics::Plain { text: "A\nB".into() }, Some(Source::Lrclib(2))));
        assert_eq!(requests.lock().unwrap().len(), 3, "the ladder stops at a good pick");
    }

    #[test]
    fn a_same_length_result_with_an_unrelated_name_is_refused() {
        let wrong = named(8, "Completely Different", "Someone Else", 200.0, true);
        let answers = vec![(404, "{}".into()), list(std::slice::from_ref(&wrong)), list(&[wrong])];
        let (url, _) = fake_server(answers);
        let t = track("Song", Some(200_000));
        let found = find(&Lrclib::new(&url, FakeClock::new()), None, &t, &AliasBook::default(), Tried::Fresh);
        assert_eq!(found, Ok((Lyrics::None, None)));
    }

    #[test]
    fn instrumental_titles_send_nothing() {
        let (url, requests) = fake_server(vec![]);
        let t = track("Unravel - Tokyo Ghoul OP [Piano]", Some(248_000));
        let found = find(&Lrclib::new(&url, FakeClock::new()), None, &t, &AliasBook::default(), Tried::Fresh);
        assert_eq!(found, Ok((Lyrics::Instrumental, None)));
        assert!(requests.lock().unwrap().is_empty());
    }

    #[test]
    fn at_most_five_requests_and_three_when_again() {
        let t = named_track("10. 설국 (Live)", "Yorushika, n-buna", 200_000);
        let mut answers = vec![(404, "{}".to_string())];
        answers.extend((0..4).map(|_| list(&[])));
        let (url, requests) = fake_server(answers);
        let found = find(&Lrclib::new(&url, FakeClock::new()), None, &t, &yorushika_book(), Tried::Fresh);
        assert_eq!(found, Ok((Lyrics::None, None)));
        assert_eq!(requests.lock().unwrap().len(), 5);

        let (url, requests) = fake_server((0..3).map(|_| list(&[])).collect());
        let found = find(&Lrclib::new(&url, FakeClock::new()), None, &t, &yorushika_book(), Tried::Again);
        assert_eq!(found, Ok((Lyrics::None, None)));
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert!(requests.iter().all(|r| r.starts_with("GET /api/search?")), "{requests:?}");
        assert!(!requests[0].contains("Live"), "the as-tagged search was sent before: {}", requests[0]);
    }

    #[test]
    fn an_error_midway_fails_the_lookup() {
        let t = named_track("Song (Live)", "Artist", 200_000);
        let (url, _) = fake_server(vec![(404, "{}".into()), list(&[]), (500, "{}".into())]);
        let found = find(&Lrclib::new(&url, FakeClock::new()), None, &t, &AliasBook::default(), Tried::Fresh);
        assert_eq!(found, Err(LookupError::Server(500)));
    }

    #[test]
    fn an_instrumental_entry_never_stands_in_for_a_sung_song() {
        // A TV-size song: a same-length "Off Vocal" entry and the full song flagged instrumental.
        let t = named_track("Song (TV Size Ver.)", "Artist", 90_000);
        let results = [instrumental(1, "Song (Off Vocal)", "Artist", 90.0), instrumental(2, "Song", "Artist", 240.0)];
        let answers = vec![(404, "{}".into()), list(&results), list(&results), list(&results)];
        let (url, _) = fake_server(answers);
        let found = find(&Lrclib::new(&url, FakeClock::new()), None, &t, &AliasBook::default(), Tried::Fresh);
        assert_eq!(found, Ok((Lyrics::None, None)));
    }

    #[test]
    fn a_refused_search_counts_as_no_results() {
        let t = named_track("Song (Live)", "Artist", 200_000);
        let hit = named(3, "Song", "Artist", 200.0, true);
        let (url, _) = fake_server(vec![(404, "{}".into()), (400, "{}".into()), list(&[hit])]);
        let (_, source) = find(&Lrclib::new(&url, FakeClock::new()), None, &t, &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(source, Some(Source::Lrclib(3)), "the next step still runs");
    }

    use crate::lyrics::netease::Netease;

    /// A NetEase search answer with these songs: (id, name, artist, length in ms).
    fn ne_search(songs: &[(u64, &str, &str, u64)]) -> (u16, String) {
        let songs: Vec<String> = songs
            .iter()
            .map(|(id, name, artist, ms)| format!(r#"{{"id":{id},"name":"{name}","artists":[{{"name":"{artist}"}}],"duration":{ms}}}"#))
            .collect();
        (200, format!(r#"{{"result":{{"songs":[{}]}},"code":200}}"#, songs.join(",")))
    }

    /// A NetEase lyric answer.
    fn ne_lyric(lrc: &str) -> (u16, String) {
        (200, serde_json::json!({ "lrc": { "lyric": lrc }, "code": 200 }).to_string())
    }

    const NE_SYNCED: &str = "[00:00.00] 作词 : X\n[00:05.00]first\n[00:09.00]second";

    fn clients(url: &str) -> (Lrclib, Netease) {
        (Lrclib::new(url, FakeClock::new()), Netease::new(url, FakeClock::new()))
    }

    #[test]
    fn lrclib_none_then_netease_synced() {
        let t = named_track("Earth Sci.", "PARANG", 150_000);
        let answers = vec![(404, "{}".into()), list(&[]), list(&[]), ne_search(&[(42, "Earth Sci.", "Parang", 150_000)]), ne_lyric(NE_SYNCED)];
        let (url, requests) = fake_server(answers);
        let (lrclib, netease) = clients(&url);
        let (lyrics, source) = find(&lrclib, Some(&netease), &t, &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(source, Some(Source::Netease(42)));
        let Lyrics::Synced { lines } = lyrics else { panic!("synced") };
        assert_eq!(lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["first", "second"], "credits dropped");
        assert!(requests.lock().unwrap()[3].starts_with("GET /api/search/get?"));
    }

    #[test]
    fn lrclib_plain_then_netease_synced_wins() {
        let t = named_track("Song", "Artist", 200_000);
        let answers = vec![(200, named(1, "Song", "Artist", 200.0, false)), ne_search(&[(9, "Song", "Artist", 200_000)]), ne_lyric(NE_SYNCED)];
        let (url, _) = fake_server(answers);
        let (lrclib, netease) = clients(&url);
        let (_, source) = find(&lrclib, Some(&netease), &t, &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(source, Some(Source::Netease(9)));
    }

    #[test]
    fn lrclib_plain_kept_when_netease_is_plain_only() {
        let t = named_track("Song", "Artist", 200_000);
        let answers = vec![(200, named(1, "Song", "Artist", 200.0, false)), ne_search(&[(9, "Song", "Artist", 200_000)]), ne_lyric("just words")];
        let (url, _) = fake_server(answers);
        let (lrclib, netease) = clients(&url);
        let found = find(&lrclib, Some(&netease), &t, &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(found, (Lyrics::Plain { text: "A\nB".into() }, Some(Source::Lrclib(1))));
    }

    #[test]
    fn an_off_length_netease_song_is_not_fetched() {
        let t = named_track("Song", "Artist", 200_000);
        let answers = vec![(200, named(1, "Song", "Artist", 200.0, false)), ne_search(&[(9, "Song", "Artist", 240_000)])];
        let (url, requests) = fake_server(answers);
        let (lrclib, netease) = clients(&url);
        let (_, source) = find(&lrclib, Some(&netease), &t, &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(source, Some(Source::Lrclib(1)));
        assert_eq!(requests.lock().unwrap().len(), 2, "no lyric fetch");
    }

    #[test]
    fn an_off_vocal_netease_song_is_not_picked() {
        let t = named_track("고래", "AKMU", 199_000);
        let answers = vec![(404, "{}".into()), list(&[]), list(&[]), ne_search(&[(5, "고래 (Instrumental)", "AKMU", 199_000)])];
        let (url, requests) = fake_server(answers);
        let (lrclib, netease) = clients(&url);
        assert_eq!(find(&lrclib, Some(&netease), &t, &AliasBook::default(), Tried::Fresh), Ok((Lyrics::None, None)));
        assert_eq!(requests.lock().unwrap().len(), 4);
    }

    fn nothing_yet() -> Tried {
        Tried::LrclibDone { kept: Lyrics::None, source: None }
    }

    #[test]
    fn the_aliased_search_only_when_it_differs() {
        let t = named_track("10. 설국", "Yorushika", 288_000);
        let (url, requests) = fake_server(vec![ne_search(&[]), ne_search(&[])]);
        let (lrclib, netease) = clients(&url);
        assert_eq!(find(&lrclib, Some(&netease), &t, &yorushika_book(), nothing_yet()), Ok((Lyrics::None, None)));
        let requests = requests.lock().unwrap().clone();
        assert_eq!(requests.len(), 2);
        assert!(requests[1].contains("%E3%83%A8%E3%83%AB%E3%82%B7%E3%82%AB"), "ヨルシカ in {}", requests[1]);

        let (url, requests) = fake_server(vec![ne_search(&[])]);
        let (lrclib, netease) = clients(&url);
        let plain = named_track("Song", "Artist", 200_000);
        assert_eq!(find(&lrclib, Some(&netease), &plain, &AliasBook::default(), nothing_yet()), Ok((Lyrics::None, None)));
        assert_eq!(requests.lock().unwrap().len(), 1);
    }

    #[test]
    fn at_most_three_netease_requests() {
        let t = named_track("10. 설국", "Yorushika", 288_000);
        let answers = vec![ne_search(&[]), ne_search(&[(3, "雪国", "ヨルシカ", 288_000)]), ne_lyric(NE_SYNCED)];
        let (url, requests) = fake_server(answers);
        let (lrclib, netease) = clients(&url);
        let (_, source) = find(&lrclib, Some(&netease), &t, &yorushika_book(), nothing_yet()).unwrap();
        assert_eq!(source, Some(Source::Netease(3)));
        assert_eq!(requests.lock().unwrap().len(), 3);
    }

    #[test]
    fn netease_error_keeps_the_lrclib_result() {
        let t = named_track("Song", "Artist", 200_000);
        let (url, _) = fake_server(vec![(200, named(1, "Song", "Artist", 200.0, false)), (500, "{}".into())]);
        let (lrclib, netease) = clients(&url);
        let found = find(&lrclib, Some(&netease), &t, &AliasBook::default(), Tried::Fresh);
        assert_eq!(found, Ok((Lyrics::Plain { text: "A\nB".into() }, Some(Source::Lrclib(1)))));
    }

    #[test]
    fn an_unreachable_netease_is_not_an_error() {
        let t = named_track("Song", "Artist", 200_000);
        let (url, _) = fake_server(vec![(404, "{}".into()), list(&[]), list(&[])]);
        let lrclib = Lrclib::new(&url, FakeClock::new());
        let nowhere = Netease::new("http://127.0.0.1:9", FakeClock::new());
        assert_eq!(find(&lrclib, Some(&nowhere), &t, &AliasBook::default(), Tried::Fresh), Ok((Lyrics::None, None)));
    }

    #[test]
    fn netease_off_sends_nothing() {
        let t = named_track("Song", "Artist", 200_000);
        let (url, requests) = fake_server(vec![(404, "{}".into()), list(&[]), list(&[])]);
        let lrclib = Lrclib::new(&url, FakeClock::new());
        assert_eq!(find(&lrclib, None, &t, &AliasBook::default(), Tried::Fresh), Ok((Lyrics::None, None)));
        assert_eq!(requests.lock().unwrap().len(), 3);
    }

    #[test]
    fn lrclib_done_sends_no_lrclib_requests() {
        let t = named_track("Song", "Artist", 200_000);
        let (url, requests) = fake_server(vec![ne_search(&[])]);
        let (lrclib, netease) = clients(&url);
        let kept = Tried::LrclibDone { kept: Lyrics::Plain { text: "kept".into() }, source: Some(Source::Lrclib(3)) };
        let found = find(&lrclib, Some(&netease), &t, &AliasBook::default(), kept);
        assert_eq!(found, Ok((Lyrics::Plain { text: "kept".into() }, Some(Source::Lrclib(3)))));
        assert!(requests.lock().unwrap()[0].starts_with("GET /api/search/get?"));
    }

    #[test]
    fn the_right_title_beats_the_same_artists_closer_song() {
        let t = named_track("Ghost Dance", "Aqu3ra", 229_000);
        let songs = [(1, "Midnight Diver", "Aqu3ra", 229_500), (2, "Ghost Dance", "Aqu3ra", 231_000)];
        let (url, _) = fake_server(vec![ne_search(&songs), ne_lyric(NE_SYNCED)]);
        let (lrclib, netease) = clients(&url);
        let (_, source) = find(&lrclib, Some(&netease), &t, &AliasBook::default(), nothing_yet()).unwrap();
        assert_eq!(source, Some(Source::Netease(2)));
    }

    #[test]
    fn netease_pure_music_is_instrumental() {
        let t = named_track("Song", "Artist", 200_000);
        let (url, _) = fake_server(vec![ne_search(&[(8, "Song", "Artist", 200_000)]), ne_lyric("[99:00.00]纯音乐，请欣赏")]);
        let (lrclib, netease) = clients(&url);
        let found = find(&lrclib, Some(&netease), &t, &AliasBook::default(), nothing_yet());
        assert_eq!(found, Ok((Lyrics::Instrumental, Some(Source::Netease(8)))));
    }


    #[test]
    fn a_netease_match_on_one_name_needs_the_same_length() {
        // The same artist's other song, 1.2 s off: not it. At 0.3 s off (a translated title): it.
        let t = named_track("Doppelganger", "kessoku band", 227_000);
        let (url, requests) = fake_server(vec![ne_search(&[(1, "ギターと孤独と蒼い惑星", "kessoku band", 228_200)]), ne_lyric(NE_SYNCED)]);
        let (lrclib, netease) = clients(&url);
        assert_eq!(find(&lrclib, Some(&netease), &t, &AliasBook::default(), nothing_yet()), Ok((Lyrics::None, None)));
        assert_eq!(requests.lock().unwrap().len(), 1, "no lyric fetch");

        let t = named_track("Aishigure", "Aqu3ra", 186_000);
        let (url, _) = fake_server(vec![ne_search(&[(2, "藍時雨", "Aqu3ra", 186_300)]), ne_lyric(NE_SYNCED)]);
        let (lrclib, netease) = clients(&url);
        let (_, source) = find(&lrclib, Some(&netease), &t, &AliasBook::default(), nothing_yet()).unwrap();
        assert_eq!(source, Some(Source::Netease(2)));
    }

    #[test]
    fn a_title_match_by_another_artist_needs_the_same_length() {
        let t = named_track("Forget it", "Yorushika", 217_000);
        let (url, _) = fake_server(vec![ne_search(&[(3, "Forget it", "SETI", 216_000)]), ne_lyric(NE_SYNCED)]);
        let (lrclib, netease) = clients(&url);
        assert_eq!(find(&lrclib, Some(&netease), &t, &AliasBook::default(), nothing_yet()), Ok((Lyrics::None, None)));
    }

    #[test]
    fn find_reads_a_songs_lrc_without_asking() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("song.flac");
        std::fs::write(&song, b"x").unwrap();
        let t = TrackInfo { path: song.clone(), ..named_track("Song", "Artist", 200_000) };
        let (url, requests) = fake_server(vec![]);
        let lrclib = Lrclib::new(&url, FakeClock::new());
        std::fs::write(crate::lyrics::sidecar::path_for(&song), "[00:05.00]theirs").unwrap();
        let (lyrics, source) = find(&lrclib, None, &t, &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(source, Some(Source::File));
        assert!(matches!(lyrics, Lyrics::Synced { .. }));
        // The app's own file (another PC): read on a first lookup...
        std::fs::remove_file(crate::lyrics::sidecar::path_for(&song)).unwrap();
        let ours = Lyrics::Synced { lines: vec![music_core::lyrics::LyricLine { at_ms: 5_000, text: "ours".into() }] };
        crate::lyrics::sidecar::save(&song, &ours, &crate::lyrics::sidecar::Header::of("Song", Some("Artist"), None)).unwrap();
        let (_, source) = find(&lrclib, None, &t, &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(source, Some(Source::File));
        assert!(requests.lock().unwrap().is_empty());
        // ...but not when looking again: it's only a copy of the cache, and NetEase may have them synced.
        let kept = Tried::LrclibDone { kept: Lyrics::Plain { text: "p".into() }, source: Some(Source::Lrclib(1)) };
        let found = find(&lrclib, None, &t, &AliasBook::default(), kept).unwrap();
        assert_eq!(found.1, Some(Source::Lrclib(1)));
    }

    #[test]
    fn after_a_tag_edit_the_apps_old_file_isnt_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("song.flac");
        std::fs::write(&song, b"x").unwrap();
        let old = crate::lyrics::sidecar::render(&Lyrics::Plain { text: "old words".into() }, &crate::lyrics::sidecar::Header::of("Old Title", Some("Artist"), None)).unwrap();
        std::fs::write(crate::lyrics::sidecar::path_for(&song), old).unwrap();
        let t = TrackInfo { path: song.clone(), ..named_track("New Title", "Artist", 200_000) };
        let (url, requests) = fake_server(vec![(200, named(4, "New Title", "Artist", 200.0, true))]);
        let lrclib = Lrclib::new(&url, FakeClock::new());
        let (_, source) = find(&lrclib, None, &t, &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(source, Some(Source::Lrclib(4)), "looked up under the new title");
        assert_eq!(requests.lock().unwrap().len(), 1);
    }

    #[test]
    fn the_apps_plain_file_reads_back_as_its_lyrics() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("song.flac");
        std::fs::write(&song, b"x").unwrap();
        let plain = Lyrics::Plain { text: "line one\nline two".into() };
        let text = crate::lyrics::sidecar::render(&plain, &crate::lyrics::sidecar::Header::of("Song", Some("Artist"), None)).unwrap();
        std::fs::write(crate::lyrics::sidecar::path_for(&song), text).unwrap();
        let t = TrackInfo { path: song.clone(), ..named_track("Song", "Artist", 200_000) };
        let (url, _) = fake_server(vec![]);
        let found = find(&Lrclib::new(&url, FakeClock::new()), None, &t, &AliasBook::default(), Tried::Fresh).unwrap();
        assert_eq!(found, (plain, Some(Source::File)));
    }
}
