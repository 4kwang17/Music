// Find lyrics…: search LRCLIB for a song's lyrics and keep the ones picked.

import { invoke } from "./api.js";
import { modal } from "./dialogs.js";
import { formatTime } from "./format.js";

const UNREACHABLE = "Couldn't reach the lyrics service";

export function createFindLyrics(root, { onChosen }) {
  const $ = (id) => root.getElementById(id);
  const title = $("find-title-input");
  const artist = $("find-artist-input");
  const status = $("find-status");
  const list = $("find-results");
  const preview = $("find-preview");
  const use = $("find-use");
  const dialog = modal(root, $("find-lyrics-dialog"));

  let track = null;
  let results = [];
  let selected = -1;
  let searching = 0;

  function select(index) {
    selected = index;
    [...list.children].forEach((item, i) => item.setAttribute("aria-selected", String(i === index)));
    const hit = results[index];
    preview.replaceChildren(...(hit?.preview ?? []).map((line) => Object.assign(document.createElement("p"), { textContent: line })));
    use.disabled = !hit;
    list.children[index]?.scrollIntoView({ block: "nearest" });
  }

  function show(found) {
    results = found;
    list.replaceChildren(
      ...found.map((hit, i) => {
        const item = document.createElement("li");
        item.className = "find-result";
        item.setAttribute("role", "option");
        item.dataset.index = String(i);
        const name = Object.assign(document.createElement("span"), {
          className: "find-name",
          textContent: `${hit.title} — ${hit.artist}`,
        });
        const details = [hit.album, hit.durationMs != null ? formatTime(hit.durationMs) : null].filter(Boolean);
        const meta = Object.assign(document.createElement("span"), {
          className: "find-meta",
          textContent: details.join(" · "),
        });
        item.append(name, meta);
        if (hit.synced) item.append(Object.assign(document.createElement("span"), { className: "find-synced", textContent: "Synced" }));
        return item;
      }),
    );
    status.textContent = found.length ? "" : "No matches";
    select(found.length ? 0 : -1);
  }

  async function search() {
    const ticket = ++searching;
    status.textContent = "Searching…";
    try {
      const found = await invoke("search_lyrics", {
        title: title.value.trim(),
        artist: artist.value.trim() || null,
        durationMs: track?.durationMs ?? null,
      });
      if (ticket === searching) show(found);
    } catch (error) {
      if (ticket !== searching) return;
      show([]);
      status.textContent = String(error).includes("off") ? "Lyrics lookup is off" : UNREACHABLE;
    }
  }

  async function choose(lrclibId) {
    try {
      const chosen = await invoke("choose_lyrics", { trackId: track.id, lrclibId });
      dialog.close();
      onChosen(chosen);
    } catch (error) {
      status.textContent = String(error).includes("reach") ? UNREACHABLE : String(error);
    }
  }

  $("find-form").addEventListener("submit", (e) => {
    e.preventDefault();
    search();
  });
  list.addEventListener("click", (e) => {
    const item = e.target.closest(".find-result");
    if (item) select(Number(item.dataset.index));
  });
  list.addEventListener("dblclick", (e) => {
    if (e.target.closest(".find-result") && results[selected]) choose(results[selected].id);
  });
  list.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const step = e.key === "ArrowDown" ? 1 : -1;
      select(Math.max(0, Math.min(results.length - 1, selected + step)));
    } else if (e.key === "Enter" && results[selected]) {
      e.preventDefault();
      choose(results[selected].id);
    }
  });
  use.addEventListener("click", () => results[selected] && choose(results[selected].id));
  $("find-none").addEventListener("click", () => choose(null));
  $("find-cancel").addEventListener("click", () => dialog.close());

  return {
    isOpen: () => !$("find-lyrics-dialog").hidden,
    /** Search for `track`'s lyrics, starting from its title and artist. */
    open(next) {
      track = next;
      title.value = next.title ?? "";
      artist.value = next.artist ?? "";
      show([]);
      status.textContent = "";
      dialog.show(title);
      search();
    },
  };
}
