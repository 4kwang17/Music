// The track table: filtered, sorted and virtualized. Only the rows in view
// (plus a few either side) exist in the DOM, so large libraries stay smooth.
// Several songs can be selected: Ctrl/⌘-click toggles, Shift-click selects a range.
// Rows are told apart by `key` (the song id unless given), so a playlist can
// list a song twice; a row whose `id` is null is a song that wasn't found.
// With `onMove`, rows given as movable can be dragged into another order.
// The look sets the row height (--row-height on .tl-scroll) and whether rows
// show their song's cover (--row-covers: 1, given to the cover cell as
// --cover); see looks/bluearchive.css.

import { formatTime } from "./format.js";
import { cueOf } from "./groups.js";

const DEFAULT_ROW_HEIGHT = 32;
const OVERSCAN = 6;
const DRAG_START = 4; // px a press moves before it's a drag rather than a click
const DRAG_SCROLL = 12; // px per frame

/** The rows to draw, view[first..last), for a scroll position: those in view plus `overscan` either side. */
export function rowRange(scrollTop, viewport, count, rowHeight, overscan = OVERSCAN) {
  return {
    first: Math.max(0, Math.floor(scrollTop / rowHeight) - overscan),
    last: Math.min(count, Math.ceil((scrollTop + viewport) / rowHeight) + overscan),
  };
}

/** The scroll position that shows row `index`, moving as little as possible. */
export function scrollToShow(index, rowHeight, scrollTop, viewport) {
  const top = index * rowHeight;
  if (top < scrollTop) return top;
  if (top + rowHeight > scrollTop + viewport) return top + rowHeight - viewport;
  return scrollTop;
}

/**
 * A row's numbers, for looks that show them: its place in the list (`n`, from
 * 1), a jukebox selection number (`sel`, from 100) and the song's track number.
 */
export function rowNumbers(index, track) {
  return { n: index + 1, sel: index + 100, no: track.trackNo == null ? "" : String(track.trackNo) };
}

/** A song's length as a share of ten minutes (at most 1; 0 when unknown), for looks that draw it (Studio's clips). */
export function laneLength(durationMs) {
  return durationMs > 0 ? Math.min(1, durationMs / 600000) : 0;
}

/** The scroll position that keeps the first visible row on top when rows change height. */
export function keepTopRow(scrollTop, oldHeight, newHeight) {
  return Math.floor(scrollTop / oldHeight) * newHeight;
}

/** Whether `track` shows under the video filter: "all", "with" (has a video) or "without". */
export function passesVideoFilter(track, mode) {
  return mode === "all" || (mode === "with") === Boolean(track.hasVideo);
}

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

export function createTrackList(root, { onPlay, onMenu, onMove, coverOf }) {
  const head = root.querySelector(".tl-head");
  const scroller = root.querySelector(".tl-scroll");
  const spacer = root.querySelector(".tl-spacer");
  const rowsEl = root.querySelector(".tl-rows");

  let tracks = []; // library order
  let view = []; // filtered and sorted
  let query = "";
  let videos = "all"; // the video filter (passesVideoFilter)
  let sortKey = null;
  let sortDir = 1;
  let selection = new Set(); // row keys
  let focus = -1; // index into view: the keyboard position, played by Enter
  let anchor = -1; // index into view where Shift ranges start
  let currentId = null;
  let playing = false;
  let frame = 0;
  let rowHeight = DEFAULT_ROW_HEIGHT;
  let covers = false; // rows show their song's cover
  let progress = 0; // how far the playing song is, 0–1
  const pool = [];
  let movable = false; // the rows can be dragged into another order
  let drag = null; // a press on a row, until it's released: maybe a drag
  let justDragged = false; // the click that ends a drag isn't a click on a row
  const dropLine = document.createElement("div");
  dropLine.className = "drop-line";
  dropLine.hidden = true;
  spacer.append(dropLine);

  /** The row height and covers the look asks for. */
  function readLayout() {
    const style = getComputedStyle(scroller);
    rowHeight = parseFloat(style.getPropertyValue("--row-height")) || DEFAULT_ROW_HEIGHT;
    covers = style.getPropertyValue("--row-covers").trim() === "1";
  }

  function rebuild() {
    readLayout();
    // A press on a row that's about to move or go can't drop anywhere sensible.
    if (drag) endDrag({ type: "cancel" });
    const focusKey = view[focus]?.key;
    const anchorKey = view[anchor]?.key;
    const shown = (t) => (!query || t.search.includes(query)) && passesVideoFilter(t, videos);
    view = query || videos !== "all" ? tracks.filter(shown) : tracks.slice();
    if (sortKey) view.sort(compareBy(sortKey, sortDir));
    // Hidden songs drop out of the selection, so actions only touch what you see.
    const visible = new Set(view.map((t) => t.key));
    selection = new Set([...selection].filter((key) => visible.has(key)));
    focus = indexOf(focusKey);
    anchor = indexOf(anchorKey);
    spacer.style.height = `${view.length * rowHeight}px`;
    render();
  }

  function indexOf(key) {
    return key == null ? -1 : view.findIndex((t) => t.key === key);
  }

  /** Where view[index] is among the rows that can play (what onPlay gets). */
  function playIndex(index) {
    return view.slice(0, index).filter((t) => t.id != null).length;
  }

  function play(index) {
    if (index >= 0 && view[index].id != null) onPlay(api.visibleIds(), playIndex(index));
  }

  function render() {
    frame = 0;
    const { first, last } = rowRange(scroller.scrollTop, scroller.clientHeight, view.length, rowHeight);
    const count = Math.max(0, last - first);
    rowsEl.style.transform = `translateY(${first * rowHeight}px)`;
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
      '<span class="cell album"></span><span class="cell genre"></span><span class="cell time"></span>' +
      '<span class="cell cover"></span><span class="cell go" aria-hidden="true">▶</span>' +
      '<span class="cell no"></span>';
    return row;
  }

  function fillRow(row, index) {
    const t = view[index];
    const [, title, artist, album, genre, time, cover, , no] = row.children;
    row.hidden = false;
    row.dataset.row = index;
    title.textContent = t.title;
    title.title = t.title;
    artist.textContent = t.artist ?? "";
    album.textContent = t.id == null ? "Not found" : (t.album ?? "");
    genre.textContent = t.genre ?? "";
    // A slot per genre that looks may color (DJ's hot cues).
    if (t.genre) genre.dataset.cue = cueOf(t.genre);
    else delete genre.dataset.cue;
    time.textContent = formatTime(t.durationMs);
    // On the cell itself: CSS attr() reads only an element's own attributes.
    const numbers = rowNumbers(index, t);
    no.textContent = numbers.no;
    no.dataset.n = numbers.n;
    no.dataset.sel = numbers.sel;
    // --cover, so the look can draw a placeholder under a cover that fails to load.
    const coverImage = covers && t.id != null && coverOf ? `url("${coverOf(t.id)}")` : "";
    if (cover.style.getPropertyValue("--cover") !== coverImage) {
      if (coverImage) cover.style.setProperty("--cover", coverImage);
      else cover.style.removeProperty("--cover");
    }
    row.style.setProperty("--length", String(laneLength(t.durationMs)));
    const isCurrent = t.id != null && t.id === currentId;
    if (isCurrent) row.style.setProperty("--progress", String(progress));
    else row.style.removeProperty("--progress");
    const isSelected = selection.has(t.key);
    row.classList.toggle("missing", t.id == null);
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
    for (let i = lo; i <= hi; i++) selection.add(view[i].key);
  }

  function selectOnly(index) {
    selection = new Set([view[index].key]);
    focus = anchor = index;
  }

  function ensureVisible(index) {
    scroller.scrollTop = scrollToShow(index, rowHeight, scroller.scrollTop, scroller.clientHeight);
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

  /** Rows move only in their own order: not sorted, not searched. */
  const canMove = () => Boolean(onMove) && movable && !sortKey && !query && videos === "all";

  // Dragging rows: a press becomes a drag once it moves DRAG_START px; the
  // selected rows (or the pressed one, if it isn't selected) then go where a
  // line shows, a gap from 0 (above the first row) to the row count.
  rowsEl.addEventListener("pointerdown", (e) => {
    const index = rowIndex(e);
    if (index < 0 || e.button !== 0 || e.shiftKey || e.ctrlKey || e.metaKey || !canMove()) return;
    // ▶ plays; it never starts a drag.
    if (e.target.closest(".go")) return;
    drag = { startX: e.clientX, startY: e.clientY, y: e.clientY, index, active: false, gap: 0, frame: 0 };
    drag.pointerId = e.pointerId;
    addEventListener("pointermove", onDragMove);
    addEventListener("pointerup", endDrag);
    addEventListener("pointercancel", endDrag);
    addEventListener("blur", endDrag);
    addEventListener("keydown", onDragKey, true);
  });

  function onDragMove(e) {
    if (!drag.active) {
      if (Math.hypot(e.clientX - drag.startX, e.clientY - drag.startY) < DRAG_START) return;
      drag.active = true;
      // Releasing the button outside the window still ends the drag here.
      rowsEl.setPointerCapture(drag.pointerId);
      if (!selection.has(view[drag.index].key)) selectOnly(drag.index);
      scroller.classList.add("dragging");
      render();
      drag.frame = requestAnimationFrame(scrollNearEdges);
    }
    drag.y = e.clientY;
    showGap();
  }

  function showGap() {
    const y = drag.y - scroller.getBoundingClientRect().top + scroller.scrollTop;
    drag.gap = Math.max(0, Math.min(view.length, Math.round(y / rowHeight)));
    dropLine.style.top = `${drag.gap * rowHeight}px`;
    dropLine.hidden = false;
  }

  function scrollNearEdges() {
    const box = scroller.getBoundingClientRect();
    // Dragging within a row's height of the top or bottom scrolls.
    if (drag.y < box.top + rowHeight) scroller.scrollTop -= DRAG_SCROLL;
    else if (drag.y > box.bottom - rowHeight) scroller.scrollTop += DRAG_SCROLL;
    showGap();
    drag.frame = requestAnimationFrame(scrollNearEdges);
  }

  // Esc drops nothing.
  function onDragKey(e) {
    if (e.key !== "Escape" || !drag.active) return;
    e.preventDefault();
    e.stopPropagation();
    endDrag(e);
  }

  function endDrag(e) {
    removeEventListener("pointermove", onDragMove);
    removeEventListener("pointerup", endDrag);
    removeEventListener("pointercancel", endDrag);
    removeEventListener("blur", endDrag);
    removeEventListener("keydown", onDragKey, true);
    const { active, gap, pointerId } = drag;
    cancelAnimationFrame(drag.frame);
    drag = null;
    if (rowsEl.hasPointerCapture(pointerId)) rowsEl.releasePointerCapture(pointerId);
    if (!active) return; // a click
    dropLine.hidden = true;
    scroller.classList.remove("dragging");
    justDragged = true;
    setTimeout(() => {
      justDragged = false;
    });
    if (e.type === "pointerup") onMove(api.selectedKeys(), gap);
  }

  rowsEl.addEventListener("click", (e) => {
    const index = rowIndex(e);
    if (index < 0 || justDragged) return;
    // ▶ on a card (looks that show it): play that song, like a double-click.
    if (e.target.closest(".go")) {
      play(index);
      return;
    }
    const toggle = e.ctrlKey || e.metaKey;
    if (e.shiftKey) {
      selectRange(anchor >= 0 ? anchor : index, index, toggle);
      focus = index;
    } else if (toggle) {
      const key = view[index].key;
      if (selection.has(key)) selection.delete(key);
      else selection.add(key);
      focus = anchor = index;
    } else {
      selectOnly(index);
    }
    render();
  });
  rowsEl.addEventListener("dblclick", (e) => {
    if (!e.target.closest(".go")) play(rowIndex(e)); // ▶'s own clicks already played
  });
  rowsEl.addEventListener("contextmenu", (e) => {
    const index = rowIndex(e);
    if (index < 0) return;
    e.preventDefault();
    // Right-clicking outside the selection selects just that song first.
    if (!selection.has(view[index].key)) selectOnly(index);
    else focus = index;
    render();
    onMenu(view[index], playIndex(index), e.clientX, e.clientY);
  });
  head.addEventListener("click", (e) => {
    const button = e.target.closest("[data-sort]");
    if (button) api.sortBy(button.dataset.sort);
  });
  scroller.addEventListener("scroll", scheduleRender, { passive: true });
  new ResizeObserver(scheduleRender).observe(scroller);

  const api = {
    /**
     * Replace the songs; keeps the search, sort and scroll position. With
     * `movable`, they can be dragged into another order (see onMove).
     */
    setTracks(list, { movable: canBeMoved = false } = {}) {
      movable = canBeMoved;
      // NFC, because macOS file names (and so untagged titles) are decomposed.
      tracks = list.map((t) => ({
        ...t,
        key: t.key ?? t.id,
        // Shown names, the tags behind them, and the aliases that find them (aliases.js)
        search: [t.title, t.artist, t.album, t.genre, t.file, ...Object.values(t.tags ?? {}), t.aliasTerms]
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
    /** Show every song ("all"), those with a video ("with") or those without ("without"). */
    setVideoFilter(mode) {
      if (mode === videos) return;
      videos = mode;
      scroller.scrollTop = 0;
      rebuild();
    },
    /** Whether a filter (search or video) hides songs. */
    filtered() {
      return Boolean(query) || videos !== "all";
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
    /** How far the playing song is (0–1), for looks that draw it on its row. */
    setProgress(fraction) {
      progress = Math.min(1, Math.max(0, fraction || 0));
      for (const row of pool) {
        if (row.classList.contains("current")) row.style.setProperty("--progress", String(progress));
      }
    },
    /** The look changed: take its row height and covers, keeping the top row in view. */
    relayout() {
      const before = rowHeight;
      const top = scroller.scrollTop;
      rebuild(); // sizes the list for the new height first, so the scroll position fits
      scroller.scrollTop = keepTopRow(top, before, rowHeight);
      render();
    },
    setCurrent(id, isPlaying) {
      currentId = id;
      playing = isPlaying;
      render();
    },
    /** The songs that can play, in the order shown. */
    visibleIds() {
      return view.filter((t) => t.id != null).map((t) => t.id);
    },
    /** The focused song (the one Enter plays). */
    selectedTrack() {
      return view[focus] ?? null;
    },
    /** Selected songs (that can play) in the order shown. */
    selectedIds() {
      return view.filter((t) => selection.has(t.key) && t.id != null).map((t) => t.id);
    },
    /** Keys of the selected rows, in the order shown. */
    selectedKeys() {
      return view.filter((t) => selection.has(t.key)).map((t) => t.key);
    },
    selectAll() {
      selection = new Set(view.map((t) => t.key));
      anchor = 0;
      render();
    },
    /**
     * Select the rows with `keys` that are in view (after a reload, for
     * instance); with `reveal`, scroll them into view.
     */
    setSelection(keys, { reveal = false } = {}) {
      const wanted = new Set(keys);
      selection = new Set(view.filter((t) => wanted.has(t.key)).map((t) => t.key));
      focus = anchor = view.findIndex((t) => selection.has(t.key));
      if (reveal && focus >= 0) {
        ensureVisible(view.findLastIndex((t) => selection.has(t.key)));
        ensureVisible(focus);
      }
      render();
    },
    /** Whether the rows show in their own order: not sorted, not searched. */
    inOrder() {
      return !sortKey && !query && videos === "all";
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
      return Math.max(1, Math.floor(scroller.clientHeight / rowHeight) - 1);
    },
    playSelected() {
      play(focus);
    },
    /** Select and scroll to a song if it is in view. */
    reveal(id) {
      const index = view.findIndex((t) => t.id === id);
      if (index < 0) return;
      selectOnly(index);
      scroller.scrollTop = Math.max(0, index * rowHeight - scroller.clientHeight / 2);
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
