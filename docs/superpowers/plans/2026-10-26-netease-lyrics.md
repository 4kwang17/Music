# NetEase lyrics Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ask NetEase Cloud Music for synced lyrics when LRCLIB has none or only plain ones, at most 3 NetEase
requests per song, with a separate switch, and NetEase results in Find lyrics….

**Architecture:** The spacing/busy-retry HTTP code moves out of `Lrclib` into `lyrics/http.rs`, which both
clients use. `lyrics/netease.rs` is the new client and the credit-line cleaner. The lookup ladder moves from
`lrclib.rs` into `lyrics/find.rs`: LRCLIB as now, then NetEase. The cache entry's `finder` version tells the
pass how much of the ladder a re-check still needs (`Tried`).

**Tech Stack:** Rust (ureq 3, serde), plain ES modules, `node --test`.

**Spec:** `docs/superpowers/specs/2026-10-26-netease-lyrics-design.md`

## Global Constraints

- Work on branch `netease-lyrics`; commit every task; merge into master locally when done.
- No automated test contacts music.163.com or lrclib.net (use `lyrics::testing::fake_server`).
- NetEase: ≤ 3 requests per song (≤ 2 searches + 1 lyric fetch), ≥ 1 s apart, with one retry after 2 s on 429/503 (as LRCLIB). Base URL `https://music.163.com`, `Referer: https://music.163.com/`, the same user agent as LRCLIB.
- Search: `GET /api/search/get?s=<text>&type=1&limit=10`; lyrics: `GET /api/song/lyric?id=<id>&lv=1`.
- `FINDER_VERSION = 3`.
- Copy, verbatim: `Also look up lyrics on NetEase`; help `Titles and artists of songs LRCLIB has no synced lyrics for are sent to music.163.com (NetEase Cloud Music).`; credit `Lyrics: NetEase`; result mark `NetEase`.
- Setting key `lyricsNetease`; missing or unreadable means `true`.
- Never run `cargo fmt`; keep each file's line endings; run long cargo commands in the background with output to a log file.
- Don't stop or rebuild the person's player while it runs.

## Review Focus

- A NetEase outage or block: LRCLIB results must still be stored, and the pass must not back off (that would stall LRCLIB). → Task 2 test `netease_error_keeps_the_lrclib_result`, and the pass test `a_netease_error_is_not_a_pass_error`.
- A v2 entry the person pinned or wrote (Own) must never be re-checked by the version bump. → Task 2 cache test `v2_pinned_and_own_entries_are_left_alone`.
- NetEase entries for covers or re-uploads at the same length with a different artist: refused unless the title also matches (good = gap ≤ 3 s and (title ≥ 0.5 or artist ≥ 0.5)); the instrumental-title rule applies. → Task 2 test `an_off_vocal_netease_song_is_not_picked`.
- Credit lines with full-width colons, and real lyrics containing a colon (`Love: me`). → Task 1 test `credits_are_dropped_and_lyrics_kept`.
- The NetEase switch off: zero NetEase requests anywhere, including Find lyrics… search. → Task 2 test `netease_off_sends_nothing`, Task 3 browser check.

---

### Task 1: Shared HTTP and the NetEase client

**Files:**
- Create: `desktop/src/lyrics/http.rs`, `desktop/src/lyrics/netease.rs`
- Modify: `desktop/src/lyrics/lrclib.rs` (`Lrclib` holds an `Http`), `desktop/src/lyrics/mod.rs` (modules, `NETEASE` const)

**Interfaces:**
- Produces:
  - `http::Http::new(base_url: &str, clock: Arc<dyn Clock>, headers: Vec<(&'static str, String)>) -> Http`
  - `Http::request(&self, path: &str, query: &[(&str, String)]) -> Result<(u16, String), LookupError>`. It does the spacing and the busy retry, as `Lrclib::request`/`send` do now.
  - `netease::NeteaseSong { id: u64, name: String, artists: Vec<String>, duration_ms: Option<u64> }`
  - `netease::Netease::new(base_url: &str, clock: Arc<dyn Clock>) -> Netease`
  - `Netease::search(&self, text: &str) -> Result<Vec<NeteaseSong>, LookupError>`. A non-200 4xx (not 429) answer or an unexpected shape gives `Ok(vec![])`; 5xx gives `Err(Server)`.
  - `Netease::lyric(&self, id: u64) -> Result<Option<String>, LookupError>`, which returns `lrc.lyric`.
  - `netease::clean_credits(lrc: &str) -> String`, with the spec §3.3 label list.
  - `lyrics::NETEASE: &str = "https://music.163.com"`.

- [ ] **Step 1: Write the failing tests** in `netease.rs` (fake server JSON shaped like the real answers: `{"result":{"songs":[{"id":1393207315,"name":"고래","artists":[{"name":"AKMU"}],"duration":199000}]},"code":200}` and `{"lrc":{"lyric":"[00:00.00] 作词 : 李灿赫\n[00:19.20]고래야"},"code":200}`):
  - `search_reads_names_artists_and_lengths`: one song with id, name, artists and `Some(199_000)`. The request starts `GET /api/search/get?`, contains `type=1` and `limit=10`, and has the Korean `s` percent-encoded (`%EA%B3%A0%EB%9E%98` for 고래). Its headers contain `referer: https://music.163.com/` and the user agent (compare in lower case).
  - `search_without_songs_or_refused_is_empty`: `{"result":{},"code":200}` → `[]`; status 400 → `[]`; status 500 → `Err(Server(500))`.
  - `lyric_returns_the_lrc_text`: `Some("[00:00.00] 作词 : 李灿赫\n[00:19.20]고래야")`; `{"code":200}` with no `lrc` → `None`.
  - `requests_are_a_second_apart_and_busy_is_retried_once`, as the LRCLIB tests are.
  - `credits_are_dropped_and_lyrics_kept`: `clean_credits("[00:00.00] 作词 : 李灿赫\n[00:01.00]作曲：X\n[00:02.00] Lyricist: Y\n[00:19.20]고래야\n[00:30.00]Love: me")` gives `"[00:19.20]고래야\n[00:30.00]Love: me"`.
- [ ] **Step 2:** `cargo test -p music-desktop lyrics::netease` (in the background, to a log) — compile errors.
- [ ] **Step 3: Implement.** Move the spacing and retry code into `Http` and make `Lrclib` use it; every existing `lrclib` test must still pass unchanged. A line is a credit when, after its leading `[…]` stamps and spaces, it starts with a label from the list and then optional spaces and `:` or `：`.
- [ ] **Step 4:** `cargo test -p music-desktop` — all pass.
- [ ] **Step 5: Commit** `feat(desktop): a NetEase lyrics client; LRCLIB and NetEase share their HTTP pacing`

---

### Task 2: The ladder with NetEase, the version bump, the switch in the pass

**Files:**
- Create: `desktop/src/lyrics/find.rs` (moves `find`, `pick`, `length_gap`, `without_times` and their tests out of `lrclib.rs`)
- Modify:
  - `desktop/src/lyrics/lrclib.rs` (`Source::Netease(u64)`);
  - `desktop/src/lyrics/names.rs` (`aliased_text`);
  - `desktop/src/lyrics/cache.rs` (`FINDER_VERSION = 3`, `needs_check`, `tried`);
  - `desktop/src/lyrics/pass.rs` (`Finder::find(&self, t, tried: Tried)`);
  - `desktop/src/lyrics/mod.rs` (`LrclibFinder` becomes `Lookup { lrclib, netease, aliases, netease_on: Arc<AtomicBool> }`);
  - `desktop/src/backend.rs` (startup sets `netease_on` from settings);
  - `desktop/src/commands.rs` (`get_lyrics` passes `tried`; `lyrics_dto` maps `Netease` → `"netease"`).

**Interfaces:**
- Consumes: Task 1's `Netease`, `NeteaseSong`, `clean_credits`.
- Produces:
  - `pub enum Tried { Fresh, Again, LrclibDone { kept: Lyrics, source: Option<Source> } }`, defined in `find.rs`:
    - `Fresh`: the whole ladder runs.
    - `Again`: an older "none", so skip the `/api/get` and as-tagged search (as today), then NetEase.
    - `LrclibDone`: a v2 "none" or v2 plain from LRCLIB, so only NetEase runs, and `kept` is returned when it finds nothing synced.
  - `LyricsCache::tried(&self, path, stamp) -> Tried`. An unpinned current entry gives:
    - none with `finder < 2` → `Again`;
    - none, or plain with source `Lrclib`, with `finder == 2` → `LrclibDone`;
    - anything else → `Fresh`.
  - `needs_check` also returns true for an unpinned plain entry with source `Lrclib` and `finder < 3`.
  - `pub fn find(lrclib: &Lrclib, netease: Option<&Netease>, t: &TrackInfo, book: &AliasBook, tried: Tried) -> Result<(Lyrics, Option<Source>), LookupError>`. `None` for `netease` means the switch is off.
  - `Names::aliased_text(&self) -> Option<String>`: the first aliased query (as `searches()` picks it) as `"{artist} {title}"`.
  - `fn pick_song(songs: Vec<NeteaseSong>, names: &Names, duration_ms: Option<u64>) -> Option<NeteaseSong>`. Only good picks count; titles that `is_instrumental` are skipped; the closest length wins.
  - Errors: a NetEase error never becomes `Err`. `find` returns the LRCLIB result (or `kept`) in its place, so the pass never backs off for NetEase.

- [ ] **Step 1: Write the failing tests** in `find.rs`. The fake server answers LRCLIB and NetEase requests in order; both clients point at the same fake server.
  - `lrclib_none_then_netease_synced`: LRCLIB `404, [], []` for `Earth Sci.` / `PARANG` (150 s), then a NetEase search with `Earth Sci.` / `Parang` at 150000 ms, then a lyric with 2 synced lines → `Synced`, `Source::Netease(id)`.
  - `lrclib_plain_then_netease_synced_wins`, and `lrclib_plain_kept_when_netease_is_plain_only`.
  - `an_off_length_netease_song_is_not_fetched`: the search gives one song 40 s off → no lyric request (count the requests).
  - `an_off_vocal_netease_song_is_not_picked`: `고래 (Instrumental)` at the same length → no lyric request; result `(None, None)`.
  - `the_aliased_search_only_when_it_differs`: `10. 설국` / `Yorushika` with the test book → the second search is `ヨルシカ 雪国`. For `Song` / `Artist` with no aliases there is a single search.
  - `at_most_three_netease_requests`.
  - `netease_error_keeps_the_lrclib_result`: LRCLIB plain, then NetEase 500 twice → `Plain`, `Source::Lrclib`.
  - `netease_off_sends_nothing`: `find(&lrclib, None, …)` with LRCLIB none → no further requests.
  - `lrclib_done_sends_no_lrclib_requests`: `Tried::LrclibDone { kept: plain, source: Some(Lrclib(3)) }` → the first request is a NetEase search; NetEase finds nothing → `kept` is returned.
  - Cache tests:
    - `v2_entries_are_checked_once_for_netease`: v2 none and v2 LRCLIB plain both need a check and give `LrclibDone`; after `record` they are v3 and don't.
    - `v2_pinned_and_own_entries_are_left_alone`.
  - Pass test `a_netease_error_is_not_a_pass_error`. A finder returning `Ok` is the contract, so this test checks that a `Lookup` whose NetEase base is unreachable still gives `Ok` and records no back-off sleep.
- [ ] **Step 2:** Run the tests (background, log) — they fail.
- [ ] **Step 3: Implement.**
  - `find`:
    - the LRCLIB part is as today, mapped from `Tried`;
    - then the NetEase part when `netease` is `Some`, the result isn't synced and the title isn't instrumental;
    - the searches are `first + " " + cleaned`, then `aliased_text` if it differs;
    - `lyric(id)` → `clean_credits` → `parse_lrc`, and only `Synced` counts.
  - `Lookup::find`:
    - reads `netease_on`;
    - clones the book (no lock across requests);
    - passes `Some(&netease)` only when the switch is on.
  - All existing lyrics tests move with their code and still pass. Update call sites; each existing test that used `again: bool` uses `Tried::Fresh`/`Tried::Again`.
- [ ] **Step 4:** `cargo test -p music-desktop` and `cargo clippy -p music-desktop --all-targets` (background, logs) — all pass, no warnings.
- [ ] **Step 5: Commit** `feat(desktop): lyrics lookups ask NetEase when LRCLIB has nothing synced`

---

### Task 3: The switch, the credit, NetEase in Find lyrics…

**Files:**
- Modify:
  - Rust: `desktop/src/settings.rs`, `desktop/src/commands.rs`, `desktop/src/main.rs`;
  - UI: `desktop/ui/index.html`, `desktop/ui/js/settings.js`, `desktop/ui/js/main.js`, `desktop/ui/js/lyrics.js`, `desktop/ui/js/findlyrics.js`;
  - mock: `desktop/ui-dev/mock-tauri.js`.

**Interfaces:**
- Produces:
  - `Settings.lyrics_netease: bool` (`#[serde(deserialize_with = "or_true")]`, default `true`); `SettingsDto.lyrics_netease`.
  - Command `set_lyrics_netease(on) -> SettingsDto`: saves at once, sets `state.lyrics.netease_on`; a failed save toasts `Couldn't save the Lyrics setting`.
  - `FoundDto` gains `source: "lrclib" | "netease"`.
  - `search_lyrics` appends NetEase results (when both switches are on) after LRCLIB's. Each has `synced: false`, an empty preview and `album: None`, from one NetEase search `artist + " " + title`, or `title` alone when there is no artist. That costs 1 request, and only the person's own searches send it.
  - Command `lyrics_preview(source: String, id: u64) -> Vec<String>`: the first 6 lines. For `"netease"` it makes 1 request; for `"lrclib"` it uses `get_by_id`. The dialog asks only when the selected result's preview is empty.
  - `choose_lyrics(track_id, choice: Option<{ source: "lrclib" | "netease", id: u64 }>)` replaces `lrclib_id`. A NetEase choice runs `lyric` → `clean_credits` → `parse_lrc` and stores it pinned with `Source::Netease(id)`. An empty result is refused with `Those lyrics are no longer on NetEase`.
- UI:
  - the switch row in Settings → Lyrics, disabled while `lyrics-online` is off;
  - `lyrics.js` shows the credit for `"netease"`;
  - Find lyrics… marks NetEase results with a `find-source` span `NetEase`, and loads previews on select.
- Mock:
  - `search_lyrics` adds one NetEase result `{ id: 77, title: "고래", artist: "AKMU", source: "netease", synced: false, preview: [] }`;
  - `lyrics_preview` returns two lines;
  - `set_lyrics_netease` stores the value;
  - `settingsDto` has `lyricsNetease`.

- [ ] **Step 1: Write the failing tests.**
  - `settings.rs`: `lyrics_netease_defaults_on`, which mirrors `lyrics_online_defaults_on`.
  - `commands.rs`: `lyrics_dto_maps_netease`.
  - A `choose_lyrics` body test, through an extracted `fn choose(state: &AppState, track_id, choice) -> Result<LyricsDto, String>` in `backend.rs`, with the NetEase base pointed at a fake server: a NetEase choice is stored pinned and synced with `Source::Netease`.
- [ ] **Step 2:** Run them (background) — they fail.
- [ ] **Step 3: Implement** the backend, then the UI and the mock.
- [ ] **Step 4:** `cargo test -p music-desktop`, `node --test "desktop/ui-dev/tests/*.test.mjs"` — all pass.
- [ ] **Step 5: Browser check** with the mock:
  - the switch, and its disabled state while lookups are off;
  - the NetEase mark in results;
  - its preview appears on select;
  - choosing it shows "Lyrics: NetEase";
  - with the switch off, `search_lyrics` is called with NetEase skipped. The mock reads the setting and drops its NetEase result.
- [ ] **Step 6: Commit** `feat(desktop): Settings and Find lyrics: NetEase`

---

### Task 4: Real run, review, merge

- [ ] **Step 1:** Full tests and clippy (background, logs) — green.
- [ ] **Step 2: Real run** (≤ 519 NetEase requests, 0 LRCLIB requests for v2 entries), with the person's player closed. Use a temporary ignored test, never committed, like the earlier crawl harness, through a local recording proxy for both hosts. It runs the pass's selection (`needs_check` + `tried`) and `find` over the library, into a copy of the cache. Report every NetEase match with its name, artist and length, so wrong songs can be spotted.
- [ ] **Step 3:** A fresh reviewer (most capable model) reviews the whole branch; fix Critical/Important, each with a failing test first.
- [ ] **Step 4:** Merge, run the full tests on master, delete the branch. Install the run's cache copy if the real cache hasn't changed since the copy was made and the player is closed, with the original kept as `lyrics-cache.before-netease.json`. Rebuild the release build.
