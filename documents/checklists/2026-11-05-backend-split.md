# Checklist: the backend split (branch `linux-egui`)

> **No longer needed** (2026-11-06): it checked the Tauri app, which has been replaced by the egui app and deleted. Kept as a record.

The app's Rust code moved into the new `backend/` crate, and the video and YouTube features were removed.
Nothing should look or work differently apart from video and YouTube being gone. This list checks
that on each computer before `linux-egui` is merged into `master`.

Neither Windows nor macOS could be compile-checked on the Linux laptop (they need Microsoft's and
Apple's own build tools), so these runs are the only check there.

## Before you start

```
git fetch
git switch linux-egui
cargo test --workspace
cargo run --release -p music-desktop
```

`cargo test --workspace` should pass everywhere. On Linux, three lyrics-file tests already failed
before these changes (they assume Windows behaviour: a read-only file can't be replaced, and file
names ignore letter case): `a_case_only_rename_follows`, `a_failed_write_leaves_no_tmp`,
`the_sweep_writes_missing_and_changed_files_and_counts`. Please note whether they pass on Windows.

## The checks

✓ = checked on the Linux laptop on 2026-11-05. "—" = doesn't apply there. Empty = yours to check.

| # | Check | What "right" looks like | Linux | Windows | macOS |
|---|---|---|---|---|---|
| 1 | Build | `cargo run --release -p music-desktop` builds and opens the window | ✓ | | |
| 2 | Tests | `cargo test --workspace` passes (see the three above on Linux) | ✓ | | |
| 3 | Your settings | Your look, accent, volume and music folder are as you left them | ✓ (same folder, read on start) | | |
| 4 | Library | Your songs are listed; the status line shows the count | ✓ (351 tracks) | | |
| 5 | Playing | Double-click a song: it plays; next, previous, seek, shuffle and repeat work | | | |
| 6 | Media keys | Play/pause key works; the song shows in the Windows media flyout / macOS Control Center / GNOME's player panel | MPRIS registered as "Music Player" ✓; keys yours | | |
| 7 | Lossless | Settings → Sound → Lossless on: the badge shows Bit-perfect or Exclusive | — | | — |
| 8 | Lyrics | The Lyrics tab shows lyrics and highlights the line; L opens the full view; Find lyrics… searches | | | |
| 9 | Editing | Right-click a song → Edit…, change its title, save; change it back | | | |
| 10 | Playlists | Create a playlist, add a song, rename it, delete it | | | |
| 11 | Photos | On an artist's page, set a photo, then remove it | | | |
| 12 | Phone page | Removed with the lightweight player (spec §13): no Phones & other devices section in Settings | ✓ | | |
| 13 | Second launch | Starting the app again brings the running window forward | | | |
| 14 | No video | No YouTube tab, no video over the cover or in the lyrics view, no video rows in Settings | ✓ | | |

Anything that's wrong: note the number and what happened, and I'll fix it (with a test where the
backend is at fault) before merging.
