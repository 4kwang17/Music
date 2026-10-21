// Spinning covers: how fast they turn while speeding up or slowing down.
// Run: node --test "desktop/ui-dev/tests/*.test.mjs"
import assert from "node:assert/strict";
import { test } from "node:test";

import { spinRate } from "../../ui/js/spin.js";

test("spinRate eases from one speed to another and holds at the ends", () => {
  assert.equal(spinRate(0, 800, 0, 1), 0);
  assert.equal(spinRate(400, 800, 0, 1), 0.5);
  assert.equal(spinRate(200, 800, 0, 1), 0.15625);
  assert.equal(spinRate(2000, 800, 0, 1), 1);
  assert.equal(spinRate(-5, 800, 0, 1), 0);
  assert.equal(spinRate(800, 800, 1, 0), 0);
});

test("spinRate starts from the current speed when reversed mid-ramp", () => {
  assert.equal(spinRate(0, 800, 0.4, 0), 0.4);
  assert.ok(spinRate(400, 800, 0.4, 0) < 0.4);
});
