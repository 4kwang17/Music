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
    onLyricsRecognize,
    onLyricsTiming,
    onLookAgain,
    onVideoFeatures,
    onShowVideos,
    onHosting,
    onNewHostCode,
    onGeminiKey,
    onFindGenres,
    onGallery,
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
    if (e.target.id === "video-features") {
      onVideoFeatures(e.target.checked);
      return;
    }
    if (e.target.id === "hosting") {
      onHosting(e.target.checked);
      return;
    }
    if (e.target.id === "show-videos") {
      onShowVideos(e.target.checked);
      return;
    }
    if (e.target.id === "gemini-key") {
      onGeminiKey(e.target.value);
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
      $("lyrics-recognize").disabled = !e.target.checked;
      $("lyrics-timing").disabled = !e.target.checked;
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
    if (e.target.id === "lyrics-recognize") {
      onLyricsRecognize(e.target.checked);
      return;
    }
    if (e.target.id === "lyrics-timing") {
      onLyricsTiming(e.target.checked);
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
  // The gallery row: Add…, and on each tile choose, ×, ✂ and Try again
  // (Delete on a tile removes it).
  $("gallery-add").addEventListener("click", (event) => {
    if (event.currentTarget.getAttribute("aria-disabled") !== "true") onGallery.add();
  });
  const tiles = $("gallery-tiles");
  tiles.addEventListener("click", (event) => {
    const button = event.target.closest("button[data-act]");
    const id = button?.closest("[data-id]")?.dataset.id;
    if (!id || button.getAttribute("aria-disabled") === "true") return;
    const act = button.dataset.act;
    if (act === "choose") onGallery.choose(id);
    else if (act === "remove") onGallery.remove(id);
    else if (act === "cut") onGallery.cutout(id, button.getAttribute("aria-pressed") !== "true");
    else if (act === "retry") onGallery.retry(id);
  });
  tiles.addEventListener("keydown", (event) => {
    if (event.key !== "Delete") return;
    const id = event.target.closest?.("button[data-act=choose]")?.closest("[data-id]")?.dataset.id;
    if (!id) return;
    event.preventDefault();
    onGallery.remove(id);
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
  $("host-new-code").addEventListener("click", () => onNewHostCode());

  /** "Saved lyrics for 386 songs", with " · Couldn't save 3" when some failed. */
  function showLyricsFiles(saved, failed) {
    const count = (n) => n.toLocaleString("en-US");
    let text = saved || failed ? `Saved lyrics for ${count(saved)} ${saved === 1 ? "song" : "songs"}` : "";
    if (failed) text += ` · Couldn't save ${count(failed)}`;
    $("lyrics-files-count").textContent = text;
  }

  /** "Recognized 31 of 54 songs": songs Shazam named, of those it was asked about. */
  function showLyricsRecognized(named, asked) {
    const count = (n) => n.toLocaleString("en-US");
    $("lyrics-recognize-count").textContent = asked ? `Recognized ${count(named)} of ${count(asked)} songs` : "";
  }

  /**
   * The timing row's line: the models' download while it runs (`model`:
   * { state, progress }), else "Timed 12 of 41 songs" (`left` still waiting),
   * and once none is left, what stayed plain.
   */
  function showLyricsTiming({ timed, total, left, model }) {
    const count = (n) => n.toLocaleString("en-US");
    let text = total ? `Timed ${count(timed)} of ${count(total)} songs` : "";
    if (total && !left) text = timed >= total ? "Timed all songs" : `${text}; the rest weren't clear enough and stay plain`;
    if (model?.state === "downloading") text = `Downloading the timing models… ${Math.floor(model.progress * 100)}%`;
    if (model?.state === "failed") text = "Couldn't download the timing models";
    $("lyrics-timing-count").textContent = text;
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

  /** One tile of the gallery row (gallery.js's `galleryTiles`). */
  function tileElement(tile) {
    const li = document.createElement("li");
    li.className = "gallery-tile";
    li.dataset.id = tile.id;
    li.dataset.cut = tile.cutState;
    const choose = document.createElement("button");
    choose.type = "button";
    choose.className = "gallery-pick";
    choose.dataset.act = "choose";
    choose.setAttribute("aria-pressed", String(tile.chosen));
    choose.setAttribute("aria-label", tile.status ? `${tile.label}, ${tile.status}` : tile.label);
    if (tile.cutState === "cutting") choose.setAttribute("aria-disabled", "true");
    choose.style.backgroundImage = `url("${tile.url}")`;
    if (tile.chosen) choose.insertAdjacentHTML("beforeend", '<span class="gallery-check" aria-hidden="true">✓</span>');
    const remove = document.createElement("button");
    remove.type = "button";
    remove.className = "gallery-remove";
    remove.dataset.act = "remove";
    remove.setAttribute("aria-label", `Remove ${tile.label.toLowerCase()}`);
    remove.textContent = "×";
    li.append(choose, remove);
    if (tile.canToggle) {
      const cut = document.createElement("button");
      cut.type = "button";
      cut.className = "gallery-cut";
      cut.dataset.act = "cut";
      cut.setAttribute("aria-pressed", String(tile.cutout));
      cut.setAttribute("aria-label", `Cut out ${tile.label.toLowerCase()}`);
      cut.title = "Cut out";
      cut.textContent = "✂";
      li.append(cut);
    }
    if (tile.status) {
      const status = document.createElement("span");
      status.className = "gallery-tile-status";
      status.setAttribute("aria-hidden", "true");
      status.textContent = tile.status;
      li.append(status);
    }
    if (tile.cutState === "failed") {
      const retry = document.createElement("button");
      retry.type = "button";
      retry.className = "gallery-retry";
      retry.dataset.act = "retry";
      retry.setAttribute("aria-label", `Try again to cut out ${tile.label.toLowerCase()}`);
      retry.textContent = "Try again";
      li.append(retry);
    }
    return li;
  }

  /** Add… while pictures are being picked and prepared: "Adding…", and it waits. */
  function showGalleryBusy(busy) {
    const add = $("gallery-add");
    add.textContent = busy ? "Adding…" : "Add…";
    if (busy) add.setAttribute("aria-disabled", "true");
    else add.removeAttribute("aria-disabled");
  }

  /** The gallery row's line about the model's download (the tiles stay as they are). */
  function showGalleryStatus(status) {
    $("gallery-status").textContent = status ?? "";
  }

  /**
   * The gallery row: Blue Archive's lobby pictures or the Konosuba
   * character's (`slot`), hidden for other looks; `label`, its `tiles`, and
   * `status` (the model's download). `focus` names the tile (or "add") to
   * focus after a change; otherwise focus stays on the tile it was on.
   */
  function showGallery({ slot, label, tiles: shown, status, focus }) {
    $("gallery-row").hidden = !slot;
    $("gallery-label").textContent = label;
    showGalleryStatus(status);
    const list = $("gallery-tiles");
    const active = document.activeElement;
    const was = list.contains(active) ? { id: active.closest("[data-id]")?.dataset.id, act: active.dataset.act } : null;
    list.replaceChildren(...shown.map(tileElement));
    const target = focus ?? (was && { id: was.id, act: was.act });
    if (target === "add") $("gallery-add").focus();
    else if (target) {
      const tile = list.querySelector(`[data-id="${CSS.escape(target.id ?? target)}"]`);
      const button = tile?.querySelector(`[data-act="${target.act ?? "choose"}"]`) ?? tile?.querySelector("[data-act=choose]");
      button?.focus();
    }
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
    showLyricsRecognized,
    showLyricsTiming,
    showGenres,
    showGallery,
    /** Show the Language setting ("system", "en", "kr" or "jp"). */
    showLanguage(setting) {
      $("language").value = setting;
    },
    /** The Aliases row's line (aliases.js aliasesText). */
    showAliases(text) {
      $("aliases-count").textContent = text;
    },
    /** Check the Show videos switch. */
    showVideos(on) {
      $("show-videos").checked = on;
    },
    /** The video features switch; Show videos and the Gemini key only matter with it on. */
    showVideoFeatures(on) {
      $("video-features").checked = on;
      $("show-videos-row").hidden = !on;
      $("gemini-key-row").hidden = !on;
    },
    /** The Hosting row: `host` is { on, address, code, error }. */
    showHost({ on, address, code, error }) {
      $("hosting").checked = on;
      $("host-details").hidden = !address;
      $("host-address").textContent = address ?? "";
      $("host-code").textContent = code ?? "";
      $("host-error").textContent = error ?? "";
    },
    /** The Gemini key field: empty, saying whether a key is saved. */
    showGeminiKey(saved) {
      $("gemini-key").value = "";
      $("gemini-key").placeholder = saved ? "Key saved; paste to replace" : "Paste a key";
    },
    showGalleryBusy,
    showGalleryStatus,
    /** Open showing `views` ("cards" or "list" for each tab), `appearance`,
     *  `sound` ({ lossless, losslessAvailable }), `lyrics` ({ online, netease, files, filesSaved, filesFailed, recognize, recognizedNamed, recognizedAsked, timing, timed, timingTotal, timingLeft, timingModel, checked, total }) and
     *  `genres` ({ missing: songs without a genre, busy: scanning or saving }) and
     *  `gallery` (as `showGallery` takes it). */
    open(views, appearance, sound, lyrics, genres, gallery) {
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
      $("lyrics-recognize").checked = lyrics.recognize;
      $("lyrics-recognize").disabled = !lyrics.online;
      showLyricsRecognized(lyrics.recognizedNamed ?? 0, lyrics.recognizedAsked ?? 0);
      $("lyrics-timing").checked = Boolean(lyrics.timing);
      $("lyrics-timing").disabled = !lyrics.online;
      showLyricsTiming({ timed: lyrics.timed ?? 0, total: lyrics.timingTotal ?? 0, left: lyrics.timingLeft ?? 0, model: lyrics.timingModel });
      $("lyrics-look-again-status").textContent = "";
      showLyricsProgress(lyrics.checked, lyrics.total);
      showGenres(genres);
      showGallery(gallery);
      backdrop.hidden = false;
      // Nothing behind the dialog can be reached (by Tab, say) while it's open.
      page.inert = true;
      backdrop.querySelector("input:checked")?.focus();
    },
  };
}
