import { test } from "node:test";
import assert from "node:assert/strict";

import { addedMessage, keepsOrder, moveTarget, nudgeTarget, playlistGroups } from "../../ui/js/playlists.js";

const song = (id, album, durationMs) => ({
  id,
  title: `Song ${id}`,
  artist: "Yorushika",
  album,
  albumArtist: null,
  genre: null,
  durationMs,
  file: `${id}.flac`,
});

test("playlistGroups keeps order, marks songs not found and adds up the length", () => {
  const tracksById = new Map([
    [1, song(1, "Elma", 200_000)],
    [2, song(2, "Magic", 100_000)],
  ]);
  const dto = {
    playlists: [
      {
        name: "Rainy days",
        revision: 7,
        entries: [
          { trackId: 2, label: "Song 2", durationMs: null },
          { trackId: null, label: "Gone", durationMs: 50_000 },
          { trackId: 1, label: "Song 1", durationMs: null },
        ],
      },
    ],
    unreadable: [],
  };

  const [group] = playlistGroups(dto, tracksById);

  assert.equal(group.name, "Rainy days");
  assert.equal(group.key, "rainy days");
  assert.equal(group.revision, 7);
  assert.deepEqual(
    group.rows.map((row) => [row.key, row.id]),
    [
      [0, 2],
      [1, null],
      [2, 1],
    ],
  );
  assert.equal(group.rows[1].title, "Gone");
  assert.deepEqual(group.trackIds, [2, 1]);
  assert.equal(group.durationMs, 350_000);
  assert.deepEqual(group.coverIds, [2]); // two albums: the first song's cover alone
});

test("addedMessage covers added, partly skipped and all skipped", () => {
  assert.equal(addedMessage("Rainy days", { added: 3, skipped: 0 }), "Added 3 songs to Rainy days");
  assert.equal(addedMessage("Rainy days", { added: 1, skipped: 0 }), "Added 1 song to Rainy days");
  assert.equal(
    addedMessage("Rainy days", { added: 2, skipped: 1 }),
    "Added 2 songs to Rainy days (1 was already in it)",
  );
  assert.equal(
    addedMessage("Rainy days", { added: 1, skipped: 2 }),
    "Added 1 song to Rainy days (2 were already in it)",
  );
  assert.equal(addedMessage("Rainy days", { added: 0, skipped: 3 }), "Rainy days already has these songs");
  assert.equal(addedMessage("Rainy days", { added: 0, skipped: 1 }), "Rainy days already has this song");
});

test("moveTarget turns a drop gap into the index in the list without the moved songs", () => {
  assert.equal(moveTarget([1, 3], 0), 0);
  assert.equal(moveTarget([1, 3], 2), 1);
  assert.equal(moveTarget([1, 3], 5), 3);
});

test("nudgeTarget moves the selection one place and stops at the ends", () => {
  assert.equal(nudgeTarget([2], -1, 5), 1);
  assert.equal(nudgeTarget([0], -1, 5), null);
  assert.equal(nudgeTarget([1, 2], 1, 5), 2);
  assert.equal(nudgeTarget([3, 4], 1, 5), null);
});

test("keepsOrder tells a move that changes nothing", () => {
  assert.equal(keepsOrder([1, 2], 1), true); // dropped just above or below itself
  assert.equal(keepsOrder([0], 0), true);
  assert.equal(keepsOrder([1, 2], 2), false);
  assert.equal(keepsOrder([1, 3], 1), false); // gathering rows apart changes the order
});
