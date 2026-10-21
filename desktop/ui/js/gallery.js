// The picture galleries in Settings → Appearance: what the row's tiles show.
// A gallery is { slot, chosen, items: [{ id, cutout, cut, state, error }] }
// (state "ready", "cutting" or "failed").

import { CHARACTERS } from "./appearance.js";

/** The row's name: "Lobby pictures" for Blue Archive, "Pictures of <character>" for Konosuba. */
export function galleryLabel(slot) {
  const name = CHARACTERS.find((c) => c.id === slot)?.name;
  return name ? `Pictures of ${name}` : "Lobby pictures";
}

const NO_CHARACTER = "No character found in this picture";

/** What the tile of `item` says under its picture. */
function statusOf(item) {
  if (item.state === "cutting") return "Cutting out…";
  if (item.state !== "failed") return "";
  return item.error === NO_CHARACTER ? NO_CHARACTER : `Couldn't cut this out: ${item.error}`;
}

/**
 * One tile per picture of `gallery`, in order: its address (`urlOf(item)`),
 * whether it's the shown one, where its cut stands, whether ✂ applies (only
 * to pictures that were cut out) and what it's called and says.
 */
export function galleryTiles(gallery, urlOf) {
  return (gallery?.items ?? []).map((item, i) => ({
    id: item.id,
    url: urlOf(item),
    chosen: item.id === gallery.chosen,
    cutState: item.state,
    canToggle: item.cut && item.state === "ready",
    cutout: item.cutout,
    label: `Picture ${i + 1}`,
    status: statusOf(item),
  }));
}

/**
 * Whether `incoming` (a command's answer or a `picture-changed` event) is at
 * least as new as `current`: the two can arrive out of order.
 */
export function isNewer(current, incoming) {
  return !current || (incoming.revision ?? 0) >= (current.revision ?? 0);
}

/** The picture shown after removing `removedId` from `items` while `chosen` was shown. */
export function nextChosen(items, removedId, chosen) {
  if (removedId !== chosen) return chosen;
  const at = items.findIndex((item) => item.id === removedId);
  return items[at + 1]?.id ?? items[at - 1]?.id ?? null;
}
