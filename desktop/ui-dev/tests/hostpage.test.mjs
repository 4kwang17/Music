import { test } from "node:test";
import assert from "node:assert/strict";

import { createQueue, filterSongs, parseRoute, routeFor, signInMessage } from "../../web/page.js";

const SONGS = [
  { id: "a", title: "Rain", artist: "Yorushika", album: "Elma", genre: "Rock" },
  { id: "b", title: "Lemon", artist: "Kenshi Yonezu", album: null, genre: null },
  { id: "c", title: "Sugar Song", artist: null, album: "Bitter Step", genre: "J-Pop" },
];

test("search finds every word in the title, artist, album or genre, any case", () => {
  const ids = (query) => filterSongs(SONGS, query).map((s) => s.id);
  assert.deepEqual(ids("rain"), ["a"]);
  assert.deepEqual(ids("YORUSHIKA elma"), ["a"]);
  assert.deepEqual(ids("j-pop"), ["c"]);
  assert.deepEqual(ids("rain kenshi"), []);
  assert.deepEqual(ids("  "), ["a", "b", "c"]);
});

test("the queue plays on from the chosen song and ends after the last", () => {
  const queue = createQueue();
  assert.equal(queue.current(), null);
  assert.equal(queue.next(), null);
  assert.equal(queue.start(["a", "b", "c"], 1), "b");
  assert.equal(queue.next(), "c");
  assert.equal(queue.current(), "c");
  assert.equal(queue.next(), null);
  assert.equal(queue.current(), "c");
});

test("previous goes back, stopping at the first song", () => {
  const queue = createQueue();
  queue.start(["a", "b"], 1);
  assert.equal(queue.previous(), "a");
  assert.equal(queue.previous(), "a");
});

test("shuffle plays every song once, the chosen one first", () => {
  const queue = createQueue(() => 0.3);
  const played = [queue.start(["a", "b", "c", "d"], 2, true)];
  for (let song = queue.next(); song; song = queue.next()) played.push(song);
  assert.equal(played[0], "c");
  assert.deepEqual([...played].sort(), ["a", "b", "c", "d"]);
});

test("a song that won't play moves on, but songs failing in a row stop the queue", () => {
  const queue = createQueue();
  queue.start(["a", "b", "c", "d", "e", "f"], 0);
  assert.equal(queue.failed(), "b");
  queue.played();
  assert.equal(queue.failed(), "c");
  assert.equal(queue.failed(), "d");
  assert.equal(queue.failed(), null);
});

test("an address names a tab and an open group, with any characters in its key", () => {
  assert.deepEqual(parseRoute(""), { tab: "songs", key: null });
  assert.deepEqual(parseRoute("#albums"), { tab: "albums", key: null });
  assert.deepEqual(parseRoute("#nonsense"), { tab: "songs", key: null });
  assert.deepEqual(parseRoute("#songs/x"), { tab: "songs", key: null });
  assert.deepEqual(parseRoute("#albums/%E0%A4%A"), { tab: "albums", key: null });
  const key = "elma\u0000요루시카/a b";
  assert.deepEqual(parseRoute(routeFor("albums", key)), { tab: "albums", key });
  assert.equal(routeFor("artists"), "#artists");
});

test("signing in says what went wrong", () => {
  assert.equal(signInMessage(401), "That code isn't right");
  assert.equal(signInMessage(429), "Too many tries. Wait a minute, then try again");
  assert.equal(signInMessage(500), "Couldn't sign in. Try again");
});
