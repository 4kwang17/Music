// Grouping rules for the Albums, Artists and Genres tabs.
// Run: node --test "desktop/ui-dev/tests/*.test.mjs"
import assert from "node:assert/strict";
import { test } from "node:test";

import { cueOf, groupAlbums, groupArtists, groupGenres, splitArtists } from "../../ui/js/groups.js";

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
    { name: "Fallback Artist", trackIds: [4], albumCount: 1, coverId: 4 },
    { name: "Hatsune Miku", trackIds: [0], albumCount: 1, coverId: 0 },
    { name: "Tak", trackIds: [0, 1], albumCount: 2, coverId: 0 },
    { name: "Ui", trackIds: [3], albumCount: 1, coverId: 3 },
    { name: "yoshimoto ojisan", trackIds: [2, 3], albumCount: 1, coverId: 2 },
    { name: nfdBada, trackIds: [6, 7], albumCount: 0, coverId: 6 },
    { name: "Unknown artist", trackIds: [5], albumCount: 0, coverId: 5 },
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
    { name: "Piano", trackIds: [3] },
    { name: "Rock", trackIds: [0, 1] },
    { name: "No genre", trackIds: [2, 4] },
  ]);
});

test("cueOf gives a genre the same slot however it's written", () => {
  assert.equal(cueOf("Rock"), cueOf("rock"));
  assert.equal(cueOf("Café"), cueOf("Café"));
  for (const name of ["Piano", "Pop", "J-Pop", "Live", "재즈"]) assert.ok(cueOf(name) >= 0 && cueOf(name) < 8);
  assert.ok(new Set(["Piano", "Rock", "Pop", "Live", "Jazz", "Anime", "Classical"].map(cueOf)).size > 3);
});
