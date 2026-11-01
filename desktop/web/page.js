// What the phone page decides without touching the page: search, the play
// queue, addresses and messages.

/** How many songs in a row may fail before the queue stops trying. */
const MAX_FAILURES = 3;

const TABS = ["songs", "albums", "artists", "genres", "playlists"];

/** The songs with every word of `query` in their title, artist, album or genre. */
export function filterSongs(songs, query) {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return songs;
  return songs.filter((song) => {
    const text = [song.title, song.artist, song.album, song.genre].filter(Boolean).join(" ").toLowerCase();
    return words.every((word) => text.includes(word));
  });
}

/** What's playing and what comes next, as song ids. */
export function createQueue(random = Math.random) {
  let list = [];
  let at = -1;
  let failures = 0;

  function next() {
    if (at < 0 || at + 1 >= list.length) return null;
    at += 1;
    return list[at];
  }

  return {
    /** Play `ids` from `index`; shuffled, the chosen song still comes first. */
    start(ids, index, shuffle = false) {
      list = [...ids];
      at = index;
      failures = 0;
      if (shuffle) {
        [list[0], list[index]] = [list[index], list[0]];
        for (let i = list.length - 1; i > 1; i--) {
          const j = 1 + Math.floor(random() * i);
          [list[i], list[j]] = [list[j], list[i]];
        }
        at = 0;
      }
      return list[at];
    },
    current: () => (at < 0 ? null : list[at]),
    next,
    previous() {
      if (at < 0) return null;
      at = Math.max(at - 1, 0);
      return list[at];
    },
    /** The song began playing: earlier failures no longer count. */
    played() {
      failures = 0;
    },
    /** The song wouldn't play: the next one, or null after too many in a row. */
    failed() {
      failures += 1;
      return failures > MAX_FAILURES - 1 ? null : next();
    },
  };
}

/** `#albums/<key>`: the tab shown and the group open in it. */
export function parseRoute(hash) {
  const [name, encoded] = hash.replace(/^#/, "").split("/", 2);
  const tab = TABS.includes(name) ? name : "songs";
  if (tab === "songs" || !encoded) return { tab, key: null };
  try {
    return { tab, key: decodeURIComponent(encoded) };
  } catch {
    return { tab, key: null };
  }
}

export function routeFor(tab, key) {
  return key == null ? `#${tab}` : `#${tab}/${encodeURIComponent(key)}`;
}

export function signInMessage(status) {
  if (status === 401) return "That code isn't right";
  if (status === 429) return "Too many tries. Wait a minute, then try again";
  return "Couldn't sign in. Try again";
}
