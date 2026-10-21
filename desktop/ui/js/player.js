// The player bar and the now-playing panel.

import { coverUrl, photoVersion } from "./api.js";
import { formatTime } from "./format.js";

const NEXT_REPEAT = { off: "all", all: "one", one: "off" };
const SEEK_STEP_MS = 5000;
const FULL_VOLUME = "Lossless plays at full volume. Set the loudness on your speakers or DAC.";

/** The output badge's text for the player state's `output`. */
function badgeText(output) {
  if (output.mode === "bitPerfect") return `Bit-perfect · ${output.format}`;
  if (output.mode === "exclusive") return `Exclusive · ${output.format}`;
  return "Shared";
}

export function createPlayer(root, { run, onReveal }) {
  const $ = (id) => root.getElementById(id);
  const seek = $("seek");
  const volume = $("volume");
  const mac = navigator.userAgent.includes("Mac");
  const mod = mac ? "⌘" : "Ctrl+";

  let state = null;
  let dragging = false;
  let volumeBeforeMute = 0.7;
  let lossless = false;
  let coverKey; // undefined until the first render, so "nothing playing" is drawn too

  $("prev-button").title = `Previous (${mod}←)`;
  $("next-button").title = `Next (${mod}→)`;
  $("play-button").title = "Play or pause (Space)";

  $("play-button").addEventListener("click", () => run("toggle_play"));
  $("prev-button").addEventListener("click", () => run("previous_track"));
  $("next-button").addEventListener("click", () => run("next_track"));
  $("shuffle-button").addEventListener("click", () => run("set_shuffle", { on: !state?.shuffle }));
  $("repeat-button").addEventListener("click", () =>
    run("set_repeat", { mode: NEXT_REPEAT[state?.repeat ?? "off"] }),
  );
  $("player-track").addEventListener("click", () => {
    if (state?.current != null) onReveal(state.current);
  });

  // While dragging only the label follows; one seek is sent on release.
  seek.addEventListener("input", () => {
    dragging = true;
    showPosition(Number(seek.value), Number(seek.max));
  });
  seek.addEventListener("change", () => {
    dragging = false;
    run("seek", { positionMs: Number(seek.value) });
  });

  volume.addEventListener("input", () => setVolume(Number(volume.value)));
  $("mute-button").addEventListener("click", () => {
    const current = Number(volume.value);
    if (current > 0) {
      volumeBeforeMute = current;
      setVolume(0);
    } else {
      setVolume(volumeBeforeMute || 0.7);
    }
  });

  function setVolume(value) {
    volume.value = String(value);
    showVolume(value);
    run("set_volume", { volume: value });
  }

  function showVolume(value) {
    volume.style.setProperty("--v", `${Math.round(value * 100)}%`);
    $("volume-icon").setAttribute("href", value === 0 ? "#i-mute" : "#i-volume");
    $("mute-button").title = value === 0 ? "Unmute" : "Mute";
  }

  function showPosition(positionMs, durationMs) {
    const known = durationMs > 0;
    const pct = known ? Math.min(100, (positionMs / durationMs) * 100) : 0;
    seek.style.setProperty("--p", `${pct}%`);
    $("elapsed").textContent = formatTime(state?.current == null ? 0 : positionMs);
    $("duration").textContent = formatTime(known ? durationMs : null);
    // Time left, for looks that show it
    const left = known && state?.current != null ? Math.max(0, durationMs - positionMs) : null;
    $("remaining").textContent = left == null ? "" : `-${formatTime(left)}`;
  }

  function setCover(img, id, generation) {
    if (id == null) {
      img.hidden = true;
      img.removeAttribute("src");
      return;
    }
    img.hidden = true;
    img.onload = () => {
      img.hidden = false;
    };
    img.onerror = () => {
      img.hidden = true;
    };
    img.src = coverUrl(id, generation);
  }

  return {
    /** `track` is the library entry for `player.current`, if any. */
    render(player, track, generation) {
      state = player;
      const current = player?.current ?? null;

      const key = current == null ? null : `${current}:${generation}:${photoVersion()}`;
      if (key !== coverKey) {
        coverKey = key;
        setCover($("np-cover"), current, generation);
        setCover($("pt-cover"), current, generation);
        // For looks that draw the playing cover (Glass); a cover that fails just doesn't paint.
        const cover = current == null ? "none" : `url("${coverUrl(current, generation)}")`;
        document.documentElement.style.setProperty("--now-cover", cover);
      }

      $("np-title").textContent = track ? track.title : "Nothing playing";
      $("np-artist").textContent = track ? (track.artist ?? "Unknown artist") : "Double-click a song to play it.";
      $("np-album").textContent = track?.album ?? "";
      $("pt-title").textContent = track?.title ?? "";
      $("pt-artist").textContent = track ? (track.artist ?? "Unknown artist") : "";
      $("player-track").disabled = !track;

      const playing = Boolean(player?.playing);
      $("play-icon").setAttribute("href", playing ? "#i-pause" : "#i-play");
      $("play-button").setAttribute("aria-label", playing ? "Pause" : "Play");

      $("shuffle-button").setAttribute("aria-pressed", String(Boolean(player?.shuffle)));
      const repeat = player?.repeat ?? "off";
      $("repeat-button").setAttribute("aria-pressed", String(repeat !== "off"));
      $("repeat-button").title = `Repeat: ${repeat}`;
      $("repeat-icon").setAttribute("href", repeat === "one" ? "#i-repeat-one" : "#i-repeat");

      if (player && document.activeElement !== volume && !lossless) {
        volume.value = String(player.volume);
        showVolume(player.volume);
      }

      const output = current == null ? null : player?.output;
      const badge = $("output-badge");
      badge.hidden = !output;
      badge.textContent = output ? badgeText(output) : "";
      badge.title = output?.reason ?? "";

      const duration = current == null ? null : player.durationMs;
      seek.disabled = !(duration > 0);
      seek.max = String(duration > 0 ? duration : 0);
      if (!dragging) {
        seek.value = String(player?.positionMs ?? 0);
        showPosition(player?.positionMs ?? 0, duration);
      }
    },

    /** Lossless plays at full volume: the slider shows 100% and is locked. */
    setLossless(on) {
      lossless = on;
      volume.disabled = on;
      $("mute-button").disabled = on;
      volume.title = on ? FULL_VOLUME : "";
      const shown = on ? 1 : (state?.volume ?? Number(volume.value));
      volume.value = String(shown);
      showVolume(shown);
    },

    renderPosition(positionMs, durationMs) {
      if (dragging || state?.current == null) return;
      state.positionMs = positionMs;
      seek.value = String(positionMs);
      showPosition(positionMs, durationMs);
    },

    /** Seek relative to the current position, for the arrow keys. */
    seekBy(direction) {
      if (state?.current == null || !(state.durationMs > 0)) return;
      const target = Math.max(0, Math.min(state.durationMs, state.positionMs + direction * SEEK_STEP_MS));
      run("seek", { positionMs: Math.round(target) });
    },

    showNoAudio(message) {
      root.getElementById("player").classList.toggle("no-audio", Boolean(message));
      const box = $("player-message");
      box.hidden = !message;
      box.textContent = message ?? "";
    },
  };
}
