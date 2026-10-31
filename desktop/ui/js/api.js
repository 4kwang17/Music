// The Tauri bridge (window.__TAURI__, enabled by `withGlobalTauri`).

const tauri = window.__TAURI__;

export function invoke(command, args = {}) {
  return tauri.core.invoke(command, args);
}

/** Calls `handler(payload)` for each event; resolves to an unlisten function. */
export function listen(event, handler) {
  return tauri.event.listen(event, (e) => handler(e.payload));
}

let version = 0;

/** The photo version image addresses carry; it changes whenever a photo does. */
export function setPhotoVersion(next) {
  version = next;
}

export function photoVersion() {
  return version;
}

/** URL of a track's cover art. `generation` changes whenever track ids do. */
export function coverUrl(trackId, generation) {
  return `${tauri.core.convertFileSrc(String(trackId), "cover")}?g=${generation}&v=${version}`;
}

/** URL of the picture in `slot` (a look's picture, lobby.rs), as of photo `version`. */
let videoBase = null;

/** Where videos are served, when not over the `artwork` scheme (video.rs). */
export function setVideoBase(base) {
  videoBase = base;
}

/** The address of track `id`'s video (video.rs serves it in byte ranges). */
export function videoUrl(id) {
  return videoBase ? `${videoBase}${id}` : tauri.core.convertFileSrc(`video/${id}`, "artwork");
}

export function pictureUrl(slot, version) {
  return `${tauri.core.convertFileSrc(`picture/${slot}`, "artwork")}?v=${version}`;
}

/** URL of an artist, genre or playlist photo (`kind`: "artist", "genre" or "playlist"). */
export function artworkUrl(kind, key) {
  return `${tauri.core.convertFileSrc(`${kind}/${key}`, "artwork")}?v=${version}`;
}
