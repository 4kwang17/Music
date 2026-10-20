// Small modal dialogs built on the markup in index.html.

/** Make a dialog backdrop modal: the page behind is inert while it's open. */
export function modal(root, backdrop, onClose) {
  const page = root.getElementById("app");
  let returnFocus = null;
  function close() {
    if (backdrop.hidden) return;
    backdrop.hidden = true;
    page.inert = false;
    returnFocus?.focus?.();
    onClose?.();
  }
  backdrop.addEventListener("pointerdown", (e) => {
    if (e.target === backdrop) close();
  });
  // Esc closes the dialog wherever the focus is (Tab can move it to the page).
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !backdrop.hidden) {
      e.preventDefault();
      close();
    }
  });
  // Keep the app's shortcuts (Space, arrows…) out of the dialog.
  backdrop.addEventListener("keydown", (e) => {
    if (e.key !== "Escape") e.stopPropagation();
  });
  return {
    show(focus) {
      returnFocus = document.activeElement;
      backdrop.hidden = false;
      page.inert = true;
      focus.focus();
    },
    close,
    isOpen: () => !backdrop.hidden,
  };
}

/** What couldn't be done: a title, a summary and one line per problem. */
export function createReportDialog(root) {
  const $ = (id) => root.getElementById(id);
  const dialog = modal(root, $("report-dialog"));
  $("report-close").addEventListener("click", dialog.close);
  return {
    isOpen: dialog.isOpen,
    /** `lines`: a summary, then one line per problem. */
    open(title, [summary, ...details]) {
      $("report-title").textContent = title;
      $("report-summary").textContent = summary;
      $("report-list").replaceChildren(
        ...details.map((line) => {
          const item = document.createElement("li");
          item.textContent = line;
          return item;
        }),
      );
      dialog.show($("report-close"));
    },
  };
}

/**
 * Asks for a playlist's name. `check(name, renaming)` resolves to the name to
 * use, or rejects with why it can't be used; the reason shows as you type.
 */
export function createNameDialog(root, { check }) {
  const $ = (id) => root.getElementById(id);
  const input = $("name-input");
  const problem = $("name-problem");
  const save = $("name-save");
  let resolve = null;
  let renaming = null;
  let timer = 0;
  let accepted = null; // the checked name, when it can be used

  const finish = (value) => {
    const done = resolve;
    resolve = null;
    done?.(value);
  };
  const dialog = modal(root, $("name-dialog"), () => finish(null));

  async function validate() {
    const typed = input.value;
    try {
      const name = await check(typed, renaming);
      if (input.value !== typed) return; // typed on meanwhile
      accepted = name;
      problem.textContent = "";
    } catch (error) {
      if (input.value !== typed) return;
      accepted = null;
      problem.textContent = String(error);
    }
    save.disabled = accepted == null;
  }

  input.addEventListener("input", () => {
    accepted = null;
    save.disabled = true;
    clearTimeout(timer);
    timer = setTimeout(validate, 150);
  });
  async function submit() {
    clearTimeout(timer);
    await validate();
    if (accepted == null) return;
    finish(accepted);
    dialog.close();
  }
  $("name-form").addEventListener("submit", (e) => {
    e.preventDefault();
    submit();
  });
  // Enter saves even while the name is still being checked (Save is off until
  // then, which would swallow it); submit waits for the check.
  input.addEventListener("keydown", (e) => {
    // The Enter that confirms a Japanese or Chinese conversion (IME) only ends it.
    if (e.key !== "Enter" || e.isComposing || e.keyCode === 229) return;
    e.preventDefault();
    submit();
  });
  $("name-cancel").addEventListener("click", dialog.close);

  return {
    isOpen: dialog.isOpen,
    /** Ask for a name. Resolves to it, or to null when cancelled. */
    open({ title, action, value = "", renaming: current = null }) {
      $("name-title").textContent = title;
      save.textContent = action;
      input.value = value;
      renaming = current;
      accepted = null;
      problem.textContent = "";
      save.disabled = true;
      dialog.show(input);
      input.select();
      if (value) validate();
      return new Promise((done) => {
        resolve = done;
      });
    },
  };
}

/** Asks before something that can't be undone. */
export function createConfirmDialog(root) {
  const $ = (id) => root.getElementById(id);
  let resolve = null;
  const finish = (value) => {
    const done = resolve;
    resolve = null;
    done?.(value);
  };
  const dialog = modal(root, $("confirm-dialog"), () => finish(false));
  $("confirm-ok").addEventListener("click", () => {
    finish(true);
    dialog.close();
  });
  $("confirm-cancel").addEventListener("click", dialog.close);
  return {
    isOpen: dialog.isOpen,
    /** Resolves to true when `action` (the button's label) is chosen. */
    open({ text, action }) {
      $("confirm-text").textContent = text;
      $("confirm-ok").textContent = action;
      dialog.show($("confirm-cancel"));
      return new Promise((done) => {
        resolve = done;
      });
    },
  };
}
