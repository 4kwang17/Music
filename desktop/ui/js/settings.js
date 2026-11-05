// The Settings dialog: the appearance (color mode, accent, look) and whether
// each grouped tab shows cards or a list. Choices apply as they're made.

import { ACCENTS, LOOKS } from "./appearance.js";
import { formatCount } from "./format.js";

const TABS = ["albums", "artists", "genres", "playlists"];

function radio(name, value) {
  const input = document.createElement("input");
  input.type = "radio";
  input.name = name;
  input.value = value;
  return input;
}

/** The accent swatches and look tiles, from the lists in appearance.js. */
function buildChoices(root) {
  root.getElementById("swatches").replaceChildren(
    ...ACCENTS.map(({ id, name }) => {
      const label = document.createElement("label");
      label.className = "swatch";
      label.title = name;
      const input = radio("accent", id);
      input.setAttribute("aria-label", name);
      const color = document.createElement("span");
      color.className = "swatch-color";
      color.dataset.swatch = id;
      label.append(input, color);
      return label;
    }),
  );
  root.getElementById("look-tiles").replaceChildren(
    ...LOOKS.map(({ id, name }) => {
      const label = document.createElement("label");
      label.className = "look-tile";
      const preview = document.createElement("span");
      preview.className = "look-preview";
      preview.dataset.preview = id;
      preview.setAttribute("aria-hidden", "true");
      preview.innerHTML = '<span class="lp-panel"></span><span class="lp-title"></span>'
        + '<span class="lp-line"></span><span class="lp-play"></span><span class="lp-horizon"></span>';
      const caption = document.createElement("span");
      caption.className = "look-name";
      caption.textContent = name;
      label.append(radio("look", id), preview, caption);
      return label;
    }),
  );
  if (navigator.platform.startsWith("Mac")) root.getElementById("match-system").textContent = "Match system";
}

export function createSettings(
  root,
  {
    onChange,
    onAppearance,
    onLossless,
    onLyricsOnline,
    onLyricsNetease,
    onLyricsFiles,
    onLookAgain,
    onFindGenres,
    onLanguage,
    onEditAliases,
  },
) {
  const $ = (id) => root.getElementById(id);
  const page = $("app");
  const backdrop = $("settings-dialog");
  buildChoices(root);

  const checked = (name) => backdrop.querySelector(`input[name="${name}"]:checked`)?.value;

  function close() {
    backdrop.hidden = true;
    page.inert = false;
    $("settings-button").focus();
  }

  backdrop.addEventListener("change", (e) => {
    if (e.target.id === "lossless") {
      onLossless(e.target.checked);
      return;
    }
    if (e.target.id === "language") {
      onLanguage(e.target.value);
      return;
    }
    if (e.target.id === "lyrics-online") {
      onLyricsOnline(e.target.checked);
      $("lyrics-look-again").disabled = !e.target.checked;
      $("lyrics-netease").disabled = !e.target.checked;
      return;
    }
    if (e.target.id === "lyrics-netease") {
      onLyricsNetease(e.target.checked);
      return;
    }
    if (e.target.id === "lyrics-files") {
      onLyricsFiles(e.target.checked);
      return;
    }
    const input = e.target.closest("input[type=radio]");
    if (!input) return;
    if (input.name.startsWith("view-")) {
      onChange(input.name.replace("view-", ""), input.value);
    } else {
      onAppearance({
        colorMode: checked("color-mode"),
        accent: checked("accent"),
        look: checked("look"),
        character: checked("character"),
      });
    }
  });
  $("settings-close").addEventListener("click", close);
  $("find-genres").addEventListener("click", () => {
    close();
    onFindGenres();
  });
  $("edit-aliases").addEventListener("click", () => {
    close();
    onEditAliases();
  });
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

  $("lyrics-look-again").addEventListener("click", () => onLookAgain());

  /** "Saved lyrics for 386 songs", with " · Couldn't save 3" when some failed. */
  function showLyricsFiles(saved, failed) {
    const count = (n) => n.toLocaleString("en-US");
    let text = saved || failed ? `Saved lyrics for ${count(saved)} ${saved === 1 ? "song" : "songs"}` : "";
    if (failed) text += ` · Couldn't save ${count(failed)}`;
    $("lyrics-files-count").textContent = text;
  }

  /** What Look again started: `count` songs (null: it failed; the toast says so). */
  function showLookAgain(count) {
    let text = "";
    if (count === 0) text = "No songs without lyrics";
    else if (count != null) text = `Looking again for ${formatCount(count, "song", "songs")}`;
    $("lyrics-look-again-status").textContent = text;
  }

  /** "Lyrics checked for 812 of 5,031 songs", or for all of them. */
  function showLyricsProgress(checked, total) {
    const count = (n) => n.toLocaleString("en-US");
    let text = `Lyrics checked for ${count(checked)} of ${count(total)} songs`;
    if (total === 0) text = "";
    else if (checked >= total) text = "Lyrics checked for all songs";
    $("lyrics-progress").textContent = text;
  }

  /** The Advanced row: how many songs have no genre, and whether Find genres can start. */
  function showGenres({ missing, busy }) {
    $("genres-missing").textContent =
      missing === 0 ? "Every song has a genre" : `${formatCount(missing, "song has", "songs have")} no genre`;
    $("find-genres").disabled = missing === 0 || busy;
  }

  /** The Character row: only for Konosuba. */
  function showCharacter(look) {
    $("character-row").hidden = look !== "konosuba";
  }

  /** Check the inputs that show `appearance`. */
  function showAppearance({ colorMode, accent, look, character }) {
    const values = [["color-mode", colorMode], ["accent", accent], ["look", look], ["character", character]];
    for (const [name, value] of values) {
      for (const input of backdrop.querySelectorAll(`input[name="${name}"]`)) input.checked = input.value === value;
    }
    showCharacter(look);
  }

  return {
    isOpen: () => !backdrop.hidden,
    showAppearance,
    showCharacter,
    showLyricsProgress,
    showLookAgain,
    showLyricsFiles,
    showGenres,
    /** Show the Language setting ("system", "en", "kr" or "jp"). */
    showLanguage(setting) {
      $("language").value = setting;
    },
    /** The Aliases row's line (aliases.js aliasesText). */
    showAliases(text) {
      $("aliases-count").textContent = text;
    },
    /** Open showing `views` ("cards" or "list" for each tab), `appearance`,
     *  `sound` ({ lossless, losslessAvailable }), `lyrics` ({ online, netease, files, filesSaved, filesFailed, checked, total }) and
     *  `genres` ({ missing: songs without a genre, busy: scanning or saving }). */
    open(views, appearance, sound, lyrics, genres) {
      for (const tab of TABS) {
        for (const input of backdrop.querySelectorAll(`input[name=view-${tab}]`)) {
          input.checked = input.value === views[tab];
        }
      }
      showAppearance(appearance);
      $("sound").hidden = !sound.losslessAvailable;
      $("lossless").checked = sound.lossless;
      $("lyrics-online").checked = lyrics.online;
      $("lyrics-look-again").disabled = !lyrics.online;
      $("lyrics-netease").checked = lyrics.netease;
      $("lyrics-files").checked = lyrics.files;
      showLyricsFiles(lyrics.filesSaved ?? 0, lyrics.filesFailed ?? 0);
      $("lyrics-netease").disabled = !lyrics.online;
      $("lyrics-look-again-status").textContent = "";
      showLyricsProgress(lyrics.checked, lyrics.total);
      showGenres(genres);
      backdrop.hidden = false;
      // Nothing behind the dialog can be reached (by Tab, say) while it's open.
      page.inert = true;
      backdrop.querySelector("input:checked")?.focus();
    },
  };
}
