# Checklist: Edit, Find lyrics, Find genres and the report (branch `egui-dialogs`; Edit aliases removed 2026-11-06)

`music-app` now has every dialog of the Tauri app. Nothing says "Coming in a later version" any more.
Phase 2's, 3's, 4a's and 4b's lists still apply.

Aliases (Edit's alias lines, Edit aliases…) were removed on 2026-11-06; their rows are struck.

```
git switch main
cargo run --release -p music-app
```

Try these on a copy of some music: Edit and Find genres write into the files.

## The checks

✓ = checked on the Linux laptop on 2026-11-06 (screenshots). Empty = yours to check.

| # | Check | What "right" looks like | Linux | Windows | macOS |
|---|---|---|---|---|---|
| 1 | Edit one song | Right-click → Edit…: "Edit song", Title, Artist, Album, Genre filled in, the keyboard in Title~~; under them Aliases with a line per name (Title, Artist, Album, Genre) and EN / KR / JP fields~~ (aliases removed 2026-11-06) | ✓ (look) | | |
| 2 | Edit several songs | Select 3 → Edit 3 songs…: "Edit 3 songs", Title greyed, fields that differ say *Several values*; a field left blank stays as it is in each song | ✓ (look) | | |
| 3 | Saving | Change the genre and press Enter or Save: "Saving…", then "Saved 1 song" and the list shows it; with nothing changed Save just closes | | | |
| 4 | Suggestions | Typing in Artist, Album or Genre lists up to 8 of the library's names below; clicking one fills it | | | |
| 5 | A file that can't be saved | A read-only file: the dialog stays open with "Couldn't save the song:" and the file and why; Cancel reads Close | | | |
| 6 | ~~Aliases in Edit~~ | ~~Type a Korean name in the Title line's KR: Save says "Saved the aliases" and, with Language set to Korean, the song shows it; a name another alias has shows why under the line and Save stays off~~ (removed 2026-11-06) | — | — | — |
| 7 | Find lyrics | Lyrics ⋯ or the pane's Find lyrics…: Title and Artist filled, results with "Synced", the first lines on the right; ↑/↓ move, Enter or double-click uses; Also try lists the song's other names | ✓ (look) | | |
| 8 | NetEase | With NetEase on in Settings, a NetEase result says "NetEase" and its lines appear once it's selected | | | |
| 9 | Your own lyrics | Your own lyrics…: paste text or Open .lrc file…, Use these keeps them and the pane shows them; Back to results goes back | ✓ (look) | | |
| 10 | Sync… | Sync… plays the song; Space times the marked line, Backspace undoes, clicking a line retaps from it, Esc leaves the step (taps stay); Save is on once every line has a time in order | ✓ (look) | | |
| 11 | Sync while another song plays | Skip to another song: "The song changed" and Back to this song; Space does nothing until it's back | | | |
| 12 | No lyrics for this song | The pane says "No lyrics found" for it from then on | | | |
| 13 | Find genres | Settings → Find genres…: a row per album without a genre, looked up one by one ("Looking up 2 of 5…"), found ones ticked with where they came from; typing a genre ticks the row; Save genres to N songs writes them | ✓ (live lookup) | | |
| 14 | Find genres offline | With no network: "Couldn't reach Apple or Deezer" | | | |
| 15 | ~~Edit aliases~~ | ~~Settings → Edit aliases…: every alias as EN / KR / JP, Search aliases filters, Add alias puts an empty row on top, × deletes; Save renames what's shown at once~~ (removed 2026-11-06) | — | — | — |
| 16 | The report | An album photo or Find genres save where some files fail: a dialog titled "Some songs couldn't be saved" (or "Couldn't save every genre") listing each file | | | |
| 17 | While saving | The folder button is greyed while songs are written; Find genres says "Wait for the songs to be saved, then find genres" | | | |
| 18 | Korean and Japanese typing | In Edit and Find lyrics~~ and Edit aliases~~ (removed 2026-11-06), an IME conversion's Enter only ends the conversion | | | |
