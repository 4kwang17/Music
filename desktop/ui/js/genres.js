// Find genres: which albums and songs to look up, and which genre edits to
// save. Pure functions; tested with node --test.

import { formatCount } from "./format.js";
import { albumKeyOf, splitArtists } from "./groups.js";

const collator = new Intl.Collator(undefined, { sensitivity: "base", numeric: true });

const trimmed = (text) => (text == null || !text.trim() ? null : text.trim());

/**
 * One lookup per album (album + album artist) among the songs without a
 * genre, and one per such song without an album, in library order (songs
 * without an artist last, like Unknown artist):
 * `{ key, label, artist, query: { artist, artists, album, title }, trackIds }`.
 */
export function genreLookups(tracks) {
  const lookups = new Map();
  for (const t of tracks) {
    if (trimmed(t.genre)) continue;
    const album = trimmed(t.album);
    const key = album ? albumKeyOf(t) : `song:${t.id}`;
    let lookup = lookups.get(key);
    if (!lookup) {
      const artist = (album && trimmed(t.albumArtist)) || trimmed(t.artist);
      const label = album ?? t.title;
      lookup = {
        key,
        label,
        artist,
        query: { artist, artists: splitArtists(artist), album, title: album ? null : t.title },
        trackIds: [],
      };
      lookups.set(key, lookup);
    }
    lookup.trackIds.push(t.id);
  }
  return [...lookups.values()].sort(
    (a, b) =>
      (a.artist == null) - (b.artist == null) ||
      collator.compare(a.artist ?? "", b.artist ?? "") ||
      collator.compare(a.label, b.label),
  );
}

/** The ticked rows' genres, one edit per genre: `[{ genre, trackIds }]`. */
export function genreEdits(rows) {
  const edits = new Map();
  for (const { ticked, genre, trackIds } of rows) {
    const name = trimmed(genre);
    if (!ticked || !name) continue;
    if (!edits.has(name)) edits.set(name, { genre: name, trackIds: [] });
    edits.get(name).trackIds.push(...trackIds);
  }
  return [...edits.values()];
}

/** What to say when saving stopped with `error` after `updated` songs were saved. */
export function saveFailure(updated, error) {
  const message = String(error);
  const reason = message.startsWith("The library was rescanned") ? "The library changed. Open Find genres again." : message;
  return updated ? `Saved genres to ${formatCount(updated, "song", "songs")}. ${reason}` : reason;
}
