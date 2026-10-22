// Grouping rules for the Albums, Artists and Genres tabs. Pure functions over
// the backend's track list; tested with node --test (desktop/ui-dev/tests).

export const UNKNOWN_ALBUM = "Unknown album";
export const UNKNOWN_ARTIST = "Unknown artist";
export const NO_GENRE = "No genre";

const collator = new Intl.Collator(undefined, { sensitivity: "base", numeric: true });

/** Names that differ only in case or Unicode form (NFD from macOS) group together. */
export const nameKey = (text) => text.normalize("NFC").toLowerCase();

/** A genre's hot-cue slot, 0–7: the same for the same name however it's written (looks color it). */
export function cueOf(name) {
  let hash = 0x811c9dc5;
  for (const char of nameKey(name)) {
    hash ^= char.codePointAt(0);
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return hash % 8;
}

const nonBlank = (text) => (text == null || !text.trim() ? null : text.trim());

// Separators between credited artists, matched at the current position.
const SEPARATOR = /^(?:, | & | feat\. | ft\. | featuring )/i;

/**
 * A credit's artists in order, each with the separator before it ("" for the
 * first), untrimmed: joining `sep + name` gives the credit back. Separators
 * inside brackets don't count.
 */
export function creditParts(credit) {
  if (credit == null) return [];
  const parts = [];
  let depth = 0;
  let start = 0;
  let sep = "";
  for (let i = 0; i < credit.length; i++) {
    const ch = credit[i];
    if ("([{".includes(ch)) {
      depth++;
    } else if (")]}".includes(ch)) {
      depth = Math.max(0, depth - 1);
    } else if (depth === 0) {
      const separator = SEPARATOR.exec(credit.slice(i));
      if (separator) {
        parts.push({ name: credit.slice(start, i), sep });
        sep = separator[0];
        start = i + separator[0].length;
        i = start - 1;
      }
    }
  }
  parts.push({ name: credit.slice(start), sep });
  return parts;
}

/** "Tak, Hatsune Miku" → ["Tak", "Hatsune Miku"]. Separators inside brackets don't count. */
export function splitArtists(credit) {
  const seen = new Set();
  return creditParts(credit)
    .map((part) => part.name.trim())
    .filter((part) => {
      const key = nameKey(part);
      if (!part || seen.has(key)) return false;
      seen.add(key);
      return true;
    });
}

const albumArtistOf = (t) => nonBlank(t.albumArtist) ?? nonBlank(t.artist);
/** What makes songs one album: the album and its album artist (else artist). */
export const albumKeyOf = (t) => `${nameKey(nonBlank(t.album) ?? "")}\u0000${nameKey(albumArtistOf(t) ?? "")}`;

const byDiscTrackTitle = (a, b) =>
  (a.discNo ?? 1) - (b.discNo ?? 1) || (a.trackNo ?? 0) - (b.trackNo ?? 0) || collator.compare(a.title, b.title);

/** Sort by name with `last` (an "Unknown …" label) after everything else. */
const byName = (last) => (a, b) => (a === last) - (b === last) || collator.compare(a, b);
const byArtist = byName(UNKNOWN_ARTIST);
const byAlbumTitle = byName(UNKNOWN_ALBUM);

/** Albums keyed by album + album artist (else artist), songs in disc/track order. */
export function groupAlbums(tracks) {
  const groups = new Map();
  for (const t of tracks) {
    const key = albumKeyOf(t);
    if (!groups.has(key)) {
      groups.set(key, {
        key,
        title: nonBlank(t.album) ?? UNKNOWN_ALBUM,
        artist: albumArtistOf(t) ?? UNKNOWN_ARTIST,
        tracks: [],
      });
    }
    groups.get(key).tracks.push(t);
  }
  return [...groups.values()]
    .map(({ key, title, artist, tracks: songs }) => {
      songs.sort(byDiscTrackTitle);
      return {
        key,
        title,
        artist,
        trackIds: songs.map((t) => t.id),
        coverId: songs[0].id,
        durationMs: songs.reduce((sum, t) => sum + (t.durationMs ?? 0), 0),
      };
    })
    .sort((a, b) => byArtist(a.artist, b.artist) || byAlbumTitle(a.title, b.title));
}

/** Every credited artist, each with their songs (library order) and album count. */
export function groupArtists(tracks) {
  const groups = new Map();
  for (const t of tracks) {
    const names = splitArtists(nonBlank(t.artist) ?? nonBlank(t.albumArtist));
    for (const name of names.length ? names : [UNKNOWN_ARTIST]) {
      const key = nameKey(name);
      if (!groups.has(key)) groups.set(key, { name, trackIds: [], albums: new Set() });
      const group = groups.get(key);
      group.trackIds.push(t.id);
      if (nonBlank(t.album)) group.albums.add(albumKeyOf(t));
    }
  }
  return [...groups.values()]
    .map(({ name, trackIds, albums }) => ({ name, trackIds, albumCount: albums.size, coverId: trackIds[0] }))
    .sort((a, b) => byArtist(a.name, b.name));
}

/** Genres with their songs; songs without one go under "No genre", listed last. */
export function groupGenres(tracks) {
  const groups = new Map();
  for (const t of tracks) {
    const name = nonBlank(t.genre) ?? NO_GENRE;
    const key = nameKey(name);
    if (!groups.has(key)) groups.set(key, { name, trackIds: [] });
    groups.get(key).trackIds.push(t.id);
  }
  return [...groups.values()].sort((a, b) => byName(NO_GENRE)(a.name, b.name));
}
