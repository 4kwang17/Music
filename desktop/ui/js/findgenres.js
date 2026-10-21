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
 * `newRun()` resolves to the backend's id for a new run of lookups (earlier
 * runs' lookups stop); `find(query, run)` resolves to `{ genre, source,
 * matched }` or null (not found), and rejects when the stores couldn't be
 * reached; `save(edits)` writes `[{ genre, trackIds }]`.
 */
export function createFindGenres(root, { newRun, find, save }) {
  const $ = (id) => root.getElementById(id);
  const status = $("genres-status");
  const list = $("genres-rows");
  const saveButton = $("genres-save");
  // Each opening is a run; answers from an earlier run are dropped.
  let run = 0;
  let rows = [];
  const dialog = modal(root, $("find-genres-dialog"), () => {
    run++;
    // The lookup on its way stops asking stores.
    newRun().catch(() => {});
  });

  const kept = () => rows.filter((r) => r.tick.checked && r.input.value.trim());

  function update() {
    const songs = kept().reduce((n, r) => n + r.lookup.trackIds.length, 0);
    saveButton.textContent = `Save genres to ${formatCount(songs, "song", "songs")}`;
    saveButton.disabled = songs === 0;
  }

  /** Status text; only the first, the last and trouble are announced, not every step. */
  function say(text, announce) {
    status.setAttribute("aria-live", announce ? "polite" : "off");
    status.textContent = text;
  }

  function row(lookup, i) {
    const item = document.createElement("li");
    item.className = "genre-row";
    const tick = Object.assign(document.createElement("input"), { type: "checkbox", id: `genre-tick-${i}` });
    // The album and its artist name the tick box, and clicking them toggles it.
    const songs = formatCount(lookup.trackIds.length, "song", "songs");
    const label = Object.assign(document.createElement("label"), { className: "genre-label", htmlFor: tick.id });
    label.append(span("genre-name", lookup.label), span("genre-meta", [lookup.artist, songs].filter(Boolean).join(" · ")));
    const input = Object.assign(document.createElement("input"), {
      className: "genre-input",
      autocomplete: "off",
      spellcheck: false,
    });
    input.setAttribute("aria-label", `Genre for ${lookup.label}${lookup.artist ? ` by ${lookup.artist}` : ""}`);
    const source = Object.assign(span("genre-source", "Looking up…"), { id: `genre-source-${i}` });
    // What the suggestion matched is read with the field.
    input.setAttribute("aria-describedby", source.id);
    item.append(tick, label, input, source);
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
    let backendRun;
    try {
      backendRun = await newRun();
    } catch {
      backendRun = 0;
    }
    let found = 0;
    let failed = 0;
    for (const [i, r] of rows.entries()) {
      if (ticket !== run) return;
      const unreachable = i > 0 && failed === i;
      say(unreachable ? UNREACHABLE : `Looking up ${i + 1} of ${rows.length}…`, i === 0 || unreachable);
      let answer;
      try {
        answer = await find(r.lookup.query, backendRun);
      } catch {
        answer = undefined;
      }
      if (ticket !== run) return;
      if (answer === undefined) failed++;
      else if (answer) found++;
      show(r, answer);
    }
    if (rows.length) say(failed === rows.length ? UNREACHABLE : `Found genres for ${found} of ${rows.length}`, true);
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
      say("", false);
      update();
      dialog.show(rows[0]?.tick ?? $("genres-cancel"));
      lookUp(ticket);
    },
  };
}
