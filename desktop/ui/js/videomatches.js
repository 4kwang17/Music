// Match videos: the words the Settings row and the dialog use, and what
// Match sends (videomatch.js shows them).

import { formatCount } from "./format.js";

/** Settings' line: how many videos could be matched, or that all are; null hides the row. */
export function summaryText(unmatched, links) {
  if (unmatched === 1) return "1 YouTube video could belong to a song you already have.";
  if (unmatched > 1) return `${formatCount(unmatched, "YouTube video", "YouTube videos")} could belong to songs you already have.`;
  return links.length ? "All YouTube videos are matched." : null;
}

/** How far apart the video and the song start (`ms`: the video's time at the song's start). */
export function offsetText(ms) {
  if (Math.abs(ms) < 100) return "in sync";
  return `video starts ${(Math.abs(ms) / 1000).toFixed(1)} s ${ms > 0 ? "earlier" : "later"}`;
}

const VERDICTS = { same: "Same recording", other: "Same song, other version", none: "No match found" };

export function verdictText(verdict) {
  return VERDICTS[verdict] ?? VERDICTS.none;
}

/**
 * Whether an answer's song id belongs to another library than the one shown
 * (`generation`): every scan numbers the songs anew.
 */
export function answerIsStale(answer, generation) {
  return answer != null && answer.generation !== generation;
}

/** Only the same recording is ticked for the person. */
export function tickedByDefault(suggestion) {
  return suggestion?.verdict === "same" && suggestion.songId != null;
}

/** The rows Match sends: ticked, with a song, the first row per song. */
export function matchRows(rows) {
  const songs = new Set();
  return rows
    .filter((r) => r.ticked && r.songId != null && !songs.has(r.songId) && songs.add(r.songId))
    .map((r) => ({ video: r.video, songId: r.songId, offsetMs: r.offsetMs ?? 0 }));
}

/** The videos of ticked rows Match leaves out, because an earlier row has their song. */
export function droppedRows(rows) {
  const sent = new Set(matchRows(rows).map((r) => r.video));
  return rows.filter((r) => r.ticked && r.songId != null && !sent.has(r.video)).map((r) => r.video);
}

/** Songs a video can be given: not YouTube downloads, not songs that have a video. */
export function choosable(tracks) {
  return tracks.filter((t) => !t.youtubeId && !t.hasVideo);
}

/** `tracks` whose title, artist or album holds `query` (any case). */
export function searchSongs(tracks, query) {
  const wanted = query.trim().toLowerCase();
  if (!wanted) return tracks;
  // Shown names, the tags behind them (aliases.js shownTrack) and their aliases
  return tracks.filter((t) =>
    [t.title, t.artist, t.album, ...Object.values(t.tags ?? {}), t.aliasTerms].some((name) => name?.toLowerCase().includes(wanted)),
  );
}
