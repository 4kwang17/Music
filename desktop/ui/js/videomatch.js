// Match videos…: suggest, for each YouTube video, the song the person
// already has (one video at a time), let them change it, and match the
// ticked rows. The words come from videomatches.js.

import { modal } from "./dialogs.js";
import { formatDuration } from "./format.js";
import {
  answerIsStale,
  choosable,
  droppedRows,
  matchRows,
  offsetText,
  searchSongs,
  tickedByDefault,
  verdictText,
} from "./videomatches.js";

/** The most songs Choose song… lists at once. */
const MAX_RESULTS = 50;

function el(tag, className, text) {
  return Object.assign(document.createElement(tag), { className, textContent: text ?? "" });
}

/**
 * `summary()` resolves to `{ videos, links, generation }`; `newRun()` to a
 * run id; `suggest(video, run)` to `{ songId, verdict, offsetMs, generation }`
 * (rejects "stopped" for an old run); `compare(video, songId)` likewise;
 * `apply(rows)` to `{ matched, failed: [{ title, reason }] }`;
 * `unmatch(songId, generation)`. Song ids belong to a library `generation`:
 * `generation()` is the shown one's, and `tracks()` its songs.
 * `thumbUrl(video)` gives a video's picture, `busy()` why matching must wait
 * (a scan), or null.
 */
export function createMatchVideos(
  root,
  { summary, newRun, suggest, compare, apply, unmatch, tracks, generation, thumbUrl, busy },
) {
  const $ = (id) => root.getElementById(id);
  const status = $("match-status");
  const list = $("match-rows");
  const matchedList = $("matched-rows");
  const matchButton = $("match-apply");
  const chooser = $("match-chooser");
  const search = $("match-search");
  const results = $("match-results");
  let ticket = 0; // each opening is a run
  let backendRun = 0;
  let rows = [];
  let choosing = null; // the row Choose song… is open for
  let pumping = false;
  let linksGeneration = 0; // the library the Matched list's song ids belong to
  const dialog = modal(root, $("match-videos-dialog"), () => {
    ticket++;
    newRun().catch(() => {}); // the suggestion on its way stops comparing
    chooser.hidden = true;
  });

  const byId = () => new Map(tracks().map((t) => [t.id, t]));
  const keyOf = (t) => t && `${t.folder}/${t.file}`;
  const songLine = (t) =>
    `→ ${[t.title, t.artist, t.album, t.durationMs ? formatDuration(t.durationMs) : null].filter(Boolean).join(" · ")}`;

  function say(text) {
    status.textContent = text;
  }

  /** What a row holds, for matchRows. */
  function state(r) {
    return { ticked: r.tick.checked, video: r.video.video, songId: r.songId, offsetMs: r.offsetMs };
  }

  function update() {
    const count = matchRows(rows.map(state)).length;
    matchButton.textContent = count ? `Match (${count})` : "Match";
    matchButton.disabled = count === 0;
  }

  /** The video's picture, or an empty box of its size. */
  function picture(video) {
    const url = thumbUrl(video);
    return url ? Object.assign(el("img", "match-thumb"), { alt: "", src: url }) : el("span", "match-thumb");
  }

  function makeRow(video) {
    const item = el("li", "match-row");
    const tick = Object.assign(document.createElement("input"), { type: "checkbox", disabled: true });
    tick.setAttribute("aria-label", `Match ${video.title}`);
    const text = el("div", "match-text");
    const title = el("span", "match-title", video.title);
    title.title = video.title;
    const song = el("span", "match-song");
    const verdict = el("span", "match-verdict", "Waiting…");
    text.append(title, song, verdict);
    const choose = el("button", "button-secondary match-choose", "Choose song…");
    choose.type = "button";
    item.append(tick, picture(video), text, choose);
    const r = { video, item, tick, song, verdict, songId: null, songKey: null, offsetMs: null, waiting: true };
    tick.addEventListener("change", update);
    choose.addEventListener("click", () => openChooser(r));
    return r;
  }

  /** Show `suggestion` (`{ songId, verdict, offsetMs }`, or null for none) on row `r`. */
  function show(r, suggestion) {
    r.waiting = false;
    const track = suggestion?.songId != null ? byId().get(suggestion.songId) : null;
    r.songId = track ? track.id : null;
    r.songKey = keyOf(track);
    r.offsetMs = track ? (suggestion.offsetMs ?? null) : null;
    r.song.textContent = track ? songLine(track) : "";
    const verdict = track ? suggestion.verdict : "none";
    const words = [verdictText(verdict)];
    if (verdict === "same") words.push(offsetText(r.offsetMs ?? 0));
    if (verdict === "other") words.push("the video may be out of sync");
    r.verdict.textContent = words.join(" · ");
    r.verdict.dataset.verdict = verdict;
    r.tick.disabled = !track;
    r.tick.checked = tickedByDefault({ ...suggestion, songId: r.songId });
    update();
  }

  /** Suggest a song for each waiting row in turn, while run `mine` lasts. */
  async function pump(mine) {
    if (pumping) return;
    pumping = true;
    try {
      for (;;) {
        const waiting = rows.filter((r) => r.waiting);
        if (mine !== ticket || !waiting.length) break;
        say(`Comparing ${rows.length - waiting.length + 1} of ${rows.length}…`);
        const r = waiting[0];
        let suggestion;
        try {
          suggestion = await suggest(r.video.video, backendRun);
        } catch (e) {
          if (mine !== ticket) break;
          suggestion = null;
          r.verdict.title = String(e);
        }
        if (mine !== ticket) break;
        // Its song id is another library's: ask again once that library is shown.
        if (answerIsStale(suggestion, generation())) break;
        // Choose song… may have answered this row meanwhile.
        if (r.waiting) show(r, suggestion);
      }
      if (mine === ticket && rows.length && !rows.some((r) => r.waiting)) say("");
    } finally {
      pumping = false;
    }
    // A run that started while this one finished its last step.
    if (mine !== ticket && dialog.isOpen()) pump(ticket);
  }

  function showMatched(links) {
    const tracksById = byId();
    matchedList.replaceChildren(
      ...links.map((link) => {
        const item = el("li", "match-row matched-row");
        const track = tracksById.get(link.songId);
        // The song's own tags first: a YouTube title is rarely the song's name.
        const text = el("div", "match-text");
        const title = el("span", "match-title", track?.title || link.title);
        title.title = title.textContent;
        const details = track ? [track.artist, track.album, track.durationMs ? formatDuration(track.durationMs) : null] : [];
        const video = el("span", "match-verdict", track ? `Video: ${link.title}` : "");
        video.title = link.title;
        text.append(title, el("span", "match-song", details.filter(Boolean).join(" · ")), video);
        const button = el("button", "button-secondary match-choose", "Unmatch");
        button.type = "button";
        button.addEventListener("click", async () => {
          button.disabled = true;
          try {
            await unmatch(link.songId, linksGeneration);
            await refresh();
          } catch (e) {
            say(String(e));
            button.disabled = false;
          }
        });
        item.append(el("span", "match-spacer"), picture(link), text, button);
        return item;
      }),
    );
    matchedList.hidden = !links.length;
    $("matched-heading").hidden = !links.length;
  }

  /** Read the videos and links again: rows of videos still there keep their state. */
  async function refresh() {
    const mine = ticket;
    const { videos, links, generation: shown } = await summary();
    if (mine !== ticket) return;
    linksGeneration = shown;
    const kept = new Map(rows.map((r) => [r.video.video, r]));
    rows = videos.map((v) => kept.get(v.video) ?? makeRow(v));
    if (choosing && !rows.includes(choosing)) {
      chooser.hidden = true;
      choosing = null;
    }
    list.replaceChildren(...rows.map((r) => r.item));
    if (choosing) choosing.item.after(chooser);
    list.hidden = !rows.length;
    showMatched(links);
    if (!rows.length) say(links.length ? "All YouTube videos are matched." : "No YouTube videos to match.");
    update();
    pump(mine);
  }

  function openChooser(r) {
    choosing = r;
    r.item.after(chooser);
    chooser.hidden = false;
    search.value = "";
    showResults();
    search.focus();
  }

  function showResults() {
    const found = searchSongs(choosable(tracks()), search.value).slice(0, MAX_RESULTS);
    results.replaceChildren(
      ...found.map((t) => {
        const item = el("li");
        const button = el("button", "match-result", [t.title, t.artist, t.album].filter(Boolean).join(" · "));
        button.type = "button";
        button.addEventListener("click", () => choose(t.id));
        item.append(button);
        return item;
      }),
    );
  }

  async function choose(songId) {
    const r = choosing;
    chooser.hidden = true;
    choosing = null;
    if (!r) return;
    r.waiting = false;
    r.verdict.textContent = "Comparing…";
    r.item.querySelector(".match-choose").focus();
    const mine = ticket;
    let suggestion;
    try {
      suggestion = await compare(r.video.video, songId);
    } catch (e) {
      if (mine !== ticket) return;
      show(r, null);
      r.verdict.textContent = String(e);
      return;
    }
    if (mine !== ticket) return;
    if (answerIsStale(suggestion, generation())) {
      show(r, null);
      r.verdict.textContent = "The library changed; choose the song again";
      return;
    }
    show(r, suggestion);
  }

  search.addEventListener("input", showResults);
  $("match-cancel").addEventListener("click", dialog.close);
  matchButton.addEventListener("click", async () => {
    const wait = busy();
    if (wait) {
      say(`${wait}, then match`);
      return;
    }
    const chosen = matchRows(rows.map(state));
    if (!chosen.length) return;
    const dropped = new Set(droppedRows(rows.map(state)));
    const left = rows.filter((r) => dropped.has(r.video.video)).map((r) => `${r.video.title}: That song already has a video`);
    matchButton.disabled = true;
    say("Matching…");
    let report;
    try {
      report = await apply(chosen);
    } catch (e) {
      say(String(e));
      update();
      return;
    }
    const lines = [`${report.matched} matched`, ...report.failed.map((f) => `${f.title}: ${f.reason}`), ...left];
    await refresh().catch(() => {});
    say(lines.join(" · "));
  });

  return {
    isOpen: dialog.isOpen,
    async open() {
      const mine = ++ticket;
      rows = [];
      list.replaceChildren();
      matchedList.replaceChildren();
      chooser.hidden = true;
      choosing = null;
      say("");
      update();
      dialog.show($("match-cancel"));
      try {
        backendRun = await newRun();
      } catch {
        backendRun = 0;
      }
      if (mine === ticket) await refresh().catch((e) => say(String(e)));
    },
    /** The library was scanned again: songs keep their place by file; their ids are new. */
    libraryChanged() {
      if (!dialog.isOpen()) return;
      const byKey = new Map(tracks().map((t) => [keyOf(t), t.id]));
      for (const r of rows) {
        if (r.songKey == null) continue;
        const id = byKey.get(r.songKey);
        if (id == null) show(r, null);
        else r.songId = id;
      }
      refresh().catch(() => {});
    },
  };
}
