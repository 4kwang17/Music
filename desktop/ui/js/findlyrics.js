// Find lyrics…: search LRCLIB for a song's lyrics and keep the ones picked,
// keep the person's own (pasted, or from a .lrc file), or time lyrics by
// tapping as each line starts (Sync…).

import { invoke } from "./api.js";
import { modal } from "./dialogs.js";
import { formatTime } from "./format.js";
import { createSync, formatStamp, fromLyrics, fromText } from "./sync.js";

const UNREACHABLE = "Couldn't reach the lyrics service";
const CANT_PLAY = "Couldn't play the song";
const NOTHING_TO_SYNC = "Paste lyrics in Your own lyrics… to sync them";
/** How often the sync step shows the song's position. */
const SYNC_TICK_MS = 100;

/** `player`: the song control (main.js) — positionMs, playing, currentId, togglePlay, seek, playSong. */
export function createFindLyrics(root, { onChosen, player }) {
  const $ = (id) => root.getElementById(id);
  const title = $("find-title-input");
  const artist = $("find-artist-input");
  const status = $("find-status");
  const list = $("find-results");
  const preview = $("find-preview");
  const use = $("find-use");
  const also = $("find-also");
  const ownText = $("find-own-text");
  const syncButton = $("find-sync");
  const syncLines = $("find-sync-lines");
  const dialog = modal(root, $("find-lyrics-dialog"), () => stopTicking());

  let track = null;
  let results = [];
  let selected = -1;
  let searching = 0;
  let opened = 0;
  let own = false;
  /** The song's own lyrics as lines to time (results mode's Sync…). */
  let songLines = [];
  /** The sync step: open or not, the taps (kept while the dialog is open), and what they were made from. */
  let syncing = false;
  // Time automatically is running: taps wait.
  let timing = false;
  let sync = null;
  let syncSource = "";
  let ticking = 0;

  const canUse = () => {
    if (syncing) return sync.complete();
    return own ? ownText.value.trim() !== "" : Boolean(results[selected]);
  };

  /** Results (searching LRCLIB) or the person's own lyrics. */
  function showOwn(on) {
    own = on;
    $("find-body").hidden = on;
    $("find-fields").hidden = on;
    $("find-own-panel").hidden = !on;
    $("find-own").hidden = on;
    also.hidden = on || also.querySelectorAll("button").length === 0;
    // Sync… sits with what it syncs: the dialog's actions, or the own-lyrics tools.
    if (on) $("find-open-file").after(syncButton);
    else $("find-own").after(syncButton);
    status.textContent = "";
    showSyncButton();
    use.disabled = !canUse();
    (on ? ownText : title).focus();
  }

  /** Sync… is there when there are lines to time. */
  function showSyncButton() {
    const empty = own ? fromText(ownText.value).length === 0 : songLines.length === 0;
    syncButton.disabled = empty;
    syncButton.title = empty && !own ? NOTHING_TO_SYNC : "";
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
    also.hidden = own || syncing || queries.length === 0;
  }

  async function loadAlso(ticket) {
    try {
      const queries = await invoke("lyrics_queries", { trackId: track.id });
      if (ticket === opened) showAlso(queries);
    } catch {
      if (ticket === opened) showAlso([]);
    }
  }

  async function loadSongLines(ticket) {
    try {
      const lyrics = await invoke("get_lyrics", { trackId: track.id });
      if (ticket === opened) songLines = fromLyrics(lyrics);
    } catch {
      if (ticket === opened) songLines = [];
    }
    if (ticket === opened) showSyncButton();
  }

  // Sync…

  /** Is the dialog's song the one playing? Taps only count then. */
  const onTheSong = () => player.currentId() === track?.id;

  /** Play the dialog's song from `ms`. */
  async function playFrom(ms) {
    try {
      if (!onTheSong()) {
        await player.playSong(track.id, ms);
      } else {
        await player.seek(ms);
        if (!player.playing()) await player.togglePlay();
      }
    } catch {
      status.textContent = CANT_PLAY;
    }
  }

  function renderSyncLines() {
    const next = sync.next();
    syncLines.replaceChildren(
      ...sync.lines().map((line, i) => {
        const item = Object.assign(document.createElement("li"), { className: "find-sync-line" });
        item.dataset.index = String(i);
        if (i === next) item.setAttribute("aria-current", "true");
        const time = Object.assign(document.createElement("span"), {
          className: "find-sync-time",
          textContent: line.atMs == null ? "—" : formatStamp(line.atMs),
        });
        const text = Object.assign(document.createElement("span"), { className: "find-sync-text", textContent: line.text });
        item.append(time, text);
        return item;
      }),
    );
    // Centered, so the lines after it can be read ahead.
    syncLines.children[Math.min(next, syncLines.children.length - 1)]?.scrollIntoView({ block: "center" });
    use.disabled = !canUse();
  }

  /** The position, Play/Pause and "The song changed", kept up to date while syncing. */
  function renderSyncState() {
    const changed = !onTheSong();
    $("find-sync-changed").hidden = !changed;
    $("find-sync-hint").hidden = changed;
    $("find-sync-play").textContent = player.playing() && !changed ? "Pause" : "Play";
    const length = track?.durationMs != null ? ` / ${formatTime(track.durationMs)}` : "";
    $("find-sync-position").textContent = changed ? "" : `${formatTime(player.positionMs())}${length}`;
  }

  function startTicking() {
    stopTicking();
    renderSyncState();
    ticking = setInterval(renderSyncState, SYNC_TICK_MS);
  }

  function stopTicking() {
    clearInterval(ticking);
    ticking = 0;
  }

  /** Show the sync step, or leave it for where it was opened. */
  function showSync(on) {
    syncing = on;
    $("find-sync-panel").hidden = !on;
    $("find-body").hidden = on || own;
    $("find-fields").hidden = on || own;
    $("find-own-panel").hidden = on || !own;
    also.hidden = on || own || also.querySelectorAll("button").length === 0;
    for (const id of ["find-none", "find-own"]) $(id).hidden = on || (id === "find-own" && own);
    syncButton.hidden = on;
    use.textContent = on ? "Save" : "Use these";
    status.textContent = "";
    if (on) {
      renderSyncLines();
      startTicking();
      syncLines.focus();
    } else {
      stopTicking();
      use.disabled = !canUse();
      (own ? ownText : title).focus();
    }
  }

  function openSync() {
    const source = own ? `own:${ownText.value}` : "song";
    if (!sync || source !== syncSource) {
      const lines = own ? fromText(ownText.value) : songLines;
      if (!lines.length) return;
      sync = createSync(lines);
      syncSource = source;
    }
    showSync(true);
    playFrom(sync.startMs());
  }

  /** Time automatically's buttons: busy while it runs (taps wait), or ready. */
  function showTiming(busy) {
    timing = busy;
    $("find-sync-auto").textContent = busy ? "Timing…" : "Time automatically";
    for (const id of ["find-sync-auto", "find-sync-tap", "find-sync-undo"]) $(id).disabled = busy;
  }

  /** Time automatically: every line's time from the app's own timing (taps stay off meanwhile). */
  async function timeAutomatically() {
    // It can take a minute or two: the result belongs to this dialog and these lines only.
    const [mine, ticket] = [sync, opened];
    const still = () => sync === mine && opened === ticket;
    showTiming(true);
    status.textContent = "";
    try {
      const times = await invoke("time_lyrics", { trackId: track.id, lines: mine.lines().map((l) => l.text) });
      if (!still()) return;
      sync.fill(times);
      renderSyncLines();
    } catch (error) {
      if (still()) status.textContent = String(error);
    } finally {
      if (still()) {
        showTiming(false);
        syncLines.focus();
      }
    }
  }

  function tap() {
    if (timing || !onTheSong()) return;
    sync.tap(player.positionMs());
    renderSyncLines();
  }

  function undo() {
    if (timing) return;
    sync.undo();
    renderSyncLines();
  }

  async function saveSync() {
    try {
      const kept = await invoke("own_lyrics", { trackId: track.id, text: sync.lrc() });
      dialog.close();
      onChosen(kept);
    } catch (error) {
      status.textContent = String(error);
    }
  }

  // Results and own lyrics

  function showPreview(hit) {
    preview.replaceChildren(...(hit?.preview ?? []).map((line) => Object.assign(document.createElement("p"), { textContent: line })));
  }

  function select(index) {
    selected = index;
    [...list.children].forEach((item, i) => item.setAttribute("aria-selected", String(i === index)));
    const hit = results[index];
    showPreview(hit);
    use.disabled = !canUse();
    list.children[index]?.scrollIntoView({ block: "nearest" });
    // NetEase results come without their lyrics: fetch the first lines when one is selected.
    if (hit && hit.source === "netease" && !hit.preview.length && !hit.previewing) {
      hit.previewing = true;
      invoke("lyrics_preview", { source: hit.source, id: hit.id })
        .then((lines) => {
          hit.preview = lines;
          if (results[selected] === hit) showPreview(hit);
        })
        .catch(() => {})
        .finally(() => {
          hit.previewing = false;
        });
    }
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
        const from = hit.source === "netease" ? "NetEase" : null;
        const details = [hit.album, hit.durationMs != null ? formatTime(hit.durationMs) : null, from].filter(Boolean);
        const meta = Object.assign(document.createElement("span"), {
          className: "find-meta",
          textContent: details.join(" · "),
        });
        item.append(name, meta);
        if (hit.synced) item.append(Object.assign(document.createElement("span"), { className: "find-synced", textContent: "Synced" }));
        return item;
      }),
    );
    if (!own && !syncing) status.textContent = found.length ? "" : "No matches";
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
      if (!own && !syncing) status.textContent = String(error).includes("off") ? "Lyrics lookup is off" : UNREACHABLE;
    }
  }

  /** Keep a result's lyrics, or none for `hit` null ("No lyrics for this song"). */
  async function choose(hit) {
    const choice = hit ? { source: hit.source ?? "lrclib", id: hit.id } : null;
    try {
      const chosen = await invoke("choose_lyrics", { trackId: track.id, choice });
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
      showSyncButton();
      use.disabled = !canUse();
    } catch (error) {
      status.textContent = String(error);
    }
  }

  $("find-form").addEventListener("submit", (e) => {
    e.preventDefault();
    if (!syncing) search();
  });
  list.addEventListener("click", (e) => {
    const item = e.target.closest(".find-result");
    if (item) select(Number(item.dataset.index));
  });
  list.addEventListener("dblclick", (e) => {
    if (e.target.closest(".find-result") && results[selected]) choose(results[selected]);
  });
  list.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const step = e.key === "ArrowDown" ? 1 : -1;
      select(Math.max(0, Math.min(results.length - 1, selected + step)));
    } else if (e.key === "Enter" && results[selected]) {
      e.preventDefault();
      choose(results[selected]);
    }
  });
  use.addEventListener("click", () => {
    if (syncing) {
      if (canUse()) saveSync();
    } else if (own) {
      if (canUse()) keepOwn();
    } else if (results[selected]) {
      choose(results[selected]);
    }
  });
  $("find-own").addEventListener("click", () => showOwn(true));
  $("find-back").addEventListener("click", () => showOwn(false));
  $("find-open-file").addEventListener("click", openFile);
  ownText.addEventListener("input", () => {
    showSyncButton();
    use.disabled = !canUse();
  });
  $("find-none").addEventListener("click", () => choose(null));
  $("find-cancel").addEventListener("click", () => {
    if (!syncing) {
      dialog.close();
      return;
    }
    // Cancel leaves the sync step like Esc: the taps stay until the dialog closes.
    showSync(false);
  });

  syncButton.addEventListener("click", openSync);
  $("find-sync-tap").addEventListener("click", () => {
    tap();
    syncLines.focus();
  });
  $("find-sync-undo").addEventListener("click", () => {
    undo();
    syncLines.focus();
  });
  $("find-sync-auto").addEventListener("click", timeAutomatically);
  $("find-sync-play").addEventListener("click", async () => {
    if (!onTheSong()) {
      await playFrom(sync.startMs());
    } else {
      try {
        await player.togglePlay();
      } catch {
        status.textContent = CANT_PLAY;
      }
    }
    syncLines.focus();
  });
  $("find-sync-back").addEventListener("click", () => {
    playFrom(sync.startMs());
    syncLines.focus();
  });
  syncLines.addEventListener("click", (e) => {
    const line = e.target.closest(".find-sync-line");
    if (!line) return;
    sync.retapFrom(Number(line.dataset.index));
    renderSyncLines();
    playFrom(sync.startMs());
  });
  // Space taps and Backspace undoes, except on a button or a text field (Space presses a button as usual).
  // Esc leaves the sync step; it runs before the dialog's own Esc, which closes the dialog.
  document.addEventListener(
    "keydown",
    (e) => {
      if (!syncing || $("find-lyrics-dialog").hidden) return;
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        showSync(false);
        return;
      }
      if (e.target.closest?.("button, input, textarea")) return;
      if (e.key === " " || e.key === "Backspace") {
        e.preventDefault();
        if (e.repeat) return;
        if (e.key === " ") tap();
        else undo();
      }
    },
    { capture: true },
  );

  return {
    isOpen: () => !$("find-lyrics-dialog").hidden,
    /** Search for `track`'s lyrics, starting from its title and artist. */
    open(next) {
      track = next;
      title.value = next.title ?? "";
      artist.value = next.artist ?? "";
      ownText.value = "";
      songLines = [];
      sync = null;
      syncSource = "";
      showTiming(false);
      showAlso([]);
      showSync(false);
      showOwn(false);
      show([]);
      status.textContent = "";
      dialog.show(title);
      search();
      const ticket = ++opened;
      loadAlso(ticket);
      loadSongLines(ticket);
    },
  };
}
