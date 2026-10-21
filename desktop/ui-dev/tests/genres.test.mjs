// Find genres: which lookups to make, and which edits to save.
// Run: node --test "desktop/ui-dev/tests/*.test.mjs"
import assert from "node:assert/strict";
import { test } from "node:test";

import { genreEdits, genreLookups, saveFailure } from "../../ui/js/genres.js";

/** A track as the backend sends it, with defaults for the fields a test doesn't care about. */
const track = (id, fields = {}) => ({
  id,
  title: `T${id}`,
  artist: null,
  album: null,
  albumArtist: null,
  trackNo: null,
  discNo: null,
  durationMs: 1000,
  genre: null,
  file: `${id}.mp3`,
  folder: "",
  ...fields,
});

test("genreLookups groups songs without a genre by album and album artist", () => {
  const lookups = genreLookups([
    track(1, { album: "Elma", artist: "Yorushika" }),
    track(2, { album: "Elma", artist: "Yorushika", genre: "  " }),
    track(3, { album: "Elma", artist: "Yorushika", genre: "Rock" }),
    track(4, { album: "Magic Lantern", artist: "n-buna", albumArtist: "Yorushika" }),
  ]);
  assert.deepEqual(
    lookups.map((l) => [l.label, l.artist, l.trackIds]),
    [
      ["Elma", "Yorushika", [1, 2]],
      ["Magic Lantern", "Yorushika", [4]],
    ],
  );
  assert.deepEqual(lookups[0].query, { artist: "Yorushika", artists: ["Yorushika"], album: "Elma", title: null });
});

test("genreLookups looks songs without an album up by title, with or without an artist", () => {
  const [a, b] = genreLookups([track(5, { title: "Natsuzora" }), track(6, { title: "DIVA", artist: "Aiobahn, Tak" })]);
  assert.deepEqual(a.query.artists, ["Aiobahn", "Tak"]);
  // Like Unknown artist in the Albums tab, songs without an artist come last.
  assert.deepEqual([b.key, b.query], ["song:5", { artist: null, artists: [], album: null, title: "Natsuzora" }]);
});

test("saveFailure says what was saved before the error", () => {
  const rescanned = "The library was rescanned. Select the songs again";
  assert.equal(saveFailure(0, rescanned), "The library changed. Open Find genres again.");
  assert.equal(saveFailure(14, rescanned), "Saved genres to 14 songs. The library changed. Open Find genres again.");
  assert.equal(saveFailure(1, "Wait for the scan to finish before editing"), "Saved genres to 1 song. Wait for the scan to finish before editing");
});

test("genreEdits groups ticked rows by genre and skips the rest", () => {
  const edits = genreEdits([
    { ticked: true, genre: "J-Pop ", trackIds: [1, 2] },
    { ticked: false, genre: "Rock", trackIds: [3] },
    { ticked: true, genre: "  ", trackIds: [4] },
    { ticked: true, genre: "J-Pop", trackIds: [5] },
    { ticked: true, genre: "Anime", trackIds: [6] },
  ]);
  assert.deepEqual(edits, [
    { genre: "J-Pop", trackIds: [1, 2, 5] },
    { genre: "Anime", trackIds: [6] },
  ]);
});
