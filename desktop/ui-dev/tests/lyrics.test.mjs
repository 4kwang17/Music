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
