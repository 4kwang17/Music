// The full lyrics view: whether there are words to show beside the cover.
// Run: node --test "desktop/ui-dev/tests/*.test.mjs"
import assert from "node:assert/strict";
import { test } from "node:test";

import { showsWords } from "../../ui/js/lyrics.js";

test("only synced or plain lyrics have words to show", () => {
  for (const state of ["synced", "plain"]) assert.equal(showsWords(state), true, state);
  for (const state of ["none", "loading", "instrumental", "unreachable", "off", "nothing", undefined]) {
    assert.equal(showsWords(state), false, String(state));
  }
});

// The view's background: the cover blurred once into a small image (soften),
// and the zoom it grows out of the playing cover with (sheetFrames).
import { sheetFrames, soften } from "../../ui/js/lyrics.js";

const pixels = (...rgb) => new Uint8ClampedArray(rgb.flatMap(([r, g, b]) => [r, g, b, 255]));

test("soften keeps grey grey and makes colour stronger", () => {
  const grey = pixels([128, 128, 128]);
  soften(grey, 1, 1);
  assert.deepEqual([...grey], [128, 128, 128, 255]);
  const red = pixels([200, 100, 100]);
  soften(red, 1, 1);
  assert.equal(red[0], 255);
  assert.ok(red[1] < 100 && red[1] === red[2], `${[...red]}`);
});

test("soften spreads a bright dot to its neighbours", () => {
  const dot = pixels(...Array.from({ length: 25 }, (_, i) => (i === 12 ? [255, 255, 255] : [0, 0, 0])));
  soften(dot, 5, 5);
  const at = (x, y) => dot[(y * 5 + x) * 4];
  assert.ok(at(2, 2) < 255, `centre ${at(2, 2)}`);
  assert.ok(at(1, 2) > 0 && at(2, 1) > 0, "the neighbours lit");
  for (let i = 3; i < dot.length; i += 4) assert.equal(dot[i], 255, "alpha untouched");
});

test("sheetFrames zoom from the cover, just inside its rounded corners, to the view", () => {
  const [small, large] = sheetFrames({ left: 100, top: 600, width: 64, height: 64 }, { left: 0, top: 0, width: 1280, height: 720 }, 4);
  assert.equal(small.transformOrigin, "0 0");
  const [, x, y, sx, sy] = small.transform.match(/translate\(([\d.]+)px, ([\d.]+)px\) scale\(([\d.]+), ([\d.]+)\)/).map(Number);
  assert.deepEqual([x, y], [104, 604]);
  assert.ok(Math.abs(sx - 56 / 1280) < 1e-9 && Math.abs(sy - 56 / 720) < 1e-9, small.transform);
  assert.deepEqual(large, { transformOrigin: "0 0", transform: "none" });
});

test("sheetFrames without a place to grow from scale up around the middle", () => {
  assert.deepEqual(sheetFrames(null, { left: 0, top: 0, width: 800, height: 600 }), [
    { transformOrigin: "50% 50%", transform: "scale(0.8)" },
    { transformOrigin: "50% 50%", transform: "none" },
  ]);
});
