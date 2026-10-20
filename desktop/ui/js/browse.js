// The Albums, Artists and Genres tabs: a cover grid or a list of rows.
// Clicking an entry calls onOpen(index) with its position in `groups`.

import { coverUrl } from "./api.js";
import { formatCount } from "./format.js";

const NOTE = '<svg class="icon cover-placeholder"><use href="#i-note" /></svg>';

/** A cover image over a note glyph; the glyph shows if there's no image. */
function cover(className, trackId, generation) {
  const box = document.createElement("span");
  box.className = className;
  box.innerHTML = NOTE;
  if (trackId != null) {
    const img = document.createElement("img");
    img.alt = "";
    // Lazy images only load while displayed, so hide it only once it fails.
    img.loading = "lazy";
    img.onerror = () => {
      img.hidden = true;
    };
    img.src = coverUrl(trackId, generation);
    box.prepend(img);
  }
  return box;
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

export function createBrowser(root, { onOpen }) {
  root.addEventListener("click", (e) => {
    const entry = e.target.closest("[data-index]");
    if (entry) onOpen(Number(entry.dataset.index));
  });

  function albumCard(album, index, generation) {
    const card = document.createElement("button");
    card.type = "button";
    card.className = "album-card";
    card.dataset.index = index;
    card.dataset.key = album.key;
    card.append(
      cover("album-cover", album.coverId, generation),
      text("span", "album-title", album.title),
      text("span", "album-artist", album.artist),
    );
    return card;
  }

  function groupRow(kind, group, index, generation) {
    const row = document.createElement("button");
    row.type = "button";
    row.className = "group-row";
    row.dataset.index = index;
    row.dataset.name = group.name;
    const details = document.createElement("span");
    details.className = "group-text";
    const meta =
      kind === "artists"
        ? songsAndAlbums(group.trackIds.length, group.albumCount)
        : formatCount(group.trackIds.length, "song", "songs");
    details.append(text("span", "group-name", group.name), text("span", "group-meta", meta));
    row.append(cover("group-avatar", kind === "artists" ? group.coverId : null, generation), details);
    return row;
  }

  return {
    /** Show `groups` (already filtered) for `kind`: "albums", "artists" or "genres". */
    show(kind, groups, generation, emptyMessage) {
      if (!groups.length) {
        root.replaceChildren(text("p", "browse-empty", emptyMessage));
        return;
      }
      const container = document.createElement("div");
      container.className = kind === "albums" ? "album-grid" : "group-list";
      container.append(
        ...groups.map((group, index) =>
          kind === "albums" ? albumCard(group, index, generation) : groupRow(kind, group, index, generation),
        ),
      );
      root.replaceChildren(container);
    },
  };
}
