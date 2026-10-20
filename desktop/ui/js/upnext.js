// "Up next": the user queue, then what follows from the list playback started in.

export function createUpNext(root, { onJumpQueue, onJumpContext, onRemove, onClear }) {
  root.addEventListener("dblclick", (e) => {
    const item = e.target.closest(".un-item");
    if (!item || e.target.closest(".un-remove")) return;
    const index = Number(item.dataset.index);
    if (item.dataset.kind === "queue") onJumpQueue(index);
    else onJumpContext(index);
  });
  root.addEventListener("click", (e) => {
    const remove = e.target.closest(".un-remove");
    if (remove) onRemove(Number(remove.closest(".un-item").dataset.index));
    else if (e.target.closest(".un-clear")) onClear();
  });

  function section(label, action) {
    const head = document.createElement("div");
    head.className = "un-section";
    const text = document.createElement("span");
    text.className = "un-label";
    text.textContent = label;
    head.append(text);
    if (action) head.append(action);
    return head;
  }

  function item(track, kind, index) {
    const row = document.createElement("div");
    row.className = "un-item";
    row.dataset.kind = kind;
    row.dataset.index = index;
    row.title = "Double-click to play";
    const text = document.createElement("span");
    text.className = "un-text";
    const title = document.createElement("span");
    title.className = "un-title";
    title.textContent = track.title;
    const artist = document.createElement("span");
    artist.className = "un-artist";
    artist.textContent = track.artist ?? "Unknown artist";
    text.append(title, artist);
    row.append(text);
    if (kind === "queue") {
      const remove = document.createElement("button");
      remove.type = "button";
      remove.className = "icon-button un-remove";
      remove.setAttribute("aria-label", `Remove ${track.title} from the queue`);
      remove.innerHTML = '<svg class="icon"><use href="#i-x" /></svg>';
      row.append(remove);
    }
    return row;
  }

  return {
    /** `contextLabel` names the list playback continues through. */
    render(player, tracksById, contextLabel) {
      const parts = [];
      const queue = player?.queue ?? [];
      const upNext = player?.upNext ?? [];

      if (queue.length) {
        const clear = document.createElement("button");
        clear.type = "button";
        clear.className = "text-button un-clear";
        clear.textContent = "Clear";
        parts.push(section("Queue", clear));
        queue.forEach((id, i) => {
          const track = tracksById.get(id);
          if (track) parts.push(item(track, "queue", i));
        });
      }
      if (upNext.length) {
        parts.push(section(contextLabel));
        for (const { track: id, orderIndex } of upNext) {
          const track = tracksById.get(id);
          if (track) parts.push(item(track, "context", orderIndex));
        }
      }
      if (!parts.length) {
        const empty = document.createElement("p");
        empty.className = "un-empty";
        empty.textContent = "Right-click a song and choose Play next or Add to queue to line it up here.";
        parts.push(empty);
      }
      root.replaceChildren(...parts);
    },
  };
}
