// Tap to sync (Find lyrics… → Sync…): each lyrics line gets the time the
// person taps as it starts. Pure functions; tested with node --test.

/** Re-tapping starts the song this long before the line above. */
const LEAD_MS = 3000;
const STAMP = /^\[(\d+):(\d+(?:\.\d+)?)\]/;
const TAG = /^\[[a-z]+:[^\]]*\]$/i;

/** "0:42.15": minutes, seconds and hundredths. */
export function formatStamp(ms) {
  const hundredths = Math.round(ms / 10);
  const minutes = Math.floor(hundredths / 6000);
  const seconds = Math.floor((hundredths % 6000) / 100);
  return `${minutes}:${String(seconds).padStart(2, "0")}.${String(hundredths % 100).padStart(2, "0")}`;
}

/** "[00:42.15]": an LRC time stamp, minutes padded to two digits. */
function lrcStamp(ms) {
  const [minutes, rest] = formatStamp(ms).split(":");
  return `[${minutes.padStart(2, "0")}:${rest}]`;
}

/** Lines to time from text: blank lines and LRC tags dropped, a line's first time stamp kept. */
export function fromText(text) {
  const lines = [];
  for (const raw of String(text ?? "").split(/\r?\n/)) {
    let line = raw.trim();
    if (!line || TAG.test(line)) continue;
    let atMs = null;
    for (let stamp = STAMP.exec(line); stamp; stamp = STAMP.exec(line)) {
      atMs ??= Number(stamp[1]) * 60000 + Math.round(Number(stamp[2]) * 1000);
      line = line.slice(stamp[0].length).trimStart();
    }
    if (line) lines.push({ text: line, atMs });
  }
  return lines;
}

/** Lines to time from a song's lyrics (a LyricsDto): synced keep their times, plain have none. */
export function fromLyrics(dto) {
  if (dto?.state === "synced") {
    return dto.lines.filter((l) => l.text.trim()).map((l) => ({ text: l.text.trim(), atMs: l.atMs }));
  }
  if (dto?.state === "plain") return fromText(dto.text).map((l) => ({ ...l, atMs: null }));
  return [];
}

/** The taps on `lines` ([{ text, atMs }]): which line is next, and the LRC they make. */
export function createSync(lines) {
  const all = lines.map((l) => ({ ...l }));
  const firstUntimed = all.findIndex((l) => l.atMs == null);
  let next = firstUntimed === -1 ? 0 : firstUntimed;

  return {
    lines: () => all.map((l) => ({ ...l })),
    next: () => next,
    /** The next line starts at `ms`; later lines timed before it lose their time. */
    tap(ms) {
      if (next >= all.length) return;
      all[next].atMs = ms;
      for (const later of all.slice(next + 1)) if (later.atMs != null && later.atMs < ms) later.atMs = null;
      next += 1;
    },
    /** The line before next loses its time and is next again. */
    undo() {
      if (next === 0) return;
      next -= 1;
      all[next].atMs = null;
    },
    /** Tap on from this line; it and later lines keep their times until tapped again. */
    retapFrom(index) {
      next = Math.max(0, Math.min(index, all.length - 1));
    },
    complete: () => all.length > 0 && all.every((l) => l.atMs != null),
    /** Where the song should play from: a little before the closest timed line above next. */
    startMs() {
      for (let i = Math.min(next, all.length) - 1; i >= 0; i--) {
        if (all[i].atMs != null) return Math.max(0, all[i].atMs - LEAD_MS);
      }
      return 0;
    },
    lrc: () => all.map((l) => `${lrcStamp(l.atMs ?? 0)}${l.text}`).join("\n"),
  };
}
