// What picture an album, artist, genre or playlist shows: its own photo, else
// covers of its songs. Pure functions; tested with node --test.

import { albumKeyOf, nameKey } from "./groups.js";

/**
 * The picture of `group`, of `kind` ("albums", "artists", "genres" or
 * "playlists"): `{ round, photo, covers }`. `photo` is the key of its own
 * photo, or null; `covers` are the songs whose covers stand in for it.
 * `photos` holds the keys of the photos that exist, as a set per kind.
 */
/** A group's tagged spellings that have a photo, in order (a merged group may have several). */
export function photoNames(kind, group, photos) {
  return (group.names ?? [group.name]).filter((name) => photos[kind]?.has(nameKey(name)));
}

export function pictureOf(kind, group, photos) {
  if (kind === "albums") return { round: false, photo: null, covers: [group.coverId] };
  // A merged group (aliases) may have its photo under any of its spellings.
  const keys = (group.names ?? [group.name]).map(nameKey);
  const photo = keys.find((key) => photos[kind]?.has(key)) ?? null;
  if (kind === "artists") {
    return { round: true, photo, covers: group.coverId == null ? [] : [group.coverId] };
  }
  if (kind === "genres") return { round: false, photo, covers: [] };
  return { round: false, photo, covers: group.coverIds ?? [] };
}

/**
 * Covers for a playlist without a photo: the first song of each of four
 * different albums; with fewer albums, the first song; with none, nothing.
 */
export function mosaicIds(tracks) {
  const firsts = [];
  const albums = new Set();
  for (const t of tracks) {
    const album = albumKeyOf(t);
    if (albums.has(album)) continue;
    albums.add(album);
    firsts.push(t.id);
    if (firsts.length === 4) return firsts;
  }
  return tracks.length ? [tracks[0].id] : [];
}
