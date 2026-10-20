// A fake Tauri backend for working on desktop/ui in an ordinary browser.
// Dev only; not shipped. Inject it before the page loads, e.g. with Playwright:
//   await page.addInitScript({ path: "<abs>/desktop/ui-dev/mock-tauri.js" });
//   await page.goto("http://localhost:5173/?tracks=10000");
// Query parameters: tracks=<n> (default 200), audioError=<message>,
// editDelay=<ms> (how long edit_tracks takes), editFails=<n> (the first n
// songs of each edit fail), rescanShifts (a rescan adds a song at the top, so
// every id moves on by one, as when new music arrives), artistPhoto=<name>
// (that artist has a photo), pickCancel (the image picker is cancelled),
// photoDelay=<ms> and photoFails=<n> (album photos: how long they take, and
// how many of the songs fail). window.__mockDrop(payload) simulates dropping
// files on the window.
// Every 9th song is Piano, every 9th+1 Rock; every 23rd is by "Tak, Hatsune Miku".
// Every invoke is recorded in window.__mockCalls; window.__mockEmit(event,
// payload) simulates a backend event.
(() => {
  const params = new URLSearchParams(location.search);
  const count = Number(params.get("tracks") ?? 200);

  const artists = ["The Night Shift", "Ada Lin", "하늘", "Marlow & Finch", "Juniper Coast", "Okra Paper"];
  const albums = ["Night Drive", "Field Notes", "노을", "Paper Boats", "Low Season", "Slow Weather"];
  const words = ["Midnight", "Neon", "Paper", "Quiet", "Golden", "Harbor", "Velvet", "Static", "Morning", "Glass"];
  const nouns = ["Run", "Rain", "Birds", "Hours", "Lights", "Tide", "Letters", "Avenue", "Field", "Garden"];

  const tracks = Array.from({ length: count }, (_, i) => {
    const album = albums[Math.floor(i / 8) % albums.length];
    // Some titles are decomposed (NFD), as macOS stores Korean file names.
    const title =
      i % 7 === 3
        ? `사랑 노래 ${i}`
        : i % 17 === 9
          ? `${"바다".normalize("NFD")} ${i}`
          : `${words[i % words.length]} ${nouns[(i * 7) % nouns.length]} ${i}`;
    return {
      id: i,
      title,
      artist: i % 23 === 11 ? "Tak, Hatsune Miku" : i % 13 === 5 ? null : artists[Math.floor(i / 8) % artists.length],
      album,
      albumArtist: null,
      trackNo: (i % 8) + 1,
      discNo: null,
      durationMs: i % 11 === 4 ? null : 95_000 + ((i * 7919) % 260_000),
      genre: i % 9 === 0 ? "Piano" : i % 9 === 1 ? "Rock" : null,
      file: `${String((i % 8) + 1).padStart(2, "0")} ${title}.mp3`,
      folder: album,
    };
  });

  const player = {
    current: null,
    playing: false,
    positionMs: 0,
    durationMs: null,
    volume: 0.7,
    shuffle: false,
    repeat: "off",
    queue: [],
    upNext: [],
  };
  let context = [];
  let pos = -1;
  let generation = 1; // of the library; edits must name the one they were made in
  const views = { albums: "cards", artists: "cards", genres: "list", playlists: "cards" };
  const photoKey = (name) => name.normalize("NFC").toLowerCase();
  let photoVersion = 1;
  const photos = {
    artists: new Set(params.has("artistPhoto") ? [photoKey(params.get("artistPhoto"))] : []),
    genres: new Set(),
    playlists: new Set(),
  };

  const listeners = new Map();
  const emit = (event, payload) => {
    for (const handler of listeners.get(event) ?? []) handler({ event, payload });
  };

  function play(id) {
    player.current = id ?? null;
    player.playing = id != null;
    player.positionMs = 0;
    player.durationMs = id == null ? null : tracks[id]?.durationMs ?? null;
  }

  const handlers = {
    get_library: () => ({
      root: "C:\\Users\\friend\\Music",
      rootName: "Music",
      scanning: false,
      generation,
      audioError: params.get("audioError"),
      tracks,
    }),
    get_state: () => structuredClone(player),
    get_settings: () => ({ views: { ...views } }),
    set_view: ({ tab, view }) => {
      views[tab] = view;
      return { views: { ...views } };
    },
    pick_image: () => (params.has("pickCancel") ? null : "C:\\Pictures\\photo.jpg"),
    set_photo: ({ target }) => changePhoto(target, true),
    remove_photo: ({ target }) => changePhoto(target, false),
    get_photos: () => ({
      version: photoVersion,
      artists: [...photos.artists],
      genres: [...photos.genres],
      playlists: [...photos.playlists],
    }),
    choose_folder: () => false,
    rescan: () => {
      generation += 1;
      if (params.has("rescanShifts")) {
        tracks.unshift({ ...tracks[0], title: `New Arrival ${generation}`, file: `00 New Arrival ${generation}.mp3` });
        tracks.forEach((track, i) => {
          track.id = i;
        });
      }
      queueMicrotask(() => emit("library-changed", null));
    },
    play_context: ({ trackIds, startIndex }) => {
      context = trackIds;
      pos = startIndex;
      play(trackIds[startIndex]);
    },
    toggle_play: () => {
      if (player.current != null) player.playing = !player.playing;
    },
    next_track: () => {
      if (player.queue.length) play(player.queue.shift());
      else if (pos + 1 < context.length) play(context[++pos]);
      else play(null);
    },
    previous_track: () => {
      if (pos > 0) play(context[--pos]);
    },
    stop: () => play(null),
    seek: ({ positionMs }) => {
      player.positionMs = positionMs;
    },
    set_volume: ({ volume }) => {
      player.volume = volume;
    },
    set_shuffle: ({ on }) => {
      player.shuffle = on;
    },
    set_repeat: ({ mode }) => {
      player.repeat = mode;
    },
    play_next: ({ trackIds }) => {
      player.queue.unshift(...trackIds);
    },
    add_to_queue: ({ trackIds }) => {
      player.queue.push(...trackIds);
    },
    remove_from_queue: ({ index }) => {
      player.queue.splice(index, 1);
    },
    clear_queue: () => {
      player.queue = [];
    },
    jump_to_queue: ({ index }) => {
      play(player.queue.splice(0, index + 1).at(-1));
    },
    edit_tracks: async ({ trackIds, edit, generation: from }) => {
      const delay = Number(params.get("editDelay") ?? 0);
      if (delay) await new Promise((resolve) => setTimeout(resolve, delay));
      // Like the backend: errors arrive as plain strings.
      if (from !== generation) throw "The library was rescanned. Select the songs again";
      const fails = Number(params.get("editFails") ?? 0);
      const failed = trackIds.slice(0, fails).map((id) => ({
        file: `${tracks[id].folder}\\${tracks[id].file}`,
        error: "Couldn't save tags: Access is denied. (os error 5)",
      }));
      for (const id of trackIds.slice(fails)) {
        for (const [field, value] of Object.entries(edit)) tracks[id][field] = value.trim() || null;
      }
      queueMicrotask(() => emit("library-changed", null));
      return { updated: trackIds.length - failed.length, failed };
    },
    jump_to_context: ({ orderIndex }) => {
      pos = orderIndex;
      play(context[pos]);
    },
  };

  // Generated covers; every fifth track has none, like real libraries.
  function coverUrl(id) {
    if (id % 5 === 2) return "data:image/png;base64,broken";
    const hue = (id * 47) % 360;
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><defs><linearGradient id="g" x2="1" y2="1"><stop stop-color="hsl(${hue} 70% 62%)"/><stop offset="1" stop-color="hsl(${(hue + 50) % 360} 60% 32%)"/></linearGradient></defs><rect width="10" height="10" fill="url(#g)"/></svg>`;
    // The trailing "#" turns the app's "?g=<generation>" suffix into a harmless fragment.
    return `data:image/svg+xml,${encodeURIComponent(svg)}#`;
  }

  async function changePhoto(target, set) {
    let report = { updated: 1, failed: [] };
    if (target.kind === "album") {
      const delay = Number(params.get("photoDelay") ?? 0);
      if (delay) await new Promise((resolve) => setTimeout(resolve, delay));
      const fails = Number(params.get("photoFails") ?? 0);
      const failed = target.trackIds.slice(0, fails).map((id) => ({
        file: `${tracks[id].folder}\\${tracks[id].file}`,
        error: "Couldn't save tags: Access is denied. (os error 5)",
      }));
      report = { updated: target.trackIds.length - failed.length, failed };
    } else {
      const keys = photos[`${target.kind}s`];
      const key = photoKey(target.name);
      report.updated = set || keys.has(key) ? 1 : 0;
      if (set) keys.add(key);
      else keys.delete(key);
    }
    photoVersion += 1;
    queueMicrotask(() => emit("photos-changed", null));
    return report;
  }

  // A photo: a flat colour from its key, with the key's first letter.
  function artworkUrl(path) {
    const key = path.slice(path.indexOf("/") + 1);
    const hue = [...key].reduce((sum, c) => sum + c.codePointAt(0), 0) % 360;
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10" fill="hsl(${hue} 55% 45%)"/><text x="5" y="6.8" font-size="5" text-anchor="middle" fill="white" font-family="sans-serif">${key[0]?.toUpperCase() ?? ""}</text></svg>`;
    return `data:image/svg+xml,${encodeURIComponent(svg)}#artwork`;
  }

  const dropHandlers = [];
  window.__mockDrop = (payload) => dropHandlers.forEach((handler) => handler({ payload }));

  window.__mockCalls = [];
  window.__mockEmit = emit;
  window.__mockPlayer = player;
  window.__TAURI__ = {
    core: {
      async invoke(command, args = {}) {
        window.__mockCalls.push({ command, args: structuredClone(args) });
        const handler = handlers[command];
        if (!handler) throw new Error(`mock: unknown command ${command}`);
        const result = handler(args);
        if (!command.startsWith("get_") && command !== "choose_folder" && command !== "rescan") {
          player.upNext = context.slice(pos + 1, pos + 51).map((track, i) => ({ track, orderIndex: pos + 1 + i }));
          queueMicrotask(() => emit("player-state", structuredClone(player)));
        }
        return result ?? null;
      },
      convertFileSrc: (path, protocol) => (protocol === "artwork" ? artworkUrl(path) : coverUrl(Number(path))),
    },
    webview: {
      getCurrentWebview: () => ({
        onDragDropEvent: async (handler) => {
          dropHandlers.push(handler);
          return () => {};
        },
      }),
    },
    event: {
      async listen(event, handler) {
        if (!listeners.has(event)) listeners.set(event, new Set());
        listeners.get(event).add(handler);
        return () => listeners.get(event).delete(handler);
      },
    },
  };
})();
