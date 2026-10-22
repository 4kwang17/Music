// The edit dialog: title, artist, album and genre for one or several songs.
// Changes are written into the music files by the backend (edit_tracks).
// For one song it also shows the aliases of its names (aliases.js), saved in
// the app's aliases, not the files.

import { applyAliasEdits, songAliasLines } from "./aliases.js";

const LANGUAGES = [
  ["en", "EN", "en", "English"],
  ["kr", "KR", "ko", "Korean"],
  ["jp", "JP", "ja", "Japanese"],
];

const FIELDS = ["title", "artist", "album", "genre"];
const SUGGESTED = ["artist", "album", "genre"];

const songCount = (n) => `${n.toLocaleString()} ${n === 1 ? "song" : "songs"}`;

/** "Saved 3 songs" or "Saved 1 song". */
export function savedMessage(updated) {
  return `Saved ${songCount(updated)}`;
}

/** What the dialog lists when songs couldn't be saved: a summary, then each file and why. */
export function problemLines({ updated, failed }) {
  const summary = updated
    ? `${savedMessage(updated)}. Couldn't save ${failed.length.toLocaleString()}:`
    : failed.length === 1
      ? "Couldn't save the song:"
      : `Couldn't save any of the ${songCount(failed.length)}:`;
  return [summary, ...failed.map(({ file, error }) => `${file}: ${error}`)];
}

/**
 * `aliases.rows()` gives the saved aliases; `aliases.save(rows)` saves every
 * alias and resolves, or rejects with why not.
 */
export function createEditor(root, { toast, suggestions, onSaving, aliases }) {
  const $ = (id) => root.getElementById(id);
  const page = $("app");
  const backdrop = $("edit-dialog");
  const form = $("edit-form");
  const save = $("edit-save");
  const cancel = $("edit-cancel");
  const problem = $("edit-problem");
  const inputs = Object.fromEntries(FIELDS.map((field) => [field, $(`edit-${field}`)]));

  let songs = [];
  let original = {}; // per field: the shared value, or null when the songs differ
  let send = null; // sends an edit of `songs` to the backend; given to open()
  let saving = false;
  let aliasLines = []; // one song's: { name, alias (as opened), inputs, problem, item }

  /** The alias lines as typed, for applyAliasEdits. */
  const aliasEdits = () =>
    aliasLines.map((line) => ({
      name: line.name,
      alias: Object.fromEntries(LANGUAGES.map(([lang]) => [lang, line.inputs[lang].value])),
    }));

  /** Whether an alias line differs from how it opened. */
  const aliasesChanged = () =>
    aliasLines.some((line) => LANGUAGES.some(([lang]) => line.inputs[lang].value.trim() !== (line.alias[lang] ?? "")));

  /** Mark the alias lines' problems; Save waits until there are none. */
  function checkAliases() {
    const { problems } = applyAliasEdits(aliases.rows(), aliasEdits());
    aliasLines.forEach((line, i) => {
      line.problem.textContent = problems[i] ?? "";
      line.problem.hidden = !problems[i];
      line.item.classList.toggle("has-problem", Boolean(problems[i]));
    });
    save.disabled = saving || problems.some(Boolean);
    return problems;
  }

  /** Show `lines` (songAliasLines) under the fields; none for several songs. */
  function showAliases(lines) {
    const box = $("edit-alias-lines");
    aliasLines = lines.map(({ label, name, alias }) => {
      const item = document.createElement("div");
      item.className = "edit-alias-line";
      const what = Object.assign(document.createElement("span"), { className: "edit-alias-label", textContent: label });
      const shown = Object.assign(document.createElement("span"), { className: "edit-alias-name", textContent: name, title: name });
      item.append(what, shown);
      const inputs = {};
      for (const [lang, short, htmlLang, language] of LANGUAGES) {
        const field = Object.assign(document.createElement("label"), { className: "alias-field" });
        const input = Object.assign(document.createElement("input"), {
          className: "genre-input alias-input",
          value: alias[lang] ?? "",
          autocomplete: "off",
          spellcheck: false,
          lang: htmlLang,
        });
        input.setAttribute("aria-label", `${name} in ${language}`);
        input.addEventListener("input", checkAliases);
        field.append(Object.assign(document.createElement("span"), { className: "alias-lang", textContent: short }), input);
        item.append(field);
        inputs[lang] = input;
      }
      const problem = Object.assign(document.createElement("p"), { className: "edit-alias-problem", hidden: true });
      item.append(problem);
      return { name, alias, inputs, problem, item };
    });
    box.replaceChildren(...aliasLines.map((line) => line.item));
    $("edit-aliases").hidden = !aliasLines.length;
    form.classList.toggle("with-aliases", aliasLines.length > 0);
  }

  function close() {
    if (saving) return;
    backdrop.hidden = true;
    page.inert = false;
  }

  /** Show a summary and its details in the dialog. What saved stays saved, so Cancel becomes Close. */
  function showProblem([summary, ...details]) {
    $("edit-problem-summary").textContent = summary;
    $("edit-problem-list").replaceChildren(
      ...details.map((line) => {
        const item = document.createElement("li");
        item.textContent = line;
        return item;
      }),
    );
    problem.hidden = false;
    cancel.textContent = "Close";
  }

  function setSaving(on) {
    saving = on;
    save.textContent = on ? "Saving…" : "Save";
    save.disabled = cancel.disabled = on;
    for (const field of FIELDS) inputs[field].readOnly = on;
    for (const line of aliasLines) for (const [lang] of LANGUAGES) line.inputs[lang].readOnly = on;
    onSaving(on);
  }

  /** Only what the user changed. For several songs a blank field means "leave as is". */
  function changes() {
    const edit = {};
    for (const field of FIELDS) {
      const input = inputs[field];
      if (input.disabled) continue;
      const value = input.value.trim();
      const before = original[field];
      if (songs.length === 1 ? value !== (before ?? "") : value !== "" && value !== before) {
        edit[field] = value;
      }
    }
    return edit;
  }

  form.addEventListener("submit", async (e) => {
    e.preventDefault();
    if (saving) return;
    const edit = changes();
    const aliasChange = aliasesChanged();
    if (!Object.keys(edit).length && !aliasChange) {
      close();
      return;
    }
    if (aliasChange && checkAliases().some(Boolean)) return;
    setSaving(true);
    let report = null;
    let error = null;
    // The aliases first: they can be refused, and then nothing is written.
    if (aliasChange) {
      try {
        await aliases.save(applyAliasEdits(aliases.rows(), aliasEdits()).rows);
        for (const line of aliasLines) line.alias = Object.fromEntries(LANGUAGES.map(([lang]) => [lang, line.inputs[lang].value.trim() || null]));
      } catch (e) {
        error = typeof e === "string" && e ? e : "Couldn't save the aliases";
      }
    }
    if (!error && !Object.keys(edit).length) {
      setSaving(false);
      close();
      toast("Saved the aliases");
      return;
    }
    if (!error) {
      try {
        report = await send(edit);
      } catch (e) {
        error = String(e);
      }
    }
    setSaving(false);
    // On a problem the dialog stays open, so nothing typed is lost.
    if (error) {
      showProblem([error]);
    } else if (report.failed.length) {
      showProblem(problemLines(report));
    } else {
      close();
      toast(savedMessage(report.updated));
    }
  });
  cancel.addEventListener("click", close);
  backdrop.addEventListener("pointerdown", (e) => {
    if (e.target === backdrop) close();
  });
  backdrop.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      e.preventDefault();
      close();
    }
    // Keep the app's shortcuts (Space, arrows…) out of the dialog.
    e.stopPropagation();
  });

  return {
    isOpen: () => !backdrop.hidden,
    /**
     * Open for `tracks` (one or more songs from the library). `saveEdit(edit)`
     * writes an edit of them and resolves to the backend's report.
     */
    open(tracks, saveEdit) {
      if (!tracks.length) return;
      songs = tracks;
      send = saveEdit;
      problem.hidden = true;
      cancel.textContent = "Cancel";
      $("edit-heading").textContent =
        tracks.length === 1 ? "Edit song" : `Edit ${tracks.length.toLocaleString()} songs`;
      const options = suggestions();
      for (const field of FIELDS) {
        const values = new Set(tracks.map((t) => (t[field] ?? "").trim()));
        const shared = values.size === 1 ? [...values][0] : null;
        original[field] = shared;
        const input = inputs[field];
        input.value = shared ?? "";
        input.placeholder = shared === null ? "Several values" : "";
        input.disabled = field === "title" && tracks.length > 1;
        input.readOnly = false;
      }
      for (const field of SUGGESTED) {
        const list = $(`edit-${field}-options`);
        list.replaceChildren(
          ...options[field].map((value) => {
            const option = document.createElement("option");
            option.value = value;
            return option;
          }),
        );
      }
      // One song: the aliases of its names, as tagged
      showAliases(tracks.length === 1 && aliases ? songAliasLines(aliases.rows(), tracks[0]) : []);
      checkAliases();
      backdrop.hidden = false;
      // Nothing behind the dialog can be reached (by Tab, say) while it's open.
      page.inert = true;
      FIELDS.map((field) => inputs[field]).find((input) => !input.disabled).focus();
    },
  };
}
