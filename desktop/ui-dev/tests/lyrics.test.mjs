// The big-video strip: the line being sung and the one waiting.
// Run: node --test "desktop/ui-dev/tests/*.test.mjs"
import assert from "node:assert/strict";
import { test } from "node:test";

import { stripLines } from "../../ui/js/lyrics.js";

const lines = [
  { atMs: 1000, text: "first" },
  { atMs: 4000, text: "" },
  { atMs: 8000, text: "last" },
];

test("before the first line only the next one waits", () => {
  assert.deepEqual(stripLines(lines, -1), { now: "", next: "first" });
});

test("mid-song: the sung line and the next (a gap shows as …)", () => {
  assert.deepEqual(stripLines(lines, 0), { now: "first", next: "…" });
  assert.deepEqual(stripLines(lines, 1), { now: "…", next: "last" });
});

test("on the last line nothing waits", () => {
  assert.deepEqual(stripLines(lines, 2), { now: "last", next: "" });
});

test("no synced lines: an empty strip", () => {
  assert.deepEqual(stripLines([], -1), { now: "", next: "" });
});
