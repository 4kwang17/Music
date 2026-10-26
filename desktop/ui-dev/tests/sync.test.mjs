// Tap to sync: lines, taps and the LRC they make.
// Run: node --test "desktop/ui-dev/tests/*.test.mjs"
import assert from "node:assert/strict";
import { test } from "node:test";

import { createSync, formatStamp, fromLyrics, fromText } from "../../ui/js/sync.js";

const times = (s) => s.lines().map((l) => l.atMs);

test("fromText drops blank lines and tags, keeps times", () => {
  const lines = fromText("[ar:Yorushika]\n[00:05.00]One\n\n  Two  \n[01:02.50]Three\n");
  assert.deepEqual(lines, [
    { text: "One", atMs: 5000 },
    { text: "Two", atMs: null },
    { text: "Three", atMs: 62500 },
  ]);
});

test("fromLyrics keeps synced times and order", () => {
  const dto = {
    state: "synced",
    lines: [
      { atMs: 1000, text: "a" },
      { atMs: 1000, text: "b" },
      { atMs: 3000, text: "" },
    ],
    text: "",
  };
  assert.deepEqual(fromLyrics(dto), [
    { text: "a", atMs: 1000 },
    { text: "b", atMs: 1000 },
  ]);
  assert.deepEqual(fromLyrics({ state: "plain", lines: [], text: "x\n\ny" }), [
    { text: "x", atMs: null },
    { text: "y", atMs: null },
  ]);
  assert.deepEqual(fromLyrics({ state: "none", lines: [], text: "" }), []);
});

test("taps time the next line in order", () => {
  const s = createSync(fromText("a\nb\nc"));
  assert.equal(s.next(), 0);
  assert.equal(s.startMs(), 0);
  s.tap(1000);
  s.tap(4000);
  assert.equal(s.next(), 2);
  assert.equal(s.complete(), false);
  s.tap(9000);
  assert.equal(s.complete(), true);
  s.tap(12000); // after the last line: nothing
  assert.deepEqual(times(s), [1000, 4000, 9000]);
});

test("undo clears the line before next; at the start it does nothing", () => {
  const s = createSync(fromText("a\nb"));
  s.undo();
  assert.equal(s.next(), 0);
  s.tap(1000);
  s.undo();
  assert.equal(s.next(), 0);
  assert.equal(s.lines()[0].atMs, null);
});

test("retapFrom keeps later times until they are tapped again", () => {
  const s = createSync(fromText("[00:01.00]a\n[00:05.00]b\n[00:09.00]c"));
  assert.equal(s.next(), 0, "all timed: next is the first line");
  s.retapFrom(1);
  assert.equal(s.next(), 1);
  assert.equal(s.startMs(), 0, "3 s before 0:01 is clamped to 0");
  assert.deepEqual(times(s), [1000, 5000, 9000]);
  s.tap(6000);
  assert.deepEqual(times(s), [1000, 6000, 9000]);
  assert.equal(s.next(), 2);
  assert.equal(s.startMs(), 3000);
});

test("a backwards tap clears later earlier lines", () => {
  const s = createSync(fromText("[00:01.00]a\n[00:05.00]b\n[00:09.00]c\n[00:20.00]d"));
  s.retapFrom(1);
  s.tap(12000); // later than c's 9 s: c loses its time, d keeps 20 s
  assert.deepEqual(times(s), [1000, 12000, null, 20000]);
  assert.equal(s.complete(), false);
  assert.equal(s.next(), 2);
});

test("lrc formats minutes and hundredths", () => {
  const s = createSync([
    { text: "a", atMs: 5004 },
    { text: "b", atMs: 61 * 60000 },
  ]);
  assert.equal(s.lrc(), "[00:05.00]a\n[61:00.00]b");
  assert.equal(formatStamp(42150), "0:42.15");
  assert.equal(formatStamp(5005), "0:05.01");
});

test("startMs opens a text with some times at the first untimed line", () => {
  const s = createSync(fromText("[00:10.00]a\nb\nc"));
  assert.equal(s.next(), 1);
  assert.equal(s.startMs(), 7000);
});

test("a tap earlier than a line above clears it, so times never go backwards", () => {
  const s = createSync(fromText("[00:10.00]a\n[00:20.00]b\n[00:30.00]c\n[00:40.00]d"));
  s.retapFrom(2);
  s.tap(18000); // the song starts 3 s before b's 20 s: c lands before b
  assert.deepEqual(times(s), [10000, null, 18000, 40000]);
  assert.equal(s.complete(), false);
});

test("fromText drops section headers, reads colon stamps and applies the offset", () => {
  const lines = fromText("[Verse 1]\n[offset:+500]\n[00:05:00]a\n[Chorus]\n[00:10.5]b\n(echo)");
  assert.deepEqual(lines, [
    { text: "a", atMs: 4500 },
    { text: "b", atMs: 10000 },
    { text: "(echo)", atMs: null },
  ]);
});

test("fill times every line at once, and re-tapping still works", () => {
  const sync = createSync(fromText("One\nTwo\nThree"));
  sync.fill([1000, 4000, 8000]);
  assert.deepEqual(times(sync), [1000, 4000, 8000]);
  assert.equal(sync.complete(), true);
  assert.equal(sync.next(), 3, "nothing left to tap");
  sync.retapFrom(1);
  sync.tap(5000);
  assert.deepEqual(times(sync), [1000, 5000, 8000]);
});
