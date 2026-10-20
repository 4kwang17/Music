import { test } from "node:test";
import assert from "node:assert/strict";

import { problemLines, savedMessage } from "../../ui/js/editor.js";

test("savedMessage counts the songs", () => {
  assert.equal(savedMessage(1), "Saved 1 song");
  assert.equal(savedMessage(1200), `Saved ${(1200).toLocaleString()} songs`);
});

test("problemLines lists every song that couldn't be saved, with why", () => {
  const failed = [
    { file: "Sub\\a.mp3", error: "Couldn't save tags: Access is denied. (os error 5)" },
    { file: "b.flac", error: "Couldn't read tags: unknown format" },
  ];
  assert.deepEqual(problemLines({ updated: 3, failed }), [
    "Saved 3 songs. Couldn't save 2:",
    "Sub\\a.mp3: Couldn't save tags: Access is denied. (os error 5)",
    "b.flac: Couldn't read tags: unknown format",
  ]);
  assert.deepEqual(problemLines({ updated: 0, failed: failed.slice(0, 1) }), [
    "Couldn't save the song:",
    "Sub\\a.mp3: Couldn't save tags: Access is denied. (os error 5)",
  ]);
  assert.equal(problemLines({ updated: 0, failed })[0], "Couldn't save any of the 2 songs:");
});
