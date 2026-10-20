// The Albums, Artists, Genres and Playlists tabs: cards or a list of rows.
// Clicking an entry calls onOpen(index) with its position in `groups`;
// right-clicking one calls onMenu(index, x, y).

import { artworkUrl, coverUrl } from "./api.js";
import { formatCount, formatDuration } from "./format.js";
import { NO_GENRE, cueOf } from "./groups.js";
import { pictureOf } from "./pictures.js";

const NOTE = '<svg class="icon cover-placeholder"><use href="#i-note" /></svg>';
/** Whose photo a tab's pictures show, for artworkUrl. */
const PHOTO_KIND = { artists: "artist", genres: "genre", playlists: "playlist" };

function image(src) {
  const img = document.createElement("img");
  img.alt = "";
  // Lazy images only load while displayed, so hide one only once it fails.
  img.loading = "lazy";
  img.onerror = () => {
    img.hidden = true;
  };
  img.src = src;
  return img;
}

/**
 * A picture for a group of `kind`, from pictureOf (`pic`): its own photo, a
 * 2×2 mosaic of four covers, one cover, or the note symbol.
 */
export function picture(className, kind, pic, generation) {
  const box = document.createElement("span");
  box.className = `${className} picture${pic.round ? " round" : ""}`;
  box.innerHTML = NOTE;
  if (pic.photo != null) {
    box.prepend(image(artworkUrl(PHOTO_KIND[kind], pic.photo)));
  } else if (pic.covers.length === 4) {
    box.classList.add("mosaic");
    box.prepend(...pic.covers.map((id) => mosaicTile(coverUrl(id, generation))));
  } else if (pic.covers.length) {
    box.prepend(image(coverUrl(pic.covers[0], generation)));
  }
  return box;
}

/** A mosaic's cover; one that fails becomes a plain tile, so the grid keeps four squares. */
function mosaicTile(src) {
  const img = image(src);
  img.onerror = () => {
    const tile = document.createElement("span");
    tile.className = "mosaic-gap";
    tile.innerHTML = '<svg class="icon"><use href="#i-note" /></svg>';
    img.replaceWith(tile);
  };
  return img;
}

function text(tag, className, content) {
  const el = document.createElement(tag);
  el.className = className;
  el.textContent = content;
  return el;
}

export function songsAndAlbums(songs, albums) {
  const parts = [formatCount(songs, "song", "songs")];
  if (albums) parts.push(formatCount(albums, "album", "albums"));
  return parts.join(", ");
}

const titleOf = (kind, group) => (kind === "albums" ? group.title : group.name);

/** The line under a group's name: who, how many songs, how long. */
function details(kind, group, view) {
  const songs = formatCount(group.songCount ?? group.trackIds.length, "song", "songs");
  if (kind === "albums") return view === "list" ? `${group.artist}, ${songs}` : group.artist;
  if (kind === "artists") return songsAndAlbums(group.trackIds.length, group.albumCount);
  if (kind === "playlists") return `${songs}, ${formatDuration(group.durationMs)}`;
  return songs;
}

export function createBrowser(root, { onOpen, onMenu }) {
  root.addEventListener("click", (e) => {
    const entry = e.target.closest("[data-index]");
    if (entry) onOpen(Number(entry.dataset.index));
  });
  root.addEventListener("contextmenu", (e) => {
    const entry = e.target.closest("[data-index]");
    if (!entry) return;
    e.preventDefault();
    onMenu(Number(entry.dataset.index), e.clientX, e.clientY);
  });

  /** A card or row button for `group`, at `index` in the list shown. */
  function entry(kind, group, index, { generation, view, photos }) {
    const pic = pictureOf(kind, group, photos);
    const el = document.createElement("button");
    el.type = "button";
    el.dataset.index = index;
    if (kind === "albums") el.dataset.key = group.key;
    else el.dataset.name = group.name;
    if (kind === "genres" && group.name !== NO_GENRE) el.dataset.cue = cueOf(group.name);
    const round = pic.round ? " round" : "";
    if (view === "list") {
      el.className = `group-row${round}`;
      const words = document.createElement("span");
      words.className = "group-text";
      words.append(
        text("span", "group-name", titleOf(kind, group)),
        text("span", "group-meta", details(kind, group, view)),
      );
      el.append(picture("group-avatar", kind, pic, generation), words);
    } else {
      el.className = `card${round} ${kind.slice(0, -1)}-card`;
      el.append(
        picture("card-picture", kind, pic, generation),
        text("span", "card-title", titleOf(kind, group)),
        text("span", "card-meta", details(kind, group, view)),
      );
    }
    return el;
  }

  return {
    /**
     * Show `groups` (already filtered) of `kind`: "albums", "artists", "genres"
     * or "playlists", as cards or a list (`view`).
     */
    show(kind, groups, { generation, view, photos, empty }) {
      if (!groups.length) {
        root.replaceChildren(text("p", "browse-empty", empty));
        return;
      }
      const container = document.createElement("div");
      container.className = view === "list" ? "group-list" : "card-grid";
      const context = { generation, view, photos };
      container.append(...groups.map((group, index) => entry(kind, group, index, context)));
      root.replaceChildren(container);
    },
  };
}
