import { test } from "node:test";
import assert from "node:assert/strict";

import { partText, resultState, timeLeft } from "../../ui/js/youtube.js";

const found = (id) => ({ id, title: "T", channel: "C", durationS: 200, thumbnail: null });
const job = (videoId, status) => ({ id: `j-${videoId}`, videoId, status });

test("a result offers Download, or says where the video stands", () => {
  const library = new Set(["inlibrary00"]);
  const jobs = [job("queued00000", "queued"), job("running0000", "running"), job("failed00000", "failed"), job("done0000000", "done")];
  assert.equal(resultState(found("fresh000000"), library, jobs), "download");
  assert.equal(resultState(found("inlibrary00"), library, jobs), "in-library");
  assert.equal(resultState(found("queued00000"), library, jobs), "queued");
  assert.equal(resultState(found("running0000"), library, jobs), "downloading");
  // A failed one can be downloaded again (Try again); a finished one is in the library.
  assert.equal(resultState(found("failed00000"), library, jobs), "download");
  assert.equal(resultState(found("done0000000"), library, jobs), "in-library");
});

test("a stream's line says how far it is", () => {
  assert.equal(partText({ state: "waiting", downloaded: 0, total: null }), "Queued");
  assert.equal(partText({ state: "downloading", downloaded: 38_000_000, total: 62_000_000 }), "61% · 38 MB of 62 MB");
  assert.equal(partText({ state: "downloading", downloaded: 3_400_000, total: null }), "3 MB");
  assert.equal(partText({ state: "downloading", downloaded: 0, total: null }), "Starting…");
  assert.equal(partText({ state: "done", downloaded: 5, total: 5 }), "✓");
  assert.equal(partText({ state: "failed", downloaded: 0, total: null }), "—");
});

test("time left reads as minutes and seconds", () => {
  assert.equal(timeLeft(12), "0:12");
  assert.equal(timeLeft(65), "1:05");
  assert.equal(timeLeft(3900), "1:05:00");
  assert.equal(timeLeft(null), "");
  assert.equal(timeLeft(undefined), "");
});
