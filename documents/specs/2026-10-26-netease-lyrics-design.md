# NetEase lyrics: design

Status: the person approved all three parts ahead ("all approved"). The decisions below are the executor's
recommendations, made under that approval.

Part 2 of 3 of "plain lyrics that follow the song":

1. Tap to sync (done).
2. **NetEase as a second source** (this spec).
3. Automatic timing.

## 1. Goal

Find synced lyrics for songs that LRCLIB doesn't have, or has only as plain text. On 2026-10-26 that was
132 songs with no lyrics and 41 with plain lyrics. NetEase Cloud Music (music.163.com) has a large catalog of
synced lyrics for Japanese, Korean, Vocaloid and English songs, and answers without an account.

Probe on 2026-10-26, with `GET /api/search/get` then `GET /api/song/lyric`:

| Song | LRCLIB | NetEase |
|---|---|---|
| AKMU — 고래 (199 s) | nothing | `고래` / AKMU, 199 s, synced (27 lines) |
| PARANG — Earth Sci. (150 s) | nothing | `Earth Sci.` / Parang, 150 s, synced |

NetEase lyrics begin with credit lines, for example `[00:00.00] 作词 : 李灿赫` (lyricist) and
`[00:01.00] 作曲 : 李灿赫` (composer). Those are not sung.

## 2. What the person sees

- **More songs with synced lyrics.** The lyrics tab credits them as "Lyrics: NetEase".
- **Settings → Lyrics:** a new switch, **Also look up lyrics on NetEase**, on by default, below "Look up
  lyrics online". Help text: "Titles and artists of songs LRCLIB has no synced lyrics for are sent to
  music.163.com (NetEase Cloud Music)." It is disabled while "Look up lyrics online" is off, because that switch
  stops every lookup. It is saved as `lyricsNetease` in `settings.json`; missing or unreadable means `true`.
- **Find lyrics…:** results from NetEase come after LRCLIB's and are marked "NetEase" beside the "Synced" mark.
  They are only searched when the switch is on. Choosing one stores it like an LRCLIB choice: pinned, with the
  NetEase credit.

## 3. How it works

### 3.1 Units

| Unit | File | Purpose |
|---|---|---|
| `Netease` client | `desktop/src/lyrics/netease.rs` (new) | `search(query: &str) -> Result<Vec<NeteaseSong>, LookupError>` (`/api/search/get?s=…&type=1&limit=10`). `lyric(id) -> Result<Option<String>, LookupError>` (`/api/song/lyric?id=…&lv=1`). The same user agent as LRCLIB, `Referer: https://music.163.com/`, its own ≥ 1 s spacing and busy retry (shared code with `Lrclib`), and an injectable base URL |
| `NeteaseSong` | same | `{ id: u64, name: String, artists: Vec<String>, duration_ms: Option<u64> }`, from `result.songs[]` (`name`, `artists[].name`, `duration`) |
| `clean_credits(lrc) -> String` | same | Drops credit lines (§3.3) |
| `find` | `desktop/src/lyrics/lrclib.rs` → the ladder moves to `desktop/src/lyrics/find.rs` (new) | LRCLIB (as now), then NetEase (§3.2) |
| `Source::Netease(u64)` | `lrclib.rs` | Serialized as `{"Netease": id}`; the DTO's source is `"netease"` |
| `FINDER_VERSION = 3` | `cache.rs` | §3.4 |
| Setting `lyrics_netease` | `settings.rs`, `commands.rs` (`set_lyrics_netease`), `ui/js/settings.js` | §2 |
| Find lyrics… | `commands.rs` (`search_lyrics` adds NetEase results; `choose_lyrics(track_id, choice)`), `ui/js/findlyrics.js` | §2 |
| Credit | `ui/js/lyrics.js` | "Lyrics: NetEase" |

### 3.2 When NetEase is asked

After the LRCLIB part of `find` (unchanged), and only when all of these hold:

- the switch is on;
- LRCLIB found nothing, or only a plain or off-length result;
- the song isn't instrumental by title.

Then, at most **3 NetEase requests** per song:

1. **Search** `s = first artist + " " + cleaned title` (names.rs).
2. If that search has no usable result, and the song has an aliased query (names.rs §3.2 step 7) that differs:
   **search** `s = artist + " " + title` in that language.
3. **Fetch the lyrics** of the picked result.

A NetEase result is picked like an LRCLIB one (`pick` in §3.3 of the matching spec), using `name` as the title,
`artists` joined as the artist and `duration` as the length. Only *good* picks count: within 3 s and named
alike. NetEase gives no lyrics in its search, so an off-length NetEase pick would cost a fetch for lyrics that
would only show unsynced.

The fetched `lrc.lyric`, after `clean_credits`, goes through `parse_lrc`:

- **Synced:** stored, with source `Netease(id)`.
- **Plain or empty:** ignored. LRCLIB's plain result, if any, stays.

An error on a NetEase request ends the NetEase part. The LRCLIB result found before it is stored, so a NetEase
outage never stops LRCLIB results. The song is then not retried on NetEase until its next normal re-check.

### 3.3 Credit lines

A line is dropped when its text, after the time stamp, starts with one of these labels and then `:` or `：`
(with or without spaces):

> 作词, 作曲, 编曲, 制作人, 作詞, 編曲, 混音, 母带, 和声, 和聲, 吉他, 贝斯, 鼓, 弦乐, 录音, 监制, 出品, 制作,
> OP, SP, Lyrics, Lyricist, Composer, Arranger, Producer, Mixing, Mastering

Example: `[00:00.00] 作词 : 李灿赫` is dropped; `[00:19.20]고래야 적어도 바다는` is kept.

### 3.4 Looking again

`FINDER_VERSION` becomes 3. An unpinned entry with `finder < 3` needs one check when it is "none", or when it is
plain from LRCLIB. Synced, instrumental, own and pinned entries don't. In such a check:

- **`finder == 2`:** LRCLIB was already asked by the current ladder. Only the NetEase part runs (≤ 3 requests),
  and a plain LRCLIB result is kept when NetEase has nothing synced.
- **`finder < 2`:** the LRCLIB re-check runs as today (≤ 3 requests), then NetEase.

On 2026-10-26 that is at most 173 × 3 = 519 NetEase requests, once, at one a second (about 9 minutes), and no
LRCLIB requests for the v2 entries.

## 4. Errors

| Situation | Result |
|---|---|
| NetEase unreachable, 5xx, or busy after one retry | That song's NetEase part ends; its LRCLIB result is stored; no back-off of the whole pass (LRCLIB still works) |
| NetEase answers with an unexpected shape | Treated as no results |
| The switch is turned off mid-pass | The next songs skip NetEase |

## 5. Testing

- **`netease.rs` (fake server):** a search parses names, artists and durations; the lyric fetch returns
  `lrc.lyric`; `Referer` and the user agent are sent; Korean and Japanese query strings round-trip; requests are
  ≥ 1 s apart; a 503 is retried once.
- **`clean_credits`:** the AKMU example; a line `Love: me` (not a label) is kept; full-width `：`.
- **`find`:**
  - LRCLIB none, then NetEase good → synced `Netease(id)`;
  - LRCLIB plain, then NetEase synced → NetEase;
  - LRCLIB plain, then NetEase only plain → the LRCLIB plain;
  - NetEase off-length → not fetched;
  - the aliased second search only when it differs;
  - at most 3 NetEase requests;
  - a NetEase error keeps the LRCLIB result;
  - the switch off → no NetEase requests;
  - a v2 "none" re-check sends no LRCLIB requests.
- **Cache:** a v2 plain LRCLIB entry needs a check; a v2 synced or own entry doesn't.
- **Settings:** `lyricsNetease` round-trips and defaults to `true`.
- **UI (mock):** the switch, disabled with lookups off; NetEase results marked in Find lyrics…; the credit.
- **By hand at the end:** run the real pass over the songs §3.4 selects, into a copy of the cache, with ≤ 519
  NetEase requests. Report every match.

## 6. Risks

- **An unofficial API.** NetEase can change or block it without notice. The lookup fails soft (§4), and
  LRCLIB is unaffected.
- **Wrong songs.** NetEase has many covers and re-uploads. The name and length check is the same as LRCLIB's;
  the by-hand run measures it.
- **Privacy.** Titles and artists go to a Chinese service. The separate switch lets the person turn that off.
