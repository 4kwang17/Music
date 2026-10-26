// Find lyrics…: search LRCLIB for a song's lyrics and keep the ones picked,
// or keep the person's own (pasted, or from a .lrc file).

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
  const also = $("find-also");
  const ownText = $("find-own-text");
  const dialog = modal(root, $("find-lyrics-dialog"));

  let track = null;
  let results = [];
  let selected = -1;
  let searching = 0;
  let opened = 0;
  let own = false;

  const canUse = () => (own ? ownText.value.trim() !== "" : Boolean(results[selected]));

  /** Results (searching LRCLIB) or the person's own lyrics. */
  function showOwn(on) {
    own = on;
    $("find-body").hidden = on;
    $("find-fields").hidden = on;
    $("find-own-panel").hidden = !on;
    $("find-own").hidden = on;
    also.hidden = on || also.querySelectorAll("button").length === 0;
    status.textContent = "";
    use.disabled = !canUse();
    (on ? ownText : title).focus();
  }

  /** The song's other names as buttons that search with them. */
  function showAlso(queries) {
    also.querySelectorAll("button").forEach((b) => b.remove());
    for (const q of queries) {
      const button = Object.assign(document.createElement("button"), {
        type: "button",
        className: "button-secondary",
        textContent: q.artist ? `${q.title} — ${q.artist}` : q.title,
      });
      button.addEventListener("click", () => {
        title.value = q.title;
        artist.value = q.artist ?? "";
        search();
      });
      also.append(button);
    }
    also.hidden = own || queries.length === 0;
  }

  async function loadAlso(ticket) {
    try {
      const queries = await invoke("lyrics_queries", { trackId: track.id });
      if (ticket === opened) showAlso(queries);
    } catch {
      if (ticket === opened) showAlso([]);
    }
  }

  function select(index) {
    selected = index;
    [...list.children].forEach((item, i) => item.setAttribute("aria-selected", String(i === index)));
    const hit = results[index];
    preview.replaceChildren(...(hit?.preview ?? []).map((line) => Object.assign(document.createElement("p"), { textContent: line })));
    use.disabled = !canUse();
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
    if (!own) status.textContent = found.length ? "" : "No matches";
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
      if (!own) status.textContent = String(error).includes("off") ? "Lyrics lookup is off" : UNREACHABLE;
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

  async function keepOwn() {
    try {
      const kept = await invoke("own_lyrics", { trackId: track.id, text: ownText.value });
      dialog.close();
      onChosen(kept);
    } catch (error) {
      status.textContent = String(error);
    }
  }

  async function openFile() {
    try {
      const text = await invoke("pick_lyrics_file");
      if (text == null) return;
      ownText.value = text;
      status.textContent = "";
      use.disabled = !canUse();
    } catch (error) {
      status.textContent = String(error);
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
  use.addEventListener("click", () => {
    if (own) {
      if (canUse()) keepOwn();
    } else if (results[selected]) {
      choose(results[selected].id);
    }
  });
  $("find-own").addEventListener("click", () => showOwn(true));
  $("find-back").addEventListener("click", () => showOwn(false));
  $("find-open-file").addEventListener("click", openFile);
  ownText.addEventListener("input", () => {
    use.disabled = !canUse();
  });
  $("find-none").addEventListener("click", () => choose(null));
  $("find-cancel").addEventListener("click", () => dialog.close());

  return {
    isOpen: () => !$("find-lyrics-dialog").hidden,
    /** Search for `track`'s lyrics, starting from its title and artist. */
    open(next) {
      track = next;
      title.value = next.title ?? "";
      artist.value = next.artist ?? "";
      ownText.value = "";
      showAlso([]);
      showOwn(false);
      show([]);
      status.textContent = "";
      dialog.show(title);
      search();
      loadAlso(++opened);
    },
  };
}
