# Tap to sync: design

Status: agreed in conversation on 2026-10-26; the person approved the spec and plan ahead ("all approved").

Part 1 of 3 of "plain lyrics that follow the song". It comes first because it's the smallest, and because it's
also how the person corrects timings that the other two parts get wrong:

1. **Tap to sync** (this spec): the person times lyrics by tapping as each line starts.
2. NetEase as a second lyrics source (its own spec).
3. Automatic timing with a speech model on the PC (its own spec).

## 1. Goal

Let the person turn any lyrics into synced lyrics, or fix synced lyrics whose timing is off, by listening and
tapping. Today 41 songs have plain lyrics and 132 have none. Their lyrics can be pasted, but not timed.

Choices the person made:

| Question | Answer |
|---|---|
| Where | Inside **Find lyrics…** |
| Which lyrics | Any: the song's current lyrics, plain or synced, or text in **Your own lyrics…** |
| Fixing some lines | **Re-tap from a line**: click a line and tap on from there |

## 2. What the person sees

### 2.1 Opening the sync step

Find lyrics… gets a **Sync…** button beside **Your own lyrics…** (in results mode). In own-lyrics mode it sits
beside **Open .lrc file…**.

- **In results mode,** Sync… uses the song's current lyrics: synced lines with their times, or plain text with
  none. It is disabled while the song has no lyrics (or is instrumental), and its tooltip says "Paste lyrics in Your own lyrics… to
  sync them".
- **In own-lyrics mode,** it uses the box's text. LRC times in it are kept, and lines without a time start
  untimed. It is disabled while the box is blank.
- **Lines** are the text's non-blank lines, trimmed, in order. Blank lines (verse gaps) are dropped. LRC
  metadata tags (`[ar:…]`) are dropped, as `parse_lrc` does.

### 2.2 The sync step

The dialog's body becomes:

- A heading line: "Press Space as each line starts".
- **The lines:** a scrolling list (the results area's height). Each line shows its time (`0:42.15`) or `—`. The
  *next* line to tap is highlighted and kept in view. Lines with a time show it in the muted color.
- **Controls:** **Tap** (the same as Space), **Undo** (the same as Backspace), **Play/Pause**, and the song's
  position `1:07 / 3:58`.
- **Actions:** **Save** (primary) is enabled when every line has a time. **Cancel** goes back to where Sync… was
  opened, without saving.

Behavior:

| Action | Result |
|---|---|
| Sync… opens | The next line is the first line without a time (the first line when all are timed). The song plays from 3 s before the previous line's time, or from 0:00 when there is none |
| **Space** / Tap | The next line gets the song's position now, and the line after it becomes next. Taps after the last line do nothing |
| **Backspace** / Undo | The line before *next* loses its time and becomes next. The song keeps playing |
| **Click a line** | That line becomes next. It and the lines after it keep their times until they are tapped again. The song jumps to 3 s before the previous line's time (0:00 for the first line) and plays |
| Play/Pause | As in the player bar. Taps while paused use the paused position |
| **Esc** | Leaves the sync step for where Sync… was opened. Taps are kept while the dialog stays open, and Sync… resumes them |
| A second **Esc** | Closes the dialog as today. Taps are dropped |
| **Save** | Stores the lines as synced lyrics for the song, pinned like **Your own lyrics** (lookups never replace them), closes the dialog and shows them in the tab |

**Times must not go backwards.** A tap earlier than an earlier line's time can happen after clicking back and
tapping early. In that case the lines between keep their order, and every later line whose time is now earlier
than the tapped one loses its time. Save stays disabled until they are tapped again.

**The song changes during syncing** (skip, the queue ends, another song is played): tapping pauses. The step says
"The song changed" with **Back to this song** and **Cancel**. Back to this song plays the dialog's song again
from `startMs()` (as when Sync… opens).

**Keyboard:** Space and Backspace act only while the sync step is open and the focus isn't on a button. On a
button, Space presses it, as usual; the step keeps focus on the lines list. The app's own shortcuts (Space =
play/pause and others) don't reach the page while the dialog is open (unchanged).

## 3. How it works

### 3.1 Units

| Unit | File | Purpose |
|---|---|---|
| `createSync(lines)` | `desktop/ui/js/sync.js` (new) | Pure; `node --test`. `lines`: `[{ text, atMs: number \| null }]`. Methods: `next()`, `tap(ms)`, `undo()`, `retapFrom(index)`, `complete()`, `startMs()` (where the song should play from, per §2.2), `lrc()`. `fromLyrics(dto)` and `fromText(text)` build the lines from a `LyricsDto` or from text |
| The sync step | `desktop/ui/js/findlyrics.js`, `desktop/ui/index.html`, `desktop/ui/styles.css` | Draws §2.2, keys and buttons, drives the song |
| Song control and position | `desktop/ui/js/main.js` | `createFindLyrics` gains `player: { positionMs(), playing(), currentId(), play(), pause(), seek(ms), playSong(id, ms) }`, built from the existing player state, `player-position` events and the existing play/seek commands |
| Saving | existing `own_lyrics(trackId, text)` | The LRC from `sync.lrc()` |
| Mock | `desktop/ui-dev/mock-tauri.js` | `get_lyrics` for song 3 returns plain lyrics with blank lines; position moves while playing |

No backend change.

### 3.2 LRC written

One line per lyric line, `[mm:ss.xx]text`, with minutes zero-padded to two digits (more digits past 99 minutes)
and hundredths rounded. `parse_lrc` in `core/src/lyrics.rs` reads it back to the same lines and times, to the
hundredth.

### 3.3 Position

The tap time is the player's position as the lyrics view computes it: the last `player-position` value plus the
time since it arrived while playing, or the value as it is while paused. The player bar uses the same value.

## 4. Errors

| Situation | Result |
|---|---|
| Saving fails | The message is shown in the dialog's status line, as for Your own lyrics; the taps are kept |
| Playing or seeking fails | "Couldn't play the song" in the status line; tapping still works on the paused position |
| The song is no longer in the library when saving | `own_lyrics`'s message ("That song is no longer in the library") |

## 5. Testing

- **`sync.js` (node --test):**
  - `fromText` drops blank lines and keeps LRC times;
  - tap order and "next";
  - undo at the start does nothing;
  - `retapFrom` keeps later times until re-tapped;
  - a backwards tap clears later earlier-timed lines;
  - `complete()`;
  - `startMs()` for the first line, a middle line and an all-timed text;
  - `lrc()` formats `0:05.004` as `[00:05.00]` and 61 minutes as `[61:00.00]`;
  - `fromLyrics` for synced, plain and none.
- **Rust:** a `parse_lrc` round-trip test of `sync.js`'s format (`[00:05.00]a` / `[61:00.00]b`), in
  `core/src/lyrics.rs`, so both sides agree.
- **Browser, with the mock (Material and Vinyl looks):**
  - Sync… is disabled for a song without lyrics and opens for song 3;
  - Space times lines and the next line stays in view;
  - Backspace undoes;
  - clicking a line seeks and re-taps;
  - Save is disabled until all lines are timed, then shows synced lyrics in the tab with no credit;
  - Esc keeps the taps and Sync… resumes them;
  - skipping the song shows "The song changed";
  - Space on a focused button presses it once and doesn't also tap.

## 6. Risks

- **Taps are a little late.** People react about 0.1–0.3 s after a line starts, and nothing shifts the times
  automatically. Re-tap from a line fixes what matters; an automatic shift can come later if it's wanted.
- **Long songs take a full listen.** That is inherent to tapping; part 3 (automatic timing) is the answer to it.
