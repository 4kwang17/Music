# Aliases and the Language setting: other-language names for search and display: design

> **Removed** 2026-11-06 with the Language setting: names show as tagged. `aliases.json` is no longer read. Kept as a record.

Status: agreed in conversation on 2026-10-22 (three sections, each "approved"). Choices made: this is
**part 1 of 2**; part 2 (translating the app's own text into EN/KR/JP) is its own project afterwards and
uses the same Language setting. Names that are aliases of each other **merge** into one artist, album or
genre ("merge, note that artists are csv": aliases apply to each credited artist). Aliases are added in
**Settings and from a right-click shortcut**. Approach **A**: aliases are resolved in the interface; the
backend stores them. After the feature is built, **Claude fills in the obvious aliases** for the person's
library by searching the web, for the person to check.

## 1. Goal

The library mixes scripts: TIDAL tags some songs `Hatsune Miku`, YouTube downloads say `初音ミク`, and the
person thinks of her as `하츠네 미쿠`. Today search only finds the spelling in the file, and the same artist
shows up as separate cards.

An **alias** says that a few names in different languages are the same thing:

| EN | KR | JP |
|---|---|---|
| Hatsune Miku | 하츠네 미쿠 | 初音ミク |
| Yorushika | 요루시카 | ヨルシカ |
| Forget it | 잊어주세요 | 忘れてください |

With it:

- **Search** in any of the languages finds the songs, wherever the name appears.
- **Names show in the person's language** (the Language setting: EN, KR or JP), wherever a name has an
  alias in it; otherwise as tagged.
- **Spellings merge**: songs tagged `Hatsune Miku` and `初音ミク` are one artist.

Nothing is written into the music files: TIDAL Downloader's tags stay as they are.

## 2. What an alias is, and how names match

### 2.1 An alias

A row of up to three names, **EN**, **KR**, **JP**; at least two filled in. Rows have no kind: the same row
works for an artist, a title, an album or a genre ("applies to anything").

Stored in `%APPDATA%\com.musicplayer.desktop\aliases.json` (beside `video-links.json`):

```json
{ "version": 1, "aliases": [ { "en": "Hatsune Miku", "kr": "하츠네 미쿠", "jp": "初音ミク" } ] }
```

A missing language is `null` (or absent). Names are trimmed; blank counts as missing.

**One row per name**: a name (compared as below) may be in only one row. A row with fewer than two names,
or a name already in another row, is refused.

### 2.2 Comparing names

As the app already compares names (`nameKey` in `groups.js`): Unicode NFC, then lower case. So
`HATSUNE MIKU` matches `Hatsune Miku`, and a decomposed (NFD, macOS) Korean name matches the composed one.

### 2.3 Whole names: display and merging

These are **whole names**: a song's **title**, **album**, **album artist**, **genre**, and **each artist of
a credit**, split as the app already splits credits (`splitArtists`: `, `, ` & `, ` feat. `, ` ft. `,
` featuring `, not inside brackets).

- **Display.** A whole name that is in a row shows as the row's name in the chosen language; if the row has
  none in that language, as tagged. A credit keeps its own separators and order:
  `Tak, Hatsune Miku` → KR `Tak, 하츠네 미쿠`. Text inside a title is not replaced:
  `Science (feat. KASANE TETO)` shows as tagged even when Kasane Teto has a row.
- **Merging.** Names in one row are one artist / album / genre: their songs group under one card in the
  Artists, Albums and Genres tabs. An album merges when both its album name and its album artist match
  (the album key is album + album artist, as now, each through the alias). The card shows the name in the
  chosen language; when the row has none in it, the first name met in library order.

### 2.4 Search

A song is found by every name of every row that **appears in** its title, artist, album, album artist or
genre: not only whole names. So `하츠네` finds `LEMON MELON COOKIE` by `Tak, Hatsune Miku`, and, with a
Kasane Teto row, `Science (feat. KASANE TETO)`.

"Appears in":

- A name with Hangul, kana or CJK ideographs appears anywhere in the text (those scripts don't put spaces
  between words): `雨衣` is in `お返事まだカナ💦❓おじさん構文😁❗️ 雨衣`.
- Any other name must stand as whole words: the characters either side are not letters or digits (or it's
  at the start or end). So a row `Ui | 우이 | 雨衣` matches `Still Waiting for Your Reply (feat. Ui)` but not
  `Quiet Rain`.

The words added are the row's other names; search keeps matching the tags too. This applies wherever
search works: the Songs list, the Albums / Artists / Genres tabs (a card is found by its songs' alias
words as well as its own names), album / artist / genre / playlist pages, and Match videos' *Choose
song…* search.

## 3. What the person sees

### 3.1 Settings: Language & aliases

A new section, **Language & aliases**, after *Appearance*:

```
Language & aliases
Language                                  [System ▾]   (System / English / 한국어 / 日本語)
Aliases                                   [Edit aliases…]
12 aliases. Search finds a name in any of its languages.
```

- **Language** is saved at once (`set_language`), as *Show videos* is. **System** follows Windows' display
  language (the WebView's `navigator.languages`): Korean → KR, Japanese → JP, anything else → EN.
- With no aliases the line under *Aliases* reads "No aliases yet. Add other-language names so search finds
  them."

### 3.2 The Edit aliases dialog

A dialog sized like Match videos:

```
Aliases
[Search aliases                                      ]
┌──────────────────────────────────────────────────────────────┐
│ EN [Hatsune Miku      ] KR [하츠네 미쿠     ] JP [初音ミク        ] [🗑] │
│ EN [Yorushika         ] KR [요루시카        ] JP [ヨルシカ        ] [🗑] │
│ EN [Ui                ] KR [               ] JP [雨衣            ] [🗑] │
│    ⚠ 雨衣 is already in another alias                                    │
└──────────────────────────────────────────────────────────────┘
[Add alias]                                        [Cancel] [Save]
```

- **Search aliases** filters the rows (any of their names, compared as in §2.2).
- **Add alias** adds an empty row at the top and focuses its first field.
- Each name field suggests names from the library as one types: artists (each credited artist), albums,
  album artists, genres and titles, through a `<datalist>` (as Edit song does).
- **Problems show on their row** as one types, and **Save** stays disabled while any row has one: "Add at
  least two names" (only when the row has one name; an empty row is simply dropped on Save), "<name> is
  already in another alias".
- **Save** sends every row; the backend checks them again (§4.1). On success the dialog closes and the app
  shows the new names at once (§3.4); on failure it stays open with the edits and shows the reason ("Couldn't
  save the aliases", or the backend's refusal).
- **Cancel** / Esc closes without changing anything.

### 3.3 Right-click: Aliases…

An **Aliases…** item:

- on an artist, album or genre card, and in the ⋯ menu of its page: the card's name (for an album, the
  album name);
- on a song: a submenu, or for one name the item itself, with the song's **title** and **each credited
  artist**.

It opens the dialog with the search box empty and the row holding that name **scrolled into view and its
field focused**; if no row has it, a **new row at the top** with the name in the column its script suggests
(Hangul → KR, kana or CJK ideographs → JP, anything else → EN). The tagged name is used, not the shown one.

### 3.4 After Save or a language change

Without a rescan and without stopping the music, everything shows the new names, merges and search: the
song list (search and sort keep), the tabs, an open page, now playing, the full view, Up next, Match videos,
and the Windows media overlay. A page whose group merged into another, or went, falls back as it does today
when a group goes after a rescan.

### 3.5 Where the tags stay as they are

What edits or looks up the real tags uses the file's values, not the shown names: **Edit song** (fields and
datalists), **Find genres** (its lookups and what it writes), **Find lyrics** (its search fields), and the
**YouTube** tab.

## 4. How it's built

### 4.1 Backend (Rust, `desktop/`)

- **`src/aliases.rs`**:
  - `Alias { en: Option<String>, kr: Option<String>, jp: Option<String> }` (serde camelCase).
  - `load(file) -> Vec<Alias>`: missing or damaged file → none, left as it is (as `videomatch/links.rs`).
  - `check(rows) -> Result<Vec<Alias>, String>`: trims names, blanks to `None`, drops rows with no names,
    refuses a row with one name ("Add at least two names to <name>") and a name in two rows ("<name> is
    already in another alias"), comparing NFC + lower case (`links::path_key`'s normalizer, without the
    slash rule).
  - `save(file, rows)`: written to `aliases.json.tmp` then renamed.
- **Commands** (`commands.rs`): `get_aliases() -> Vec<Alias>`; `save_aliases(rows) -> Result<Vec<Alias>,
  String>` (checks, saves, returns what was saved; "Couldn't save the aliases" on an I/O error).
- **Settings** (`settings.rs`): `language: Language` (`System` default, `En`, `Kr`, `Jp`; serde lower case,
  an unknown value reads as `System`), in `SettingsDto`; `set_language(language)` saves at once like
  `set_show_videos`.
- **Media overlay** (`media.rs`): `set_shown_names(track_id, title, artist)` stores the names for that id;
  `now_playing` uses them while that id is the current song, the tags otherwise; a new song clears them
  unless they're for it.
- **Paths**: `aliases_file` beside `video_links_file`.

### 4.2 Interface (`desktop/ui/js/`)

- **`aliases.js`**: pure functions, tested with node:
  - `resolveLanguage(setting, languages)`: `"en" | "kr" | "jp"`.
  - `createAliasIndex(rows)`: each name (NFC + lower case) → its row.
  - `shownName(index, text, lang)`, `shownCredit(index, credit, lang)` (credits re-joined with their own
    separators: `splitArtists` gains a sibling that keeps separators), `mergeKey(index, name)` (the row's
    id, else `nameKey(name)`), `searchTerms(index, track)` (§2.4), `validate(rows)` (the backend's checks,
    for the dialog), `scriptColumn(name)` (§3.3).
- **Shown songs.** When the library, the aliases or the language changes, `main.js` builds the shown songs
  once: each song is the backend's with `title`, `artist`, `album`, `albumArtist`, `genre` replaced by the
  shown names, plus `tags` (the file's values) and `aliasTerms` (the extra search words). Every view takes
  these, so the screens that draw names need no change of their own.
- **Real tags**: Edit song, Find genres, Find lyrics and the YouTube tab read `track.tags` (§3.5).
- **Merging**: `groupAlbums`, `groupArtists`, `groupGenres` take an optional key function (default `nameKey`,
  as now); `main.js` passes `mergeKey`, and the group name is the shown name (§2.3).
- **Search**: `tracklist.js` adds `aliasTerms` to a song's search text; the tabs' search in `main.js` adds
  the alias words of a group's songs; `videomatches.js`'s `searchSongs` matches `aliasTerms` too.
- **Media overlay**: when the playing song or its shown names change, `main.js` calls `set_shown_names`.
- **`aliasdialog.js`**: the Edit aliases dialog (§3.2); **`settings.js`**: the section (§3.1); the
  Aliases… menu items in `main.js`'s card, page and song menus (§3.3).
- **`ui-dev/mock-tauri.js`**: `get_aliases`, `save_aliases` (same checks), `set_language`,
  `set_shown_names`, `language` in the settings; a few sample aliases with `?aliases`.

## 5. Errors

- Damaged `aliases.json`: no aliases; the file is left until the next Save replaces it.
- Save refused or failing: the dialog stays open with the edits and the reason.
- `set_language` failing: the choice snaps back, as other settings do ("Couldn't save the Language
  setting").

## 6. Testing

- **node** (`ui-dev/tests/aliases.test.mjs`): shown names in each language and the fallback; credits keep
  separators and order; whole-word matching for Latin names, anywhere for CJK/Hangul; `Ui` doesn't match
  `Quiet`; merge keys; validation messages; `resolveLanguage`; `scriptColumn`.
  `groups.test.mjs`: artists, albums and genres merge through a key function; credits merge per artist.
- **cargo**: `aliases.rs` round trip, a damaged file, `check`'s refusals and trimming; the language setting
  round trip and an unknown value; the overlay uses shown names only for their song.
- **Browser, with the mock**: add aliases (including a refused duplicate), Save, switch the language,
  merged cards, search in Songs and each tab, right-click → Aliases… on a card and a song, Edit song still
  shows the tags.

## 7. After it's built: filling in the obvious aliases

Claude lists the library's artists (and the obvious titles and genres), searches the web for their
established EN / KR / JP names (e.g. Hatsune Miku / 하츠네 미쿠 / 初音ミク, Kasane Teto / 카사네 테토 /
重音テト, Yorushika / 요루시카 / ヨルシカ), writes them to `aliases.json` through the same checks, and lists
what was added for the person to check. Only names with an established spelling are added; nothing
guessed.

## 8. Not in this project

- Translating the app's own text (part 2).
- Writing aliases into the music files.
- Looking aliases up online from the app.
