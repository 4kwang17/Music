// The UI has to load in the WebKit of macOS 11 (Safari 14), the oldest
// system the app supports.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";

const js = new URL("../../ui/js/", import.meta.url);

test("no module awaits at the top level (WebKit 15 and later only)", () => {
  for (const name of readdirSync(js).filter((n) => n.endsWith(".js"))) {
    const source = readFileSync(new URL(name, js), "utf8");
    // Top-level statements start in the first column; function bodies are indented.
    assert.doesNotMatch(source, /^(?=\S).*\bawait\b/m, name);
  }
});
