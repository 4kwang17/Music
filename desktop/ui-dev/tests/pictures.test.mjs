import { test } from "node:test";
import assert from "node:assert/strict";

import { nameKey } from "../../ui/js/groups.js";
import { mosaicIds, photoNames, pictureOf } from "../../ui/js/pictures.js";

const photos = ({ artists = [], genres = [], playlists = [] } = {}) => ({
  artists: new Set(artists),
  genres: new Set(genres),
  playlists: new Set(playlists),
});

test("nameKey matches the core's photo_key", () => {
  // The same examples as the Rust test.
  assert.equal(nameKey("Yoshimoto Ojisan"), "yoshimoto ojisan");
  assert.equal(nameKey("\u{1107}\u{1161}\u{1103}\u{1161}"), "바다");
});

test("artists use their photo, else a song's cover", () => {
  const artist = { name: "Ada Lin", trackIds: [7, 8], albumCount: 1, coverId: 7 };
  assert.deepEqual(pictureOf("artists", artist, photos({ artists: ["ada lin"] })), {
    round: true,
    photo: "ada lin",
    covers: [7],
  });
  assert.deepEqual(pictureOf("artists", artist, photos()), { round: true, photo: null, covers: [7] });
  const album = { key: "k", title: "Elma", artist: "Yorushika", trackIds: [5], coverId: 5 };
  assert.deepEqual(pictureOf("albums", album, photos()), { round: false, photo: null, covers: [5] });
});

test("genres use their photo, else nothing", () => {
  const genre = { name: "Rock", trackIds: [1] };
  assert.deepEqual(pictureOf("genres", genre, photos({ genres: ["rock"] })), {
    round: false,
    photo: "rock",
    covers: [],
  });
  assert.deepEqual(pictureOf("genres", genre, photos()), { round: false, photo: null, covers: [] });
});

test("playlists use their photo, else their mosaic", () => {
  const playlist = { name: "Rainy days", coverIds: [1, 2, 3, 4] };
  assert.deepEqual(pictureOf("playlists", playlist, photos({ playlists: ["rainy days"] })), {
    round: false,
    photo: "rainy days",
    covers: [1, 2, 3, 4],
  });
  assert.deepEqual(pictureOf("playlists", playlist, photos()), {
    round: false,
    photo: null,
    covers: [1, 2, 3, 4],
  });
});

test("mosaicIds takes the first song of four different albums", () => {
  const song = (id, album, artist = "Yorushika") => ({ id, album, artist, albumArtist: null });
  const five = [song(1, "Elma"), song(2, "Elma"), song(3, "Plagiarism"), song(4, "Magic"), song(5, "Sunny")];
  assert.deepEqual(mosaicIds(five), [1, 3, 4, 5]);
  assert.deepEqual(mosaicIds([song(1, "Elma"), song(2, "Magic"), song(3, "Elma")]), [1]);
  assert.deepEqual(mosaicIds([]), []);
});

test("pictureOf finds a photo under any of the group's spellings", () => {
  const miku = { name: "하츠네 미쿠", names: ["Hatsune Miku"], coverId: 1 };
  assert.equal(pictureOf("artists", miku, photos({ artists: ["hatsune miku"] })).photo, "hatsune miku");
  assert.equal(pictureOf("artists", miku, photos()).photo, null);
});

test("photoNames lists a merged group's spellings that have a photo, in order", () => {
  const miku = { name: "하츠네 미쿠", names: ["Hatsune Miku", "初音ミク"] };
  assert.deepEqual(photoNames("artists", miku, photos({ artists: ["初音ミク"] })), ["初音ミク"]);
  assert.deepEqual(photoNames("artists", miku, photos({ artists: ["初音ミク", "hatsune miku"] })), ["Hatsune Miku", "初音ミク"]);
  assert.deepEqual(photoNames("artists", miku, photos()), []);
  assert.deepEqual(photoNames("playlists", { name: "Rainy Days" }, photos({ playlists: ["rainy days"] })), ["Rainy Days"]);
});
