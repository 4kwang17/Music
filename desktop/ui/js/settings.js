// The Settings dialog: whether each grouped tab shows cards or a list.

const TABS = ["albums", "artists", "genres", "playlists"];

export function createSettings(root, { onChange }) {
  const $ = (id) => root.getElementById(id);
  const page = $("app");
  const backdrop = $("settings-dialog");

  function close() {
    backdrop.hidden = true;
    page.inert = false;
    $("settings-button").focus();
  }

  backdrop.addEventListener("change", (e) => {
    const input = e.target.closest("input[type=radio]");
    if (input) onChange(input.name.replace("view-", ""), input.value);
  });
  $("settings-close").addEventListener("click", close);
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
    isOpen: () => !backdrop.hidden,
    /** Open showing `views`: "cards" or "list" for each tab. */
    open(views) {
      for (const tab of TABS) {
        for (const input of backdrop.querySelectorAll(`input[name=view-${tab}]`)) {
          input.checked = input.value === views[tab];
        }
      }
      backdrop.hidden = false;
      // Nothing behind the dialog can be reached (by Tab, say) while it's open.
      page.inert = true;
      backdrop.querySelector("input:checked")?.focus();
    },
  };
}
