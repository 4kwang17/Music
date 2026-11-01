import { test } from "node:test";
import assert from "node:assert/strict";

import { showsWords } from "../../ui/js/lyrics.js";
import { createMpvVideo, seekLead, seekTarget, shouldPlay, shownTab, showsVideoFilter, videosPlay } from "../../ui/js/video.js";

test("the video is nudged only when it drifts more than half a second", () => {
  assert.equal(seekTarget(10, 10400, false), null);
  assert.equal(seekTarget(10, 9600, false), null);
  assert.equal(seekTarget(10, 10600, false), 10.6);
  assert.equal(seekTarget(10, 9400, false), 9.4);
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

test("a seek aims ahead of the song by how long the last one took", () => {
  assert.equal(seekTarget(10, 30000, false, 0, Infinity, 0.5), 30.5);
  // Close enough: no seek, whatever the lead.
  assert.equal(seekTarget(30, 30000, false, 0, Infinity, 0.5), null);
  // Never past the video's end.
  assert.equal(seekTarget(10, 30000, false, 0, 30.2, 0.5), 30.2);
  assert.equal(seekLead(400), 0.4);
  assert.equal(seekLead(60000), 5);
});

test("a 4K seek landing behind the song isn't sent off again while it settles", () => {
  // It took 0.7 s, so it landed 0.7 s behind: more than a playing video may drift.
  assert.equal(seekTarget(30, 30700, false), 30.7);
  assert.equal(seekTarget(30, 30700, true), null);
  // A jump in the song still moves it.
  assert.equal(seekTarget(30, 60000, true), 60);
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

test("with video features off, the YouTube tab gives way to Songs and other tabs stay", () => {
  assert.equal(shownTab("youtube", false), "songs");
  assert.equal(shownTab("youtube", true), "youtube");
  assert.equal(shownTab("albums", false), "albums");
  assert.equal(shownTab("albums", true), "albums");
});

test("with video features off, no video plays whatever Show videos says", () => {
  assert.equal(videosPlay(true, true), true);
  assert.equal(videosPlay(true, false), false);
  assert.equal(videosPlay(false, true), false);
  assert.equal(videosPlay(false, false), false);
});

test("with video features off, the video filter is hidden even when songs have videos", () => {
  assert.equal(showsVideoFilter([{ hasVideo: true }], true), true);
  assert.equal(showsVideoFilter([{ hasVideo: false }], true), false);
  assert.equal(showsVideoFilter([{ hasVideo: true }], false), false);
});

function mpvCalls() {
  const calls = [];
  return { calls, video: createMpvVideo((command, args) => calls.push([command, args])) };
}

test("the mpv window follows a song with a video", () => {
  const { calls, video } = mpvCalls();
  video.show({ id: 7, hasVideo: true }, true, true);
  video.position(1500, true);
  assert.deepEqual(calls.at(-1), ["mpv_video", { id: 7, playing: true, positionMs: 1500 }]);
});

test("the mpv window hears about a pause", () => {
  const { calls, video } = mpvCalls();
  video.show({ id: 7, hasVideo: true }, true, true);
  video.position(1500, false);
  assert.deepEqual(calls.at(-1), ["mpv_video", { id: 7, playing: false, positionMs: 1500 }]);
});

test("a song without a video closes the mpv window once", () => {
  const { calls, video } = mpvCalls();
  video.show({ id: 7, hasVideo: true }, true, true);
  calls.length = 0;
  video.show({ id: 8, hasVideo: false }, true, true);
  video.show({ id: 8, hasVideo: false }, true, true);
  video.position(2000, true);
  assert.deepEqual(calls, [["mpv_video", { id: null, playing: true, positionMs: 0 }]]);
});

test("nothing is sent while no video has played", () => {
  const { calls, video } = mpvCalls();
  video.show({ id: 8, hasVideo: false }, true, true);
  video.position(2000, true);
  assert.deepEqual(calls, []);
});

test("Show videos off closes the mpv window", () => {
  const { calls, video } = mpvCalls();
  video.show({ id: 7, hasVideo: true }, true, true);
  video.show({ id: 7, hasVideo: true }, true, false);
  assert.equal(calls.at(-1)[1].id, null);
});

test("a system asking for less motion gets no mpv window", () => {
  globalThis.matchMedia = () => ({ matches: true });
  try {
    const { calls, video } = mpvCalls();
    video.show({ id: 7, hasVideo: true }, true, true);
    video.position(1500, true);
    assert.deepEqual(calls, []);
  } finally {
    delete globalThis.matchMedia;
  }
});
