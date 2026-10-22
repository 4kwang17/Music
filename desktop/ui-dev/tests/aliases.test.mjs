// Aliases: other-language names for display, merging and search.
// Run: node --test "desktop/ui-dev/tests/*.test.mjs"
import assert from "node:assert/strict";
import { test } from "node:test";

import {
  aliasesText,
  applyAliasEdits,
  songAliasLines,
  aliasWords,
  createAliasIndex,
  creditKey,
  dialogProblems,
  findName,
  rowMatches,
  mergeKey,
  resolveLanguage,
  scriptColumn,
  shownCredit,
  shownName,
  shownTrack,
  validate,
} from "../../ui/js/aliases.js";
import { creditParts } from "../../ui/js/groups.js";

const index = createAliasIndex([
  { en: "Hatsune Miku", kr: "하츠네 미쿠", jp: "初音ミク" },
  { en: "Ui", kr: null, jp: "雨衣" },
  { en: "Forget it", kr: "잊어주세요", jp: "忘れてください" },
]);

test("creditParts keeps each artist with the separator before it", () => {
  assert.deepEqual(creditParts("Tak, Hatsune Miku & Ui"), [
    { name: "Tak", sep: "" },
    { name: "Hatsune Miku", sep: ", " },
    { name: "Ui", sep: " & " },
  ]);
  assert.deepEqual(creditParts("Science (feat. Teto)"), [{ name: "Science (feat. Teto)", sep: "" }]);
});

test("shown names follow the language and fall back to the tag", () => {
  assert.equal(shownName(index, "初音ミク", "kr"), "하츠네 미쿠");
  assert.equal(shownName(index, "hatsune miku", "jp"), "初音ミク");
  assert.equal(shownName(index, "雨衣", "kr"), "雨衣");
  assert.equal(shownName(index, "Someone", "kr"), "Someone");
  assert.equal(shownName(index, null, "kr"), null);
});

test("credits show as a comma-separated list, in order", () => {
  assert.equal(shownCredit(index, "Tak, Hatsune Miku & Ui", "jp"), "Tak, 初音ミク, 雨衣");
  assert.equal(shownCredit(index, "Marlow & Finch", "en"), "Marlow, Finch");
  assert.equal(shownCredit(index, "Tak feat. Ui", "en"), "Tak, Ui");
  assert.equal(shownCredit(index, "Tak ft. Ui featuring Hatsune Miku", "kr"), "Tak, Ui, 하츠네 미쿠");
  assert.equal(shownCredit(index, "Simon & Garfunkel (Live & Loud)", "en"), "Simon, Garfunkel (Live & Loud)");
  assert.equal(shownCredit(index, "Science (feat. Hatsune Miku)", "kr"), "Science (feat. Hatsune Miku)");
});

test("titles are not replaced inside", () => {
  assert.equal(shownName(index, "LEMON MELON COOKIE feat. Hatsune Miku", "kr"), "LEMON MELON COOKIE feat. Hatsune Miku");
});

test("spellings in one row share a merge key", () => {
  assert.equal(mergeKey(index, "初音ミク"), mergeKey(index, "HATSUNE MIKU"));
  assert.equal(mergeKey(index, "Tak"), "tak");
  assert.equal(creditKey(index, "Tak, 初音ミク"), creditKey(index, "tak, Hatsune Miku"));
  assert.notEqual(creditKey(index, "Tak, 初音ミク"), creditKey(index, "Tak"));
});

test("search words come from names that appear anywhere, latin ones as whole words", () => {
  const words = aliasWords(index, ["LEMON MELON COOKIE (feat. Hatsune Miku)"]);
  assert.ok(words.includes("하츠네 미쿠") && words.includes("初音ミク"), words.join());
  assert.ok(aliasWords(index, ["お返事まだカナ 雨衣"]).includes("Ui"));
});

test("latin names match only as whole words", () => {
  assert.deepEqual(aliasWords(index, ["Quiet Rain"]), []);
  assert.ok(aliasWords(index, ["Still Waiting (feat. Ui)"]).includes("雨衣"));
});

test("an NFD name matches a composed alias", () => {
  assert.equal(shownName(index, "하츠네 미쿠".normalize("NFD"), "en"), "Hatsune Miku");
});

test("shownTrack keeps the tags and adds search words", () => {
  const song = { id: 1, title: "忘れてください", artist: "Yorushika", album: null, albumArtist: null, genre: "J-Pop" };
  const shown = shownTrack(index, "kr", song);
  assert.equal(shown.title, "잊어주세요");
  assert.equal(shown.artist, "Yorushika");
  assert.deepEqual(shown.tags, { title: "忘れてください", artist: "Yorushika", album: null, albumArtist: null, genre: "J-Pop" });
  assert.ok(shown.aliasTerms.includes("Forget it"), shown.aliasTerms);
  assert.equal(shown.id, 1);
});

test("validate flags one-name rows and repeated names", () => {
  const problems = validate([
    { en: "A", kr: null, jp: null },
    { en: "Hatsune Miku", kr: "x" },
    { en: "B", kr: "hatsune miku" },
    { en: "", kr: "", jp: "" },
  ]);
  assert.deepEqual(
    [...problems],
    [
      [0, "Add at least two names"],
      [2, "hatsune miku is already in another alias"],
    ],
  );
});

test("resolveLanguage takes the setting, or Windows' language for system", () => {
  assert.equal(resolveLanguage("system", ["ko-KR", "en"]), "kr");
  assert.equal(resolveLanguage("system", ["ja"]), "jp");
  assert.equal(resolveLanguage("system", ["fr"]), "en");
  assert.equal(resolveLanguage("system", []), "en");
  assert.equal(resolveLanguage("jp", ["ko"]), "jp");
});

test("scriptColumn picks the column a name's script suggests", () => {
  assert.equal(scriptColumn("하츠네"), "kr");
  assert.equal(scriptColumn("初音ミク"), "jp");
  assert.equal(scriptColumn("ひらがな"), "jp");
  assert.equal(scriptColumn("Miku"), "en");
});

test("aliasesText counts the aliases for Settings", () => {
  assert.equal(aliasesText(0), "No aliases yet. Add other-language names so search finds them.");
  assert.equal(aliasesText(1), "1 alias. Search finds a name in any of its languages.");
  assert.equal(aliasesText(12), "12 aliases. Search finds a name in any of its languages.");
});

test("findName finds the row and column holding a name, whatever its case or form", () => {
  const rows = [{ en: "Ui", kr: null, jp: "雨衣" }, { en: "Hatsune Miku", kr: "하츠네 미쿠", jp: "初音ミク" }];
  assert.deepEqual(findName(rows, "HATSUNE MIKU"), { row: 1, lang: "en" });
  assert.deepEqual(findName(rows, "하츠네 미쿠".normalize("NFD")), { row: 1, lang: "kr" });
  assert.equal(findName(rows, "Tak"), null);
});

test("rowMatches filters the dialog's rows by any of their names", () => {
  const row = { en: "Hatsune Miku", kr: "하츠네 미쿠", jp: "初音ミク" };
  assert.ok(rowMatches(row, ""));
  assert.ok(rowMatches(row, "miku"));
  assert.ok(rowMatches(row, "하츠네"));
  assert.ok(!rowMatches(row, "teto"));
});

test("in the dialog, a row just added is the one flagged for a name a saved row has", () => {
  const saved = { alias: { en: "Hatsune Miku", kr: null, jp: "初音ミク" }, fresh: false };
  const added = { alias: { en: "Miku", kr: null, jp: "初音ミク" }, fresh: true };
  // New rows show on top.
  assert.deepEqual(dialogProblems([added, saved]), ["初音ミク is already in another alias", undefined]);
  const second = { alias: { en: "Miku2", kr: null, jp: "初音ミク" }, fresh: true };
  assert.deepEqual(dialogProblems([second, added, saved]), [
    "初音ミク is already in another alias",
    "初音ミク is already in another alias",
    undefined,
  ]);
});

test("merge keys don't depend on the rows' order", () => {
  const a = createAliasIndex([{ en: "Hatsune Miku", jp: "初音ミク" }, { en: "Kasane Teto", jp: "重音テト" }]);
  const b = createAliasIndex([{ en: "Kasane Teto", jp: "重音テト" }, { en: "Hatsune Miku", jp: "初音ミク" }]);
  assert.equal(mergeKey(a, "初音ミク"), mergeKey(b, "Hatsune Miku"));
  assert.notEqual(mergeKey(a, "初音ミク"), mergeKey(b, "重音テト"));
});

test("a song's alias lines: title, each credited artist, album, genre, each name and alias once", () => {
  const rows = [{ en: "Hatsune Miku", kr: "하츠네 미쿠", jp: "初音ミク" }];
  const lines = songAliasLines(rows, {
    title: "忘れてください",
    artist: "Tak feat. Hatsune Miku & 初音ミク",
    album: null,
    genre: "J-Pop",
  });
  assert.deepEqual(
    lines.map((l) => [l.label, l.name, l.alias]),
    [
      ["Title", "忘れてください", { en: null, kr: null, jp: "忘れてください" }],
      ["Artist", "Tak", { en: "Tak", kr: null, jp: null }],
      ["Artist", "Hatsune Miku", { en: "Hatsune Miku", kr: "하츠네 미쿠", jp: "初音ミク" }],
      ["Genre", "J-Pop", { en: "J-Pop", kr: null, jp: null }],
    ],
  );
});

test("alias edits from Edit song replace, add or remove rows; one-name lines aren't aliases", () => {
  const rows = [{ en: "Hatsune Miku", kr: "하츠네 미쿠", jp: "初音ミク" }, { en: "Ui", kr: null, jp: "雨衣" }];
  const { rows: next, problems } = applyAliasEdits(rows, [
    { name: "Hatsune Miku", alias: { en: "Hatsune Miku", kr: "하츠네미쿠", jp: "初音ミク" } }, // changed
    { name: "Ui", alias: { en: "Ui", kr: null, jp: "" } }, // emptied to one name: no alias
    { name: "Tak", alias: { en: "Tak", kr: "탁", jp: null } }, // new
    { name: "J-Pop", alias: { en: "J-Pop", kr: null, jp: null } }, // one name: nothing
  ]);
  assert.deepEqual(next, [
    { en: "Hatsune Miku", kr: "하츠네미쿠", jp: "初音ミク" },
    { en: "Tak", kr: "탁", jp: null },
  ]);
  assert.deepEqual(problems, [undefined, undefined, undefined, undefined]);
});

test("an alias edit using a name another alias has is refused on its line", () => {
  const rows = [{ en: "Hatsune Miku", kr: "하츠네 미쿠", jp: "初音ミク" }];
  const { problems } = applyAliasEdits(rows, [{ name: "Miku", alias: { en: "Miku", kr: null, jp: "初音ミク" } }]);
  assert.deepEqual(problems, ["初音ミク is already in another alias"]);
});
