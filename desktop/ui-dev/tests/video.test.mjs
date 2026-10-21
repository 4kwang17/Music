import { test } from "node:test";
import assert from "node:assert/strict";

import { showsWords } from "../../ui/js/lyrics.js";
import { seekTarget } from "../../ui/js/video.js";

test("the video is nudged only when it drifts more than a quarter second", () => {
  assert.equal(seekTarget(10, 10200, false), null);
  assert.equal(seekTarget(10, 9800, false), null);
  assert.equal(seekTarget(10, 10300, false), 10.3);
  assert.equal(seekTarget(10, 9600, false), 9.6);
  assert.equal(seekTarget(0, 95000, false), 95);
  assert.equal(seekTarget(95, 95000, false), null);
});

test("a video still seeking isn't sent elsewhere unless the song jumped", () => {
  // A slow 4K seek: the song moves on 0.6 s meanwhile; seeking again would restart it.
  assert.equal(seekTarget(10, 10600, true), null);
  assert.equal(seekTarget(10, 11900, true), null);
  // A seek in the song while the video seeks: follow it.
  assert.equal(seekTarget(10, 30000, true), 30);
});

test("the full view gives a video the whole stage only when there are no words", () => {
  for (const state of ["synced", "plain"]) assert.equal(showsWords(state), true, state);
  for (const state of ["none", "loading", "instrumental", "unreachable", "off", "nothing", undefined]) {
    assert.equal(showsWords(state), false, String(state));
  }
});
