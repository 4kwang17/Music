// Small modal dialogs built on the markup in index.html.

/** Make a dialog backdrop modal: the page behind is inert while it's open. */
function modal(root, backdrop, onClose) {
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
