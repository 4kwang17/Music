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
/** How long the full view takes to grow out of the panel, and to shrink back. */
const VIEW_OPEN_MS = 420;
const VIEW_CLOSE_MS = 320;
const VIEW_EASING = "cubic-bezier(0.2, 0.8, 0.2, 1)";
const SCROLL_KEYS = new Set(["ArrowUp", "ArrowDown", "PageUp", "PageDown", "Home", "End"]);
/** The full view's background cover is drawn this small (px a side), and stretched. */
const SOFT_SIZE = 32;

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

/** A computed corner radius in px; a percentage is of `size`. */
function radiusPx(value, size) {
  const n = parseFloat(value) || 0;
  return value.trim().split(/\s/)[0].endsWith("%") ? (n / 100) * size : n;
}

/** Whether lyrics in `state` have words to show (else the full view shows the cover alone). */
export function showsWords(state) {
  return state === "synced" || state === "plain";
}

/**
 * Strengthen colour as CSS `saturate(amount)` does, then blur with two passes of a 3×3 box: the full
 * view's background cover, done once on a small copy (RGBA `pixels`, in place) instead of a CSS blur
 * the window would redo every frame.
 */
export function soften(pixels, width, height, amount = 1.7) {
  for (let i = 0; i < pixels.length; i += 4) {
    const [r, g, b] = [pixels[i], pixels[i + 1], pixels[i + 2]];
    pixels[i] = (0.213 + 0.787 * amount) * r + (0.715 - 0.715 * amount) * g + (0.072 - 0.072 * amount) * b;
    pixels[i + 1] = (0.213 - 0.213 * amount) * r + (0.715 + 0.285 * amount) * g + (0.072 - 0.072 * amount) * b;
    pixels[i + 2] = (0.213 - 0.213 * amount) * r + (0.715 - 0.715 * amount) * g + (0.072 + 0.928 * amount) * b;
  }
  for (let pass = 0; pass < 2; pass++) boxBlur(pixels, width, height);
}

/** Each pixel's colour becomes the mean of the 3×3 around it (edges repeat). */
function boxBlur(pixels, width, height) {
  const copy = pixels.slice();
  const at = (x, y, c) => copy[(Math.min(height - 1, Math.max(0, y)) * width + Math.min(width - 1, Math.max(0, x))) * 4 + c];
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      for (let c = 0; c < 3; c++) {
        let sum = 0;
        for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) sum += at(x + dx, y + dy, c);
        pixels[(y * width + x) * 4 + c] = sum / 9;
      }
    }
  }
}

/**
 * The full view's background growing out of `from` (where the view opens from; `inset` keeps it just
 * inside the cover's rounded corners, under the cover) to `to`, the view: a zoom the GPU does, where
 * reshaping the window's clip would repaint all of it every frame. Without a `from`, around the middle.
 */
export function sheetFrames(from, to, inset = 0) {
  if (!from) return [{ transformOrigin: "50% 50%", transform: "scale(0.8)" }, { transformOrigin: "50% 50%", transform: "none" }];
  const x = from.left + inset - to.left;
  const y = from.top + inset - to.top;
  const sx = Math.max(from.width - 2 * inset, 1) / to.width;
  const sy = Math.max(from.height - 2 * inset, 1) / to.height;
  return [{ transformOrigin: "0 0", transform: `translate(${x}px, ${y}px) scale(${sx}, ${sy})` }, { transformOrigin: "0 0", transform: "none" }];
}

export function createLyrics(root, { onSeek, onFind, onSettings, onRetry }) {
  const $ = (id) => root.getElementById(id);
  const view = $("lyrics-view");
  const stage = view.querySelector(".lv-stage");
  const backdrop = view.querySelector(".lv-backdrop");
  const soft = view.querySelector(".lv-soft");
  const tint = view.querySelector(".lv-tint");
  const closeButton = view.querySelector(".lv-close");
  const cover = view.querySelector(".lv-cover");
  const names = view.querySelector(".lv-names");
  const glass = view.querySelector(".lv-glass");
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
  let morphs = [];
  let origin = null; // the picture the view was opened from, which it closes back into
  let coverToken = 0;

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
    // Where the lyrics came from, and the name Shazam heard the song as (so a wrong match shows).
    const credit = { lrclib: "Lyrics: LRCLIB", netease: "Lyrics: NetEase", timed: "Timed on this PC" }[dto?.source];
    const heard = dto?.recognized;
    if (credit && heard) parts.push(el("p", "lyrics-credit", `${credit} · recognized as ${heard}`));
    else if (credit) parts.push(el("p", "lyrics-credit", credit));
    else if (heard) parts.push(el("p", "lyrics-credit", `Recognized as ${heard}`));
    return parts;
  }

  function render() {
    view.dataset.words = showsWords(dto?.state) ? "yes" : "no";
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
  closeButton.addEventListener("click", () => closeView());
  cover.addEventListener("click", () => closeView());

  /**
   * Where the full view grows from: the picture it was opened from, else the lyrics in the panel,
   * else the panel's tabs, else nowhere.
   */
  function source() {
    const from = [origin, $("lyrics-panel"), $("panel")?.querySelector(".upnext")].find(
      (n) => n && n.offsetParent !== null,
    );
    const box = from?.getBoundingClientRect();
    return box?.width && box.height ? { box, picture: from === origin } : null;
  }

  /** Grow the full view out of the panel, or shrink it back there and hide it. */
  function morph(opening) {
    for (const animation of morphs) animation.cancel();
    morphs = [];
    if (reduceMotion?.matches || !view.animate) {
      view.hidden = !opening;
      return;
    }
    const to = view.getBoundingClientRect();
    const { box: from, picture } = source() ?? {};
    const radius = picture ? radiusPx(getComputedStyle(origin).borderTopLeftRadius, from.width) : 14;
    const dx = from ? from.left + from.width / 2 - (to.left + to.width / 2) : 0;
    const dy = from ? from.top + from.height / 2 - (to.top + to.height / 2) : 0;
    const scale = from ? Math.max(from.width / to.width, from.height / to.height) : 0.9;
    const small = { transform: `translate(${dx}px, ${dy}px) scale(${scale})` };
    const large = { transform: "none" };
    const [a, b] = opening ? [small, large] : [large, small];
    const timing = { duration: opening ? VIEW_OPEN_MS : VIEW_CLOSE_MS, easing: VIEW_EASING, fill: "forwards" };
    const swap = (frames) => (opening ? frames : frames.reverse());
    // The cover and the glass show up as the window opens and are gone before it closes.
    const fade = opening
      ? [{ opacity: 0 }, { opacity: 1, offset: 0.6 }, { opacity: 1 }]
      : [{ opacity: 1 }, { opacity: 0, offset: 0.5 }, { opacity: 0 }];
    const blend = { ...timing, easing: opening ? "ease-in-out" : "ease-out" };
    // Only the growing background shows behind the parts meanwhile; it starts out the panel's own
    // colour, and the cover's colours come in as it grows.
    view.classList.add("morphing");
    tint.style.backgroundColor = getComputedStyle($("panel")).backgroundColor;
    morphs = [
      backdrop.animate(swap(sheetFrames(from, to, picture ? radius * 0.3 : 0)), timing),
      tint.animate(swap([{ opacity: 1 }, { opacity: 0 }]), blend),
    ];
    if (picture) {
      // Opened from the playing cover: that cover itself grows into the big one, and the rest fades in
      // around it.
      const big = cover.getBoundingClientRect();
      const s = from.width / big.width;
      const shrunk = `translate(${from.left - big.left}px, ${from.top - big.top}px) scale(${s})`;
      const frames = [
        { transformOrigin: "0 0", transform: shrunk, borderRadius: `${radius / s}px` },
        { transformOrigin: "0 0", transform: "none", borderRadius: getComputedStyle(cover).borderRadius },
      ];
      morphs.push(
        cover.animate(swap(frames), timing),
        ...[names, glass, closeButton].map((part) => part.animate(fade, timing)),
      );
    } else {
      morphs.push(
        // The lyrics and cover grow with the window.
        stage.animate([{ transform: a.transform }, { transform: b.transform }], timing),
        ...[...stage.children, closeButton].map((part) => part.animate(fade, timing)),
      );
    }
    morphs[0].onfinish = () => {
      if (!opening) view.hidden = true;
      view.classList.remove("morphing");
      for (const animation of morphs) animation.cancel();
      morphs = [];
    };
  }

  /** The background's cover: a small copy, softened once (soften); the GPU stretches and turns it. */
  function paintSoft(url, token) {
    const draw = (picture, readable) => {
      if (token !== coverToken) return;
      const ctx = soft.getContext("2d", { willReadFrequently: true });
      ctx.imageSmoothingQuality = "high";
      ctx.clearRect(0, 0, SOFT_SIZE, SOFT_SIZE);
      ctx.drawImage(picture, 0, 0, SOFT_SIZE, SOFT_SIZE);
      if (!readable) return;
      try {
        const data = ctx.getImageData(0, 0, SOFT_SIZE, SOFT_SIZE);
        soften(data.data, SOFT_SIZE, SOFT_SIZE);
        ctx.putImageData(data, 0, 0);
      } catch {
        // A cover the page may not read stays as drawn: that small, it's still soft.
      }
    };
    const picture = new Image();
    picture.crossOrigin = "anonymous";
    picture.onload = () => draw(picture, true);
    picture.onerror = () => {
      const plain = new Image();
      plain.onload = () => draw(plain, false);
      plain.src = url;
    };
    picture.src = url;
  }

  function closeView() {
    if (!viewOpen) return;
    viewOpen = false;
    morph(false);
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
      // The chat strip some looks draw over the lyrics (Blue Archive's MomoTalk)
      $("lv-chat-title").textContent = $("lv-title").textContent;
      $("lv-chat-artist").textContent = $("lv-artist").textContent;
    },
    /** The full view's picture: the first of `urls` that loads (the song's cover, then its album's), else none. */
    setCover(urls) {
      const token = ++coverToken;
      const img = $("lv-cover");
      const tryCover = (i) => {
        if (token !== coverToken) return;
        if (i >= urls.length) {
          img.hidden = true;
          img.removeAttribute("src");
          view.classList.remove("has-cover");
          return;
        }
        const probe = new Image();
        probe.onload = () => {
          if (token !== coverToken) return;
          img.src = urls[i];
          img.hidden = false;
          paintSoft(urls[i], token);
          view.classList.add("has-cover");
        };
        probe.onerror = () => tryCover(i + 1);
        probe.src = urls[i];
      };
      tryCover(0);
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
    /** Open the full view, growing out of `from` (the playing cover) if given, else out of the panel. */
    openView(from = null) {
      if (viewOpen) return;
      viewOpen = true;
      origin = from;
      returnFocus = document.activeElement;
      view.hidden = false;
      update(true);
      closeButton.focus({ preventScroll: true });
      morph(true);
    },
    closeView,
    isViewOpen: () => viewOpen,
  };
}
