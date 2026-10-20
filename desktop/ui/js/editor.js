// The edit dialog: title, artist, album and genre for one or several songs.
// Changes are written into the music files by the backend (edit_tracks).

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

export function createEditor(root, { toast, suggestions, onSaving }) {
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
    let report = null;
    let error = null;
    try {
      report = await send(edit);
    } catch (e) {
      error = String(e);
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
      backdrop.hidden = false;
      // Nothing behind the dialog can be reached (by Tab, say) while it's open.
      page.inert = true;
      FIELDS.map((field) => inputs[field]).find((input) => !input.disabled).focus();
    },
  };
}
