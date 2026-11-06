# Character pictures Implementation Plan

> **Removed** 2026-11-05: the app became a lightweight music player (no look pictures). Kept as a record.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Picture galleries for Blue Archive and each Konosuba character, an automatic AI cutout of added pictures, and Konosuba's card-left / character-right layout.

**Architecture:** A new `desktop/src/pictures.rs` owns galleries on disk (`pictures/<slot>/<id>.png`, `<id>-cut.png`, `gallery.json`), migration from today's single pictures, and serving. A new `desktop/src/cutout.rs` holds the pure cutout pipeline behind a `Segmenter` trait plus the ONNX implementation (`ort`), and `desktop/src/model.rs` downloads and verifies the model. A background worker cuts pictures one at a time and emits events. The window gets a gallery row in Settings.

**Tech Stack:** Rust (`ort` 2.0.0-rc.15, `sha2` 0.11, `image`, `ureq` 3, Tauri 2), ES modules, CSS; `cargo test`, `node --test`, Playwright harness.

**Spec:** `documents/specs/2026-10-21-character-pictures-design.md`

## Global Constraints

- Slots: `bluearchive`, `megumin`, `aqua`, `darkness`; gallery folder `<config>/pictures/<slot>/`; files `<id>.png` (original, prepared like today: upright, PNG, transparency kept, ≤ 2048 px) and `<id>-cut.png`; `gallery.json` = `{ "chosen": id|null, "items": [{ "id", "cutout": bool }] }`.
- At most 50 pictures per gallery: "A gallery holds up to 50 pictures".
- Already transparent = more than 2% of pixels with alpha 0 → no cut. Trim to the alpha bounding box plus a 2% margin (of the trimmed box's longer side). No character = mask > 0.5 on fewer than 0.5% of pixels → "No character found in this picture".
- Model: `https://huggingface.co/skytnt/anime-seg/resolve/main/isnetis.onnx` → `<app cache>/models/isnetis.onnx`, verified by size and SHA-256 (pinned in Task 2 Step 0) via a `.part` file.
- Inference: fit into 1024 × 1024 keeping ratio, pad, RGB float 0–1 NCHW; output 0 is the 1 × 1 × 1024 × 1024 mask.
- Copy, exact: rows "Lobby pictures" / "Pictures of Megumin" (Aqua, Darkness); "Add…"; "Cutting out…"; "Downloading the cutout model… 42%"; "Couldn't cut this out: <reason>"; "Try again"; help "Kept on this PC only. Pictures are cut out automatically; already transparent ones are kept as they are."
- Never kill `music-desktop` by name; test copies by PID with identifier `com.musicplayer.desktop.check`. Don't run `cargo fmt`. Commits end with the Co-Authored-By / Claude-Session lines.

## Review Focus

1. Removing the shown picture while a cut of another picture is running: the gallery stays consistent (no lost or duplicated item, the right picture shown). → Task 3 Rust test with the worker paused mid-job.
2. App closed while a cut or the download runs: next start has no half-written files (only complete `.png`s and `gallery.json`; a stale `.part` is replaced) and the item is cut again or shown uncut. → Task 2 test for a leftover `.part`; Task 3 test that a `cutting` item without a cut file restarts.
3. Two quick Adds into the same gallery: both batches land in order, no id clash, the 50 limit holds. → Task 1 test.
4. The encoded window address (`/picture%2Faqua%2F<id>`) and an id with `..` or a slash: served or 404, never outside the folder. → Task 1 test.
5. Switching character or look while a picture of the old gallery is being cut: the window shows the new gallery's chosen picture; the old cut still lands in its gallery. → Task 3 harness check.

---

### Task 1: Galleries on disk, migration, serving

**Files:** Create `desktop/src/pictures.rs`; modify `desktop/src/lobby.rs` (keep `save_lobby`-style helpers only if reused, else fold into pictures.rs and delete), `desktop/src/backend.rs` (migrate at setup; `Pictures` in `AppState`), `desktop/src/photos.rs` (route), `desktop/src/commands.rs` (`set_lobby_image` = add + choose, `remove_lobby_image` = remove the chosen, `SettingsDto.pictures` unchanged shape for now: slots with a chosen picture), `desktop/src/main.rs`.

**Interfaces:**
- Produces (pictures.rs):
  - `pub const SLOTS: [&str; 4]`, `pub const MAX_PICTURES: usize = 50`.
  - `#[derive(Serialize, Deserialize)] pub struct Item { pub id: String, pub cutout: bool }`, `pub struct GalleryFile { pub chosen: Option<String>, pub items: Vec<Item> }` (camelCase, default on missing file).
  - `pub struct Pictures { root: PathBuf }` (`root` = `<config>/pictures`), `Mutex`-guarded in AppState.
  - `impl Pictures { pub fn new(root) -> Self; pub fn load(&self, slot) -> Result<GalleryFile, String>; pub fn add(&self, slot, png: &[u8]) -> Result<String, String>; pub fn remove(&self, slot, id) -> Result<GalleryFile, String>; pub fn choose(&self, slot, id) -> Result<GalleryFile, String>; pub fn set_cutout(&self, slot, id, on: bool) -> Result<GalleryFile, String>; pub fn save_cut(&self, slot, id, png: &[u8]) -> Result<(), String>; pub fn original_file(&self, slot, id) -> Result<PathBuf, String>; pub fn shown_file(&self, slot, id) -> Option<PathBuf>; pub fn chosen_file(&self, slot) -> Option<PathBuf>; pub fn migrate(&self, config_dir: &Path) -> Result<(), String> }`.
  - `pub fn picture_response(pictures: &Pictures, request_path: &str) -> Option<Response<Vec<u8>>>`: percent-decodes; `/lobby` → bluearchive chosen; `/picture/<slot>` → chosen; `/picture/<slot>/<id>` → shown file; unknown slot / id not in the gallery → 404; other paths → None.
  - Ids: 8 lowercase hex chars from the clock and a counter, re-drawn on clash; validated as `[0-9a-f]{8}` before any path is built.
  - Rules: `add` appends (the first in an empty gallery becomes chosen), refuses beyond 50; `remove` deletes both files, and if it was chosen chooses the next item, else the previous, else none; all writes temp file + rename.

- [ ] **Step 1: Failing tests** in pictures.rs (temp dirs; PNG bytes via `music_core::testutil::solid_png`):
  - `adding_appends_and_chooses_the_first`, `removing_the_chosen_picks_the_next_then_previous_then_none`, `the_fifty_first_is_refused` (message exact), `two_adds_in_a_row_keep_order_and_ids_unique`,
  - `cutout_flag_picks_the_shown_file` (`shown_file` = cut when `cutout` and the cut exists, else the original),
  - `migration_moves_old_pictures_in_as_chosen` (`lobby.png` → bluearchive, `picture-aqua.png` → aqua; old files gone; `cutout: false`; running it again changes nothing),
  - `serving_routes_and_refuses` (`/picture/aqua` chosen 200, `/picture%2Faqua%2F<id>` 200, `/picture/aqua/../../x` 404, `/picture/aqua/zzzzzzzz` 404, `/picture/bard` 404, `/lobby` 200, `/artist/x` None).
- [ ] **Step 2: Run** `cargo test -p music-desktop pictures` → compile errors.
- [ ] **Step 3: Implement**; wire `Pictures` into AppState (`<config>/pictures`), run `migrate` in `backend::setup` before the window loads settings, route in `artwork_response_for`; old lobby commands become wrappers (add then choose / remove chosen); `SettingsDto.pictures` = slots whose gallery has a chosen picture (same shape the window uses today, so the UI keeps working).
- [ ] **Step 4: Run** `cargo test -p music-desktop`, clippy → pass. UI tests → pass (unchanged).
- [ ] **Step 5: Commit** `feat(desktop): picture galleries on disk, migrated from the single pictures`

---

### Task 2: The cutout pipeline and the model

**Files:** Create `desktop/src/cutout.rs`, `desktop/src/model.rs`; modify `desktop/Cargo.toml` (`ort = "2.0.0-rc.15"`, `sha2 = "0.11"`, `image` if not reachable through music-core), `desktop/src/main.rs`.

**Interfaces:**
- Produces:
  - cutout.rs: `pub trait Segmenter { fn mask(&mut self, input: &RgbImage) -> Result<GrayImage, String>; }` (input 1024 × 1024, output 1024 × 1024); `pub fn is_transparent(img: &RgbaImage) -> bool`; `pub fn letterbox(img: &RgbaImage, side: u32) -> (RgbImage, (u32, u32, u32, u32))` (content x, y, w, h); `pub fn cut_out(img: &RgbaImage, seg: &mut dyn Segmenter) -> Result<RgbaImage, String>`; `pub struct OrtSegmenter` with `pub fn load(model: &Path) -> Result<Self, String>` implementing `Segmenter`.
  - model.rs: `pub const MODEL_URL: &str`, `pub const MODEL_SIZE: u64`, `pub const MODEL_SHA256: &str`; `pub fn ensure_model(dir: &Path, url: &str, size: u64, sha256: &str, progress: &mut dyn FnMut(u64, u64)) -> Result<PathBuf, String>` (present and valid → returns at once; else downloads to `isnetis.onnx.part`, checks, renames; mismatch deletes the part and errors "The cutout model didn't download correctly").

- [ ] **Step 0: Pin the model.** Download `MODEL_URL` once to the scratchpad, record its byte size and SHA-256 (`certutil -hashfile … SHA256` or sha2), recheck the license line on the model card; put the values in `model.rs`. Ledger them.
- [ ] **Step 1: Failing tests:**
  - cutout.rs with a fake segmenter (returns a disc or a rectangle mask): `letterbox_fits_and_centers` (2000 × 1000 → content 1024 × 512 at y 256), `mask_becomes_alpha_and_trims_with_margin` (a 100 × 50 rectangle mask on a 400 × 400 picture → output size = rectangle + 2% margin, outside alpha 0, inside 255), `already_transparent_is_detected` (3% zero alpha → true; 1% → false), `an_empty_mask_is_no_character` (message exact), `existing_alpha_is_kept_where_the_mask_keeps_it`.
  - model.rs against a `std::net::TcpListener` serving bytes: `downloads_verifies_and_renames`, `a_wrong_checksum_deletes_the_part` (message exact), `a_valid_file_is_not_downloaded_again` (no request made), `a_leftover_part_is_replaced`.
- [ ] **Step 2: Run** `cargo test -p music-desktop cutout model` → compile errors.
- [ ] **Step 3: Implement.** `OrtSegmenter::load` builds an `ort` session from the file; `mask` feeds `[1, 3, 1024, 1024]` f32 and reads output 0. Resize the mask with `image::imageops::resize` (Triangle) to the letterboxed content size, then to the picture's size.
- [ ] **Step 4: Run** `cargo test -p music-desktop` and clippy → pass; `cargo build -p music-desktop --release` succeeds; record the release binary's size before/after in the ledger.
- [ ] **Step 5: Commit** `feat(desktop): cut characters out with an anime segmentation model`

---

### Task 3: The worker, the commands and the gallery row

**Files:** Modify `desktop/src/pictures.rs` (runtime states), `desktop/src/backend.rs` (`CutoutWorker` start), `desktop/src/commands.rs`, `desktop/src/main.rs`, `desktop/ui/index.html`, `desktop/ui/js/settings.js`, `desktop/ui/js/main.js`, `desktop/ui/js/api.js`, `desktop/ui/styles.css`, `desktop/ui-dev/mock-tauri.js`; Create `desktop/ui/js/gallery.js`, `desktop/ui-dev/tests/gallery.test.mjs`.

**Interfaces:**
- Consumes: Task 1 `Pictures`, Task 2 `cut_out`, `is_transparent`, `ensure_model`, `OrtSegmenter`.
- Produces:
  - Rust: `#[derive(Serialize)] GalleryDto { slot, chosen: Option<String>, items: Vec<ItemDto { id, cutout, cut: bool, state: "ready"|"cutting"|"failed", error: Option<String> }> }`; `SettingsDto.pictures: BTreeMap<String, GalleryDto>` for all four slots; commands `pick_images() -> Vec<String>`, `add_pictures(slot, paths) -> GalleryDto` (unreadable files reported as an error string list in a toast-friendly `Err` only when none was added; otherwise the readable ones are added and `skipped: Vec<String>` comes back in the DTO), `remove_picture`, `choose_picture`, `set_cutout`, `retry_cutout`; events `picture-changed { slot, gallery }`, `cutout-model { state, progress, error? }`. `set_lobby_image` / `remove_lobby_image` are removed.
  - Worker: one background thread with a job queue of `(slot, id)`; for each job: skip if the item is gone; `ensure_model` (emitting progress), load the segmenter once, read the original, `is_transparent` → ready without a cut, else `cut_out` → `save_cut` + `set_cutout(on)` → ready, failure → `failed` with the message. On start, items whose state would be `cutting` (cut file missing and not marked done) are not re-queued automatically; they show uncut with Try again (stated in the item as `failed` "The cut was interrupted").
  - JS gallery.js: `export function galleryTiles(gallery, versionOf) -> [{ id, url, chosen, cutState, canToggle, label }]`; `export function galleryLabel(slot) -> string` ("Lobby pictures" / "Pictures of Megumin" …); `export function nextChosen(items, removedId, chosen) -> string | null`.
  - Settings markup: replace the lobby row with `#gallery-row` (`#gallery-label`, `#gallery-tiles` list of tile buttons with × and ✂, `#gallery-add` "Add…", `#gallery-status` aria-live for download progress, help text). main.js keeps `state.galleries`, updates them from command results and `picture-changed`, and `applyLobby()` uses the chosen picture of `pictureSlot(look, character)`.
- [ ] **Step 1: Failing tests:** gallery.test.mjs for the three JS helpers (exact labels; `nextChosen` next/previous/null); Rust: `worker_cuts_queued_pictures_in_order` and `removing_during_a_cut_keeps_the_gallery_consistent` with a fake segmenter and a gate to pause the worker; `an_interrupted_cut_shows_as_failed_on_start`.
- [ ] **Step 2: Run** → FAIL.
- [ ] **Step 3: Implement**; the mock gets galleries per slot, `pick_images` returning two paths, `add_pictures` adding items in `cutting` then emitting `picture-changed` ready after 300 ms (`?cutFails` → failed), and `cutout-model` progress events on the first add (`?modelProgress`).
- [ ] **Step 4: Run** `cargo test --workspace`, clippy, UI tests → pass.
- [ ] **Step 5: Harness:** add two (tiles "Cutting out…" then ready), choose the second (window `--lobby` follows), remove the shown (next shows), ✂ toggles, `?cutFails` → "Couldn't cut this out: …" and Try again, download progress text; keyboard: Tab to a tile, Enter chooses, Delete removes; switch character mid-cut (Review Focus 5); Blue Archive "Lobby pictures"; other looks pixel-identical.
- [ ] **Step 6: Commit** `feat(desktop): picture galleries in Settings with automatic cutout`

---

### Task 4: Konosuba's card-left, character-right layout

**Files:** Modify `desktop/ui/looks/konosuba.css`.

- [ ] **Step 1: Styles** (spec §2.3), inside `@media (min-width: 981px)`: `.app` columns `360px minmax(0, 1fr) 320px` and areas `"top top top" "panel library picture" "player player player"` when `html.has-lobby`, else `360px minmax(0, 1fr)` with `"top top" "panel library" "player player"`; the picture drawn by `.has-lobby .app::before` placed in the picture column (`grid-area: picture`-equivalent via absolute right 0, width 320 px, top 56 px, bottom 84 px, `background: var(--lobby) no-repeat center bottom / contain`); the panel (card + quest log) on the left with the effects; the quest log fills the remaining height.
- [ ] **Step 2: Harness:** each character, light + dark, with and without a picture: screenshots; card left of the board, picture right of it (bounding boxes); contrast and drawn-surface pairs as batch 2; one-shot effects still play once; Tab-walk; 1000 / 960; other looks identical.
- [ ] **Step 3: Run** UI tests → pass. **Step 4: Commit** `feat(desktop): Konosuba shows the card on the left and the character on the right`

---

### Task 5: Real app check

- [ ] **Step 1:** `cargo test --workspace`, clippy, UI tests → pass.
- [ ] **Step 2:** Test copy (identifier `com.musicplayer.desktop.check`, `target\ba-check`), CDP 9223. Over CDP: `add_pictures("megumin", [<the transparent sprite>])` → ready without a cut (`cut: false`), the model not needed; then a picture of the same sprite composited onto a busy background (generated in the scratchpad) → the model downloads (progress events), the item becomes ready with `cut: true`; read back `<id>-cut.png` and compare its alpha to the original sprite's alpha after aligning the trim box: intersection over union ≥ 0.9. Konosuba screenshot with the cut picture on the right. Close by PID; remove the check folders and `target\ba-check` (keep the downloaded model out of the user's cache: it lives in the check identifier's cache folder).
- [ ] **Step 3:** Ledger the result, including the cut time per picture.
