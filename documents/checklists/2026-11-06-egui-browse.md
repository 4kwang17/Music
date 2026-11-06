# Checklist: browsing, pages, menus, playlists and photos (branch `egui-browse`)

`music-app` now has the Albums, Artists, Genres and Playlists tabs, each group's page, the
right-click menus, and the playlist and photo actions. Edit…, Find lyrics… and Settings come in
later phases (Edit… says "Coming in a later version"). Phase 2's and 3's lists still apply.

```
git switch main
cargo run --release -p music-app
```

Cards or a list per tab come from Settings' views: set them in the Tauri app's Settings, or put
`"views": {"albums": "cards", "artists": "list", "genres": "cards", "playlists": "list"}` in
`settings.json`.

## The checks

✓ = checked on the Linux laptop on 2026-11-06 (screenshots). Empty = yours to check.

| # | Check | What "right" looks like | Linux | Windows | macOS |
|---|---|---|---|---|---|
| 1 | Browse tabs | Albums, Artists, Genres and Playlists show cards or rows with a picture, the name and a line under it ("Ada Lin", "4 songs, 1 album"); artists are round; the status says "4 albums" | ✓ | | |
| 2 | Search a tab | Typing filters the groups (an album by its artist too); the status says "1 of 4 albums"; nothing found says "Nothing matches “…”." | | | |
| 3 | Many groups | A library with thousands of artists scrolls smoothly in cards and in the list | | | |
| 4 | A page | Click a card: back arrow, picture, title, the artist under an album's title, "4 songs, 12 min", Play, Shuffle, ⋯, the songs; the search says "Search these songs"; Esc clears a search, then goes back | ✓ (look) | | |
| 5 | Play and Shuffle | Play starts the page's first song and Up next says "Next from {title}"; Shuffle turns shuffle on and starts somewhere in it | | | |
| 6 | Song not found | A playlist naming a missing file shows it greyed with "Not found"; double-click does nothing; it's counted in "5 songs" | ✓ | | |
| 7 | Song menu | Right-click a song outside the selection: just it is selected and the menu shows Play, Play next, Add to queue, Add to playlist ▸, Edit…; "Playing next: Rain", "Added to queue: 3 songs" toasts | | | |
| 8 | Add to playlist | ▸ lists New playlist…, then the playlists A–Z; adding says "Added 2 songs to Road Trip" or "Road Trip already has this song" | | | |
| 9 | New playlist | The Playlists tab's New playlist and New playlist… ask for a name; an empty name, a name a playlist has, or "a/b" shows why and Create stays off; Enter creates | ✓ (look) | | |
| 10 | Rename and delete | A playlist's ⋯ or right-click: Rename… (its page follows the new name), Delete playlist… asks "Delete Road Trip? Its songs stay in your library." | ✓ (look) | | |
| 11 | Move and remove | On a playlist page, unsorted and unsearched: Alt+↑/↓ moves the selected songs one place (they stay selected; nothing at the ends); dragging songs shows a line where they'll go, scrolls when held near the top or bottom, and drops them there (Esc cancels); sorted or searched, nothing moves; Delete and Remove from playlist take them out | | | |
| 12 | Photos | Change photo… on an artist, genre or playlist picks an image and it shows on the card and the page; Remove photo takes it away (off when there's none); on an album it saves into the songs ("Saved the photo in 4 songs") | | | |
| 13 | Drop a photo | Drag an image onto a page's picture: a dashed outline, then it's the photo (Windows, macOS, X11; not Wayland) | | | |
| 14 | Korean and Japanese names | Groups named in Korean or Japanese show as tagged and sort by the system's language | ✓ (Korean) | | |
| 15 | Typing a name in Korean or Japanese | In the name dialog, an IME conversion's Enter only ends the conversion, it doesn't create | | | |
| 16 | Show in library | Click the playing song's cover or name in the player: the Songs tab shows it selected and in view (a search hiding it is cleared); "Show in library" on hover | | | |
| 17 | Rescan folder | The ⟳ beside the folder button (every look's top bar) reads the folder again; "Rescan folder" on hover; off with no folder or while songs are being saved; the bar never runs off the window's edge (try 820 wide) | ✓ (look, 9 looks at 820/981/1180) | | |
| 18 | Folder tooltip | Hover the folder button: the folder's whole path, then "Click to choose another folder" ("Choose your music folder" with none) | | | |
| 19 | Empty library on every tab | An empty folder: "No music in this folder" with Choose another folder on Songs, Albums, Artists, Genres and Playlists alike (and "Choose your music folder", "Scanning your music" likewise) | ✓ (Albums, Artists, Playlists) | | |
| 20 | Tab kept | Go to Albums, quit, start again: Albums | ✓ | | |
| 21 | Toasts | Several at once (four unreadable playlists): three stacked, the newest at the bottom, each gone after 4 s | ✓ | | |
| 22 | Album photo toast | Change an album's photo: "Saving the photo into N songs…" stays until it's saved, then "Saved the photo in N songs" (Remove photo likewise) | | | |
| 23 | Ctrl+F selects | Search for something, click elsewhere, Ctrl+F (⌘F): the cursor is in the search with its words selected | | | |
