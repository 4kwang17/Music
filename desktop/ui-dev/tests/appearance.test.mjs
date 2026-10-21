import { test } from "node:test";
import assert from "node:assert/strict";

import {
  ACCENTS,
  DEFAULT_APPEARANCE,
  LOOKS,
  cacheAppearance,
  normalizeAppearance,
  readCachedAppearance,
  showsLobby,
} from "../../ui/js/appearance.js";

test("normalizeAppearance keeps known ids and replaces the rest", () => {
  assert.deepEqual(normalizeAppearance({ colorMode: "dark", accent: "teal", look: "dj" }), {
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
  assert.deepEqual(readCachedAppearance(storage), { colorMode: "light", accent: "rose", look: "vinyl" });
  memory.set("music-player.appearance", "{not json");
  assert.deepEqual(readCachedAppearance(storage), DEFAULT_APPEARANCE);
});

test("the lists hold exactly the spec's ids", () => {
  assert.deepEqual(
    LOOKS.map((l) => l.id),
    ["dusk", "glass", "studio", "vinyl", "neon", "future", "dj", "material", "anime", "bluearchive"],
  );
  assert.deepEqual(
    ACCENTS.map((a) => a.id),
    ["own", "rose", "red", "orange", "amber", "lime", "green", "teal", "sky", "blue", "violet"],
  );
});

test("showsLobby is only for Blue Archive with an image", () => {
  assert.equal(showsLobby("bluearchive", true), true);
  assert.equal(showsLobby("bluearchive", false), false);
  assert.equal(showsLobby("dusk", true), false);
});
