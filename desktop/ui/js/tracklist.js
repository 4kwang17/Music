// The track table: filtered, sorted and virtualized. Only the rows in view
// (plus a few either side) exist in the DOM, so large libraries stay smooth.
// Several songs can be selected: Ctrl/⌘-click toggles, Shift-click selects a range.

import { formatTime } from "./format.js";

export const ROW_HEIGHT = 32;
const OVERSCAN = 6;

const collator = new Intl.Collator(undefined, { sensitivity: "base", numeric: true });

const SORT_VALUES = {
  title: (t) => t.title,
  artist: (t) => t.artist,
  album: (t) => t.album,
  genre: (t) => t.genre,
  duration: (t) => t.durationMs,
};

const isMissing = (value) => value == null || value === "";

/** Ascending when `dir` is 1, descending when -1; missing values always go last. */
function compareBy(key, dir) {
  const value = SORT_VALUES[key];
  return (a, b) => {
    const va = value(a);
    const vb = value(b);
    if (isMissing(va) || isMissing(vb)) return isMissing(va) - isMissing(vb);
    return dir * (typeof va === "number" ? va - vb : collator.compare(va, vb));
  };
}

export function createTrackList(root, { onPlay, onMenu }) {
  const head = root.querySelector(".tl-head");
  const scroller = root.querySelector(".tl-scroll");
  const spacer = root.querySelector(".tl-spacer");
  const rowsEl = root.querySelector(".tl-rows");

  let tracks = []; // library order
  let view = []; // filtered and sorted
  let query = "";
  let sortKey = null;
  let sortDir = 1;
  let selection = new Set(); // track ids
  let focus = -1; // index into view: the keyboard position, played by Enter
  let anchor = -1; // index into view where Shift ranges start
  let currentId = null;
  let playing = false;
  let frame = 0;
  const pool = [];

  function rebuild() {
    const focusId = view[focus]?.id;
    const anchorId = view[anchor]?.id;
    view = query ? tracks.filter((t) => t.search.includes(query)) : tracks.slice();
    if (sortKey) view.sort(compareBy(sortKey, sortDir));
    // Hidden songs drop out of the selection, so actions only touch what you see.
    const visible = new Set(view.map((t) => t.id));
    selection = new Set([...selection].filter((id) => visible.has(id)));
    focus = indexOf(focusId);
    anchor = indexOf(anchorId);
    spacer.style.height = `${view.length * ROW_HEIGHT}px`;
    render();
  }

  function indexOf(id) {
    return id == null ? -1 : view.findIndex((t) => t.id === id);
  }

  function render() {
    frame = 0;
    const top = scroller.scrollTop;
    const first = Math.max(0, Math.floor(top / ROW_HEIGHT) - OVERSCAN);
    const last = Math.min(view.length, Math.ceil((top + scroller.clientHeight) / ROW_HEIGHT) + OVERSCAN);
    const count = Math.max(0, last - first);
    rowsEl.style.transform = `translateY(${first * ROW_HEIGHT}px)`;
    while (pool.length < count) pool.push(rowsEl.appendChild(createRow()));
    pool.forEach((row, i) => {
      if (i < count) {
        fillRow(row, first + i);
      } else if (!row.hidden) {
        row.hidden = true;
        delete row.dataset.row;
      }
    });
  }

  function scheduleRender() {
    if (!frame) frame = requestAnimationFrame(render);
  }

  function createRow() {
    const row = document.createElement("div");
    row.className = "row";
    row.setAttribute("role", "row");
    row.innerHTML =
      '<span class="cell mark"><span class="bars"><i></i><i></i><i></i></span></span>' +
      '<span class="cell title"></span><span class="cell artist"></span>' +
      '<span class="cell album"></span><span class="cell genre"></span><span class="cell time"></span>';
    return row;
  }

  function fillRow(row, index) {
    const t = view[index];
    const [, title, artist, album, genre, time] = row.children;
    row.hidden = false;
    row.dataset.row = index;
    title.textContent = t.title;
    title.title = t.title;
    artist.textContent = t.artist ?? "";
    album.textContent = t.album ?? "";
    genre.textContent = t.genre ?? "";
    time.textContent = formatTime(t.durationMs);
    const isCurrent = t.id === currentId;
    const isSelected = selection.has(t.id);
    row.classList.toggle("selected", isSelected);
    row.classList.toggle("focused", index === focus);
    row.classList.toggle("current", isCurrent);
    row.classList.toggle("paused", isCurrent && !playing);
    row.setAttribute("aria-selected", String(isSelected));
  }

  function rowIndex(event) {
    const row = event.target.closest(".row");
    return row && row.dataset.row !== undefined ? Number(row.dataset.row) : -1;
  }

  /** Select view[from..=to] (either order), adding to the selection when `add`. */
  function selectRange(from, to, add) {
    if (!add) selection = new Set();
    const [lo, hi] = from <= to ? [from, to] : [to, from];
    for (let i = lo; i <= hi; i++) selection.add(view[i].id);
  }

  function selectOnly(index) {
    selection = new Set([view[index].id]);
    focus = anchor = index;
  }

  function ensureVisible(index) {
    const top = index * ROW_HEIGHT;
    if (top < scroller.scrollTop) {
      scroller.scrollTop = top;
    } else if (top + ROW_HEIGHT > scroller.scrollTop + scroller.clientHeight) {
      scroller.scrollTop = top + ROW_HEIGHT - scroller.clientHeight;
    }
  }

  function updateHead() {
    for (const button of head.querySelectorAll("[data-sort]")) {
      if (button.dataset.sort === sortKey) {
        button.setAttribute("aria-sort", sortDir === 1 ? "ascending" : "descending");
      } else {
        button.removeAttribute("aria-sort");
      }
    }
  }

  rowsEl.addEventListener("click", (e) => {
    const index = rowIndex(e);
    if (index < 0) return;
    const toggle = e.ctrlKey || e.metaKey;
    if (e.shiftKey) {
      selectRange(anchor >= 0 ? anchor : index, index, toggle);
      focus = index;
    } else if (toggle) {
      const id = view[index].id;
      if (selection.has(id)) selection.delete(id);
      else selection.add(id);
      focus = anchor = index;
    } else {
      selectOnly(index);
    }
    render();
  });
  rowsEl.addEventListener("dblclick", (e) => {
    const index = rowIndex(e);
    if (index >= 0) onPlay(api.visibleIds(), index);
  });
  rowsEl.addEventListener("contextmenu", (e) => {
    const index = rowIndex(e);
    if (index < 0) return;
    e.preventDefault();
    // Right-clicking outside the selection selects just that song first.
    if (!selection.has(view[index].id)) selectOnly(index);
    else focus = index;
    render();
    onMenu(view[index], index, e.clientX, e.clientY);
  });
  head.addEventListener("click", (e) => {
    const button = e.target.closest("[data-sort]");
    if (button) api.sortBy(button.dataset.sort);
  });
  scroller.addEventListener("scroll", scheduleRender, { passive: true });
  new ResizeObserver(scheduleRender).observe(scroller);

  const api = {
    /** Replace the songs; keeps the search, sort and scroll position. */
    setTracks(list) {
      // NFC, because macOS file names (and so untagged titles) are decomposed.
      tracks = list.map((t) => ({
        ...t,
        search: [t.title, t.artist, t.album, t.genre, t.file]
          .filter(Boolean)
          .join("\n")
          .normalize("NFC")
          .toLowerCase(),
      }));
      selection = new Set();
      focus = anchor = -1;
      rebuild();
    },
    setQuery(text) {
      const next = text.trim().normalize("NFC").toLowerCase();
      if (next === query) return;
      query = next;
      scroller.scrollTop = 0;
      rebuild();
    },
    /** Ascending, then descending, then back to library order. */
    sortBy(key) {
      if (sortKey !== key) {
        sortKey = key;
        sortDir = 1;
      } else if (sortDir === 1) {
        sortDir = -1;
      } else {
        sortKey = null;
        sortDir = 1;
      }
      updateHead();
      rebuild();
    },
    setCurrent(id, isPlaying) {
      currentId = id;
      playing = isPlaying;
      render();
    },
    visibleIds() {
      return view.map((t) => t.id);
    },
    /** The focused song (the one Enter plays). */
    selectedTrack() {
      return view[focus] ?? null;
    },
    /** Selected songs in the order shown. */
    selectedIds() {
      return view.filter((t) => selection.has(t.id)).map((t) => t.id);
    },
    selectAll() {
      selection = new Set(view.map((t) => t.id));
      anchor = 0;
      render();
    },
    /** Select `ids` that are in view (after a reload, for instance). */
    setSelection(ids) {
      const wanted = new Set(ids);
      selection = new Set(view.filter((t) => wanted.has(t.id)).map((t) => t.id));
      focus = anchor = view.findIndex((t) => selection.has(t.id));
      render();
    },
    /** Move the focus and select only that song. */
    moveSelection(delta) {
      if (!view.length) return;
      const from = focus < 0 ? (delta > 0 ? -1 : view.length) : focus;
      selectOnly(Math.min(view.length - 1, Math.max(0, from + delta)));
      ensureVisible(focus);
      render();
    },
    /** Shift+↑/↓: grow or shrink the selection from the anchor. */
    extendSelection(delta) {
      if (focus < 0) return api.moveSelection(delta);
      if (anchor < 0) anchor = focus;
      focus = Math.min(view.length - 1, Math.max(0, focus + delta));
      selectRange(anchor, focus, false);
      ensureVisible(focus);
      render();
    },
    pageSize() {
      return Math.max(1, Math.floor(scroller.clientHeight / ROW_HEIGHT) - 1);
    },
    playSelected() {
      if (focus >= 0) onPlay(api.visibleIds(), focus);
    },
    /** Select and scroll to a song if it is in view. */
    reveal(id) {
      const index = indexOf(id);
      if (index < 0) return;
      selectOnly(index);
      scroller.scrollTop = Math.max(0, index * ROW_HEIGHT - scroller.clientHeight / 2);
      render();
    },
    count() {
      return view.length;
    },
    total() {
      return tracks.length;
    },
    focus() {
      scroller.focus();
    },
  };
  return api;
}
