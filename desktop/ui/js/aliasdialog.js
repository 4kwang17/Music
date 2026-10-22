// Edit aliases…: every alias as a row of EN / KR / JP names. Nothing changes
// until Save; problems show on their row and keep Save disabled. Opened from
// Settings, or from a right-click's Aliases… at that name's row.

import { dialogProblems, findName, rowMatches, scriptColumn } from "./aliases.js";
import { modal } from "./dialogs.js";

const COLUMNS = [
  ["en", "EN", "en"],
  ["kr", "KR", "ko"],
  ["jp", "JP", "ja"],
];

function el(tag, className, text) {
  return Object.assign(document.createElement(tag), { className, textContent: text ?? "" });
}

/**
 * `save(rows)` saves every alias and resolves, or rejects with why not;
 * `suggestions()` gives names from the library (as tagged) for the fields.
 */
export function createAliasDialog(root, { save, suggestions }) {
  const $ = (id) => root.getElementById(id);
  const list = $("alias-rows");
  const search = $("alias-search");
  const status = $("alias-status");
  const saveButton = $("alias-save");
  const dialog = modal(root, $("alias-dialog"));
  let rows = []; // { item, inputs: { en, kr, jp }, problem, fresh }, in the order shown (fresh: added now)

  const valueOf = (r) => Object.fromEntries(COLUMNS.map(([lang]) => [lang, r.inputs[lang].value]));

  /** Mark each row's problem; Save waits until there are none. */
  function check() {
    const problems = dialogProblems(rows.map((r) => ({ alias: valueOf(r), fresh: r.fresh })));
    rows.forEach((r, i) => {
      const problem = problems[i];
      r.problem.textContent = problem ?? "";
      r.problem.hidden = !problem;
      r.item.classList.toggle("has-problem", Boolean(problem));
    });
    saveButton.disabled = problems.some(Boolean);
    status.textContent = "";
  }

  function filter() {
    for (const r of rows) r.item.hidden = !rowMatches(valueOf(r), search.value);
  }

  function makeRow(alias, fresh = false) {
    const item = el("li", "alias-row");
    const inputs = {};
    for (const [lang, label, htmlLang] of COLUMNS) {
      const field = el("label", "alias-field");
      const input = Object.assign(document.createElement("input"), {
        className: "genre-input alias-input",
        value: alias[lang] ?? "",
        autocomplete: "off",
        spellcheck: false,
        lang: htmlLang,
      });
      input.setAttribute("list", "alias-names");
      input.setAttribute("aria-label", `${label} name`);
      input.addEventListener("input", check);
      field.append(el("span", "alias-lang", label), input);
      item.append(field);
      inputs[lang] = input;
    }
    const remove = el("button", "alias-remove", "×");
    remove.type = "button";
    remove.setAttribute("aria-label", "Delete alias");
    remove.title = "Delete alias";
    const problem = el("p", "alias-problem");
    problem.hidden = true;
    item.append(remove, problem);
    const r = { item, inputs, problem, fresh };
    remove.addEventListener("click", () => {
      const at = rows.indexOf(r);
      rows.splice(at, 1);
      item.remove();
      check();
      (rows[at] ?? rows[at - 1])?.inputs.en.focus();
    });
    return r;
  }

  /** A new row on top, `alias` in it, the focus in `focus`'s field. */
  function addRow(alias = {}, focus = "en") {
    search.value = "";
    filter();
    const r = makeRow(alias, true);
    rows.unshift(r);
    list.prepend(r.item);
    list.scrollTop = 0;
    check();
    r.inputs[focus].focus();
  }

  search.addEventListener("input", filter);
  $("alias-add").addEventListener("click", () => addRow());
  $("alias-cancel").addEventListener("click", dialog.close);
  saveButton.addEventListener("click", async () => {
    const values = rows.map(valueOf).filter((alias) => Object.values(alias).some((name) => name.trim()));
    saveButton.disabled = true;
    status.textContent = "Saving…";
    try {
      await save(values);
      dialog.close();
    } catch (e) {
      status.textContent = typeof e === "string" && e ? e : "Couldn't save the aliases";
      saveButton.disabled = false;
    }
  });

  return {
    isOpen: dialog.isOpen,
    /** Open with `aliases` (the saved rows); with `focusName`, at its row, or a new row holding it. */
    open(aliases, focusName = null) {
      const names = [...new Set(suggestions().filter(Boolean))].sort();
      $("alias-names").replaceChildren(...names.map((name) => Object.assign(document.createElement("option"), { value: name })));
      rows = aliases.map((alias) => makeRow(alias));
      list.replaceChildren(...rows.map((r) => r.item));
      search.value = "";
      check();
      filter();
      dialog.show(search);
      if (!focusName) return;
      const at = findName(aliases, focusName);
      if (at) {
        const r = rows[at.row];
        r.item.scrollIntoView({ block: "nearest" });
        r.inputs[at.lang].focus();
      } else {
        const column = scriptColumn(focusName);
        addRow({ [column]: focusName }, COLUMNS.find(([lang]) => lang !== column)[0]);
      }
    },
  };
}
