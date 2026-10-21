// Find genres…: look genres up for the songs without one, an album at a
// time, and save the ones the person keeps.

import { modal } from "./dialogs.js";
import { formatCount } from "./format.js";
import { genreEdits } from "./genres.js";

const UNREACHABLE = "Couldn't reach Apple or Deezer";

function span(className, text) {
  return Object.assign(document.createElement("span"), { className, textContent: text });
}

/**
 * `find(query)` resolves to `{ genre, source, matched }` or null (not found),
 * and rejects when the stores couldn't be reached; `save(edits)` writes
 * `[{ genre, trackIds }]`.
 */
export function createFindGenres(root, { find, save }) {
  const $ = (id) => root.getElementById(id);
  const status = $("genres-status");
  const list = $("genres-rows");
  const saveButton = $("genres-save");
  // Each opening is a run; answers from an earlier run are dropped.
  let run = 0;
  let rows = [];
  const dialog = modal(root, $("find-genres-dialog"), () => run++);

  const kept = () => rows.filter((r) => r.tick.checked && r.input.value.trim());

  function update() {
    const songs = kept().reduce((n, r) => n + r.lookup.trackIds.length, 0);
    saveButton.textContent = `Save genres to ${formatCount(songs, "song", "songs")}`;
    saveButton.disabled = songs === 0;
  }

  function row(lookup) {
    const item = document.createElement("li");
    item.className = "genre-row";
    const tick = Object.assign(document.createElement("input"), { type: "checkbox" });
    tick.setAttribute("aria-label", lookup.label);
    const input = Object.assign(document.createElement("input"), {
      className: "genre-input",
      autocomplete: "off",
      spellcheck: false,
    });
    input.setAttribute("aria-label", `Genre for ${lookup.label}`);
    const songs = formatCount(lookup.trackIds.length, "song", "songs");
    const source = span("genre-source", "Looking up…");
    item.append(
      tick,
      span("genre-name", lookup.label),
      span("genre-meta", [lookup.artist, songs].filter(Boolean).join(" · ")),
      input,
      source,
    );
    tick.addEventListener("change", update);
    // Typing a genre keeps the row; clearing it leaves the row out.
    input.addEventListener("input", () => {
      tick.checked = Boolean(input.value.trim());
      update();
    });
    return { lookup, item, tick, input, source };
  }

  function show(r, answer) {
    if (answer === undefined) {
      r.source.textContent = "Couldn't look this up";
    } else if (answer === null) {
      r.source.textContent = "Not found";
    } else {
      // Something typed while the lookup ran stays.
      if (!r.input.value.trim()) {
        r.input.value = answer.genre;
        r.tick.checked = true;
      }
      r.source.textContent = `${answer.source}: ${answer.matched}`;
      r.source.title = r.source.textContent;
    }
    update();
  }

  /** Look the rows up one by one, while run `ticket` lasts. */
  async function lookUp(ticket) {
    let found = 0;
    let failed = 0;
    for (const [i, r] of rows.entries()) {
      status.textContent = i > 0 && failed === i ? UNREACHABLE : `Looking up ${i + 1} of ${rows.length}…`;
      let answer;
      try {
        answer = await find(r.lookup.query);
      } catch {
        answer = undefined;
      }
      if (ticket !== run) return;
      if (answer === undefined) failed++;
      else if (answer) found++;
      show(r, answer);
    }
    status.textContent = failed === rows.length ? UNREACHABLE : `Found genres for ${found} of ${rows.length}`;
  }

  $("genres-cancel").addEventListener("click", dialog.close);
  saveButton.addEventListener("click", () => {
    const edits = genreEdits(
      rows.map((r) => ({ ticked: r.tick.checked, genre: r.input.value, trackIds: r.lookup.trackIds })),
    );
    dialog.close();
    save(edits);
  });

  return {
    isOpen: dialog.isOpen,
    /** Show `lookups` (from `genreLookups`) and start looking them up. */
    open(lookups) {
      const ticket = ++run;
      rows = lookups.map(row);
      list.replaceChildren(...rows.map((r) => r.item));
      status.textContent = "";
      update();
      dialog.show(rows[0]?.tick ?? $("genres-cancel"));
      lookUp(ticket);
    },
  };
}
