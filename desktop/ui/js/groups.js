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

/**
 * How groups key and show names: as tagged (PLAIN), or through aliases
 * (aliases.js `naming`): `key` and `show` take a name, `creditKey` and
 * `showCredit` a credit ("Tak, Hatsune Miku").
 */
export const PLAIN = { key: nameKey, show: (name) => name, showCredit: (credit) => credit, creditKey: nameKey };

/** What makes songs one album: the album and its album artist (else artist). */
export const albumKeyOf = (t, naming = PLAIN) =>
  `${naming.key(nonBlank(t.album) ?? "")}\u0000${naming.creditKey(albumArtistOf(t) ?? "")}`;

const byDiscTrackTitle = (a, b) =>
  (a.discNo ?? 1) - (b.discNo ?? 1) || (a.trackNo ?? 0) - (b.trackNo ?? 0) || collator.compare(a.title, b.title);

/** Sort by name with `last` (an "Unknown …" label) after everything else. */
const byName = (last) => (a, b) => (a === last) - (b === last) || collator.compare(a, b);
const byArtist = byName(UNKNOWN_ARTIST);
const byAlbumTitle = byName(UNKNOWN_ALBUM);

/** `name` added to `names` unless it's already there as written. */
const spelling = (names, name) => {
  if (!names.includes(name)) names.push(name);
};

/**
 * Albums keyed by album + album artist (else artist), songs in disc/track order.
 * `tracks` are the backend's (as tagged); `naming` keys and shows their names.
 */
export function groupAlbums(tracks, naming = PLAIN) {
  const groups = new Map();
  for (const t of tracks) {
    const key = albumKeyOf(t, naming);
    if (!groups.has(key)) {
      const artist = albumArtistOf(t);
      groups.set(key, {
        key,
        title: naming.show(nonBlank(t.album)) ?? UNKNOWN_ALBUM,
        artist: artist == null ? UNKNOWN_ARTIST : naming.showCredit(artist),
        names: [],
        tracks: [],
      });
    }
    const group = groups.get(key);
    spelling(group.names, nonBlank(t.album) ?? UNKNOWN_ALBUM);
    group.tracks.push(t);
  }
  return [...groups.values()]
    .map(({ key, title, artist, names, tracks: songs }) => {
      songs.sort(byDiscTrackTitle);
      return {
        key,
        title,
        artist,
        names,
        trackIds: songs.map((t) => t.id),
        coverId: songs[0].id,
        durationMs: songs.reduce((sum, t) => sum + (t.durationMs ?? 0), 0),
      };
    })
    .sort((a, b) => byArtist(a.artist, b.artist) || byAlbumTitle(a.title, b.title));
}

/**
 * `group` (an open page's) among `groups` built anew: by its key, else, when
 * its names changed (aliases), an album by its first song and an artist or
 * genre by a spelling they share; a playlist by its name.
 */
export function findGroup(kind, group, groups) {
  if (kind === "playlists") return groups.find((g) => nameKey(g.name) === nameKey(group.name));
  const same = groups.find((g) => g.key === group.key);
  if (same) return same;
  if (kind === "albums") return groups.find((g) => g.trackIds.includes(group.trackIds?.[0]));
  const spellings = new Set((group.names ?? [group.name]).map(nameKey));
  return groups.find((g) => (g.names ?? [g.name]).some((name) => spellings.has(nameKey(name))));
}

/** Every credited artist, each with their songs (library order) and album count. */
export function groupArtists(tracks, naming = PLAIN) {
  const groups = new Map();
  for (const t of tracks) {
    const names = splitArtists(nonBlank(t.artist) ?? nonBlank(t.albumArtist));
    const counted = new Set(); // a credit naming one artist twice (two scripts) counts once
    for (const name of names.length ? names : [UNKNOWN_ARTIST]) {
      const key = naming.key(name);
      if (!groups.has(key)) groups.set(key, { key, name: naming.show(name), names: [], trackIds: [], albums: new Set() });
      const group = groups.get(key);
      spelling(group.names, name);
      if (counted.has(key)) continue;
      counted.add(key);
      group.trackIds.push(t.id);
      if (nonBlank(t.album)) group.albums.add(albumKeyOf(t, naming));
    }
  }
  return [...groups.values()]
    .map(({ key, name, names, trackIds, albums }) => ({ key, name, names, trackIds, albumCount: albums.size, coverId: trackIds[0] }))
    .sort((a, b) => byArtist(a.name, b.name));
}

/** Genres with their songs; songs without one go under "No genre", listed last. */
export function groupGenres(tracks, naming = PLAIN) {
  const groups = new Map();
  for (const t of tracks) {
    const genre = nonBlank(t.genre);
    const name = genre ?? NO_GENRE;
    const key = genre == null ? nameKey(NO_GENRE) : naming.key(genre);
    if (!groups.has(key)) groups.set(key, { key, name: genre == null ? NO_GENRE : naming.show(genre), names: [], trackIds: [] });
    const group = groups.get(key);
    spelling(group.names, name);
    group.trackIds.push(t.id);
  }
  return [...groups.values()].sort((a, b) => byName(NO_GENRE)(a.name, b.name));
}
