// Wires the UI to the backend: library, events, header and keyboard.

import { invoke, listen } from "./api.js";
import { formatCount } from "./format.js";
import { hideMenu, showMenu } from "./menu.js";
import { createPlayer } from "./player.js";
import { createTrackList } from "./tracklist.js";
import { createUpNext } from "./upnext.js";

const $ = (id) => document.getElementById(id);

const state = {
  library: null,
  tracksById: new Map(),
  player: null,
  scan: null, // { done, total } while scanning
  contextLabel: "Next from Library",
};

const search = $("search");

export function toast(message) {
  const el = document.createElement("div");
  el.className = "toast";
  el.textContent = message;
  const box = $("toasts");
  box.append(el);
  while (box.children.length > 3) box.firstElementChild.remove();
  setTimeout(() => {
    el.classList.add("leaving");
    setTimeout(() => el.remove(), 200);
  }, 4000);
}

/** Invoke a command; failures are shown as a toast. */
async function run(command, args) {
  try {
    return await invoke(command, args);
  } catch (error) {
    toast(String(error));
    return undefined;
  }
}

/** Play `ids[startIndex]`, continuing through `ids` (the list as shown). */
function playFrom(ids, startIndex) {
  const query = search.value.trim();
  state.contextLabel = query ? `Next from “${query}”` : "Next from Library";
  run("play_context", { trackIds: ids, startIndex });
}

/** The right-click menu for a track table; queue actions use its selection. */
function songMenu(list, track, index, x, y) {
  const ids = list.selectedIds();
  const songs = ids.length === 1 ? track.title : `${ids.length.toLocaleString()} songs`;
  // A failed command resolves to undefined (and has already shown its error).
  const queue = (command, message) => async () => {
    if ((await run(command, { trackIds: ids })) !== undefined) toast(message);
  };
  showMenu(x, y, [
    { label: "Play", action: () => playFrom(list.visibleIds(), index) },
    { label: "Play next", action: queue("play_next", `Playing next: ${songs}`) },
    { label: "Add to queue", action: queue("add_to_queue", `Added to queue: ${songs}`) },
  ]);
}

const tracklist = createTrackList($("library"), {
  onPlay: playFrom,
  onMenu: (track, index, x, y) => songMenu(tracklist, track, index, x, y),
});

/** The track table that keyboard shortcuts act on. */
function activeList() {
  return tracklist;
}

const player = createPlayer(document, {
  run,
  onReveal: (id) => {
    if (!tracklist.visibleIds().includes(id)) clearSearch();
    tracklist.reveal(id);
  },
});

const upNext = createUpNext($("upnext-list"), {
  onJumpQueue: (index) => run("jump_to_queue", { index }),
  onJumpContext: (orderIndex) => run("jump_to_context", { orderIndex }),
  onRemove: (index) => run("remove_from_queue", { index }),
  onClear: () => run("clear_queue"),
});

async function loadLibrary() {
  const library = await run("get_library");
  if (!library) return;
  state.library = library;
  state.tracksById = new Map(library.tracks.map((t) => [t.id, t]));
  if (!library.scanning) state.scan = null;
  const folder = $("folder-button");
  $("folder-name").textContent = library.rootName ?? "Choose folder";
  folder.title = library.root ? `${library.root}\nClick to choose another folder` : "Choose your music folder";
  $("rescan-button").disabled = !library.root;
  player.showNoAudio(
    library.audioError
      ? "Music Player can't find a sound output. Connect speakers or headphones, then restart Music Player."
      : null,
  );
  tracklist.setTracks(library.tracks);
  renderPlayer();
  renderStatus();
  renderEmpty();
}

async function loadState() {
  try {
    setPlayer(await invoke("get_state"));
  } catch {
    // No sound output: get_library's audioError explains it.
  }
}

function setPlayer(next) {
  state.player = next;
  renderPlayer();
}

function renderPlayer() {
  const current = state.player?.current ?? null;
  tracklist.setCurrent(current, Boolean(state.player?.playing));
  player.render(state.player, state.tracksById.get(current), state.library?.generation ?? 0);
  upNext.render(state.player, state.tracksById, state.contextLabel);
}

function renderStatus() {
  const status = $("library-status");
  const library = state.library;
  if (library?.scanning) {
    const { done = 0, total = 0 } = state.scan ?? {};
    status.textContent = total ? `Scanning ${done.toLocaleString()} of ${total.toLocaleString()}` : "Scanning…";
  } else if (search.value.trim()) {
    status.textContent = `${tracklist.count().toLocaleString()} of ${formatCount(tracklist.total(), "track", "tracks")}`;
  } else {
    status.textContent = library ? formatCount(tracklist.total(), "track", "tracks") : "";
  }
}

function renderEmpty() {
  const library = state.library;
  const show = (title, text, action, onAction) => {
    $("empty").hidden = false;
    $("empty-title").textContent = title;
    $("empty-text").textContent = text;
    const button = $("empty-action");
    button.hidden = !action;
    button.textContent = action ?? "";
    button.onclick = onAction ?? null;
  };
  const formats = "MP3, FLAC, WAV, OGG and M4A";

  if (!library) {
    $("empty").hidden = true;
  } else if (library.scanning && tracklist.total() === 0) {
    show("Scanning your music", "This can take a minute the first time.");
  } else if (!library.root) {
    show(
      "Choose your music folder",
      `Music Player plays ${formats} files from a folder on this computer.`,
      "Choose folder",
      chooseFolder,
    );
  } else if (tracklist.total() === 0) {
    show(
      "No music in this folder",
      `Music Player looks for ${formats} files in ${library.rootName} and its subfolders.`,
      "Choose another folder",
      chooseFolder,
    );
  } else if (tracklist.count() === 0) {
    show("No matches", `Nothing in your library matches “${search.value.trim()}”.`, "Clear search", clearSearch);
  } else {
    $("empty").hidden = true;
  }
}

function chooseFolder() {
  run("choose_folder");
}

function onSearch() {
  tracklist.setQuery(search.value);
  renderStatus();
  renderEmpty();
}

function clearSearch() {
  search.value = "";
  onSearch();
}

$("folder-button").addEventListener("click", chooseFolder);
$("rescan-button").addEventListener("click", () => run("rescan"));
search.addEventListener("input", onSearch);

document.addEventListener("keydown", (e) => {
  // Text fields keep their keys; the sliders are not text fields.
  const typing = e.target.closest?.("textarea, input:not([type=range])") != null;
  const mod = e.ctrlKey || e.metaKey;

  if (mod && e.key.toLowerCase() === "f") {
    e.preventDefault();
    search.focus();
    search.select();
    return;
  }
  if (e.key === "Escape") {
    hideMenu();
    if (search.value) clearSearch();
    if (typing) tracklist.focus();
    return;
  }
  if (typing) return;

  // Space always plays or pauses, even right after clicking a button
  // (Enter still activates a focused button; the menu handles its own keys).
  if (e.key === " ") {
    e.preventDefault();
    run("toggle_play");
    return;
  }
  if (e.key === "Enter" && e.target.closest("button")) return;
  // The volume slider keeps its arrow keys; everywhere else ←/→ seek.
  if (e.target.id === "volume" && e.key.startsWith("Arrow")) return;
  if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
    e.preventDefault();
    const direction = e.key === "ArrowRight" ? 1 : -1;
    if (mod) run(direction > 0 ? "next_track" : "previous_track");
    else player.seekBy(direction);
    return;
  }

  const list = activeList();
  if (mod && e.key.toLowerCase() === "a") {
    e.preventDefault();
    list.selectAll();
    return;
  }
  const moves = {
    ArrowDown: 1,
    ArrowUp: -1,
    PageDown: list.pageSize(),
    PageUp: -list.pageSize(),
    Home: -Infinity,
    End: Infinity,
  };
  if (e.key in moves) {
    e.preventDefault();
    const step = moves[e.key];
    if (e.shiftKey && Math.abs(step) === 1) list.extendSelection(step);
    else list.moveSelection(Number.isFinite(step) ? step : Math.sign(step) * list.count());
  } else if (e.key === "Enter") {
    e.preventDefault();
    list.playSelected();
  }
});

// The webview's own menu (Reload, Inspect…) is not useful in an app.
document.addEventListener("contextmenu", (e) => {
  if (!e.target.closest("input, textarea")) e.preventDefault();
});

listen("library-scan", (progress) => {
  state.scan = progress;
  if (state.library) state.library.scanning = true;
  renderStatus();
  renderEmpty();
});
listen("library-changed", loadLibrary);
listen("player-state", setPlayer);
listen("player-position", ({ positionMs, durationMs }) => player.renderPosition(positionMs, durationMs));
listen("player-error", ({ message }) => toast(message));

loadLibrary();
loadState();
