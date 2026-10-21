import { test } from "node:test";
import assert from "node:assert/strict";

import { seekTarget } from "../../ui/js/video.js";

test("the video is nudged only when it drifts more than a quarter second", () => {
  assert.equal(seekTarget(10, 10200, true), null);
  assert.equal(seekTarget(10, 9800, true), null);
  assert.equal(seekTarget(10, 10300, true), 10.3);
  assert.equal(seekTarget(10, 9600, true), 9.6);
  // Paused: it still follows a seek.
  assert.equal(seekTarget(0, 95000, false), 95);
  assert.equal(seekTarget(95, 95000, false), null);
});
