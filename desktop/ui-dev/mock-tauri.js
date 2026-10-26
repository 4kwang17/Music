// A fake Tauri backend for working on desktop/ui in an ordinary browser.
// Dev only; not shipped. Inject it before the page loads, e.g. with Playwright:
//   await page.addInitScript({ path: "<abs>/desktop/ui-dev/mock-tauri.js" });
//   await page.goto("http://localhost:5173/?tracks=10000");
// Query parameters: tracks=<n> (default 200), audioError=<message>,
// editDelay=<ms> (how long edit_tracks takes), editFails=<n> (the first n
// songs of each edit fail), rescanShifts (a rescan adds a song at the top, so
// every id moves on by one, as when new music arrives), artistPhoto=<name>
// (that artist has a photo), pickCancel (the image picker is cancelled),
// pickDelay=<ms> (how long the image picker stays open), playlistDelay=<ms>
// (how long removing or moving playlist songs takes), photoDelay=<ms> and
// photoFails=<n> (album photos: how long they take, and how many of the songs
// fail), genreDelay=<ms> (how long each Find genres lookup takes).
// window.__mockDrop(payload) simulates dropping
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
      // Song 3 came from YouTube (the mock's search finds it again).
      youtubeId: i === 3 ? "ytlibrary01" : null,
      hasVideo: params.has("video") && i === Number(params.get("video") || 1),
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
    output: null,
  };
  let context = [];
  let pos = -1;
  let generation = 1; // of the library; edits must name the one they were made in
  const views = { albums: "cards", artists: "cards", genres: "list", playlists: "cards" };
  // ?appearance=<json> (e.g. {"look":"dj","accent":"teal"}) is the saved appearance;
  // ?saveFails makes set_appearance fail.
  const appearance = { colorMode: "system", accent: "own", look: "material", ...JSON.parse(params.get("appearance") ?? "{}") };
  // ?lossless starts with Lossless on; ?losslessFallback makes every song fall back to the shared
  // output; ?noLossless is a system without exclusive output (a Mac).
  let lossless = params.has("lossless");
  const losslessAvailable = !params.has("noLossless");
  const BUSY = "Lossless is off for this song: another app is using the speakers exclusively.";
  // Lyrics: song 0 synced (a line every 4 s), 1 plain, 2 instrumental, the rest none.
  // ?lyricsDelay=ms delays answers; ?lyricsOffline can't reach LRCLIB; ?lyricsOff has lookups off.
  const SYNCED = [
    "Hello, hello",
    "사랑해 사랑해 오늘 밤에도",
    "夜に駆ける 夜に駆ける 二人だけの世界で 夜に駆ける 夜に駆ける 二人だけの世界で 夜に駆ける",
    "Into the night",
    "Paper lights, paper lights",
    "아직도 너를",
    "まだ見ぬ明日へ",
    "",
    "One more time",
    "The end",
    "끝",
  ];
  const chosenLyrics = new Map(); // Find lyrics… choices, as the backend keeps them
  const lyricsOf = (trackId) => {
    if (chosenLyrics.has(trackId)) return chosenLyrics.get(trackId);
    if (params.has("lyricsOffline")) return { trackId, state: "unreachable", lines: [], text: "", source: null };
    if (params.has("lyricsOff")) return { trackId, state: "off", lines: [], text: "", source: null };
    if (trackId === 0) {
      const lines = SYNCED.map((text, i) => ({ atMs: i * 4000, text }));
      // ?recognized: its lyrics were found under the name Shazam heard.
      const recognized = params.has("recognized") ? "LOCO — ITZY" : null;
      // ?timed: its lyrics were timed on this PC.
      return { trackId, state: "synced", lines, text: "", source: params.has("timed") ? "timed" : "lrclib", recognized };
    }
    const plain = "Plain words\n\nNo timing here\nThird line";
    if (trackId === 1) return { trackId, state: "plain", lines: [], text: plain, source: "file" };
    if (trackId === 2) return { trackId, state: "instrumental", lines: [], text: "", source: "lrclib" };
    return { trackId, state: "none", lines: [], text: "", source: null };
  };
  let lyricsOnline = !params.has("lyricsOff");
  let lyricsNetease = !params.has("neteaseOff");
  // .lrc files beside songs: on, and a sweep reports 300 ms after load (?filesFailed: 3 couldn't be saved).
  let lyricsFiles = true;
  let lyricsRecognize = !params.has("recognizeOff");
  let lyricsTiming = params.has("timingOn");
  let filesSaved = 0;
  let filesFailed = 0;
  setTimeout(() => {
    filesSaved = 386;
    filesFailed = params.has("filesFailed") ? 3 : 0;
    emit("lyrics-files", { saved: filesSaved, failed: filesFailed });
  }, 300);
  // ?video: the test clip, held in memory so it can be seeked (a plain test
  // server doesn't answer byte ranges; the app's own server does).
  let videoBlob = null;
  if (params.has("video")) {
    fetch(new URL("../ui-dev/fixtures/test-clip.webm", location.href))
      .then((r) => r.blob())
      .then((blob) => (videoBlob = URL.createObjectURL(blob)))
      .catch(() => {});
  }
  let showVideos = !params.has("videosOff");
  // ?language=kr (or en, jp) is the saved Language; ?aliases starts with two aliases for mock artists.
  let language = params.get("language") ?? "system";
  let aliases = params.has("aliases")
    ? [
        { en: "Hatsune Miku", kr: "하츠네 미쿠", jp: "初音ミク" },
        { en: "The Night Shift", kr: "더 나이트 시프트", jp: "ナイトシフト" },
      ]
    : [];
  /** save_aliases' checks, as aliases.rs makes them. */
  const checkAliases = (rows) => {
    const seen = new Set();
    const kept = [];
    for (const row of rows) {
      const clean = (name) => (name == null || !String(name).trim() ? null : String(name).trim());
      const next = { en: clean(row.en), kr: clean(row.kr), jp: clean(row.jp) };
      const names = [next.en, next.kr, next.jp].filter(Boolean);
      if (!names.length) continue;
      if (names.length === 1) throw `Add at least two names to ${names[0]}`;
      const own = new Set();
      for (const name of names) {
        const key = name.normalize("NFC").toLowerCase();
        if (seen.has(key) && !own.has(key)) throw `${name} is already in another alias`;
        own.add(key);
      }
      own.forEach((key) => seen.add(key));
      kept.push(next);
    }
    return kept;
  };
  const settingsDto = () => ({
    views: { ...views },
    appearance: { ...appearance },
    lossless,
    losslessAvailable,
    lyricsOnline,
    lyricsNetease,
    lyricsFiles,
    lyricsFilesSaved: filesSaved,
    lyricsFilesFailed: filesFailed,
    lyricsRecognize,
    lyricsRecognizedNamed: 31,
    lyricsRecognizedAsked: 54,
    lyricsTiming,
    lyricsTimed: 9,
    lyricsTimingTotal: 23,
    lyricsTimingLeft: params.has("timingDone") ? 0 : 5,
    showVideos,
    language,
    lyricsChecked: 812,
    lyricsTotal: 5031,
    pictures: structuredClone(galleries),
  });
  const FOUND = [
    { id: 11, title: "Far Away", artist: "Someone", album: "Long", durationMs: 400000, synced: true,
      preview: ["far one"] },
    { id: 12, title: "Close", artist: "Someone", album: "Near", durationMs: 0, synced: true,
      preview: ["first line", "second line"] },
    { id: 13, title: "No length", artist: "Someone", album: null, durationMs: null, synced: false, preview: ["plain"] },
  ];
  const showOutput = () => {
    player.output =
      !lossless || !losslessAvailable || player.current == null
        ? null
        : params.has("losslessFallback")
          ? { mode: "shared", format: "44.1 kHz", reason: BUSY }
          : { mode: "bitPerfect", format: "24-bit / 96 kHz", reason: null };
  };
  const photoKey = (name) => name.normalize("NFC").toLowerCase();
  let photoVersion = 1;
  // The picture galleries: ?lobby starts Blue Archive's with a picture (and
  // ?pictures=megumin,aqua Konosuba's). Added pictures are cut out 300 ms
  // later (?cutFails: the cut fails; ?modelProgress: the model downloads
  // first); ?addFails makes adding fail.
  const galleries = Object.fromEntries(
    ["bluearchive", "megumin", "aqua", "darkness"].map((slot) => [slot, { slot, chosen: null, items: [], revision: 0 }]),
  );
  let pictureCount = 0;
  const changed = (slot) => {
    galleries[slot].revision += 1;
    return structuredClone(galleries[slot]);
  };
  const newPicture = (slot, state) => {
    const id = `p${String(++pictureCount).padStart(7, "0")}`;
    galleries[slot].items.push({ id, cutout: false, cut: false, state, error: null });
    galleries[slot].chosen ??= id;
    return id;
  };
  for (const slot of [
    ...(params.has("lobby") ? ["bluearchive"] : []),
    ...(params.get("pictures")?.split(",").filter(Boolean) ?? []),
  ]) {
    newPicture(slot, "ready");
  }
  const pictureItem = (slot, id) => {
    const item = galleries[slot]?.items.find((it) => it.id === id);
    if (!item) throw "That picture is gone";
    return item;
  };
  let modelReady = !params.has("modelProgress");
  const cutLater = (slot, id, { fails = params.has("cutFails") } = {}) => {
    let wait = 300;
    if (!modelReady) {
      modelReady = true;
      emit("cutout-model", { state: "downloading", progress: 0, error: null });
      setTimeout(() => emit("cutout-model", { state: "downloading", progress: 0.42, error: null }), 100);
      setTimeout(() => emit("cutout-model", { state: "ready", progress: 1, error: null }), 1000);
      wait = 1300;
    }
    setTimeout(() => {
      const item = galleries[slot].items.find((it) => it.id === id);
      if (!item) return;
      if (fails) Object.assign(item, { state: "failed", error: "Couldn't download the cutout model: offline" });
      else Object.assign(item, { state: "ready", error: null, cut: true, cutout: true });
      emit("picture-changed", { slot, gallery: changed(slot) });
    }, wait);
  };
  const photos = {
    artists: new Set(params.has("artistPhoto") ? [photoKey(params.get("artistPhoto"))] : []),
    genres: new Set(),
    playlists: new Set(),
  };

  // Playlists: "Morning run" (5 songs from 5 albums) and "Rainy days" (3 songs
  // and one that isn't found).
  let lastRevision = 0;
  const revise = () => ++lastRevision;
  const entryOf = (id) => ({ trackId: id, label: tracks[id].title, durationMs: null });
  const playlists = [
    // With fewer tracks (?tracks=20), the songs that don't exist are left out.
    { name: "Morning run", revision: revise(), entries: [0, 9, 17, 26, 33].filter((id) => id < count).map(entryOf) },
    {
      name: "Rainy days",
      revision: revise(),
      entries: [entryOf(3), { trackId: null, label: "Gone", durationMs: 200_000 }, entryOf(4), entryOf(5)],
    },
  ];
  const playlistsDto = () => ({
    playlists: structuredClone(
      [...playlists].sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: "base" })),
    ),
    // ?unreadable=<name> lists a playlist file that couldn't be read.
    unreadable: params.getAll("unreadable"),
  });
  const playlistsChanged = () => queueMicrotask(() => emit("playlists-changed", null));
  const playlistDelay = () =>
    new Promise((resolve) => setTimeout(resolve, Number(params.get("playlistDelay") ?? 0)));
  const playlistNamed = (name) => {
    const playlist = playlists.find((p) => p.name === name);
    if (!playlist) throw `No playlist called ${name}`;
    return playlist;
  };
  const sameGeneration = (from) => {
    if (from !== generation) throw "The library was rescanned. Select the songs again";
  };
  // The backend's rules for names (core/src/playlists.rs check_name).
  const checkName = (typed, renaming = null) => {
    const name = typed.trim();
    if (!name) throw "Give the playlist a name";
    if ([...name].length > 100) throw "Use 100 characters or fewer";
    if (/[\\/:*?"<>|]/.test(name)) throw `A name can't contain \\ / : * ? " < > |`;
    if (name.startsWith(".") || /[. ]$/.test(name)) {
      throw "A name can't start with a dot or end with a dot or a space";
    }
    if (/^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/i.test(name.split(".")[0])) {
      throw "Windows doesn't allow that name";
    }
    const taken = playlists.find((p) => p.name !== renaming && photoKey(p.name) === photoKey(name));
    if (taken) throw `There's already a playlist called ${taken.name}`;
    return name;
  };

  // The YouTube tab: ?ytTools gets the tools first (≈1.5 s), ?ytToolsFail
  // fails that, ?ytFails makes the first download fail, ?ytOffline fails search.
  let ytTools = params.has("ytTools") || params.has("ytToolsFail")
    ? { state: "missing", progress: 0, error: null }
    : { state: "ready", progress: 1, error: null };
  let ytToolsTimer = null;
  const startYtTools = () => {
    if (ytTools.state === "ready" || ytToolsTimer) return;
    ytTools = { state: "downloading", progress: 0, error: null };
    ytToolsTimer = setInterval(() => {
      ytTools.progress = Math.min(1, ytTools.progress + 0.14);
      if (params.has("ytToolsFail") && ytTools.progress > 0.4) {
        ytTools = { state: "failed", progress: 0, error: "Couldn't download the YouTube tools: yt-dlp.exe didn't download correctly" };
      } else if (ytTools.progress >= 1) {
        ytTools = { state: "ready", progress: 1, error: null };
      }
      emit("youtube-tools", { ...ytTools });
      if (ytTools.state !== "downloading") {
        clearInterval(ytToolsTimer);
        ytToolsTimer = null;
      }
    }, 200);
  };
  const ytThumb = (i) => {
    const hue = (i * 47) % 360;
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 9"><rect width="16" height="9" fill="hsl(${hue} 60% 45%)"/><path d="M6.5 2.5v4l3.5-2z" fill="white"/></svg>`;
    return `data:image/svg+xml,${encodeURIComponent(svg)}`;
  };
  const ytPart = () => ({ state: "waiting", downloaded: 0, total: null, etaS: null });
  const ytJobs = [];
  let ytFailNext = params.has("ytFails");
  const ytAdd = (video, album) => {
    if (ytJobs.some((j) => j.videoId === video.id)) return;
    ytJobs.push({
      id: `job-${video.id}`, videoId: video.id, title: video.title, channel: video.channel, album,
      thumbnail: video.thumbnail ?? null, durationS: video.durationS ?? null, stem: video.title, folder: video.channel,
      status: "queued", audio: ytPart(), video: ytPart(), error: null, note: null,
    });
  };
  let ytTimer = null;
  // One download at a time: audio 20 MB, then video 60 MB, a few MB per 0.2 s.
  const ytTick = () => {
    if (ytTimer) return;
    ytTimer = setInterval(() => {
      let job = ytJobs.find((j) => j.status === "running");
      if (!job) {
        job = ytJobs.find((j) => j.status === "queued");
        if (!job) {
          clearInterval(ytTimer);
          ytTimer = null;
          return;
        }
        job.status = "running";
      }
      const part = job.audio.state !== "done" ? job.audio : job.video;
      const total = part === job.audio ? 20_000_000 : 60_000_000;
      if (part.state !== "downloading") Object.assign(part, { state: "downloading", downloaded: 0, total, etaS: null });
      if (ytFailNext && part === job.audio && part.downloaded >= 4_000_000) {
        ytFailNext = false;
        Object.assign(job, { status: "failed", error: "Private video. Sign in if you've been granted access to this video" });
        part.state = "failed";
      } else {
        part.downloaded = Math.min(total, part.downloaded + (part === job.audio ? 4_000_000 : 9_000_000));
        part.etaS = Math.round(((total - part.downloaded) / 9_000_000) * 0.2 * 5);
        if (part.downloaded >= total) {
          part.state = "done";
          if (part === job.video) job.status = "done";
        }
      }
      emit("youtube-jobs", { jobs: structuredClone(ytJobs) });
    }, 200);
  };

  const listeners = new Map();
  const emit = (event, payload) => {
    for (const handler of listeners.get(event) ?? []) handler({ event, payload });
  };

  // The song plays: its position moves on and is reported, as the backend does.
  setInterval(() => {
    if (!player.playing || player.current == null) return;
    player.positionMs = Math.min(player.positionMs + 200, player.durationMs ?? Infinity);
    emit("player-position", { positionMs: player.positionMs, durationMs: player.durationMs });
  }, 200);

  function play(id) {
    player.current = id ?? null;
    player.playing = id != null;
    player.positionMs = 0;
    player.durationMs = id == null ? null : tracks[id]?.durationMs ?? null;
    showOutput();
    if (player.output?.mode === "shared") queueMicrotask(() => emit("player-error", { message: BUSY }));
  }

  // Find genres runs, and the run of each lookup asked (window.__genreAsks).
  let genreRun = 0;
  const genreAsks = (window.__genreAsks = []);

  // Match videos: song 3's video is song 10's same recording, "Busy video"
  // another version of song 20 (and can't be recycled), an old one matches
  // nothing; song 30 already plays "Guitar video".
  let matchRun = 0;
  const matchVideos = [
    { video: "C:\\Music\\YouTube\\Chan\\three.video.mp4", title: tracks[3].title, trackId: 3, thumb: null, durationMs: tracks[3].durationMs },
    { video: "C:\\Music\\YouTube\\Chan\\busy.video.mp4", title: "Busy video (MV)", trackId: null, thumb: null, durationMs: 200_000 },
    { video: "C:\\Music\\YouTube\\Chan\\old.video.webm", title: "Old video", trackId: null, thumb: null, durationMs: 180_000 },
  ];
  const matchLinks = [{ songId: 30, video: "C:\\Music\\YouTube\\Chan\\guitar.video.mp4", title: "Guitar video", thumb: null }];
  const suggestions = {
    three: { songId: 10, verdict: "same", offsetMs: 3100 },
    busy: { songId: 20, verdict: "other", offsetMs: null },
    old: { songId: null, verdict: "none", offsetMs: null },
  };
  const suggestionFor = (video) => suggestions[video.split("\\").pop().split(".")[0]] ?? suggestions.old;

  const handlers = {
    video_match_summary: () => structuredClone({ videos: matchVideos, links: matchLinks, generation }),
    new_video_match_run: () => ++matchRun,
    suggest_video_match: async ({ video, run }) => {
      await new Promise((resolve) => setTimeout(resolve, Number(params.get("matchDelay") ?? 300)));
      if (run !== matchRun) throw "stopped";
      return { ...suggestionFor(video), generation };
    },
    compare_video: async ({ songId }) => {
      await new Promise((resolve) => setTimeout(resolve, 200));
      return { songId, verdict: songId % 2 ? "other" : "same", offsetMs: songId % 2 ? null : -1200, generation };
    },
    apply_video_matches: ({ rows }) => {
      const report = { matched: 0, failed: [] };
      for (const row of rows) {
        const at = matchVideos.findIndex((v) => v.video === row.video);
        if (at < 0) continue;
        if (matchVideos[at].title.includes("Busy")) {
          report.failed.push({ title: matchVideos[at].title, reason: "Couldn't move it to the Recycle Bin: in use" });
          continue;
        }
        const [video] = matchVideos.splice(at, 1);
        matchLinks.push({ songId: row.songId, video: video.video, title: video.title, thumb: null });
        report.matched++;
      }
      if (report.matched) queueMicrotask(() => emit("library-changed", null));
      return report;
    },
    unmatch_video: ({ songId }) => {
      const at = matchLinks.findIndex((l) => l.songId === songId);
      if (at < 0) throw "That song has no matched video";
      const [link] = matchLinks.splice(at, 1);
      matchVideos.push({ video: link.video, title: link.title, trackId: null, thumb: null, durationMs: 200_000 });
      queueMicrotask(() => emit("library-changed", null));
      return null;
    },
    get_library: () => ({
      root: "C:\\Users\\friend\\Music",
      rootName: "Music",
      scanning: false,
      generation,
      audioError: params.get("audioError"),
      tracks,
    }),
    get_state: () => structuredClone(player),
    get_settings: settingsDto,
    set_view: ({ tab, view }) => {
      views[tab] = view;
      return settingsDto();
    },
    search_lyrics: ({ durationMs }) => {
      if (params.has("lyricsOffline")) throw "Couldn't reach the lyrics service";
      if (!lyricsOnline) throw "Lyrics lookup is off";
      const found = FOUND.map((hit) => (hit.id === 12 ? { ...hit, durationMs: (durationMs ?? 200000) + 1000 } : hit));
      const off = (hit) =>
        hit.durationMs == null || durationMs == null ? Infinity : Math.abs(hit.durationMs - durationMs);
      const sorted = found.sort((a, b) => off(a) - off(b));
      // NetEase results after LRCLIB's, without their lyrics (lyrics_preview has them).
      const netease = { id: 77, title: "고래", artist: "AKMU", album: null, durationMs: 199000, synced: false, preview: [], source: "netease" };
      return lyricsNetease ? [...sorted, netease] : sorted;
    },
    lyrics_preview: ({ source }) => (source === "netease" ? ["고래야 적어도 바다는", "네가 가졌으면 좋겠어"] : []),
    set_lyrics_files: ({ on }) => {
      lyricsFiles = on;
      return settingsDto();
    },
    // ?timingFails: Time automatically isn't sure. The switch "downloads" in two steps.
    set_lyrics_timing: ({ on }) => {
      lyricsTiming = on;
      if (on) {
        setTimeout(() => emit("timing-model", { state: "downloading", progress: 0.3, error: null }), 100);
        setTimeout(() => emit("timing-model", { state: "downloading", progress: 0.8, error: null }), 200);
        setTimeout(() => emit("timing-model", { state: "ready", progress: 1, error: null }), 300);
      }
      return settingsDto();
    },
    time_lyrics: async ({ lines }) => {
      await new Promise((resolve) => setTimeout(resolve, Number(params.get("timingDelay") ?? 300)));
      if (params.has("timingFails")) throw "Couldn't time these lyrics confidently";
      return lines.map((_, i) => 2000 + i * 4000);
    },
    set_lyrics_recognize: ({ on }) => {
      lyricsRecognize = on;
      return settingsDto();
    },
    set_lyrics_netease: ({ on }) => {
      lyricsNetease = on;
      return settingsDto();
    },
    choose_lyrics: ({ trackId, choice }) => {
      queueMicrotask(() => emit("lyrics-changed", { trackId }));
      const lines = ["first line", "second line"].map((text, i) => ({ atMs: i * 4000, text }));
      const chosen =
        choice == null
          ? { trackId, state: "none", lines: [], text: "", source: null }
          : { trackId, state: "synced", lines, text: "", source: choice.source };
      chosenLyrics.set(trackId, chosen);
      return chosen;
    },
    look_again_lyrics: () => 179,
    // Find lyrics… Also try: song 3 has other names, the rest none.
    lyrics_queries: ({ trackId }) =>
      trackId === 3
        ? [
            { title: "설국", artist: "Yorushika" },
            { title: "雪国", artist: "ヨルシカ" },
          ]
        : [],
    own_lyrics: ({ trackId, text }) => {
      if (!text.trim()) throw "Add some lyrics first";
      queueMicrotask(() => emit("lyrics-changed", { trackId }));
      const stamped = [...text.matchAll(/^\[(\d+):(\d+(?:\.\d+)?)\](.*)$/gm)];
      const kept = stamped.length
        ? { trackId, state: "synced", lines: stamped.map((m) => ({ atMs: (Number(m[1]) * 60 + Number(m[2])) * 1000, text: m[3] })), text: "", source: "own" }
        : { trackId, state: "plain", lines: [], text, source: "own" };
      chosenLyrics.set(trackId, kept);
      return kept;
    },
    // ?lyricsFileError: the picked file isn't text.
    pick_lyrics_file: () => {
      if (params.has("lyricsFileError")) throw "Couldn't read that file as text";
      return "[00:01.00]From a file\n[00:05.00]Second line";
    },
    set_lyrics_online: ({ on }) => {
      lyricsOnline = on;
      return settingsDto();
    },
    // Find genres: "Field Notes" can't be reached; a name ending in 0, 3, 6 or 9 isn't found.
    new_genre_run: () => ++genreRun,
    find_genre: async ({ query, run }) => {
      await new Promise((resolve) => setTimeout(resolve, Number(params.get("genreDelay") ?? 150)));
      genreAsks.push(run);
      const name = query.album ?? query.title;
      if (name === "Field Notes") throw "Couldn't reach Apple or Deezer";
      if (/[0369]$/.test(name)) return null;
      return { genre: "J-Pop", source: "iTunes", matched: name };
    },
    get_lyrics: async ({ trackId }) => {
      await new Promise((resolve) => setTimeout(resolve, Number(params.get("lyricsDelay") ?? 0)));
      return lyricsOf(trackId);
    },
    set_lossless: ({ on }) => {
      lossless = on;
      showOutput();
      return settingsDto();
    },
    set_appearance: ({ colorMode, accent, look, character }) => {
      if (params.has("saveFails")) throw "Couldn't save the settings: Access is denied. (os error 5)";
      Object.assign(appearance, { colorMode, accent, look, character });
      return settingsDto();
    },
    pick_image: async () => {
      await new Promise((resolve) => setTimeout(resolve, Number(params.get("pickDelay") ?? 0)));
      return params.has("pickCancel") ? null : "C:\\Pictures\\photo.jpg";
    },
    pick_images: async () => {
      await new Promise((resolve) => setTimeout(resolve, Number(params.get("pickDelay") ?? 0)));
      return params.has("pickCancel") ? [] : ["C:\\Pictures\\one.png", "C:\\Pictures\\two.jpg"];
    },
    add_pictures: ({ slot, paths }) => {
      if (params.has("addFails")) throw "Couldn't open that image: The image format could not be determined";
      const gallery = galleries[slot];
      const skipped = [];
      for (const _ of paths) {
        if (gallery.items.length >= 50) {
          skipped.push("A gallery holds up to 50 pictures");
          break;
        }
        cutLater(slot, newPicture(slot, "cutting"));
      }
      return { ...changed(slot), ...(skipped.length ? { skipped } : {}) };
    },
    remove_picture: ({ slot, id }) => {
      const gallery = galleries[slot];
      const at = gallery.items.indexOf(pictureItem(slot, id));
      gallery.items.splice(at, 1);
      if (gallery.chosen === id) gallery.chosen = (gallery.items[at] ?? gallery.items[at - 1])?.id ?? null;
      return changed(slot);
    },
    choose_picture: ({ slot, id }) => {
      pictureItem(slot, id);
      galleries[slot].chosen = id;
      return changed(slot);
    },
    set_cutout: ({ slot, id, on }) => {
      pictureItem(slot, id).cutout = on;
      return changed(slot);
    },
    retry_cutout: ({ slot, id }) => {
      Object.assign(pictureItem(slot, id), { state: "cutting", error: null });
      cutLater(slot, id, { fails: false });
      return changed(slot);
    },
    set_show_videos: ({ on }) => {
      showVideos = on;
      return settingsDto();
    },
    set_language: ({ language: next }) => {
      if (params.has("languageFails")) throw "Couldn't save the Language setting";
      language = next;
      return settingsDto();
    },
    get_aliases: () => structuredClone(aliases),
    save_aliases: ({ rows }) => {
      aliases = checkAliases(rows);
      return structuredClone(aliases);
    },
    set_shown_names: (names) => {
      window.__mockShownNames = names;
    },
    youtube_status: () => {
      startYtTools();
      return { tools: { ...ytTools }, jobs: structuredClone(ytJobs) };
    },
    youtube_search: async ({ query }) => {
      await new Promise((resolve) => setTimeout(resolve, 150));
      if (params.has("ytOffline")) throw "Couldn't reach YouTube";
      return Array.from({ length: 20 }, (_, i) => ({
        id: i === 2 ? "ytlibrary01" : `ytresult${String(i).padStart(3, "0")}`,
        title: i === 0 ? `${query} (Official Music Video) — a rather long title that goes on and on` : `${query} ${i + 1}`,
        channel: i % 3 ? "Some Channel" : "Yorushika - Topic",
        durationS: 120 + i * 17,
        thumbnail: ytThumb(i),
      }));
    },
    youtube_add: ({ links, found, channelLimit }) => {
      for (const link of links) {
        if (!/^(https?:\/\/)?([a-z]+\.)?(youtube\.com|youtu\.be)\//i.test(link.trim())) {
          throw "Use a youtube.com or youtu.be video, playlist or channel link";
        }
      }
      for (const video of found) ytAdd(video, null);
      for (const [n, link] of links.entries()) {
        const count = link.includes("list=") ? 3 : link.includes("@") ? Math.min(channelLimit, 2) : 1;
        for (let i = 0; i < count; i++) {
          ytAdd({ id: `ytlink${n}${i}`.padEnd(11, "0"), title: `Linked video ${i + 1}`, channel: "Linked Channel", durationS: 200 }, link.includes("list=") ? "A Playlist" : null);
        }
      }
      ytTick();
      return structuredClone(ytJobs);
    },
    youtube_cancel: ({ id }) => {
      const job = ytJobs.find((j) => j.id === id);
      if (!job || !["queued", "running"].includes(job.status)) throw "This download has already stopped";
      job.status = "cancelled";
      for (const part of [job.audio, job.video]) if (part.state === "downloading") part.state = "waiting";
      return structuredClone(ytJobs);
    },
    youtube_retry: ({ id }) => {
      const job = ytJobs.find((j) => j.id === id);
      Object.assign(job, { status: "queued", error: null });
      if (job.audio.state !== "done") job.audio = ytPart();
      job.video = ytPart();
      ytTick();
      return structuredClone(ytJobs);
    },
    youtube_clear_finished: () => {
      ytJobs.splice(0, ytJobs.length, ...ytJobs.filter((j) => !["done", "failed", "cancelled"].includes(j.status)));
      return structuredClone(ytJobs);
    },
    youtube_retry_tools: () => {
      ytTools = { state: "missing", progress: 0, error: null };
      startYtTools();
      return { ...ytTools };
    },
    set_photo: ({ target }) => changePhoto(target, true),
    remove_photo: ({ target }) => changePhoto(target, false),
    get_playlists: () => playlistsDto(),
    check_playlist_name: ({ name, renaming }) => checkName(name, renaming),
    create_playlist: ({ name, trackIds, generation: from }) => {
      sameGeneration(from);
      playlists.push({ name: checkName(name), revision: revise(), entries: [...new Set(trackIds)].map(entryOf) });
      playlistsChanged();
      return playlistsDto();
    },
    add_to_playlist: ({ name, trackIds, generation: from }) => {
      sameGeneration(from);
      const playlist = playlistNamed(name);
      const present = new Set(playlist.entries.map((e) => e.trackId));
      const fresh = trackIds.filter((id) => !present.has(id));
      // Like the backend: a song sent twice goes in once.
      const added = [...new Set(fresh)];
      if (added.length) {
        playlist.entries.push(...added.map(entryOf));
        playlist.revision = revise();
      }
      playlistsChanged();
      return { added: added.length, skipped: trackIds.length - fresh.length, playlists: playlistsDto() };
    },
    remove_from_playlist: async ({ name, positions, revision }) => {
      await playlistDelay();
      const playlist = playlistNamed(name);
      if (playlist.revision !== revision) throw "The playlist changed. Try again";
      playlist.entries = playlist.entries.filter((_, i) => !positions.includes(i));
      playlist.revision = revise();
      playlistsChanged();
      return playlistsDto();
    },
    move_in_playlist: async ({ name, positions, to, revision }) => {
      await playlistDelay();
      const playlist = playlistNamed(name);
      // ?moveStale: someone else changed the playlist first (here, reversed it).
      if (params.has("moveStale")) {
        playlist.entries.reverse();
        playlist.revision = revise();
      }
      if (playlist.revision !== revision) throw "The playlist changed. Try again";
      const moved = playlist.entries.filter((_, i) => positions.includes(i));
      const rest = playlist.entries.filter((_, i) => !positions.includes(i));
      if (to > rest.length) throw "The playlist changed. Try again";
      rest.splice(to, 0, ...moved);
      playlist.entries = rest;
      playlist.revision = revise();
      playlistsChanged();
      return playlistsDto();
    },
    rename_playlist: ({ name, newName }) => {
      const playlist = playlistNamed(name);
      const renamed = checkName(newName, name);
      if (photos.playlists.delete(photoKey(name))) photos.playlists.add(photoKey(renamed));
      playlist.name = renamed;
      playlist.revision = revise();
      playlistsChanged();
      return playlistsDto();
    },
    delete_playlist: ({ name }) => {
      playlists.splice(playlists.indexOf(playlistNamed(name)), 1);
      photos.playlists.delete(photoKey(name));
      playlistsChanged();
      return playlistsDto();
    },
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
      // Like the backend: the songs must be from the library as it is now.
      sameGeneration(target.generation);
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

  // The lobby image: a standing figure with a halo on a transparent background.
  const LOBBY_SVG =
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 60 140">' +
    '<ellipse cx="30" cy="7" rx="12" ry="3.5" fill="none" stroke="#ffd43b" stroke-width="2"/>' +
    '<circle cx="30" cy="22" r="11" fill="#f2d3c2"/><path d="M18 20q12-16 24 0v8q-12-6-24 0z" fill="#2b4f86"/>' +
    '<path d="M16 38q14-6 28 0l4 46H12z" fill="#1d6fd1"/><path d="M12 84h36l6 26H6z" fill="#173d73"/>' +
    '<rect x="20" y="110" width="7" height="28" fill="#f2d3c2"/><rect x="33" y="110" width="7" height="28" fill="#f2d3c2"/></svg>';

  // Each picture its own coat color, so the harness can tell them apart.
  const lobbySvg = (path) => {
    const hue = [...path].reduce((h, c) => (h * 31 + c.codePointAt(0)) % 360, 0);
    return LOBBY_SVG.replace("#1d6fd1", `hsl(${hue} 70% 47%)`);
  };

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
      convertFileSrc: (path, protocol) =>
        protocol === "artwork"
          ? path.startsWith("video/")
            ? (videoBlob ?? new URL("../ui-dev/fixtures/test-clip.webm", location.href).href)
            : path.startsWith("picture/")
            ? `data:image/svg+xml,${encodeURIComponent(lobbySvg(path))}#${path}`
            : artworkUrl(path)
          : coverUrl(Number(path)),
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
