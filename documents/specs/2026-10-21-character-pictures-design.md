# Character pictures: galleries, AI cutout, Konosuba's new layout: design

> **Removed** 2026-11-05: the app became a lightweight music player (no look pictures). Kept as a record.

Status: agreed in conversation on 2026-10-21 ("approved"). Project A of two; project B (Studio, removing
Dusk) gets its own spec.

## 1. Goal

Let the person keep several character pictures per look and pick the one that shows, have the app cut the
character out of its background automatically, and rearrange Konosuba around the picture.

| Question | Answer |
|---|---|
| How many pictures | **Several per gallery**, one shown; add, choose, remove |
| Galleries | Blue Archive: one ("Lobby pictures"). Konosuba: **one per character** (Megumin, Aqua, Darkness); each character keeps her colors and effects, switching character shows her chosen picture |
| Background | **AI cutout, downloaded once**: an anime-character segmentation model runs on this PC; the model downloads the first time it's needed |
| Konosuba layout | Adventurer card with lyrics / Up next on the **left**, quest board in the middle, the character on the **right** |

Model (checked 2026-10-21 on Hugging Face): `skytnt/anime-seg`, file `isnetis.onnx` (ISNet, 176 MB),
license Apache-2.0. The exact byte size and SHA-256 are pinned in the plan from the downloaded file.

## 2. What the person sees

### 2.1 The gallery row (Settings → Appearance)

```
 Character:  (•) Megumin  ( ) Aqua  ( ) Darkness          ← Konosuba only
 Pictures of Megumin                                       ← "Lobby pictures" for Blue Archive
  [ img ] [ img ✓ ] [ img … ]  [ + Add… ]
     ×        ×  ✂      ×
 Kept on this PC only. Pictures are cut out automatically; already transparent ones are kept as they are.
```

- Shown for Blue Archive (its gallery) and Konosuba (the chosen character's gallery); hidden for other looks.
- Each picture is a thumbnail button. Clicking it (or Enter / Space) shows it in the window; the shown one has
  a check mark and `aria-pressed="true"`.
- **×** on a picture (or Delete with it focused) removes it. Removing the shown picture shows the next one
  (or the previous when it was last); removing the last leaves none.
- **✂** toggles that picture's cutout on or off (only on pictures that were cut out), to fall back to the
  original when a cut went wrong.
- **Add…** opens the file picker allowing several images (jpg, jpeg, png, webp, gif, bmp); each is added at
  the end, in the order picked. The first picture added to an empty gallery becomes the shown one.
- While a picture is being cut out its tile shows "Cutting out…" and isn't clickable yet.
- While the model downloads, the row shows "Downloading the cutout model… 42%"; pictures added meanwhile wait
  and are cut out when it's ready.
- At most 50 pictures per gallery; adding beyond that adds up to the limit and says "A gallery holds up to 50
  pictures".

### 2.2 The cutout

- When a picture is added, the app prepares it as today (upright, PNG, transparency kept, shrunk to fit
  2048 px), then:
  - If it is already transparent (more than 2% of its pixels fully transparent), it is kept as is: no cut.
  - Otherwise the model finds the character; the background becomes transparent with soft edges, and the
    picture is trimmed to the character (empty margins removed, a 2% margin kept).
- The original is kept beside the cut, so ✂ can switch back.
- If the model can't be downloaded or can't run, the picture is added uncut and the row says "Couldn't cut
  this out: <reason>" with a **Try again** on that tile.
- Pictures never leave the PC. The only network use is the one-time model download from Hugging Face.

### 2.3 Konosuba's layout (≥ 981 px)

```
┌ guild sign (no words) · folder · tabs · search ──────────────────────┐
│ ╔ card ╗            │ quest board (songs)       │   (character,      │
│ ║cover ║ Name …     │ 📜 notice …               │    full height)    │
│ ╚══════╝            │ 📜 notice …               │                    │
│ Up next / Lyrics    │                           │                    │
└── controls on the guild counter ─────────────────────────────────────┘
```

- Columns: left 360 px (the adventurer card, then the quest log with Up next / Lyrics, filling the height),
  middle the quest board, right 320 px the character standing on the counter, scaled to the column's height.
- No picture for the chosen character → no right column; the board takes its space.
- The character's effects (Megumin's circle and explosion, Aqua's bubbles and ripple, Darkness's crest and
  glint) move with the card to the left column.

### 2.4 Blue Archive

Unchanged in placement (main window under the tab column, full lyrics view), now showing the gallery's chosen
picture.

## 3. How it works

### 3.1 Storage

- `pictures/<slot>/` in the app config folder, slots `bluearchive`, `megumin`, `aqua`, `darkness`.
- Per picture `<id>.png` (the prepared original) and, when cut, `<id>-cut.png`. `<id>` is a short random hex
  id.
- `pictures/<slot>/gallery.json`: `{ "chosen": "<id>" | null, "items": [{ "id": "<id>", "cutout": true }] }`
  in display order; `cutout` says which file shows (cut when true and the cut file exists).
- Writes go through a temp file + rename, as the lobby image does.
- **Migration** (once, at start): an existing `lobby.png` becomes the first picture of `bluearchive`,
  `picture-<character>.png` the first of that character's gallery, chosen, no cut (`cutout: false`); the old
  files are moved, not copied.

### 3.2 Commands and events

- `pick_images() -> string[]` (several files; empty when cancelled).
- `add_pictures(slot, paths) -> Gallery`, `remove_picture(slot, id) -> Gallery`,
  `choose_picture(slot, id) -> Gallery`, `set_cutout(slot, id, on) -> Gallery`, `retry_cutout(slot, id) -> Gallery`.
- `Gallery = { slot, chosen, items: [{ id, cutout, cut: bool, state: "ready" | "cutting" | "failed", error? }] }`.
- `SettingsDto.pictures` becomes `{ [slot]: Gallery }`.
- Events: `picture-changed { slot, gallery }` when a background cut finishes or fails;
  `cutout-model { state: "downloading" | "ready" | "failed", progress, error? }`.
- Adding returns at once with new items in `cutting` (or `ready` when already transparent); the cut runs on a
  background thread, one picture at a time.

### 3.3 The model

- Rust `ort` crate (ONNX Runtime) on a background thread; the runtime is linked into the app.
- The model file is downloaded to `<app cache dir>/models/isnetis.onnx` from
  `https://huggingface.co/skytnt/anime-seg/resolve/main/isnetis.onnx`, written to a `.part` file and renamed
  only after its size and SHA-256 match the pinned values; a mismatch deletes it and reports failure.
- Inference as the reference apps do: scale the image to fit 1024 × 1024 keeping the ratio, pad to
  1024 × 1024, RGB float 0–1, NCHW; the output's first tensor is a 1 × 1 × 1024 × 1024 mask (0–1); crop the
  padding, resize the mask to the picture's size, use it as alpha (multiplied with any existing alpha), trim
  to the alpha bounding box plus a 2% margin.
- A `Segmenter` trait wraps the model so the cutout pipeline is tested with a fake.

### 3.4 Serving and the window

- `artwork://localhost/picture/<slot>/<id>` serves the cut or the original per the item's `cutout`;
  `/picture/<slot>` (no id) serves the gallery's chosen picture; `/lobby` stays for Blue Archive's chosen one.
  Paths are percent-decoded (the window encodes slashes).
- The window shows the chosen picture of the current look and character through `--lobby` / `has-lobby` as
  today; thumbnails use the per-id address with a version.

## 4. Errors

| Case | What the person gets |
|---|---|
| Offline / download fails / checksum mismatch | Pictures added uncut, "Couldn't cut this out: <reason>", Try again per tile; the model is retried on the next cut |
| A picture that can't be read | Toast "Couldn't open that image: …"; the others in the same pick are still added |
| The model finds no character (mask almost empty) | Kept uncut, "No character found in this picture" on the tile |
| More than 50 | Added up to 50, "A gallery holds up to 50 pictures" |
| Removing the shown picture | The next (or previous) shows; none when it was the last |
| Old lobby / character pictures | Migrated as the first picture of their gallery, shown |

## 5. Testing

- **Rust:** gallery add/remove/choose order and chosen-fallback rules; the 50 limit; migration from
  `lobby.png` / `picture-<c>.png` (moved, chosen, no cut); serving cut vs original vs chosen, 404s, encoded
  paths; the cutout pipeline with a fake segmenter (letterbox math, mask → alpha, trim with margin,
  already-transparent skip, empty-mask failure); model download verification (size / SHA-256 mismatch deletes
  the `.part`) against a local file server.
- **UI (node --test):** the pure helpers for the gallery row (which tiles, labels, chosen-after-remove).
- **Browser harness:** the gallery row (add several, choose, remove shown, ✂ toggle, "Cutting out…",
  download progress text), keyboard (Tab, Enter, Delete), Konosuba's three-column layout with and without a
  picture, contrast and focus rings, other looks pixel-identical.
- **Real app:** test copy: the model downloads, the user's own transparent sprite is kept as is, and the same
  sprite composited over a busy background is cut out so its alpha matches the original's within 10%
  (intersection over union ≥ 0.9).

## 6. Risks

- **Size and speed:** ~176 MB download once; ~1–3 s per picture on a CPU; the installer grows by the ONNX
  Runtime (measured in the plan). Cuts run in the background and never block the window.
- **Cut quality:** good on anime art, weaker on photos or cluttered scenes; ✂ falls back to the original.
- **The model's terms:** Apache-2.0 on the model card; re-checked when pinning the file.
