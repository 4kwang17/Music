// The edit dialog: title, artist, album and genre for one or several songs.
// Changes are written into the music files by the backend (edit_tracks).

const FIELDS = ["title", "artist", "album", "genre"];
const SUGGESTED = ["artist", "album", "genre"];

/** "Saved 3 songs" or "Saved 2 songs, 1 failed: a.mp3: Couldn't save tags: …". */
export function resultMessage({ updated, failed }) {
  const saved = `Saved ${updated.toLocaleString()} ${updated === 1 ? "song" : "songs"}`;
  if (!failed.length) return saved;
  const [first] = failed;
  return `${saved}, ${failed.length.toLocaleString()} failed: ${first.file}: ${first.error}`;
}

export function createEditor(root, { run, toast, suggestions, onSaving }) {
  const $ = (id) => root.getElementById(id);
  const backdrop = $("edit-dialog");
  const form = $("edit-form");
  const save = $("edit-save");
  const cancel = $("edit-cancel");
  const inputs = Object.fromEntries(FIELDS.map((field) => [field, $(`edit-${field}`)]));

  let songs = [];
  let original = {}; // per field: the shared value, or null when the songs differ
  let saving = false;

  function close() {
    if (saving) return;
    backdrop.hidden = true;
  }

  function setSaving(on) {
    saving = on;
    save.textContent = on ? "Saving…" : "Save";
    save.disabled = cancel.disabled = on;
    for (const field of FIELDS) inputs[field].readOnly = on;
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
    if (!Object.keys(edit).length) {
      close();
      return;
    }
    setSaving(true);
    const report = await run("edit_tracks", { trackIds: songs.map((t) => t.id), edit });
    setSaving(false);
    // A failed command already showed its error; keep the dialog so nothing is lost.
    if (report === undefined) return;
    close();
    toast(resultMessage(report));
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
    /** Open for `tracks` (one or more songs from the library). */
    open(tracks) {
      if (!tracks.length) return;
      songs = tracks;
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
      backdrop.hidden = false;
      FIELDS.map((field) => inputs[field]).find((input) => !input.disabled).focus();
    },
  };
}
