// Grouping rules for the Albums, Artists and Genres tabs.
// Run: node --test "desktop/ui-dev/tests/*.test.mjs"
import assert from "node:assert/strict";
import { test } from "node:test";

import { cueOf, findGroup, groupAlbums, groupArtists, groupGenres, splitArtists } from "../../ui/js/groups.js";

/** A naming where 初音ミク and Hatsune Miku are one and show in Korean. */
const MIKU = new Set(["初音ミク", "hatsune miku"]);
const keyOf = (name) => (MIKU.has(name.normalize("NFC").toLowerCase()) ? "miku" : name.toLowerCase());
const naming = {
  key: keyOf,
  show: (name) => (name != null && keyOf(name) === "miku" ? "하츠네 미쿠" : name),
  showCredit: (credit) => (credit == null ? credit : splitArtists(credit).map((n) => (keyOf(n) === "miku" ? "하츠네 미쿠" : n)).join(", ")),
  creditKey: (credit) => [...new Set(splitArtists(credit).map(keyOf))].join(""),
};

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

test("splitArtists splits credits outside brackets and drops duplicates", () => {
  const cases = [
    ["Tak, Hatsune Miku", ["Tak", "Hatsune Miku"]],
    ["Disclosure & Pa Salieu", ["Disclosure", "Pa Salieu"]],
    ["A feat. B", ["A", "B"]],
    ["A ft. B", ["A", "B"]],
    ["A Featuring B", ["A", "B"]],
    ["ONIMAI SISTERS(Kohno Marika,Ishihara Kaori)", ["ONIMAI SISTERS(Kohno Marika,Ishihara Kaori)"]],
    ["Group [A, B] & C", ["Group [A, B]", "C"]],
    ["yoshimoto ojisan, Ui, Tamaki", ["yoshimoto ojisan", "Ui", "Tamaki"]],
    ["Tak, tak", ["Tak"]],
    ["K/DA", ["K/DA"]],
    ["  ", []],
    [null, []],
  ];
  for (const [credit, expected] of cases) {
    assert.deepEqual(splitArtists(credit), expected, String(credit));
  }
});

test("groupAlbums groups by album and album artist, orders songs and albums", () => {
  const tracks = [
    track(0, { album: "Night Drive", albumArtist: "The Night Shift", artist: "The Night Shift", trackNo: 2 }),
    track(1, { album: "Night Drive", albumArtist: "The Night Shift", artist: "Guest", trackNo: 1, durationMs: 2000 }),
    track(2, { album: "Night Drive", albumArtist: "The Night Shift", discNo: 2, trackNo: 1, durationMs: null }),
    track(3, { artist: "Animenz", title: "B song" }),
    track(4, { artist: "Animenz", title: "A song" }),
    track(5, { artist: "Ada Lin" }),
    track(6, { album: "Mix", albumArtist: "Various", artist: "X" }),
    track(7, { album: "night drive", albumArtist: "THE NIGHT SHIFT", trackNo: 3 }),
    track(8, {}),
  ];

  const albums = groupAlbums(tracks);

  assert.deepEqual(
    albums.map(({ title, artist, trackIds, coverId, durationMs }) => ({ title, artist, trackIds, coverId, durationMs })),
    [
      { title: "Unknown album", artist: "Ada Lin", trackIds: [5], coverId: 5, durationMs: 1000 },
      { title: "Unknown album", artist: "Animenz", trackIds: [4, 3], coverId: 4, durationMs: 2000 },
      { title: "Night Drive", artist: "The Night Shift", trackIds: [1, 0, 7, 2], coverId: 1, durationMs: 4000 },
      { title: "Mix", artist: "Various", trackIds: [6], coverId: 6, durationMs: 1000 },
      { title: "Unknown album", artist: "Unknown artist", trackIds: [8], coverId: 8, durationMs: 1000 },
    ],
  );
  assert.equal(new Set(albums.map((a) => a.key)).size, albums.length, "album keys are unique");
});

test("groupArtists lists a song under each credited artist and merges spellings", () => {
  const nfdBada = "바다".normalize("NFD");
  const tracks = [
    track(0, { artist: "Tak, Hatsune Miku", album: "A1" }),
    track(1, { artist: "Tak", album: "A2" }),
    track(2, { artist: "yoshimoto ojisan" }),
    track(3, { artist: "Yoshimoto Ojisan, Ui", album: "B" }),
    track(4, { albumArtist: "Fallback Artist", album: "C" }),
    track(5, {}),
    track(6, { artist: nfdBada }),
    track(7, { artist: "바다" }),
  ];

  assert.deepEqual(groupArtists(tracks), [
    { key: "fallback artist", name: "Fallback Artist", names: ["Fallback Artist"], trackIds: [4], albumCount: 1, coverId: 4 },
    { key: "hatsune miku", name: "Hatsune Miku", names: ["Hatsune Miku"], trackIds: [0], albumCount: 1, coverId: 0 },
    { key: "tak", name: "Tak", names: ["Tak"], trackIds: [0, 1], albumCount: 2, coverId: 0 },
    { key: "ui", name: "Ui", names: ["Ui"], trackIds: [3], albumCount: 1, coverId: 3 },
    {
      key: "yoshimoto ojisan",
      name: "yoshimoto ojisan",
      names: ["yoshimoto ojisan", "Yoshimoto Ojisan"],
      trackIds: [2, 3],
      albumCount: 1,
      coverId: 2,
    },
    { key: "바다", name: nfdBada, names: [nfdBada, "바다"], trackIds: [6, 7], albumCount: 0, coverId: 6 },
    { key: "unknown artist", name: "Unknown artist", names: ["Unknown artist"], trackIds: [5], albumCount: 0, coverId: 5 },
  ]);
});

test("groupGenres merges case, sorts, and puts No genre last", () => {
  const tracks = [
    track(0, { genre: "Rock" }),
    track(1, { genre: "rock" }),
    track(2, {}),
    track(3, { genre: "Piano" }),
    track(4, { genre: "  " }),
  ];

  assert.deepEqual(groupGenres(tracks), [
    { key: "piano", name: "Piano", names: ["Piano"], trackIds: [3] },
    { key: "rock", name: "Rock", names: ["Rock", "rock"], trackIds: [0, 1] },
    { key: "no genre", name: "No genre", names: ["No genre"], trackIds: [2, 4] },
  ]);
});

test("cueOf gives a genre the same slot however it's written", () => {
  assert.equal(cueOf("Rock"), cueOf("rock"));
  assert.equal(cueOf("Café"), cueOf("Café"));
  for (const name of ["Piano", "Pop", "J-Pop", "Live", "재즈"]) assert.ok(cueOf(name) >= 0 && cueOf(name) < 8);
  assert.ok(new Set(["Piano", "Rock", "Pop", "Live", "Jazz", "Anime", "Classical"].map(cueOf)).size > 3);
});

test("artists merge across spellings and show the shown name", () => {
  const tracks = [track(0, { artist: "Tak, Hatsune Miku" }), track(1, { artist: "初音ミク" })];
  const miku = groupArtists(tracks, naming).find((g) => g.key === "miku");
  assert.deepEqual(
    { name: miku.name, names: miku.names, trackIds: miku.trackIds },
    { name: "하츠네 미쿠", names: ["Hatsune Miku", "初音ミク"], trackIds: [0, 1] },
  );
});

test("a credit naming one artist in two scripts counts once", () => {
  const groups = groupArtists([track(0, { artist: "Hatsune Miku & 初音ミク" })], naming);
  assert.deepEqual(groups.map((g) => [g.key, g.trackIds]), [["miku", [0]]]);
});

test("albums merge when album and album artist both match", () => {
  const tracks = [
    track(0, { album: "Album", artist: "Hatsune Miku" }),
    track(1, { album: "Album", artist: "初音ミク" }),
    track(2, { album: "Album", artist: "Tak" }),
  ];
  const albums = groupAlbums(tracks, naming);
  assert.deepEqual(
    albums.map((a) => [a.title, a.artist, a.trackIds]),
    [
      ["Album", "Tak", [2]],
      ["Album", "하츠네 미쿠", [0, 1]],
    ],
  );
});

test("genres merge through the naming", () => {
  const genreNaming = { ...naming, key: (n) => (["j-pop", "제이팝"].includes(n.toLowerCase()) ? "jpop" : n.toLowerCase()), show: (n) => n };
  const groups = groupGenres([track(0, { genre: "J-Pop" }), track(1, { genre: "제이팝" })], genreNaming);
  assert.deepEqual(groups.map((g) => [g.key, g.name, g.names, g.trackIds]), [["jpop", "J-Pop", ["J-Pop", "제이팝"], [0, 1]]]);
});

test("an open page finds its group again after its names change", () => {
  const tracks = [track(0, { artist: "Yorushika", album: "Plagiarism", genre: "J-Pop" }), track(1, { artist: "Tak" })];
  const before = { artists: groupArtists(tracks), albums: groupAlbums(tracks), genres: groupGenres(tracks) };
  // Yorushika and J-Pop get an alias: their keys and names change.
  const keyOf = (n) => (["yorushika", "j-pop"].includes(n.toLowerCase()) ? `alias:${n.toLowerCase()}` : n.toLowerCase());
  const renamed = {
    key: keyOf,
    show: (n) => (n?.toLowerCase() === "yorushika" ? "요루시카" : n),
    showCredit: (c) => (c?.toLowerCase() === "yorushika" ? "요루시카" : c),
    creditKey: (c) => keyOf(c),
  };
  const after = { artists: groupArtists(tracks, renamed), albums: groupAlbums(tracks, renamed), genres: groupGenres(tracks, renamed) };
  const yorushika = before.artists.find((g) => g.name === "Yorushika");
  assert.equal(findGroup("artists", yorushika, after.artists).name, "요루시카");
  assert.equal(findGroup("albums", before.albums.find((g) => g.title === "Plagiarism"), after.albums).artist, "요루시카");
  assert.deepEqual(findGroup("genres", before.genres.find((g) => g.name === "J-Pop"), after.genres).trackIds, [0]);
  assert.equal(findGroup("artists", { key: "gone", names: ["Gone"], trackIds: [9] }, after.artists), undefined);
  const playlists = [{ name: "Mix", rows: [] }];
  assert.equal(findGroup("playlists", { name: "mix" }, playlists), playlists[0]);
});
