# Checklist: every look's colours, corners and fonts (branch `egui-looks-tokens`)

Each look now has its own colours (light and dark), corners and fonts. Its own layout and drawings
(Vinyl's turntable, Studio's meters, …) come in phase 5b. Try a look without saving it:

```
cargo run --release -p music-app -- --look vinyl
cargo run --release -p music-app -- --look konosuba --character aqua --dark
```

✓ = checked on the Linux laptop on 2026-11-06 (screenshots). Empty = yours to check.

| # | Check | What "right" looks like | Linux | Windows | macOS |
|---|---|---|---|---|---|
| 1 | Colours | Each look in Settings → Look changes the window to its colours at once, light and dark, like the Tauri app's same look | ✓ | | |
| 2 | Konosuba's characters | Megumin crimson on parchment, Aqua blue, Darkness gold on steel; at night each its own dark | ✓ (Aqua) | | |
| 3 | Corners | Material and Glass keep pill tabs and buttons; Future is square; dialogs have the look's corners | ✓ | | |
| 4 | Titles | Dialog, page and now-playing titles in the look's heading font: a serif in Vinyl and Konosuba (Constantia / Palatino on Windows), Bahnschrift in Studio and Future, condensed Bahnschrift in Neon | ✓ (serif) | | |
| 5 | Semibold | On Windows, Bahnschrift and Segoe UI titles look semibold, not regular (variable fonts: if they look regular, say so) | | | |
| 6 | Bold look name | Settings → Look: the chosen look's name is bold | ✓ | | |
| 7 | Times | The player's time doesn't wiggle as it counts | | | |
