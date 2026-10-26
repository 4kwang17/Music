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

/** The big-video strip: the line being sung (`sung`, -1 before the first) and the next one. */
export function stripLines(lines, sung) {
  const text = (i) => (i >= 0 && i < lines.length ? lines[i].text || "…" : "");
  return { now: text(sung), next: text(sung + 1) };
}

/** A computed corner radius in px; a percentage is of `size`. */
function radiusPx(value, size) {
  const n = parseFloat(value) || 0;
  return value.trim().split(/\s/)[0].endsWith("%") ? (n / 100) * size : n;
}

/** How far `el` is turned (its spin, spin.js), in degrees between -180 and 180. */
function turnOf(el) {
  const t = el ? getComputedStyle(el).transform : "none";
  const m = t.startsWith("matrix(") ? t.slice(7, -1).split(",").map(Number) : null;
  return m ? (Math.atan2(m[1], m[0]) * 180) / Math.PI : 0;
}

/** `deg` between -180 and 180, so a turn back takes the short way. */
function shortTurn(deg) {
  return ((((deg + 180) % 360) + 360) % 360) - 180;
}

/** Whether lyrics in `state` have words to show (else a song's video takes the full view's stage). */
export function showsWords(state) {
  return state === "synced" || state === "plain";
}

export function createLyrics(root, { onSeek, onFind, onSettings, onRetry }) {
  const $ = (id) => root.getElementById(id);
  const view = $("lyrics-view");
  const stage = view.querySelector(".lv-stage");
  const backdrop = view.querySelector(".lv-backdrop");
  const closeButton = view.querySelector(".lv-close");
  const cover = view.querySelector(".lv-cover");
  const video = view.querySelector(".lv-video");
  const names = view.querySelector(".lv-names");
  const glass = view.querySelector(".lv-glass");
  const strip = $("lv-strip");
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
  let big = false; // the video takes the view, the lyrics a two-line strip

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
    showStrip();
    update(true);
  }

  /** The strip's two lines (shown only in big video, with synced lyrics). */
  function showStrip() {
    const { now, next } = stripLines(lines, sung);
    $("lv-now").textContent = now;
    $("lv-next").textContent = next;
    strip.hidden = !(big && lines.length);
  }

  /** Big video on or off; the video grows (or shrinks) where it stands. */
  function setBig(on) {
    if (on === big) return;
    const from = video.getBoundingClientRect();
    big = on;
    view.classList.toggle("big-video", on);
    video.setAttribute("aria-label", on ? "Back to lyrics" : "Bigger video");
    video.title = on ? "Back to lyrics (Esc)" : "Bigger video";
    showStrip();
    const to = video.getBoundingClientRect();
    if (viewOpen && !reduceMotion?.matches && from.width && to.width) {
      const s = from.width / to.width;
      const moved = `translate(${from.left - to.left}px, ${from.top - to.top}px) scale(${s})`;
      video.animate([{ transformOrigin: "0 0", transform: moved }, { transformOrigin: "0 0", transform: "none" }], {
        duration: VIEW_OPEN_MS,
        easing: VIEW_EASING,
      });
    }
    if (!on) update(true);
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
    showStrip();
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
  video.addEventListener("click", () => setBig(!big));
  strip.addEventListener("click", () => setBig(false));
  // The next song without a video: back to the lyrics.
  new MutationObserver(() => {
    if (!document.documentElement.hasAttribute("data-video")) setBig(false);
  }).observe(document.documentElement, { attributes: true, attributeFilter: ["data-video"] });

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

  /**
   * The big video's frames, small then large, from the video as the playing cover shows it: the same
   * part of the picture in the same place, corners and turn (Vinyl's record label is round and turns),
   * so it lifts off the cover and grows into its own shape. When closing, it lands where the turning
   * label will be by then. Null when the cover shows no video.
   */
  function videoFrames(opening) {
    const small = origin?.querySelector(".cover-video:not([hidden])");
    if (!small?.offsetWidth || !small.offsetHeight || !video.offsetWidth || !video.offsetHeight) return null;
    const [pw, ph, w, h] = [small.offsetWidth, small.offsetHeight, video.offsetWidth, video.offsetHeight];
    // The cover shows the middle of the video, filling its box.
    const s = pw / ph < w / h ? ph / h : pw / w;
    const [x, y] = [(w - pw / s) / 2, (h - ph / s) / 2];
    const corner = radiusPx(getComputedStyle(small).borderTopLeftRadius, pw) / s;
    const spin = small.closest(".np-spin");
    let turn = turnOf(spin);
    const spinning = spin?.getAnimations().find((a) => a.playState === "running");
    if (!opening && spinning) {
      turn += (360 * VIEW_CLOSE_MS * spinning.playbackRate) / (spinning.effect.getTiming().duration || Infinity);
    }
    const at = small.getBoundingClientRect();
    const big = video.getBoundingClientRect();
    const dx = at.left + at.width / 2 - (big.left + big.width / 2);
    const dy = at.top + at.height / 2 - (big.top + big.height / 2);
    // Its shadow lies outside its box: the clip ends wide of it, with corners around its own.
    const round = radiusPx(getComputedStyle(video).borderTopLeftRadius, w);
    const wide = 120;
    return [
      {
        transformOrigin: "50% 50%",
        transform: `translate(${dx}px, ${dy}px) rotate(${shortTurn(turn)}deg) scale(${s})`,
        clipPath: `inset(${y}px ${x}px round ${corner}px)`,
      },
      {
        transformOrigin: "50% 50%",
        transform: "translate(0px, 0px) rotate(0deg) scale(1)",
        clipPath: `inset(-${wide}px round ${round + wide}px)`,
      },
    ];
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
    const clip = from
      ? `inset(${from.top - to.top}px ${to.right - from.right}px ${to.bottom - from.bottom}px ${from.left - to.left}px round ${radius}px)`
      : "inset(10% round 28px)";
    const dx = from ? from.left + from.width / 2 - (to.left + to.width / 2) : 0;
    const dy = from ? from.top + from.height / 2 - (to.top + to.height / 2) : 0;
    const scale = from ? Math.max(from.width / to.width, from.height / to.height) : 0.9;
    const small = { clipPath: clip, transform: `translate(${dx}px, ${dy}px) scale(${scale})` };
    const large = { clipPath: "inset(0px round 0px)", transform: "none" };
    const [a, b] = opening ? [small, large] : [large, small];
    const timing = { duration: opening ? VIEW_OPEN_MS : VIEW_CLOSE_MS, easing: VIEW_EASING, fill: "forwards" };
    const swap = (frames) => (opening ? frames : frames.reverse());
    // The cover and the glass show up as the window opens and are gone before it closes. They fade
    // themselves: a fading stage would keep the glass from blurring what's behind it until the end.
    const fade = opening
      ? [{ opacity: 0 }, { opacity: 1, offset: 0.6 }, { opacity: 1 }]
      : [{ opacity: 1 }, { opacity: 0, offset: 0.5 }, { opacity: 0 }];
    // The window starts out the panel's own color, and the cover's colors come in as it grows.
    const panelColor = { backgroundColor: getComputedStyle($("panel")).backgroundColor };
    const viewColor = { backgroundColor: getComputedStyle(view).backgroundColor };
    const blend = { ...timing, easing: opening ? "ease-in-out" : "ease-out" };
    morphs = [
      view.animate([{ clipPath: a.clipPath }, { clipPath: b.clipPath }], timing),
      view.animate(swap([panelColor, viewColor]), blend),
      backdrop.animate(swap([{ opacity: 0 }, { opacity: 1 }]), blend),
    ];
    if (picture) {
      // Opened from the playing cover: that cover itself grows into the big one (the song's video, when it
      // has one), and the rest fades in around it.
      const picture = video.offsetParent !== null ? video : cover;
      const big = picture.getBoundingClientRect();
      const s = from.width / big.width;
      const shrunk = `translate(${from.left - big.left}px, ${from.top - big.top}px) scale(${s})`;
      const frames = (picture === video && videoFrames(opening)) || [
        { transformOrigin: "0 0", transform: shrunk, borderRadius: `${radius / s}px` },
        { transformOrigin: "0 0", transform: "none", borderRadius: getComputedStyle(picture).borderRadius },
      ];
      morphs.push(
        picture.animate(swap(frames), timing),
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
      for (const animation of morphs) animation.cancel();
      morphs = [];
    };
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
          view.style.removeProperty("--lv-cover");
          view.classList.remove("has-cover");
          return;
        }
        const probe = new Image();
        probe.onload = () => {
          if (token !== coverToken) return;
          img.src = urls[i];
          img.hidden = false;
          view.style.setProperty("--lv-cover", `url("${urls[i]}")`);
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
      setBig(false);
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
    /** Big video: Esc leaves it before it closes the view. */
    isBig: () => big,
    leaveBig: () => setBig(false),
  };
}
