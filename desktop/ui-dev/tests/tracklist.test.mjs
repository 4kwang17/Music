// The track list's layout arithmetic, for any row height.
// Run: node --test "desktop/ui-dev/tests/*.test.mjs"
import assert from "node:assert/strict";
import { test } from "node:test";

import { keepTopRow, laneLength, passesVideoFilter, rowNumbers, rowRange, scrollToShow } from "../../ui/js/tracklist.js";

test("the video filter keeps every song, those with a video, or those without one", () => {
  const withVideo = { hasVideo: true };
  const without = { hasVideo: false };
  const unknown = {};
  assert.deepEqual([withVideo, without, unknown].map((t) => passesVideoFilter(t, "all")), [true, true, true]);
  assert.deepEqual([withVideo, without, unknown].map((t) => passesVideoFilter(t, "with")), [true, false, false]);
  assert.deepEqual([withVideo, without, unknown].map((t) => passesVideoFilter(t, "without")), [false, true, true]);
});

test("rowRange draws the rows in view plus overscan, for any row height", () => {
  assert.deepEqual(rowRange(0, 320, 345, 32, 6), { first: 0, last: 16 });
  assert.deepEqual(rowRange(720, 360, 345, 72, 6), { first: 4, last: 21 });
  assert.deepEqual(rowRange(24000, 360, 345, 72, 6), { first: 327, last: 345 });
});

test("scrollToShow scrolls just enough to show a row", () => {
  assert.equal(scrollToShow(10, 72, 0, 360), 432); // 10*72 + 72 - 360
  assert.equal(scrollToShow(2, 72, 500, 360), 144);
  assert.equal(scrollToShow(5, 72, 300, 360), 300); // already visible
});

test("keepTopRow keeps the first visible row when the height changes", () => {
  assert.equal(keepTopRow(3200, 32, 72), 7200);
  assert.equal(keepTopRow(7250, 72, 32), 3200);
});

test("rowNumbers gives the place in the list, the jukebox number and the track number", () => {
  assert.deepEqual(rowNumbers(0, { trackNo: 3 }), { n: 1, sel: 100, no: "3" });
  assert.deepEqual(rowNumbers(12, { trackNo: null }), { n: 13, sel: 112, no: "" });
});

test("laneLength is the song's share of ten minutes", () => {
  assert.equal(laneLength(null), 0);
  assert.equal(laneLength(undefined), 0);
  assert.equal(laneLength(0), 0);
  assert.equal(laneLength(-5), 0);
  assert.equal(laneLength(300000), 0.5);
  assert.equal(laneLength(600000), 1);
  assert.equal(laneLength(1500000), 1);
});
