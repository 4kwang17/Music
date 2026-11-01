// The phone page: browse the library, and play songs in this device's browser.

import { formatCount, formatDuration, formatTime } from "./format.js";
import { groupAlbums, groupArtists, groupGenres } from "./groups.js";
import { createQueue, filterSongs, parseRoute, routeFor, signInMessage } from "./page.js";

const $ = (id) => document.getElementById(id);
const audio = $("audio");
/** Rows added at a time: a big library mustn't weigh a phone down. */
const PAGE_SIZE = 60;
/** How often to look again while the PC is still reading its music folder. */
const SCAN_POLL_MS = 2000;

let songs = [];
let byId = new Map();
let groups = { albums: [], artists: [], genres: [], playlists: [] };
let scanning = false;
let shownRows = []; // what the list holds now, for adding more as it scrolls
let shownCount = 0;
let openIds = []; // the song ids of the list on screen
let pollTimer = null;
const queue = createQueue();

function show(screen) {
  for (const id of ["sign-in", "notice", "app"]) $(id).hidden = id !== screen;
}

function showNotice(text) {
  $("notice-text").textContent = text;
  show("notice");
}

const coverOf = (id) => `/cover/${id}`;

/** A cover, or the plain square behind it for a song without one. */
function thumb(id) {
  const box = document.createElement("span");
  box.className = "thumb";
  if (id != null) {
    const image = document.createElement("img");
    image.alt = "";
    image.loading = "lazy";
    image.decoding = "async";
    image.addEventListener("error", () => image.remove(), { once: true });
    image.src = coverOf(id);
    box.append(image);
  }
  return box;
}

function names(title, detail) {
  const box = document.createElement("span");
  box.className = "names";
  const name = document.createElement("p");
  name.className = "name";
  name.textContent = title;
  const line = document.createElement("p");
  line.className = "detail";
  line.textContent = detail;
  box.append(name, line);
  return box;
}

const songDetail = (song) => [song.artist, song.album].filter(Boolean).join(" · ");

function songRow(song, index) {
  const item = document.createElement("li");
  const button = document.createElement("button");
  button.type = "button";
  button.dataset.song = song.id;
  if (song.id === queue.current()) button.dataset.playing = "";
  const time = document.createElement("span");
  time.className = "times";
  time.textContent = song.durationMs == null ? "" : formatTime(song.durationMs);
  button.append(thumb(song.id), names(song.title, songDetail(song)), time);
  button.addEventListener("click", () => playList(openIds, index));
  item.append(button);
  return item;
}

function groupRow(tab, group) {
  const item = document.createElement("li");
  const link = document.createElement("a");
  link.href = routeFor(tab, group.key);
  link.append(thumb(group.coverId), names(group.title ?? group.name, groupDetail(tab, group)));
  item.append(link);
  return item;
}

function groupDetail(tab, group) {
  const count = formatCount(group.trackIds.length, "song", "songs");
  return tab === "albums" ? `${group.artist} · ${count}` : count;
}

function addMoreRows() {
  const more = shownRows.slice(shownCount, shownCount + PAGE_SIZE);
  shownCount += more.length;
  $("rows").append(...more.map((make) => make()));
}

new IntersectionObserver((entries) => {
  if (entries.some((entry) => entry.isIntersecting)) addMoreRows();
}, { rootMargin: "600px" }).observe($("more"));

function setRows(makers) {
  shownRows = makers;
  shownCount = 0;
  $("rows").replaceChildren();
  addMoreRows();
}

function setStatus() {
  const { tab, key } = parseRoute(location.hash);
  const query = $("search").value.trim();
  let text = "";
  if (scanning && !songs.length) text = "Your PC is reading its music folder…";
  else if (!songs.length) text = "No songs yet. Add music in the app on your PC.";
  else if (key == null && !shownRows.length) text = query ? "Nothing found" : `No ${tab} yet`;
  $("status").textContent = text;
}

function render() {
  const { tab, key } = parseRoute(location.hash);
  const group = key == null ? null : groups[tab].find((g) => g.key === key);
  const inGroup = key != null && Boolean(group);
  $("browse-top").hidden = inGroup;
  $("group-top").hidden = !inGroup;
  $("group-actions").hidden = !inGroup;
  for (const link of document.querySelectorAll(".tabs a")) {
    if (link.dataset.tab === tab) link.setAttribute("aria-current", "page");
    else link.removeAttribute("aria-current");
  }
  if (inGroup) {
    const shown = group.trackIds.map((id) => byId.get(id)).filter(Boolean);
    const length = shown.reduce((sum, song) => sum + (song.durationMs ?? 0), 0);
    $("back").href = routeFor(tab);
    $("group-title").textContent = group.title ?? group.name;
    const count = formatCount(shown.length, "song", "songs");
    const subtitle = [tab === "albums" ? group.artist : null, count, formatDuration(length)];
    $("group-subtitle").textContent = subtitle.filter(Boolean).join(" · ");
    openIds = shown.map((song) => song.id);
    setRows(shown.map((song, i) => () => songRow(song, i)));
  } else {
    const query = $("search").value.trim().toLowerCase();
    if (tab === "songs") {
      const shown = filterSongs(songs, query);
      openIds = shown.map((song) => song.id);
      setRows(shown.map((song, i) => () => songRow(song, i)));
    } else {
      const named = groups[tab].filter((g) => (g.title ?? g.name).toLowerCase().includes(query));
      openIds = [];
      setRows(named.map((g) => () => groupRow(tab, g)));
    }
  }
  setStatus();
}

/** Group the library; playlists keep their own order. */
function setLibrary(library) {
  songs = library.tracks;
  byId = new Map(songs.map((song) => [song.id, song]));
  scanning = library.scanning;
  groups = {
    albums: groupAlbums(songs),
    artists: groupArtists(songs),
    genres: groupGenres(songs),
    playlists: library.playlists.map((playlist) => ({
      key: playlist.name,
      name: playlist.name,
      trackIds: playlist.tracks,
      coverId: playlist.tracks[0] ?? null,
    })),
  };
}

async function load() {
  clearTimeout(pollTimer);
  let response;
  try {
    response = await fetch("/api/library");
  } catch {
    if (!songs.length) showNotice("Can't reach your PC. Check that the app is open, hosting is on, and this device is on the same Wi-Fi.");
    return;
  }
  if (response.status === 401) {
    show("sign-in");
    $("code").focus();
    return;
  }
  if (!response.ok) {
    showNotice("Your PC couldn't send the library. Try again in a moment.");
    return;
  }
  setLibrary(await response.json());
  show("app");
  render();
  if (scanning) pollTimer = setTimeout(load, SCAN_POLL_MS);
}

$("sign-in-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  $("sign-in-message").textContent = "";
  try {
    const response = await fetch("/api/sign-in", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ code: $("code").value }),
    });
    if (response.ok) {
      $("code").value = "";
      await load();
    } else {
      $("sign-in-message").textContent = signInMessage(response.status);
    }
  } catch {
    $("sign-in-message").textContent = "Can't reach your PC. Check that this device is on the same Wi-Fi.";
  }
});

$("notice-retry").addEventListener("click", load);
$("search").addEventListener("input", render);
let lastTab = parseRoute(location.hash).tab;
window.addEventListener("hashchange", () => {
  const { tab } = parseRoute(location.hash);
  // As on the desktop, another tab starts with no search.
  if (tab !== lastTab) $("search").value = "";
  lastTab = tab;
  window.scrollTo(0, 0);
  render();
});
// Back from the lock screen or another app: the PC may have new music.
document.addEventListener("visibilitychange", () => {
  if (!document.hidden && !$("app").hidden) reloadQuietly();
});

async function reloadQuietly() {
  const scroll = window.scrollY;
  await load();
  window.scrollTo(0, scroll);
}

// Playing

function playSong(id) {
  const song = byId.get(id);
  if (!song) {
    const next = queue.failed();
    if (next) playSong(next);
    return;
  }
  $("player-message").textContent = "";
  audio.src = `/audio/${id}`;
  audio.play().catch(() => {});
  $("player").hidden = false;
  $("player-title").textContent = song.title;
  $("player-detail").textContent = songDetail(song);
  $("player-cover").replaceChildren(thumb(id).firstChild);
  for (const row of document.querySelectorAll("[data-song]")) {
    if (row.dataset.song === id) row.dataset.playing = "";
    else delete row.dataset.playing;
  }
  showOnLockScreen(song);
}

function playList(ids, index, shuffle = false) {
  if (ids.length) playSong(queue.start(ids, index, shuffle));
}

function showOnLockScreen(song) {
  if (!("mediaSession" in navigator) || typeof MediaMetadata !== "function") return;
  navigator.mediaSession.metadata = new MediaMetadata({
    title: song.title,
    artist: song.artist ?? "",
    album: song.album ?? "",
    artwork: [{ src: new URL(coverOf(song.id), location.href).href }],
  });
}

function goNext() {
  const id = queue.next();
  if (id) playSong(id);
  else audio.pause();
}

function goPrevious() {
  // Into a song, back means its start, as on the desktop.
  if (audio.currentTime > 3) audio.currentTime = 0;
  else {
    const id = queue.previous();
    if (id) playSong(id);
  }
}

$("group-play").addEventListener("click", () => playList(openIds, 0));
$("group-shuffle").addEventListener("click", () => playList(openIds, Math.floor(Math.random() * openIds.length), true));
$("play").addEventListener("click", () => (audio.paused ? audio.play().catch(() => {}) : audio.pause()));
$("next").addEventListener("click", goNext);
$("previous").addEventListener("click", goPrevious);

audio.addEventListener("ended", goNext);
audio.addEventListener("playing", () => queue.played());
audio.addEventListener("error", () => {
  if (!audio.getAttribute("src")) return;
  const next = queue.failed();
  if (next) {
    playSong(next);
  } else {
    $("player-message").textContent = "This device can't play these songs, or your PC can't be reached.";
    // A replaced code signs this device out: show that instead.
    load();
  }
});

function showPlaying() {
  const playing = !audio.paused;
  $("play-icon").setAttribute("href", playing ? "#i-pause" : "#i-play");
  $("play").setAttribute("aria-label", playing ? "Pause" : "Play");
  if ("mediaSession" in navigator) navigator.mediaSession.playbackState = playing ? "playing" : "paused";
}
audio.addEventListener("play", showPlaying);
audio.addEventListener("pause", showPlaying);

let seeking = false;
function showPosition() {
  const length = audio.duration;
  if (!seeking && Number.isFinite(length) && length > 0) $("seek").value = String(Math.round((audio.currentTime / length) * 1000));
  $("player-time").textContent = `${formatTime(audio.currentTime * 1000)} / ${formatTime(Number.isFinite(length) ? length * 1000 : null)}`;
}
audio.addEventListener("timeupdate", showPosition);
audio.addEventListener("loadedmetadata", showPosition);
$("seek").addEventListener("input", () => {
  seeking = true;
});
$("seek").addEventListener("change", () => {
  seeking = false;
  if (Number.isFinite(audio.duration)) audio.currentTime = (Number($("seek").value) / 1000) * audio.duration;
});

if ("mediaSession" in navigator) {
  const actions = {
    play: () => audio.play().catch(() => {}),
    pause: () => audio.pause(),
    nexttrack: goNext,
    previoustrack: goPrevious,
    seekto: ({ seekTime }) => {
      audio.currentTime = seekTime;
    },
  };
  for (const [action, handler] of Object.entries(actions)) {
    try {
      navigator.mediaSession.setActionHandler(action, handler);
    } catch {
      // This browser doesn't offer that one.
    }
  }
}

load();
