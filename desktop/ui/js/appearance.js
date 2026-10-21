// The appearance: color mode, accent and look. The looks' stylesheets are all
// linked in index.html, switched off with media="not all" except the chosen
// one; the accent is data-accent on <html> (looks/accents.css). js/boot.js
// applies the stored copy before the first paint, the same way as here.

export const COLOR_MODES = [
  { id: "system", name: "Match Windows" },
  { id: "light", name: "Light" },
  { id: "dark", name: "Dark" },
];

export const ACCENTS = [
  { id: "own", name: "Look's own" },
  { id: "rose", name: "Rose" },
  { id: "red", name: "Red" },
  { id: "orange", name: "Orange" },
  { id: "amber", name: "Amber" },
  { id: "lime", name: "Lime" },
  { id: "green", name: "Green" },
  { id: "teal", name: "Teal" },
  { id: "sky", name: "Sky" },
  { id: "blue", name: "Blue" },
  { id: "violet", name: "Violet" },
];

export const LOOKS = [
  { id: "glass", name: "Glass" },
  { id: "studio", name: "Studio" },
  { id: "vinyl", name: "Vinyl" },
  { id: "neon", name: "Neon" },
  { id: "future", name: "Future" },
  { id: "dj", name: "DJ" },
  { id: "material", name: "Material Grey" },
  { id: "konosuba", name: "Konosuba" },
  { id: "bluearchive", name: "Blue Archive" },
];

/** Konosuba's characters (<html data-character>). */
export const CHARACTERS = [
  { id: "megumin", name: "Megumin" },
  { id: "aqua", name: "Aqua" },
  { id: "darkness", name: "Darkness" },
];

export const DEFAULT_APPEARANCE = Object.freeze({
  colorMode: "system",
  accent: "own",
  look: "material",
  character: "megumin",
});

const STORAGE_KEY = "music-player.appearance";

const known = (list, id, fallback) => (list.some((item) => item.id === id) ? id : fallback);

/** `value` with every field this version knows; anything else gets its default. */
export function normalizeAppearance(value) {
  return {
    colorMode: known(COLOR_MODES, value?.colorMode, DEFAULT_APPEARANCE.colorMode),
    accent: known(ACCENTS, value?.accent, DEFAULT_APPEARANCE.accent),
    // Japanese Anime became Konosuba; Dusk was removed, so it falls to Material Grey.
    look: known(LOOKS, value?.look === "anime" ? "konosuba" : value?.look, DEFAULT_APPEARANCE.look),
    character: known(CHARACTERS, value?.character, DEFAULT_APPEARANCE.character),
  };
}

/**
 * The picture slot a look shows (the person's own picture): Blue Archive's
 * lobby image, Konosuba's chosen character, or none (null).
 */
export function pictureSlot(look, character) {
  if (look === "bluearchive") return "bluearchive";
  if (look === "konosuba") return character;
  return null;
}

/** The window's storage, or null where even reaching it throws (blocked). */
export function windowStorage() {
  try {
    return window.localStorage;
  } catch {
    return null;
  }
}

/** The appearance last used in this window, or the defaults. */
export function readCachedAppearance(storage) {
  try {
    return normalizeAppearance(JSON.parse(storage.getItem(STORAGE_KEY)));
  } catch {
    return { ...DEFAULT_APPEARANCE };
  }
}

/** Remember `appearance` for the next start's first paint. Storage may be unavailable. */
export function cacheAppearance(storage, appearance) {
  try {
    storage.setItem(STORAGE_KEY, JSON.stringify(normalizeAppearance(appearance)));
  } catch {
    // Without storage the next start shows Material Grey until the settings arrive.
  }
}

/**
 * Switch on the look and accent of `appearance`. Resolves to false, changing
 * nothing, when the look's stylesheet didn't load; then, if the look that's on
 * didn't load either (a stale copy at start), Material Grey goes on.
 */
export async function applyAppearance(doc, appearance) {
  const { look, accent, character } = normalizeAppearance(appearance);
  const links = [...doc.querySelectorAll("link[data-look]")];
  const chosen = links.find((link) => link.dataset.look === look);
  const switchTo = (on) => {
    for (const link of links) link.media = link === on ? "all" : "not all";
  };
  if (!(await arrived(chosen))) {
    const on = links.find((link) => link.media === "all");
    if (!(await arrived(on))) switchTo(links.find((link) => link.dataset.look === "material"));
    return false;
  }
  switchTo(chosen);
  doc.documentElement.dataset.accent = accent;
  // Konosuba's colors and effects follow the character.
  if (look === "konosuba") doc.documentElement.dataset.character = character;
  else delete doc.documentElement.dataset.character;
  return true;
}

const hasRules = (link) => {
  try {
    return Boolean(link.sheet?.cssRules.length);
  } catch {
    return false;
  }
};

/**
 * Whether a look's stylesheet arrived. Looks that are off load in the
 * background, so wait for it; a missing file still gets an empty sheet.
 */
function arrived(link) {
  if (!link) return Promise.resolve(false);
  if (hasRules(link)) return Promise.resolve(true);
  return new Promise((resolve) => {
    const done = () => resolve(hasRules(link));
    link.addEventListener("load", done, { once: true });
    link.addEventListener("error", done, { once: true });
    // A sheet that loaded before the listeners were added: decide now-ish.
    setTimeout(done, 3000);
  });
}
