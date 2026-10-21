import { test } from "node:test";
import assert from "node:assert/strict";

import { galleryLabel, galleryTiles, isNewer, nextChosen } from "../../ui/js/gallery.js";

const item = (id, more = {}) => ({ id, cutout: false, cut: false, state: "ready", error: null, ...more });

test("the row is named after its gallery", () => {
  assert.equal(galleryLabel("bluearchive"), "Lobby pictures");
  assert.equal(galleryLabel("megumin"), "Pictures of Megumin");
  assert.equal(galleryLabel("aqua"), "Pictures of Aqua");
  assert.equal(galleryLabel("darkness"), "Pictures of Darkness");
});

test("tiles say which is shown, what the cut is doing and whether ✂ applies", () => {
  const gallery = {
    slot: "aqua",
    chosen: "b",
    items: [
      item("a", { state: "cutting" }),
      item("b", { cutout: true, cut: true }),
      item("c", { state: "failed", error: "Couldn't download the cutout model: offline" }),
      item("d", { state: "failed", error: "No character found in this picture" }),
    ],
  };
  const tiles = galleryTiles(gallery, (it) => `u/${it.id}`);
  assert.deepEqual(
    tiles.map(({ id, url, chosen, cutState, canToggle }) => ({ id, url, chosen, cutState, canToggle })),
    [
      { id: "a", url: "u/a", chosen: false, cutState: "cutting", canToggle: false },
      { id: "b", url: "u/b", chosen: true, cutState: "ready", canToggle: true },
      { id: "c", url: "u/c", chosen: false, cutState: "failed", canToggle: false },
      { id: "d", url: "u/d", chosen: false, cutState: "failed", canToggle: false },
    ],
  );
  assert.deepEqual(
    tiles.map((t) => t.label),
    ["Picture 1", "Picture 2", "Picture 3", "Picture 4"],
  );
  assert.deepEqual(
    tiles.map((t) => t.status),
    ["Cutting out…", "", "Couldn't cut this out: Couldn't download the cutout model: offline", "No character found in this picture"],
  );
});

test("an empty or missing gallery has no tiles", () => {
  assert.deepEqual(galleryTiles(undefined, () => ""), []);
  assert.deepEqual(galleryTiles({ slot: "aqua", chosen: null, items: [] }, () => ""), []);
});

test("removing the shown picture shows the next, then the previous, then none", () => {
  const items = [item("a"), item("b"), item("c")];
  assert.equal(nextChosen(items, "b", "b"), "c");
  assert.equal(nextChosen(items, "c", "c"), "b");
  assert.equal(nextChosen([item("a")], "a", "a"), null);
  // Removing another picture keeps the shown one.
  assert.equal(nextChosen(items, "a", "c"), "c");
  assert.equal(nextChosen(items, "a", null), null);
});

test("an older copy of a gallery doesn't replace a newer one", () => {
  const at = (revision) => ({ slot: "aqua", chosen: null, items: [], revision });
  assert.equal(isNewer(undefined, at(1)), true);
  assert.equal(isNewer(at(3), at(4)), true);
  assert.equal(isNewer(at(4), at(4)), true);
  assert.equal(isNewer(at(4), at(3)), false);
});
