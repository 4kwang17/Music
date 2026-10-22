// Match videos: the Settings row's text, the rows' words, and what Match sends.
// Run: node --test "desktop/ui-dev/tests/*.test.mjs"
import assert from "node:assert/strict";
import { test } from "node:test";

import { answerIsStale, choosable, droppedRows, matchRows, offsetText, searchSongs, summaryText, tickedByDefault, verdictText } from "../../ui/js/videomatches.js";

test("the Settings row counts the videos to match, or says they're all matched", () => {
  assert.equal(summaryText(3, []), "3 YouTube videos could belong to songs you already have.");
  assert.equal(summaryText(1, []), "1 YouTube video could belong to a song you already have.");
  assert.equal(summaryText(0, [{ songId: 1 }]), "All YouTube videos are matched.");
  assert.equal(summaryText(2, [{ songId: 1 }]), "2 YouTube videos could belong to songs you already have.");
  assert.equal(summaryText(0, []), null);
});

test("an answer about another library's songs is stale: its song ids mean other songs now", () => {
  assert.equal(answerIsStale({ songId: 4, verdict: "same", generation: 7 }, 7), false);
  assert.equal(answerIsStale({ songId: 4, verdict: "same", generation: 6 }, 7), true);
  assert.equal(answerIsStale({ songId: 4, verdict: "same", generation: 8 }, 7), true);
  assert.equal(answerIsStale(null, 7), false);
});

test("the offset says which starts first", () => {
  assert.equal(offsetText(3100), "video starts 3.1 s earlier");
  assert.equal(offsetText(-1200), "video starts 1.2 s later");
  assert.equal(offsetText(90), "in sync");
  assert.equal(offsetText(-99), "in sync");
});

test("verdicts read as the dialog says them; only the same recording is ticked", () => {
  assert.equal(verdictText("same"), "Same recording");
  assert.equal(verdictText("other"), "Same song, other version");
  assert.equal(verdictText("none"), "No match found");
  assert.equal(tickedByDefault({ verdict: "same", songId: 4 }), true);
  assert.equal(tickedByDefault({ verdict: "other", songId: 4 }), false);
  assert.equal(tickedByDefault({ verdict: "none", songId: null }), false);
  assert.equal(tickedByDefault(null), false);
});

test("Match sends ticked rows with a song, the first per song, offset 0 when unknown", () => {
  const rows = [
    { ticked: true, video: "a", songId: 4, offsetMs: 3100 },
    { ticked: true, video: "b", songId: 4, offsetMs: 0 },
    { ticked: false, video: "c", songId: 5, offsetMs: 0 },
    { ticked: true, video: "d", songId: null, offsetMs: null },
    { ticked: true, video: "e", songId: 6, offsetMs: null },
  ];
  assert.deepEqual(matchRows(rows), [
    { video: "a", songId: 4, offsetMs: 3100 },
    { video: "e", songId: 6, offsetMs: 0 },
  ]);
});

test("ticked rows left out because another row has their song are named", () => {
  const rows = [
    { ticked: true, video: "a", songId: 4, offsetMs: 3100 },
    { ticked: true, video: "b", songId: 4, offsetMs: 0 },
    { ticked: false, video: "c", songId: 4, offsetMs: 0 },
    { ticked: true, video: "d", songId: 6, offsetMs: null },
  ];
  assert.deepEqual(droppedRows(rows), ["b"]);
  assert.deepEqual(droppedRows([]), []);
});

test("songs to choose from aren't YouTube downloads or songs with a video, and search finds them", () => {
  const tracks = [
    { id: 1, title: "Haru", artist: "Yorushika", album: "Plagiarism", youtubeId: null, hasVideo: false },
    { id: 2, title: "Haru (MV)", artist: "Yorushika", album: "YouTube", youtubeId: "aaaaaaaaaaa", hasVideo: true },
    { id: 3, title: "Elma", artist: "Yorushika", album: "Elma", youtubeId: null, hasVideo: true },
    { id: 4, title: "설국", artist: "Yorushika", album: null, youtubeId: null, hasVideo: false },
  ];
  assert.deepEqual(choosable(tracks).map((t) => t.id), [1, 4]);
  assert.deepEqual(searchSongs(choosable(tracks), "haru").map((t) => t.id), [1]);
  assert.deepEqual(searchSongs(choosable(tracks), "YORUSHIKA").map((t) => t.id), [1, 4]);
  assert.deepEqual(searchSongs(choosable(tracks), "설").map((t) => t.id), [4]);
  assert.equal(searchSongs(choosable(tracks), "").length, 2);
});

test("Choose song… finds a song by its aliases", () => {
  const tracks = [{ id: 1, title: "Science", artist: "MIMI", aliasTerms: "카사네 테토\n重音テト" }, { id: 2, title: "Other" }];
  assert.deepEqual(searchSongs(tracks, "테토").map((t) => t.id), [1]);
});

test("Choose song… still finds a song by its tags when it shows in another language", () => {
  const tracks = [{ id: 1, title: "잊어주세요", artist: "하츠네 미쿠", tags: { title: "忘れてください", artist: "Hatsune Miku" }, aliasTerms: "" }];
  assert.deepEqual(searchSongs(tracks, "miku").map((t) => t.id), [1]);
  assert.deepEqual(searchSongs(tracks, "忘れて").map((t) => t.id), [1]);
});
