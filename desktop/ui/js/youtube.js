// The YouTube tab: search results with a Download button each, pasted links,
// and the downloads list. Titles and channel names come from YouTube, so they
// only ever go into the page as text.

/** What a search result's button says: "download" | "in-library" | "queued" | "downloading". */
export function resultState(found, libraryIds, jobs) {
  if (libraryIds.has(found.id)) return "in-library";
  const job = jobs.find((j) => j.videoId === found.id);
  if (!job) return "download";
  if (job.status === "queued") return "queued";
  if (job.status === "running") return "downloading";
  if (job.status === "done") return "in-library";
  return "download";
}

const megabytes = (bytes) => `${Math.round(bytes / 1_000_000)} MB`;

/** How far one stream (audio or video) of a download is. */
export function partText(part) {
  if (part.state === "done") return "✓";
  if (part.state === "failed") return "—";
  if (part.state !== "downloading") return "Queued";
  if (part.total) {
    const percent = Math.floor((part.downloaded / part.total) * 100);
    return `${percent}% · ${megabytes(part.downloaded)} of ${megabytes(part.total)}`;
  }
  return part.downloaded ? megabytes(part.downloaded) : "Starting…";
}

/** Seconds as "0:12" or "1:05:00"; "" when unknown. */
export function timeLeft(seconds) {
  if (seconds == null || !Number.isFinite(seconds)) return "";
  const s = Math.max(0, Math.round(seconds));
  const two = (n) => String(n).padStart(2, "0");
  return s >= 3600 ? `${Math.floor(s / 3600)}:${two(Math.floor((s % 3600) / 60))}:${two(s % 60)}` : `${Math.floor(s / 60)}:${two(s % 60)}`;
}

const BUTTONS = {
  download: "Download",
  "in-library": "✓ In library",
  queued: "Queued",
  downloading: "Downloading",
};

const STATUS = {
  queued: "Queued",
  running: "Downloading",
  done: "Done",
  failed: "Failed",
  cancelled: "Cancelled",
  interrupted: "Interrupted",
};

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text != null) node.textContent = text;
  return node;
}

/**
 * The tab's view in `root`. `invoke(command, args)` calls the backend and
 * throws its message; `toast(message)` shows a message; `libraryIds()` gives
 * the YouTube ids of the songs in the library.
 */
export function createYouTube(root, { invoke, toast, libraryIds }) {
  const $ = (id) => root.querySelector(`#${id}`);
  let jobs = [];
  let results = [];
  let tools = { state: "missing", progress: 0, error: null };

  async function call(command, args) {
    try {
      return await invoke(command, args);
    } catch (error) {
      toast(String(error));
      return undefined;
    }
  }

  function renderTools() {
    const line = $("yt-tools");
    const retry = $("yt-tools-retry");
    if (tools.state === "downloading" || tools.state === "missing") {
      line.hidden = false;
      line.firstChild.textContent = `Getting the download tools… ${Math.floor((tools.progress ?? 0) * 100)}%`;
      retry.hidden = true;
    } else if (tools.state === "failed") {
      line.hidden = false;
      line.firstChild.textContent = tools.error ?? "Couldn't download the YouTube tools";
      retry.hidden = false;
    } else {
      line.hidden = true;
    }
  }

  /** A result's button, for the state it's in; changed only when the state changes. */
  function updateResult(item, found, ids) {
    const state = resultState(found, ids, jobs);
    const button = item.querySelector(".yt-get");
    if (button.dataset.state === state) return;
    button.dataset.state = state;
    button.className = state === "download" ? "button-primary yt-get" : "button-secondary yt-get";
    button.textContent = BUTTONS[state];
    button.setAttribute("aria-label", `${BUTTONS[state]}: ${found.title}`);
    if (state === "download") button.removeAttribute("aria-disabled");
    else button.setAttribute("aria-disabled", "true");
  }

  function resultItem(found, ids) {
    const item = el("li", "yt-result");
    item.dataset.id = found.id;
    const thumb = el("img", "yt-thumb");
    thumb.alt = "";
    thumb.loading = "lazy";
    if (found.thumbnail) thumb.src = found.thumbnail;
    const info = el("div", "yt-info");
    info.append(el("span", "yt-name", found.title));
    const length = timeLeft(found.durationS);
    info.append(el("span", "yt-meta", length ? `${found.channel} · ${length}` : found.channel));
    const button = el("button", "yt-get");
    button.type = "button";
    item.append(thumb, info, button);
    updateResult(item, found, ids);
    return item;
  }

  /**
   * The results: built anew for a new search (`rebuild`); otherwise only the
   * buttons whose state changed are touched, so a click in progress isn't
   * lost while downloads report progress.
   */
  function renderResults(rebuild = false) {
    const ids = libraryIds();
    const list = $("yt-results");
    if (rebuild) {
      list.replaceChildren(...results.map((found) => resultItem(found, ids)));
      return;
    }
    for (const item of list.children) {
      const found = results.find((f) => f.id === item.dataset.id);
      if (found) updateResult(item, found, ids);
    }
  }

  /** The element for each download, kept while it's listed. */
  const jobItems = new Map();

  function button(text, act) {
    const node = el("button", "button-secondary", text);
    node.type = "button";
    node.dataset.act = act;
    return node;
  }

  function jobItem() {
    const item = el("li", "yt-job");
    const head = el("div", "yt-job-head");
    head.append(el("span", "yt-job-title"), el("span", "yt-job-status"));
    const parts = el("div", "yt-parts");
    for (const label of ["Audio", "Video"]) {
      const line = el("span", "yt-part");
      line.append(el("span", "yt-part-label", label), el("span", "yt-part-text"));
      parts.append(line);
    }
    const bar = el("progress", "yt-bar");
    const left = el("span", "yt-left");
    parts.append(bar, left);
    const note = el("p", "yt-job-note");
    const actions = el("div", "yt-job-actions");
    actions.append(button("Cancel", "cancel"), button("Try again", "retry"));
    item.append(head, parts, note, actions);
    return item;
  }

  /** Bring `item` up to date with `job`, changing only what changed. */
  function updateJob(item, job) {
    const set = (node, text) => {
      if (node.textContent !== text) node.textContent = text;
    };
    item.dataset.id = job.id;
    item.dataset.status = job.status;
    set(item.querySelector(".yt-job-title"), job.title);
    set(item.querySelector(".yt-job-status"), STATUS[job.status] ?? job.status);
    const stopped = !["queued", "running"].includes(job.status);
    const lines = item.querySelectorAll(".yt-part");
    [job.audio, job.video].forEach((part, i) => {
      lines[i].dataset.state = part.state;
      set(lines[i].querySelector(".yt-part-text"), stopped && part.state === "waiting" ? "—" : partText(part));
    });
    const current = job.audio.state === "downloading" ? job.audio : job.video.state === "downloading" ? job.video : null;
    const bar = item.querySelector(".yt-bar");
    bar.hidden = !current;
    if (current) {
      bar.max = current.total || 1;
      bar.value = current.total ? current.downloaded : 0;
      bar.setAttribute("aria-label", `${job.title}: ${partText(current)}`);
    }
    const left = current ? timeLeft(current.etaS) : "";
    const leftNode = item.querySelector(".yt-left");
    leftNode.hidden = !left;
    set(leftNode, left ? `${left} left` : "");
    const message = job.error ?? job.note ?? "";
    const note = item.querySelector(".yt-job-note");
    note.hidden = !message;
    set(note, message);
    const cancel = item.querySelector('[data-act="cancel"]');
    const retry = item.querySelector('[data-act="retry"]');
    cancel.hidden = stopped;
    cancel.setAttribute("aria-label", `Cancel ${job.title}`);
    retry.hidden = !["failed", "cancelled", "interrupted"].includes(job.status);
    retry.setAttribute("aria-label", `Try again: ${job.title}`);
    item.querySelector(".yt-job-actions").hidden = cancel.hidden && retry.hidden;
    // A focused Cancel hides when the download ends: keep the keyboard in this download.
    if (cancel.hidden && document.activeElement === cancel && !retry.hidden) retry.focus();
  }

  /** The downloads, newest first; elements are kept and moved only when the order changes. */
  function renderJobs() {
    const list = $("yt-jobs");
    $("yt-downloads").hidden = jobs.length === 0;
    $("yt-clear").hidden = !jobs.some((j) => ["done", "failed", "cancelled"].includes(j.status));
    const shown = [...jobs].reverse();
    const wanted = new Set(shown.map((job) => job.id));
    for (const [id, item] of jobItems) {
      if (!wanted.has(id)) {
        item.remove();
        jobItems.delete(id);
      }
    }
    shown.forEach((job, index) => {
      let item = jobItems.get(job.id);
      if (!item) {
        item = jobItem();
        jobItems.set(job.id, item);
      }
      updateJob(item, job);
      if (list.children[index] !== item) list.insertBefore(item, list.children[index] ?? null);
    });
  }

  function render() {
    renderTools();
    renderResults(true);
    renderJobs();
  }

  async function download(found) {
    const existing = jobs.find((j) => j.videoId === found.id);
    const list = existing
      ? await call("youtube_retry", { id: existing.id })
      : await call("youtube_add", { links: [], found: [found], channelLimit: 50 });
    if (list) setJobs(list);
  }

  async function addLinks() {
    const text = $("yt-links-text").value;
    const links = text.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
    const problem = $("yt-links-problem");
    problem.textContent = "";
    if (!links.length) return;
    const limit = Math.min(500, Math.max(1, Math.round(Number($("yt-channel-limit").value) || 50)));
    $("yt-links-add").setAttribute("aria-disabled", "true");
    try {
      setJobs(await invoke("youtube_add", { links, found: [], channelLimit: limit }));
      $("yt-links-text").value = "";
    } catch (error) {
      problem.textContent = String(error);
    } finally {
      $("yt-links-add").removeAttribute("aria-disabled");
    }
  }

  function setJobs(list) {
    jobs = list ?? [];
    renderResults();
    renderJobs();
  }

  function setTools(status) {
    tools = status;
    renderTools();
  }

  $("yt-results").addEventListener("click", (event) => {
    const button = event.target.closest(".yt-get");
    if (!button || button.getAttribute("aria-disabled") === "true") return;
    const found = results.find((f) => f.id === button.closest(".yt-result").dataset.id);
    if (found) download(found);
  });
  $("yt-jobs").addEventListener("click", async (event) => {
    const button = event.target.closest("button[data-act]");
    if (!button) return;
    const id = button.closest(".yt-job").dataset.id;
    const list = await call(button.dataset.act === "cancel" ? "youtube_cancel" : "youtube_retry", { id });
    if (list) setJobs(list);
  });
  $("yt-clear").addEventListener("click", async () => {
    const list = await call("youtube_clear_finished");
    if (list) setJobs(list);
  });
  $("yt-links-add").addEventListener("click", () => {
    if ($("yt-links-add").getAttribute("aria-disabled") !== "true") addLinks();
  });
  $("yt-tools-retry").addEventListener("click", async () => {
    const status = await call("youtube_retry_tools");
    if (status) setTools(status);
  });

  return {
    /** The tab opened: where the tools stand (getting them if missing) and the downloads. */
    async open() {
      const status = await call("youtube_status");
      if (!status) return;
      tools = status.tools;
      jobs = status.jobs;
      render();
    },
    /** Search YouTube for `query`. */
    async search(query) {
      const words = query.trim();
      if (!words) return;
      const line = $("yt-search-status");
      line.textContent = "Searching…";
      try {
        results = await invoke("youtube_search", { query: words });
        line.textContent = results.length ? "" : `Nothing found for “${words}”.`;
      } catch (error) {
        results = [];
        line.textContent = String(error);
      }
      renderResults(true);
    },
    setJobs,
    setTools,
    /** The library changed: results may now be in it. */
    refresh: renderResults,
  };
}
