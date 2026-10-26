// Tap to sync (Find lyrics… → Sync…): each lyrics line gets the time the
// person taps as it starts. Pure functions; tested with node --test.

/** Re-tapping starts the song this long before the line above. */
const LEAD_MS = 3000;
/** `[mm:ss]`, `[mm:ss.xx]` or `[mm:ss:xx]`, as parse_lrc (core/src/lyrics.rs) reads them. */
const STAMP = /^\[(\d+):(\d+)(?:[.:](\d+))?\]/;
/** `[offset:+500]`: every time is that many ms earlier. */
const OFFSET = /^\[offset:\s*([+-]?\d+)\s*\]$/i;
/** A line that is only a bracket: a tag (`[ar:…]`) or a section header (`[Chorus]`), not sung. */
const BRACKETED = /^\[[^\]]*\]$/;

const stampMs = (stamp) =>
  Number(stamp[1]) * 60000 + Number(stamp[2]) * 1000 + (stamp[3] ? Math.round(Number(`0.${stamp[3]}`) * 1000) : 0);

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

/** Lines to time from text: blank lines, tags and section headers dropped, a line's first time stamp kept (with the offset applied). */
export function fromText(text) {
  const rows = String(text ?? "").split(/\r?\n/).map((row) => row.trim());
  const offset = rows.map((row) => OFFSET.exec(row)).find(Boolean);
  const shift = offset ? Number(offset[1]) : 0;
  const lines = [];
  for (let line of rows) {
    if (!line || (BRACKETED.test(line) && !STAMP.test(line))) continue;
    let atMs = null;
    for (let stamp = STAMP.exec(line); stamp; stamp = STAMP.exec(line)) {
      atMs ??= Math.max(0, stampMs(stamp) - shift);
      line = line.slice(stamp[0].length).trimStart();
    }
    if (line && !BRACKETED.test(line)) lines.push({ text: line, atMs });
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
    /** The next line starts at `ms`; lines that would now be out of order lose their time. */
    tap(ms) {
      if (next >= all.length) return;
      all[next].atMs = ms;
      all.forEach((line, i) => {
        if (line.atMs == null || i === next) return;
        if ((i < next && line.atMs > ms) || (i > next && line.atMs < ms)) line.atMs = null;
      });
      next += 1;
    },
    /** The line before next loses its time and is next again. */
    undo() {
      if (next === 0) return;
      next -= 1;
      all[next].atMs = null;
    },
    /** Every line's time at once (Time automatically); taps can still change any line. */
    fill(timesMs) {
      timesMs.forEach((ms, i) => {
        if (all[i] && ms != null) all[i].atMs = ms;
      });
      next = all.length;
    },
    /** Tap on from this line; it and later lines keep their times until tapped again. */
    retapFrom(index) {
      next = Math.max(0, Math.min(index, all.length - 1));
    },
    complete: () => all.length > 0 && all.every((l, i) => l.atMs != null && (i === 0 || l.atMs >= all[i - 1].atMs)),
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
