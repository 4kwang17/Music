# Lyrics matching Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Find lyrics for songs whose tags don't match LRCLIB's names (cleaned titles, first artist, aliases,
free text), label songs without vocals "Instrumental", look "none" songs up again cheaply, and let the person
paste or open their own lyrics.

**Architecture:** A pure `lyrics/names.rs` turns a song's tags plus an `AliasBook` into its ways of being named,
its search queries and name scores. `lrclib::find` walks a short ladder of those queries and picks a result
with a length and name check. The cache records which lookup version produced a "none", so the pass re-checks
those once, skipping queries already sent. Find lyrics… gets "Also try" buttons and an own-lyrics box.

**Tech Stack:** Rust (Tauri 2, ureq 3, serde, icu_normalizer), plain ES modules, `node --test`.

**Spec:** `docs/superpowers/specs/2026-10-26-lyrics-matching-design.md`

## Global Constraints

- Work on branch `lyrics-matching`; commit at the end of every task; the finished branch merges into master locally.
- No automated test sends a request to lrclib.net: Rust tests use `lyrics::testing::fake_server`, the UI uses `ui-dev/mock-tauri.js`.
- Requests: ≥ 1 s apart (unchanged `MIN_INTERVAL`). At most **5** per song on a first check, at most **3** when it's checked again. A query already sent in this lookup is not sent again.
- Music files and the TIDAL Downloader folder are never written to. Own lyrics go only into `lyrics-cache.json`.
- Names compare as NFC + lower case for alias lookups (`aliases::name_key`), and as `words_only(nfkc_lower(x))` for similarity.
- Thresholds, verbatim: good = gap ≤ 3 s and (title ≥ 0.5 or artist ≥ 0.5); off-length = not good, title ≥ 0.8 and artist ≥ 0.5.
- `FINDER_VERSION = 2`; `Entry.finder` is serde-default 0.
- Copy, verbatim: `Also try`, `Your own lyrics…`, `Paste lyrics, or open a .lrc file`, `Open .lrc file…`, `Back to results`, `Couldn't read that file as text`, `Add some lyrics first`, `Look again for songs without lyrics`, `Looking again for N songs` (1: `Looking again for 1 song`), `No songs without lyrics`.
- The person's player may be running: never stop `music-desktop` by name. Don't rebuild `target\release` while it runs.

## Review Focus

- A song with no artist tag: no query may send an empty or "None" artist; the free-text query is the cleaned title alone. → Task 1 test `queries_without_an_artist`.
- Titles that cleaning could wreck (`【ブルアカ】2nd PV`, `(Intro)`, `1999`, `5. 451`, `忘れてください（OFFICIAL VIDEO）`): never cut to nothing, never cut a year. → Task 1 test `cleaning_never_empties_or_eats_numbers`.
- Pressing Look again twice, or while the pass is running: the progress must not count songs twice or show more unchecked songs than exist. → Task 3 test `look_again_twice_counts_once`.
- A "No lyrics for this song" choice (pinned none) must survive the version bump, Look again and alias changes. → Task 3 test `pinned_none_is_never_put_back`, Task 4 test `alias_change_skips_pinned`.
- Saving aliases with the same rows reordered or re-spaced must not re-check anything. → Task 4 test `unchanged_rows_touch_nothing`.

---

### Task 1: Names: cleaned titles, credited artists, instrumental titles, queries, scores

**Files:**
- Create: `desktop/src/textmatch.rs` (move `nfkc_lower`, `words_only`, `similarity` and the `similarity_counts_words_and_characters` test out of `desktop/src/videomatch/names.rs`, made `pub`; `videomatch/names.rs` imports them)
- Create: `desktop/src/lyrics/names.rs`
- Modify: `desktop/src/aliases.rs` (add `AliasBook`, make `name_key` `pub(crate)`), `desktop/src/main.rs` (`mod textmatch;`), `desktop/src/lyrics/mod.rs` (`pub mod names;`)

**Interfaces:**
- Produces, in `aliases.rs`: `#[derive(Clone, Default)] pub struct AliasBook` with `AliasBook::new(rows: &[Alias]) -> AliasBook`, `fn row(&self, name: &str) -> Option<&Alias>` (whole name, `name_key` of the trimmed name) and `fn rows(&self) -> &[Alias]`. `Alias` gains `pub fn get(&self, lang: &str) -> Option<&str>` for `"en" | "kr" | "jp"`.
- Produces, in `lyrics/names.rs`:
  - `pub enum Query { Fields { title: String, artist: Option<String> }, Text(String) }` (`Clone, Debug, PartialEq`)
  - `pub fn clean_title(title: &str) -> String`. The title itself when nothing applies.
  - `pub fn credited_artists(artist: &str) -> Vec<String>` and `pub fn first_artist(artist: &str) -> String`
  - `pub fn is_instrumental(title: &str) -> bool`
  - `pub fn compare_text(s: &str) -> String` = `words_only(&nfkc_lower(s))`
  - `pub struct Names { .. }` with `Names::of(title: &str, artist: Option<&str>, book: &AliasBook) -> Names`, `fn searches(&self) -> Vec<Query>` (steps 5–8, deduped, step 5 first), `fn title_match(&self, found_title: &str) -> f64` and `fn artist_match(&self, found_artist: &str) -> f64`
  - `pub fn uses_names(title: &str, artist: Option<&str>, keys: &HashSet<String>) -> bool`: whether the title, cleaned title or any credited artist has its `name_key` in `keys`. Used by Task 4.
- The old `lrclib::clean_title` (returns `Option`) is removed in Task 2; this task adds the new one beside it.

- [ ] **Step 1: Write the failing tests** in `lyrics/names.rs`:

```rust
#[test]
fn titles_lose_numbers_brackets_and_suffixes() {
    for (title, cleaned) in [
        ("10. 설국", "설국"),
        ("03 - Song", "Song"),
        ("Distortion!! -We will B- Live version", "Distortion!!"),
        ("MTMTM (feat. Hatsune Miku)", "MTMTM"),
        ("Himegoto*CriSisters (TV Size Ver.)", "Himegoto*CriSisters"),
        ("逆さ月 (Reverse Moon)", "逆さ月"),
        ("Stay Alive - Rie Takahashi, Heart's Cry (Re:ZERO ENDING)", "Stay Alive"),
        ("Song feat. X", "Song"),
        ("Song [Remastered 2011]", "Song"),
        ("Uni", "Uni"),
        ("Love is War", "Love is War"),
        ("【MMD】『Rollin'』by いろは、こより、ラプラス、クロヱ【UWQHD】60fps", "【MMD】『Rollin'』by いろは、こより、ラプラス、クロヱ【UWQHD】60fps"),
    ] {
        assert_eq!(clean_title(title), cleaned, "{title}");
    }
}

#[test]
fn cleaning_never_empties_or_eats_numbers() {
    assert_eq!(clean_title("(Intro)"), "(Intro)");
    assert_eq!(clean_title("【ブルアカ】2nd PV"), "【ブルアカ】2nd PV");
    assert_eq!(clean_title("1999"), "1999");
    assert_eq!(clean_title("5. 451"), "451");
    assert_eq!(clean_title("忘れてください（OFFICIAL VIDEO）"), "忘れてください");
}

#[test]
fn credits_split_and_brackets_count_as_halves() {
    assert_eq!(credited_artists("Aqu3ra, Hatsune Miku"), ["Aqu3ra", "Hatsune Miku"]);
    assert_eq!(credited_artists("Tak feat. Ui & Miku"), ["Tak", "Ui", "Miku"]);
    assert_eq!(credited_artists("AKMU (악동뮤지션)"), ["AKMU (악동뮤지션)", "AKMU", "악동뮤지션"]);
    let onimai = "ONIMAI SISTERS(Kohno Marika,Ishihara Kaori)";
    assert_eq!(credited_artists(onimai).len(), 3, "the name and its two halves; the comma is inside brackets");
    assert_eq!(first_artist("AKMU (악동뮤지션)"), "AKMU");
    assert_eq!(first_artist("Tak, Hatsune Miku"), "Tak");
}

#[test]
fn titles_without_vocals() {
    for title in [
        "Unravel - Tokyo Ghoul OP [Piano]",
        "Jiyuu no Tsubasa - Attack on Titan OP2 [Piano Duet with Tehishter]",
        "Nagi no Asu kara Piano Medley - All OPs and EDs",
        "Studio Ghibli Piano Medley (6 movies)",
        "Kantai Collection - Soundtrack Medley [Piano]",
        "Lucky Bon Bon (Instrumental)",
        "Song (Off Vocal)",
        "Song (Inst.)",
        "Song (Karaoke)",
    ] {
        assert!(is_instrumental(title), "{title}");
    }
    for title in ["Hikaru Nara", "Piano Man", "Instrumentalist", "Ivory"] {
        assert!(!is_instrumental(title), "{title}");
    }
}

fn book() -> AliasBook {
    let row = |en: &str, kr: &str, jp: &str| Alias { en: Some(en.into()), kr: Some(kr.into()), jp: Some(jp.into()) };
    AliasBook::new(&[row("Yorushika", "요루시카", "ヨルシカ"), row("Snow Country", "설국", "雪国")])
}

#[test]
fn queries_in_order_without_repeats() {
    let names = Names::of("10. 설국", Some("Yorushika"), &book());
    let fields = |t: &str, a: &str| Query::Fields { title: t.into(), artist: Some(a.into()) };
    assert_eq!(
        names.searches(),
        [
            fields("10. 설국", "Yorushika"),
            fields("설국", "Yorushika"),
            fields("雪国", "ヨルシカ"),
            Query::Text("Yorushika 설국".into()),
        ]
    );
    // Nothing to clean and no aliases: the as-tagged search, then free text.
    let plain = Names::of("Song", Some("Artist"), &AliasBook::default());
    assert_eq!(plain.searches(), [fields("Song", "Artist"), Query::Text("Artist Song".into())]);
}

#[test]
fn queries_without_an_artist() {
    let names = Names::of("Song (Live)", None, &AliasBook::default());
    let fields = |t: &str| Query::Fields { title: t.into(), artist: None };
    assert_eq!(names.searches(), [fields("Song (Live)"), fields("Song"), Query::Text("Song".into())]);
}

#[test]
fn names_score_against_every_spelling() {
    let ui = Names::of("UIKOUSEN", Some("Shigure Ui"), &AliasBook::default());
    assert!(ui.title_match("UIKOUSEN") >= 0.8);
    assert!(ui.artist_match("Ui Shigure") >= 0.5);
    let war = Names::of("Love is War", Some("Supercell"), &AliasBook::default());
    assert!(war.title_match("恋は戦争 (Love is War)") >= 0.5);
    let snow = Names::of("10. 설국", Some("Yorushika"), &book());
    assert_eq!(snow.title_match("雪国"), 1.0, "through the title's alias");
    assert_eq!(snow.artist_match("ヨルシカ"), 1.0, "through the artist's alias");
    assert!(snow.artist_match("Aimer") < 0.5);
}

#[test]
fn songs_using_names() {
    let keys: HashSet<String> = ["설국".to_string(), "hatsune miku".to_string()].into();
    assert!(uses_names("10. 설국", Some("Yorushika"), &keys));
    assert!(uses_names("Ghost Dance", Some("Aqu3ra, Hatsune Miku"), &keys));
    assert!(!uses_names("Ghost Dance", Some("Aqu3ra"), &keys));
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p music-desktop lyrics::names`
Expected: compile errors (the module's items don't exist yet).

- [ ] **Step 3: Implement**

- `clean_title`: repeat until nothing changes. On each round, try in this order and apply the first cut that leaves non-empty trimmed text:
  1. a leading `^\d{1,3}(\.|\s-)\s+` (hand-written, no regex crate);
  2. a trailing bracketed part: the title ends in `)` `]` `】` `）` and its opening partner is found;
  3. a trailing ` -X- …` part: the last ` -` followed by a non-space, with a later `-`;
  4. a trailing ` - …` part: the last ` - `;
  5. a trailing ` feat. …` or ` ft. …` (case-insensitive) outside brackets.
- `credited_artists`: split like `splitArtists` in `ui/js/groups.js` (separators `, ` ` & ` ` feat. ` ` ft. ` ` featuring `, case-insensitive, not inside `()[]{}`). Then, for each part with a bracketed part, also add the text before the bracket and the text inside it. Trim everything, drop blanks, dedupe by `name_key`, keep the order.
- `is_instrumental`: lower-case the title. True when `instrumental`, `inst.`, `off vocal`, `karaoke`, `piano medley` or `soundtrack medley` appears with no letter or digit on either side, or when a bracketed part (`()`, `[]`, `【】`) holds the word `inst` or `piano` as a whole word.
- `Names::of`:
  - keeps the title, `clean_title(title)`, the credited artists and `first_artist`;
  - `title_aliases` are every name of `book.row(cleaned)` (else `book.row(title)`);
  - `artist_aliases` are every name of `book.row(first)`.
- `searches`, deduped by equality and in this order:
  1. `Fields(title, artist as tagged)`;
  2. `Fields(cleaned, first)`;
  3. the aliased query: walk `jp`, `kr`, `en` and take the first language where the title row has a name and the artist row has one too. If none has both, take the first language where the title row has a name. If the title has no row, take the artist row's first name in that order. Fill a missing side with the cleaned title or the first artist;
  4. `Text("{first} {cleaned}")`, or just `Text(cleaned)` without an artist.
- `title_match`: the best `textmatch::similarity` between `compare_text` of the found title (and of `clean_title` of it) and `compare_text` of the title, the cleaned title and each title alias.
- `artist_match`: the same between `credited_artists(found)` and the song's credited artists, first artist and artist aliases. 0.0 when the song has no artist.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p music-desktop lyrics::names` and then `cargo test -p music-desktop videomatch`
Expected: all pass. The moved `similarity` test passes in `textmatch`.

- [ ] **Step 5: Commit** `feat(desktop): lyrics names: cleaned titles, credits, instrumental titles, queries`

---

### Task 2: The lookup ladder and the pick

**Files:**
- Modify: `desktop/src/lyrics/lrclib.rs` (search by `Query`, new `find`, `pick`; remove the old `clean_title` and `best`), `desktop/src/lyrics/mod.rs` (`LrclibFinder`, `Lyricist.aliases`, `Lyricist::start` signature), `desktop/src/lyrics/pass.rs` (`Finder::find(.., again)`; the pass works out `again`), `desktop/src/lyrics/cache.rs` (`tried_before`), `desktop/src/backend.rs` (`start_lyrics` loads `aliases::load(&paths.aliases_file)`; test state passes `Vec::new()`), `desktop/src/commands.rs` (`get_lyrics` passes a clone of the book and `again`; `search_lyrics` builds `Query::Fields`)

**Interfaces:**
- Consumes: Task 1's `Names`, `Query`, `is_instrumental`, `AliasBook`.
- Produces:
  - `Lrclib::search(&self, query: &Query) -> Result<Vec<Found>, LookupError>`. `Fields` sends `track_name`/`artist_name`; `Text` sends `q`.
  - `pub fn find(client: &Lrclib, t: &TrackInfo, book: &AliasBook, again: bool) -> Result<(Lyrics, Option<Source>), LookupError>`
  - `pub trait Finder { fn find(&self, t: &TrackInfo, again: bool) -> .. }`
  - `pub struct LrclibFinder { pub client: Arc<Lrclib>, pub aliases: Arc<RwLock<AliasBook>> }`. It clones the book before finding; no lock is held across requests.
  - `Lyricist { cache, client, aliases: Arc<RwLock<AliasBook>>, pass }`
  - `Lyricist::start(cache_file: &Path, base_url: &str, aliases: Vec<Alias>, on_progress, on_found)`
  - `LyricsCache::tried_before(&self, path: &Path, stamp: Option<(u64, u64)>) -> bool`: the current entry is an unpinned `Lyrics::None`.

- [ ] **Step 1: Write the failing tests** in `lrclib.rs` (helper `named(id, title, artist, duration, synced)` like `hit` but with names; `fake_server` answers in order):

```rust
#[test]
fn a_miss_as_tagged_then_a_hit_with_the_first_artist() {
    let t = TrackInfo { artist: Some("Aqu3ra, Hatsune Miku".into()), ..track("Transparent Palette", Some(180_000)) };
    let hit = named(5, "Transparent Palette", "Aqu3ra", 180.0, false);
    let (url, requests) = fake_server(vec![(404, "{}".into()), (200, "[]".into()), (200, format!("[{hit}]"))]);
    let (lyrics, source) = find(&Lrclib::new(&url, FakeClock::new()), &t, &AliasBook::default(), false).unwrap();
    assert_eq!(source, Some(Source::Lrclib(5)));
    assert!(matches!(lyrics, Lyrics::Plain { .. }));
    let third = requests.lock().unwrap()[2].clone();
    assert!(third.contains("artist_name=Aqu3ra") && !third.contains("Hatsune"), "{third}");
}

#[test]
fn a_hit_through_an_alias() { /* "10. 설국"/"Yorushika", 288 s, book with Yorushika + Snow Country rows;
   answers: 404, [], [], [雪国/ヨルシカ 288 synced]; the 4th request has track_name=%E9%9B%AA%E5%9B%BD (雪国);
   result Synced, Lrclib(id) */ }

#[test]
fn a_hit_only_by_free_text() { /* "UIKOUSEN"/"Shigure Ui", 266 s: 404, [] (as tagged; step 6 is the same query
   so not sent), then q= answer [UIKOUSEN/Ui Shigure 265]; requests[2] starts "GET /api/search?q=" */ }

#[test]
fn off_length_name_match_is_kept_as_plain() { /* "Love is War"/"Supercell" 188 s; answers: 404, then both
   searches (as tagged, free text) [Love is War/ryo (supercell) id 3 at 238 synced, Love is War/supercell id 2
   at 236 synced]; lyrics are Plain with the synced lines' text joined by "\n", source Lrclib(2) (closer) */ }

#[test]
fn a_good_pick_beats_an_earlier_off_length_one() { /* step 5 gives an off-length name match, step 6 a good
   one: the good one is used and the ladder stops (no step 8 request) */ }

#[test]
fn a_same_length_result_with_an_unrelated_name_is_refused() {
    let wrong = named(8, "Completely Different", "Someone Else", 200.0, true);
    let answers = vec![(404, "{}".into()), (200, format!("[{wrong}]")), (200, format!("[{wrong}]"))];
    let (url, _) = fake_server(answers);
    let t = track("Song", Some(200_000));
    assert_eq!(find(&Lrclib::new(&url, FakeClock::new()), &t, &AliasBook::default(), false), Ok((Lyrics::None, None)));
}

#[test]
fn instrumental_titles_send_nothing() {
    let (url, requests) = fake_server(vec![]);
    let t = track("Unravel - Tokyo Ghoul OP [Piano]", Some(248_000));
    assert_eq!(find(&Lrclib::new(&url, FakeClock::new()), &t, &AliasBook::default(), false), Ok((Lyrics::Instrumental, None)));
    assert!(requests.lock().unwrap().is_empty());
}

#[test]
fn at_most_five_requests_and_three_when_again() {
    // "10. 설국 (Live)"/"Yorushika, n-buna" with the book: every step differs.
    // Answers all "[]" (and 404 for get): first check sends 5, again sends 3 and none to /api/get.
}

#[test]
fn an_error_midway_fails_the_lookup() { /* "Song (Live)": 404, [], then 500 (only 429/503 are retried):
   Err(LookupError::Server(500)) */ }
```

Fill in the bodies marked `/* */` with the answers and assertions their comments give. Update the existing tests:
- every `find(&client, &t)` call becomes `find(&client, &t, &AliasBook::default(), false)`;
- `find_nothing_and_instrumental` gains a third answer `(200, "[]")` for the free-text step;
- `find_retries_with_a_cleaned_title` drops its `clean_title` assertions, which Task 1 covers.

In `pass.rs`, `FakeFinder` records `again` too (`agains: Mutex<Vec<bool>>`). Add `a_song_cached_as_none_is_looked_up_again_with_again`: store a none entry, set its `checked_at_ms` past 30 days with the fake clock, `set_library`, enable. The recorded `again` is `true`, and `false` for a new song.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p music-desktop lyrics`
Expected: compile errors, then failures in the new tests.

- [ ] **Step 3: Implement**

`find`:
1. embedded;
2. `is_instrumental` → `(Instrumental, None)`;
3. `Names::of`;
4. unless `again`: `/api/get` as today, used without a name check;
5. each of `names.searches()`, skipping the first (as tagged) when `again`. Each answer goes through `pick`; return the first good one. Remember the off-length pick with the smallest gap across steps;
6. after the ladder, the off-length pick as plain, else `(None, None)`.

`pick(results: Vec<Found>, names: &Names, duration_ms: Option<u64>) -> (Option<Found>, Option<(f64, Found)>)`:
- the gap is as the old `best`;
- results whose `to_lyrics` is `None` are dropped;
- good means gap ≤ 3 and (title ≥ 0.5 or artist ≥ 0.5): prefer synced, then the smallest gap;
- off-length means not good, title ≥ 0.8 and artist ≥ 0.5: the smallest gap.

Off-length lyrics are `Lyrics::Plain { text }`, where `text` is the synced lines' texts joined by `\n` or the plain text (an `Instrumental` stays as it is).

In `run` and `get_lyrics`, `again = cache.tried_before(path, stamp)` is read before finding.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p music-desktop`
Expected: all pass.

- [ ] **Step 5: Commit** `feat(desktop): lyrics lookups try cleaned names, the first artist, aliases and free text`

---

### Task 3: Looking again: the finder version, Look again and its Settings button

**Files:**
- Modify: `desktop/src/lyrics/cache.rs` (`Entry.finder`, `FINDER_VERSION`, `needs_check`, `put_back`), `desktop/src/lyrics/pass.rs` (`recheck`), `desktop/src/commands.rs` + `desktop/src/main.rs` (`look_again_lyrics`), `desktop/ui/index.html` (button + status under `#lyrics-progress`), `desktop/ui/js/settings.js`, `desktop/ui/js/main.js` (`onLookAgain`), `desktop/ui/styles.css` if the row needs layout, `desktop/ui-dev/mock-tauri.js` (`look_again_lyrics` returns 179)

**Interfaces:**
- Produces:
  - `pub const FINDER_VERSION: u32 = 2;`
  - `Entry { .., #[serde(default)] pub finder: u32 }`. `record` writes `FINDER_VERSION`.
  - `LyricsCache::put_back(&mut self, path: &Path, stamp: Option<(u64, u64)>, now_ms: u64) -> bool`: sets `checked_at_ms = 0` on a current, unpinned none entry that doesn't need a check yet. True only then.
  - `LyricsPass::recheck(&self, paths: Vec<PathBuf>) -> usize`: puts back what it can and adds that count to `pending` (capped at the library size). It also appends those paths to `priority`, sets `cursor = 0`, reports progress, wakes the pass and returns the count.
  - command `look_again_lyrics() -> usize`: every library song, in library order, through `recheck`.
  - settings.js: `showLookAgain(count: number)` writes the status text; the button `#lyrics-look-again` is disabled while `#lyrics-online` is off.

- [ ] **Step 1: Write the failing tests**

In `cache.rs`:
- `an_old_cache_without_finder_reads_and_rechecks_none`: write JSON without `finder` for one none entry and one plain entry, load it. The none one `needs_check` at once and the plain one doesn't. After `record` it's `finder == 2`, and a fresh none is not re-checked until 30 days.
- `pinned_none_is_never_put_back`: `put_back` returns false for a pinned none, a plain entry and a missing path.

In `pass.rs`:
- `look_again_rechecks_only_unpinned_none`: three songs answer none, plain, none, and the third is pinned via `record(.., true)`. After the first pass finishes, `recheck(all)` returns 1 and progress shows `(2, 3)`. The finder is then called once more, for the first song, with `again == true`.
- `look_again_twice_counts_once`: two `recheck(all)` calls in a row while the finder is gated return 1, then 0, and progress never shows fewer than `(2, 3)`.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p music-desktop lyrics::cache lyrics::pass`
Expected: compile errors / failures.

- [ ] **Step 3: Implement** the interfaces above. `needs_check` for an unpinned none is `finder < FINDER_VERSION || now - checked_at_ms >= RECHECK_NONE_MS`.

UI:
- Under the progress line: `<div class="setting-actions"><button class="button-secondary" id="lyrics-look-again" type="button">Look again for songs without lyrics</button><span class="setting-help" id="lyrics-look-again-status" aria-live="polite"></span></div>`. Reuse an existing settings action-row class if one exists (look at the Advanced section's Find genres row) instead of a new one.
- A click invokes `look_again_lyrics` and shows `Looking again for N songs` / `Looking again for 1 song` / `No songs without lyrics`.
- If the invoke fails, the toast says `Couldn't look again`.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p music-desktop` and `node --test "desktop/ui-dev/tests/*.test.mjs"`
Expected: all pass.

- [ ] **Step 5: Commit** `feat(desktop): look again for songs without lyrics, once after an update and on request`

---

### Task 4: Alias changes refresh the book and re-check the songs they touch

**Files:**
- Modify: `desktop/src/aliases.rs` (`touched`), `desktop/src/commands.rs` (`save_aliases`)

**Interfaces:**
- Consumes: Task 1's `uses_names`, `AliasBook`; Task 3's `LyricsPass::recheck`.
- Produces:
  - `pub fn touched(old: &[Alias], new: &[Alias]) -> HashSet<String>`: the `name_key`s of every name in a row of one list that has no equal row in the other. Rows compare by their three names after trim + `name_key`, so order and spacing don't count.
  - `save_aliases` then sets `*state.lyrics.aliases.write() = AliasBook::new(&rows)` and calls `state.lyrics.pass.recheck(paths)`, where `paths` are the library songs (in library order) with `uses_names(title, artist, &touched)`.

- [ ] **Step 1: Write the failing tests**

In `aliases.rs`:
- `unchanged_rows_touch_nothing`: the same two rows, reordered and with extra spaces → empty set.
- `a_changed_row_touches_its_old_and_new_names`: `Snow Country/설국/None` → `Snow Country/설국/雪国` touches all three keys (`snow country`, `설국`, `雪国`). An added row touches its names; a removed row touches its names.

In `commands.rs` tests (use the existing test `AppState` helper, as `an_edit_gives_the_lyrics_pass_the_new_tags` in `backend.rs` does):
- `saving_aliases_rechecks_songs_that_use_them`: two songs cached as none (`10. 설국`/`Yorushika` and `Other`/`Someone`) plus a pinned none `설국`/`X`. Saving a row `Snow Country/설국/雪国` puts back only the first. Check `cache.needs_check` and the book: `state.lyrics.aliases.read().row("雪国")` is `Some`.
- `alias_change_skips_pinned`: the pinned song above stays `needs_check == false`.

If calling the `#[tauri::command]` directly from tests is awkward, move the body into `fn apply_aliases(state: &AppState, rows: Vec<Alias>) -> Result<Vec<Alias>, String>` and test that.

- [ ] **Step 2: Run them to see them fail** — `cargo test -p music-desktop aliases`
- [ ] **Step 3: Implement** the interfaces above.
- [ ] **Step 4: Run the tests** — `cargo test -p music-desktop`; all pass.
- [ ] **Step 5: Commit** `feat(desktop): an alias change re-checks the lyrics of songs that use it`

---

### Task 5: Find lyrics…: Also try, free-text fallback, your own lyrics

**Files:**
- Modify: `desktop/src/lyrics/lrclib.rs` (`Source::Own`), `desktop/src/lyrics/mod.rs` (`decode_text`), `desktop/src/commands.rs` + `desktop/src/main.rs` (`lyrics_queries`, `search_lyrics` fallback, `own_lyrics`, `pick_lyrics_file`; `lyrics_dto` maps `Own` → `"own"`), `desktop/ui/index.html` (find dialog), `desktop/ui/js/findlyrics.js`, `desktop/ui/styles.css`, `desktop/ui-dev/mock-tauri.js`

**Interfaces:**
- Consumes: Task 1's `Names`, `Query`; Task 2's `Lrclib::search(&Query)`.
- Produces:
  - `Source::Own`
  - `pub fn decode_text(bytes: &[u8]) -> Option<String>`: UTF-8 with or without a BOM, or UTF-16 LE/BE with a BOM; `None` otherwise.
  - `#[derive(Serialize)] pub struct QueryDto { title: String, artist: Option<String> }`
  - `lyrics_queries(track_id) -> Result<Vec<QueryDto>, String>`: steps 6–8. `Text` shows as `{ title: cleaned, artist: first }`. Pairs are deduped, and the pair equal to the tags as written is left out.
  - `search_lyrics`: when the field search is empty and `artist` isn't blank, search `Query::Text(format!("{artist} {title}"))`.
  - `own_lyrics(track_id, text) -> Result<LyricsDto, String>`: `parse_lrc`; `Lyrics::None` → `Err("Add some lyrics first")`; else `record(.., Some(Source::Own), .., true)`, save, emit `lyrics-changed`.
  - `pick_lyrics_file(app) -> Result<Option<String>, String>`: picker filter `Lyrics` `["lrc", "txt"]`, parented like `pick_images`; `decode_text` or `Err("Couldn't read that file as text")`.

- [ ] **Step 1: Write the failing tests** (Rust):
- `decode_text`: `b"[00:01.00]A"` → that text; a UTF-8 BOM is stripped; UTF-16 LE with a BOM decodes `"가"`; `[0xff, 0xfe]` alone → `Some("")`; `[0x82, 0xa0]` (Shift-JIS あ) → `None`.
- `own_lyrics_are_pinned_and_synced`: through a testable body `fn keep_own_lyrics(state: &AppState, track_id, text) -> Result<LyricsDto, String>`. LRC text → state `"synced"` and source `"own"`, and the cache entry is pinned. `"  \n "` → `Err("Add some lyrics first")`.
- `queries_for_the_dialog`: `10. 설국`/`Yorushika` with the test book → `[설국/Yorushika, 雪国/ヨルシカ]`. The free-text query becomes `설국/Yorushika` and is deduped away.
- `search_falls_back_to_free_text`: fake server `[]` then `[hit]` → one result, and the second request starts `GET /api/search?q=`. To test it, extract `fn search_or_text(client: &Lrclib, title: &str, artist: Option<&str>) -> Result<Vec<Found>, LookupError>`.

- [ ] **Step 2: Run them to see them fail** — `cargo test -p music-desktop`
- [ ] **Step 3: Implement the backend**, then the dialog:
  - **Also try:** `<div class="find-also" id="find-also" hidden><span class="find-also-label">Also try</span></div>` under `.find-fields`. On `open`, `invoke("lyrics_queries", { trackId })` fills one `button-secondary` per query (`title — artist`, or just the title). The row stays hidden when the list is empty or the call fails. A click fills both fields and searches. A dialog opened again for another song drops a late answer for the earlier one (reuse the `searching` ticket pattern).
  - **Your own lyrics…:** a `button-secondary` beside `#find-none`. It hides `.find-body` and shows `<div class="find-own" id="find-own-panel" hidden>`, which holds a `<textarea id="find-own-text" placeholder="Paste lyrics, or open a .lrc file">`, an `Open .lrc file…` button (`#find-open-file`) and a `Back to results` button (`#find-back`).
  - In own mode, **Use these** is enabled only for non-blank text and invokes `own_lyrics`, then closes and calls `onChosen`. Open .lrc file… puts the returned text in the box, or shows the error in `#find-status` and keeps the text. Opening the dialog always starts in results mode with an empty box.
  - Keyboard: Enter inside the textarea inserts a newline and doesn't submit the form.
  - Mock: `lyrics_queries` returns two pairs for song 3 and `[]` for others; `own_lyrics` stores it like `choose_lyrics`; `pick_lyrics_file` returns `"[00:01.00]From a file\n[00:05.00]Second line"`. `?lyricsFileError` makes it throw.

- [ ] **Step 4: Run the tests** — `cargo test -p music-desktop`, `node --test "desktop/ui-dev/tests/*.test.mjs"`; all pass.
- [ ] **Step 5: Browser check with the mock** (Material and Vinyl looks):
  - Also try appears for song 3 and is hidden for song 4; a click fills the fields and searches.
  - Your own lyrics… then Back to results.
  - Use these is disabled for blank text; pasted LRC shows synced in the tab with no credit.
  - Open .lrc file… fills the box, and `?lyricsFileError` shows `Couldn't read that file as text`.
  - Enter in the box makes a newline; Esc closes.
- [ ] **Step 6: Commit** `feat(desktop): Find lyrics: also try other names, free text, your own lyrics`

---

### Task 6: Whole-feature check, real sample, review, merge

- [ ] **Step 1:** `cargo test -p music-desktop`, `cargo clippy -p music-desktop --all-targets` (no new warnings), `node --test "desktop/ui-dev/tests/*.test.mjs"` — all pass.
- [ ] **Step 2: Real sample (≤ 90 requests).** Pick 30 of the "none" songs in the real lyrics cache: 6 several-artists, 5 Yorushika numbered or translated, 5 kessoku live, 6 other, 4 instrumental-titled, 4 video rips.
  - Write their `TrackInfo`s (from `library-cache.json`) and the real `aliases.json` rows to a scratch JSON in the session scratchpad.
  - Add a temporary `#[test] #[ignore]` in `lrclib.rs` that reads that file from the env var `LYRICS_SAMPLE`, runs `find(.., again = true)` against `https://lrclib.net` with `SystemClock`, and prints each result: the title, the kind, and the chosen LRCLIB entry's name, artist and length via `get_by_id`. Those `get_by_id` calls are only for songs with a match, and they count toward the 90.
  - Run it once: `LYRICS_SAMPLE=<file> cargo test -p music-desktop live_sample -- --ignored --nocapture`.
  - Then delete the test; it is never committed. Report the counts and every match to the person, flagging any that look like the wrong song.
- [ ] **Step 3:** Final review of the whole branch by a fresh reviewer (most capable model); fix findings, re-run Step 1.
- [ ] **Step 4:** Merge into master, run the full tests on the merged result, delete the branch. Rebuild `cargo build --release -p music-desktop` only if `Get-Process music-desktop` finds nothing; else tell the person to restart the player after closing it so the rebuild can happen.
