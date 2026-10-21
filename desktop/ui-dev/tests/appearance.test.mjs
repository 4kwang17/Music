import { test } from "node:test";
import assert from "node:assert/strict";

import {
  ACCENTS,
  DEFAULT_APPEARANCE,
  LOOKS,
  cacheAppearance,
  normalizeAppearance,
  readCachedAppearance,
  pictureSlot,
} from "../../ui/js/appearance.js";

test("normalizeAppearance keeps known ids and replaces the rest", () => {
  assert.deepEqual(normalizeAppearance({ colorMode: "dark", accent: "teal", look: "dj" }), {
    character: "megumin",
    colorMode: "dark",
    accent: "teal",
    look: "dj",
  });
  assert.deepEqual(normalizeAppearance({ colorMode: "dim", look: "sunset" }), DEFAULT_APPEARANCE);
  assert.deepEqual(normalizeAppearance(null), DEFAULT_APPEARANCE);
});

test("the stored copy survives broken or missing storage", () => {
  const blocked = () => {
    throw new Error("blocked");
  };
  const throwing = { getItem: blocked, setItem: blocked };
  assert.deepEqual(readCachedAppearance(throwing), DEFAULT_APPEARANCE);
  cacheAppearance(throwing, DEFAULT_APPEARANCE); // doesn't throw
  const memory = new Map();
  const storage = { getItem: (k) => memory.get(k) ?? null, setItem: (k, v) => memory.set(k, v) };
  cacheAppearance(storage, { colorMode: "light", accent: "rose", look: "vinyl" });
  assert.deepEqual(readCachedAppearance(storage), { colorMode: "light", accent: "rose", look: "vinyl", character: "megumin" });
  memory.set("music-player.appearance", "{not json");
  assert.deepEqual(readCachedAppearance(storage), DEFAULT_APPEARANCE);
});

test("the lists hold exactly the spec's ids", () => {
  assert.deepEqual(
    LOOKS.map((l) => l.id),
    ["glass", "studio", "vinyl", "neon", "future", "dj", "material", "konosuba", "bluearchive"],
  );
  assert.deepEqual(
    ACCENTS.map((a) => a.id),
    ["own", "rose", "red", "orange", "amber", "lime", "green", "teal", "sky", "blue", "violet"],
  );
});

test("pictureSlot names the picture a look and character show", () => {
  assert.equal(pictureSlot("bluearchive", "aqua"), "bluearchive");
  assert.equal(pictureSlot("konosuba", "aqua"), "aqua");
  assert.equal(pictureSlot("material", "megumin"), null);
});

test("Dusk is gone: Material Grey is the default and takes Dusk's place", () => {
  assert.equal(DEFAULT_APPEARANCE.look, "material");
  assert.equal(normalizeAppearance({ look: "dusk" }).look, "material");
  assert.equal(normalizeAppearance({ look: "sunset" }).look, "material");
});

test("normalizeAppearance moves Japanese Anime to Konosuba and fills the character", () => {
  assert.deepEqual(normalizeAppearance({ colorMode: "dark", accent: "own", look: "anime" }),
    { colorMode: "dark", accent: "own", look: "konosuba", character: "megumin" });
  assert.equal(normalizeAppearance({ look: "konosuba", character: "aqua" }).character, "aqua");
  assert.equal(normalizeAppearance({ look: "konosuba", character: "bard" }).character, "megumin");
});
