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

  function renderResults() {
    const ids = libraryIds();
    const list = $("yt-results");
    const focused = document.activeElement?.closest?.(".yt-result")?.dataset.id;
    list.replaceChildren(
      ...results.map((found) => {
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
        const state = resultState(found, ids, jobs);
        const button = el("button", state === "download" ? "button-primary yt-get" : "button-secondary yt-get", BUTTONS[state]);
        button.type = "button";
        button.dataset.state = state;
        button.setAttribute("aria-label", `${BUTTONS[state]}: ${found.title}`);
        if (state !== "download") button.setAttribute("aria-disabled", "true");
        item.append(thumb, info, button);
        return item;
      }),
    );
    if (focused) list.querySelector(`[data-id="${CSS.escape(focused)}"] .yt-get`)?.focus();
  }

  /** One stream's line; a stopped download's untouched stream says "—", not "Queued". */
  function partLine(label, part, stopped) {
    const line = el("span", "yt-part");
    line.dataset.state = part.state;
    const text = stopped && part.state === "waiting" ? "—" : partText(part);
    line.append(el("span", "yt-part-label", label), el("span", "yt-part-text", text));
    return line;
  }

  function renderJobs() {
    const list = $("yt-jobs");
    const focused = document.activeElement?.closest?.(".yt-job");
    const focus = focused && { id: focused.dataset.id, act: document.activeElement.dataset.act };
    $("yt-downloads").hidden = jobs.length === 0;
    $("yt-clear").hidden = !jobs.some((j) => ["done", "failed", "cancelled"].includes(j.status));
    list.replaceChildren(
      ...[...jobs].reverse().map((job) => {
        const item = el("li", "yt-job");
        item.dataset.id = job.id;
        item.dataset.status = job.status;
        const head = el("div", "yt-job-head");
        head.append(el("span", "yt-job-title", job.title), el("span", "yt-job-status", STATUS[job.status] ?? job.status));
        const parts = el("div", "yt-parts");
        const stopped = !["queued", "running"].includes(job.status);
        parts.append(partLine("Audio", job.audio, stopped), partLine("Video", job.video, stopped));
        const current = job.audio.state === "downloading" ? job.audio : job.video.state === "downloading" ? job.video : null;
        if (current) {
          const bar = el("progress", "yt-bar");
          bar.max = current.total || 1;
          bar.value = current.total ? current.downloaded : 0;
          bar.setAttribute("aria-label", `${job.title}: ${partText(current)}`);
          const left = timeLeft(current.etaS);
          parts.append(bar);
          if (left) parts.append(el("span", "yt-left", `${left} left`));
        }
        item.append(head, parts);
        const message = job.error ?? job.note;
        if (message) item.append(el("p", "yt-job-note", message));
        const actions = el("div", "yt-job-actions");
        if (job.status === "queued" || job.status === "running") {
          const cancel = el("button", "button-secondary", "Cancel");
          cancel.type = "button";
          cancel.dataset.act = "cancel";
          cancel.setAttribute("aria-label", `Cancel ${job.title}`);
          actions.append(cancel);
        } else if (["failed", "cancelled", "interrupted"].includes(job.status)) {
          const retry = el("button", "button-secondary", "Try again");
          retry.type = "button";
          retry.dataset.act = "retry";
          retry.setAttribute("aria-label", `Try again: ${job.title}`);
          actions.append(retry);
        }
        if (actions.childElementCount) item.append(actions);
        return item;
      }),
    );
    if (focus) {
      const item = list.querySelector(`[data-id="${CSS.escape(focus.id)}"]`);
      (item?.querySelector(`[data-act="${focus.act}"]`) ?? item?.querySelector("button"))?.focus();
    }
  }

  function render() {
    renderTools();
    renderResults();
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
      renderResults();
    },
    setJobs,
    setTools,
    /** The library changed: results may now be in it. */
    refresh: renderResults,
  };
}
