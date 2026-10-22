import { test } from "node:test";
import assert from "node:assert/strict";

import { showsWords } from "../../ui/js/lyrics.js";
import { seekTarget, shouldPlay } from "../../ui/js/video.js";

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

test("a matched video follows the song shifted by its offset, kept inside the video", () => {
  // The video starts 3.1 s earlier than the song.
  assert.equal(seekTarget(0, 10000, false, 3100), 13.1);
  assert.equal(seekTarget(13.1, 10000, false, 3100), null);
  // The video starts 3 s later: before then it waits on its first frame.
  assert.equal(seekTarget(5, 1000, false, -3000), 0);
  assert.equal(seekTarget(0, 1000, false, -3000), null);
  // Past the video's end it rests on its last frame.
  assert.equal(seekTarget(10, 100000, false, 0, 60), 60);
  assert.equal(seekTarget(60, 100000, false, 0, 60), null);
});

test("a video plays only inside its own length: before its start it waits, past its end it rests", () => {
  assert.equal(shouldPlay(true, 5000, 0, 60), true);
  assert.equal(shouldPlay(false, 5000, 0, 60), false);
  // Starts 3 s after the song.
  assert.equal(shouldPlay(true, 1000, -3000, 60), false);
  assert.equal(shouldPlay(true, 4000, -3000, 60), true);
  // The song outlasts the video (60 s): it rests on its last frame, not replayed.
  assert.equal(shouldPlay(true, 70000, 0, 60), false);
  assert.equal(shouldPlay(true, 58000, 3100, 60), false);
  // Length not known yet.
  assert.equal(shouldPlay(true, 70000, 0, Infinity), true);
});

test("the full view gives a video the whole stage only when there are no words", () => {
  for (const state of ["synced", "plain"]) assert.equal(showsWords(state), true, state);
  for (const state of ["none", "loading", "instrumental", "unreachable", "off", "nothing", undefined]) {
    assert.equal(showsWords(state), false, String(state));
  }
});
