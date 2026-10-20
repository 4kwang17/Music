// Playlists as the Playlists tab and pages show them. Pure functions; tested
// with node --test (desktop/ui-dev/tests).

import { formatCount } from "./format.js";
import { nameKey } from "./groups.js";
import { mosaicIds } from "./pictures.js";

/**
 * The backend's playlists (`dto`) as groups, A–Z as given. Each has `rows`
 * for the song table (`key` is the entry's position; songs not found have
 * `id: null`), the `trackIds` that can play, covers for its picture and its
 * length.
 */
export function playlistGroups(dto, tracksById) {
  return dto.playlists.map(({ name, revision, entries }) => {
    const rows = entries.map((entry, key) => {
      const track = entry.trackId == null ? null : tracksById.get(entry.trackId);
      if (track) return { ...track, key };
      return { key, id: null, title: entry.label, durationMs: entry.durationMs, file: entry.label };
    });
    const songs = rows.filter((row) => row.id != null);
    return {
      name,
      key: nameKey(name),
      revision,
      rows,
      trackIds: songs.map((row) => row.id),
      songCount: rows.length,
      coverIds: mosaicIds(songs),
      durationMs: rows.reduce((sum, row) => sum + (row.durationMs ?? 0), 0),
    };
  });
}

/** The toast after adding songs to the playlist `name`. */
export function addedMessage(name, { added, skipped }) {
  if (!added) return `${name} already has ${skipped === 1 ? "this song" : "these songs"}`;
  const message = `Added ${formatCount(added, "song", "songs")} to ${name}`;
  if (!skipped) return message;
  return `${message} (${skipped.toLocaleString()} ${skipped === 1 ? "was" : "were"} already in it)`;
}

/**
 * Dropping the rows at `positions` into `gap` (0 to the row count): the `to`
 * of move_in_playlist, an index in the list without the moved rows.
 */
export function moveTarget(positions, gap) {
  return gap - positions.filter((p) => p < gap).length;
}

/** Alt+↑/↓: the `to` that moves the rows at `positions` one place, or null at the ends. */
export function nudgeTarget(positions, delta, count) {
  const to = Math.min(...positions) + delta;
  return to < 0 || to > count - positions.length ? null : to;
}

/** Whether moving the rows at `positions` (ascending) to `to` leaves the order as it is. */
export function keepsOrder(positions, to) {
  return positions.every((p, i) => p === to + i);
}
