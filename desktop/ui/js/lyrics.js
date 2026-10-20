// The current song's lyrics: the panel's Lyrics tab and the full-window view.

const MESSAGES = {
  nothing: "Lyrics appear here when a song plays",
  loading: "Looking for lyrics…",
  none: "No lyrics found",
  unreachable: "Couldn't reach the lyrics service",
  off: "Lyrics lookup is off",
  instrumental: "Instrumental",
};
/** A hand scroll stops the lines following the song for this long. */
const FOLLOW_PAUSE_MS = 5000;
/** How long the full view takes to fade in or out (matches styles.css). */
const VIEW_FADE_MS = 220;
const SCROLL_KEYS = new Set(["ArrowUp", "ArrowDown", "PageUp", "PageDown", "Home", "End"]);

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

function button(className, text) {
  const node = el("button", className, text);
  node.type = "button";
  return node;
}

/** The last line sung at `ms`, or -1 before the first. */
export function sungIndex(lines, ms) {
  let lo = 0;
  let hi = lines.length - 1;
  let found = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (lines[mid].atMs <= ms) {
      found = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return found;
}

export function createLyrics(root, { onSeek, onFind, onSettings, onRetry }) {
  const $ = (id) => root.getElementById(id);
  const view = $("lyrics-view");
  const boxes = [$("lyrics-panel").querySelector(".lyrics-lines"), view.querySelector(".lyrics-lines")];
  const pausedUntil = new Map(boxes.map((box) => [box, 0]));
  const reduceMotion = window.matchMedia?.("(prefers-reduced-motion: reduce)");

  let dto = null;
  let lines = [];
  let sung = -1;
  let positionMs = 0;
  let positionAt = performance.now();
  let playing = false;
  let frame = 0;
  let returnFocus = null;
  let viewOpen = false;
  let hideTimer = 0;

  function content() {
    const parts = [];
    const state = dto?.state ?? "nothing";
    if (state === "synced") {
      for (const line of lines) {
        const p = el("p", "lyric", line.text || "…");
        p.dataset.at = String(line.atMs);
        parts.push(p);
      }
    } else if (state === "plain") {
      parts.push(el("div", "lyrics-plain", dto.text), el("p", "lyrics-note", "Not synced"));
    } else {
      parts.push(el("p", "lyrics-message", MESSAGES[state] ?? MESSAGES.none));
      if (state === "none") parts.push(button("button-secondary lyrics-find", "Find lyrics…"));
      if (state === "unreachable") parts.push(button("button-secondary lyrics-retry", "Retry"));
      if (state === "off") parts.push(button("link-button lyrics-settings", "Settings"));
    }
    if (dto?.source === "lrclib") parts.push(el("p", "lyrics-credit", "Lyrics: LRCLIB"));
    return parts;
  }

  function render() {
    for (const box of boxes) {
      box.replaceChildren(...content());
      box.classList.toggle("synced", dto?.state === "synced");
      box.scrollTop = 0;
    }
    sung = -1;
    update(true);
  }

  function currentMs() {
    return playing ? positionMs + (performance.now() - positionAt) : positionMs;
  }

  /** Mark the sung line and keep it centered where the person isn't scrolling. */
  function update(instant = false) {
    if (!lines.length) return;
    const index = sungIndex(lines, currentMs());
    if (index === sung && !instant) return;
    sung = index;
    for (const box of boxes) {
      const items = box.querySelectorAll(".lyric");
      items.forEach((item, i) => {
        item.classList.toggle("sung", i === index);
        if (i === index) item.setAttribute("aria-current", "true");
        else item.removeAttribute("aria-current");
      });
      const line = items[Math.max(index, 0)];
      if (!line || box.offsetParent === null || performance.now() < pausedUntil.get(box)) continue;
      const top = line.offsetTop - box.clientHeight / 2 + line.offsetHeight / 2;
      box.scrollTo({ top, behavior: instant || reduceMotion?.matches ? "auto" : "smooth" });
    }
  }

  function tick() {
    frame = 0;
    update();
    if (playing && lines.length) frame = requestAnimationFrame(tick);
  }

  for (const box of boxes) {
    box.addEventListener("click", (e) => {
      const line = e.target.closest(".lyric");
      if (line) {
        pausedUntil.set(box, 0);
        onSeek(Number(line.dataset.at));
      } else if (e.target.closest(".lyrics-find")) onFind();
      else if (e.target.closest(".lyrics-retry")) onRetry();
      else if (e.target.closest(".lyrics-settings")) onSettings();
    });
    const pause = () => pausedUntil.set(box, performance.now() + FOLLOW_PAUSE_MS);
    box.addEventListener("wheel", pause, { passive: true });
    box.addEventListener("touchmove", pause, { passive: true });
    box.addEventListener("keydown", (e) => {
      if (SCROLL_KEYS.has(e.key)) pause();
    });
  }
  view.querySelector(".lv-close").addEventListener("click", () => closeView());

  function closeView() {
    if (!viewOpen) return;
    viewOpen = false;
    view.classList.add("closed");
    hideTimer = setTimeout(() => (view.hidden = true), reduceMotion?.matches ? 0 : VIEW_FADE_MS);
    returnFocus?.focus?.();
    returnFocus = null;
  }

  return {
    /** Show lyrics (a get_lyrics answer, `{ state: "loading" }`, or null for nothing playing). */
    show(next) {
      dto = next;
      lines = next?.state === "synced" ? next.lines : [];
      render();
      if (playing && lines.length && !frame) frame = requestAnimationFrame(tick);
    },
    /** The song's title and artist, for the full view. */
    setTrack(track) {
      $("lv-title").textContent = track?.title ?? "";
      $("lv-artist").textContent = track ? (track.artist ?? "Unknown artist") : "";
    },
    /** Where the song is; between calls the sung line moves on by itself while playing. */
    position(ms, isPlaying) {
      positionMs = ms;
      positionAt = performance.now();
      playing = isPlaying;
      update();
      if (playing && lines.length && !frame) frame = requestAnimationFrame(tick);
    },
    /** Center the sung line now (a view that was hidden couldn't scroll). */
    recenter() {
      update(true);
    },
    openView() {
      if (viewOpen) return;
      viewOpen = true;
      clearTimeout(hideTimer);
      returnFocus = document.activeElement;
      view.hidden = false;
      void view.offsetWidth; // start the fade from the closed look
      view.classList.remove("closed");
      update(true);
      view.querySelector(".lv-close").focus();
    },
    closeView,
    isViewOpen: () => viewOpen,
  };
}
