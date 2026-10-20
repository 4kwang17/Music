// Wires the UI to the backend: library, events, header and keyboard.

import { invoke, listen } from "./api.js";
import { formatCount } from "./format.js";
import { hideMenu, showMenu } from "./menu.js";
import { createTrackList } from "./tracklist.js";

const $ = (id) => document.getElementById(id);

const state = {
  library: null,
  player: null,
  scan: null, // { done, total } while scanning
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

const tracklist = createTrackList($("library"), {
  onPlay: (ids, startIndex) => run("play_context", { trackIds: ids, startIndex }),
  onMenu: (track, index, x, y) =>
    showMenu(x, y, [
      {
        label: "Play",
        action: () => run("play_context", { trackIds: tracklist.visibleIds(), startIndex: index }),
      },
      {
        label: "Play next",
        action: async () => {
          await run("play_next", { trackIds: [track.id] });
          toast(`Playing next: ${track.title}`);
        },
      },
      {
        label: "Add to queue",
        action: async () => {
          await run("add_to_queue", { trackIds: [track.id] });
          toast(`Added to queue: ${track.title}`);
        },
      },
    ]),
});

async function loadLibrary() {
  const library = await run("get_library");
  if (!library) return;
  state.library = library;
  if (!library.scanning) state.scan = null;
  const folder = $("folder-button");
  $("folder-name").textContent = library.rootName ?? "Choose folder";
  folder.title = library.root ? `${library.root}\nClick to choose another folder` : "Choose your music folder";
  $("rescan-button").disabled = !library.root;
  tracklist.setTracks(library.tracks);
  renderStatus();
  renderEmpty();
}

async function loadState() {
  try {
    setPlayer(await invoke("get_state"));
  } catch {
    // No audio device; get_library's audioError explains it.
  }
}

function setPlayer(player) {
  state.player = player;
  tracklist.setCurrent(player.current, player.playing);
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
  const typing = e.target.closest?.("input, textarea") != null;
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

  const moves = {
    ArrowDown: 1,
    ArrowUp: -1,
    PageDown: tracklist.pageSize(),
    PageUp: -tracklist.pageSize(),
    Home: -Infinity,
    End: Infinity,
  };
  if (e.key in moves) {
    e.preventDefault();
    const step = moves[e.key];
    tracklist.moveSelection(Number.isFinite(step) ? step : Math.sign(step) * tracklist.count());
  } else if (e.key === "Enter") {
    e.preventDefault();
    tracklist.playSelected();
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
listen("player-error", ({ message }) => toast(message));

loadLibrary();
loadState();
