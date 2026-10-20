/** "3:07", or "1:02:03" from an hour; "--:--" when unknown. */
export function formatTime(ms) {
  if (ms == null || !Number.isFinite(ms)) return "--:--";
  const total = Math.floor(ms / 1000);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = String(total % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${s}` : `${m}:${s}`;
}

/** A total length for a group of songs: "52 min" or "1 h 12 min". */
export function formatDuration(ms) {
  const minutes = Math.round((ms ?? 0) / 60000);
  return minutes >= 60 ? `${Math.floor(minutes / 60)} h ${minutes % 60} min` : `${minutes} min`;
}

export function formatCount(n, one, many) {
  return `${n.toLocaleString()} ${n === 1 ? one : many}`;
}
