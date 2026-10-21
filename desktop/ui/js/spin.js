// Covers that turn while a song plays (Vinyl's record, DJ's jog wheel). A
// look turns them on with --spin-period on .np-spin (one turn per period);
// without it nothing turns. Playing speeds them up, pausing slows them down,
// like a platter; with reduced motion they stand still.

const RAMP_MS = 800;

/** The speed `elapsedMs` into a change from `from` to `to` over `rampMs`, eased at both ends. */
export function spinRate(elapsedMs, rampMs, from, to) {
  const t = Math.min(1, Math.max(0, elapsedMs / rampMs));
  return from + (to - from) * t * t * (3 - 2 * t);
}

const periodOf = (el) => parseFloat(getComputedStyle(el).getPropertyValue("--spin-period")) || 0;

export function createSpinner(doc) {
  const reduceMotion = doc.defaultView.matchMedia?.("(prefers-reduced-motion: reduce)");
  const spins = new Map(); // element → { animation, period }
  let playing = false;
  let frame = 0;

  /** Start, keep or stop each cover's turning to match the look. */
  function sync() {
    const still = reduceMotion?.matches;
    for (const el of doc.querySelectorAll(".np-spin")) {
      const period = still ? 0 : periodOf(el) * 1000;
      const spin = spins.get(el);
      if (spin && spin.period === period) continue;
      spin?.animation.cancel();
      spins.delete(el);
      if (!period) continue;
      const animation = el.animate([{ transform: "rotate(0deg)" }, { transform: "rotate(360deg)" }], {
        duration: period,
        iterations: Infinity,
      });
      animation.playbackRate = playing ? 1 : 0;
      spins.set(el, { animation, period });
    }
  }

  /** Ease every turning cover's speed towards playing (1) or paused (0). */
  function ramp() {
    cancelAnimationFrame(frame);
    const to = playing ? 1 : 0;
    const start = performance.now();
    const from = new Map([...spins].map(([el, { animation }]) => [el, animation.playbackRate]));
    const step = (now) => {
      for (const [el, { animation }] of spins) {
        animation.playbackRate = spinRate(now - start, RAMP_MS, from.get(el) ?? to, to);
      }
      frame = now - start < RAMP_MS ? requestAnimationFrame(step) : 0;
    };
    frame = requestAnimationFrame(step);
  }

  reduceMotion?.addEventListener("change", sync);

  return {
    setPlaying(next) {
      if (next === playing) return;
      playing = next;
      sync();
      ramp();
    },
    /** The look changed: covers may start or stop turning. */
    refresh: sync,
  };
}
