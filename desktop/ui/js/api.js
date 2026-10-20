// The Tauri bridge (window.__TAURI__, enabled by `withGlobalTauri`).

const tauri = window.__TAURI__;

export function invoke(command, args = {}) {
  return tauri.core.invoke(command, args);
}

/** Calls `handler(payload)` for each event; resolves to an unlisten function. */
export function listen(event, handler) {
  return tauri.event.listen(event, (e) => handler(e.payload));
}

/** URL of a track's cover art. `generation` changes whenever track ids do. */
export function coverUrl(trackId, generation) {
  return `${tauri.core.convertFileSrc(String(trackId), "cover")}?g=${generation}`;
}
