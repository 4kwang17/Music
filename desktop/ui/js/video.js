// A song's video in place of its cover: a muted <video> over the cover in the
// now-playing panel and the full-window lyrics view, following the player
// (the sound is always the audio file, through the engine).

/** How far the video may drift from the song before it's moved, in seconds. */
const DRIFT = 0.5;
/**
 * While a video is still seeking (a 4K one can take a while), how far the song
 * must be from where it's going before it's sent elsewhere: seeking again
 * for small drift would restart the seek each time and freeze the video.
 */
const SEEKING_DRIFT = 2.5;
/** How far ahead of the song to aim before a video's seeks have been timed, in seconds. */
const FIRST_LEAD = 0.5;
/** The furthest ahead of the song to aim, in seconds. */
const MAX_LEAD = 5;
/**
 * How long after a seek small drift is left alone, in ms. A 4K seek can take
 * longer than DRIFT allows: seeking again on landing would never stop.
 */
const SETTLE_MS = 2000;

/**
 * Where to move the video, in seconds, or null when it's close enough to the
 * song's position. `seeking`: the video hasn't finished its last seek (or is
 * settling after it); `offsetMs`: the video's time at the song's start (a
 * matched video); `durationS`: the video's length, which the target stays
 * inside; `leadS`: how far ahead to aim, as the song moves on during the seek.
 */
export function seekTarget(videoTime, positionMs, seeking, offsetMs = 0, durationS = Infinity, leadS = 0) {
  const target = Math.min(Math.max((positionMs + offsetMs) / 1000, 0), durationS);
  if (Math.abs(videoTime - target) <= (seeking ? SEEKING_DRIFT : DRIFT)) return null;
  return Math.min(target + leadS, durationS);
}

/** How far ahead to aim after a seek that took `elapsedMs`, in seconds. */
export function seekLead(elapsedMs) {
  return Math.min(elapsedMs / 1000, MAX_LEAD);
}

/**
 * Whether the video should be playing: the song plays and its place in the
 * video (song position + `offsetMs`) is inside the video's `durationS`. Before
 * its start it waits on the first frame; past its end it rests on the last
 * (playing an ended video would start it over).
 */
export function shouldPlay(playing, positionMs, offsetMs, durationS) {
  const at = (positionMs + offsetMs) / 1000;
  return playing && at >= 0 && at < durationS;
}

/** The tab to show for `tab`: with video features off there's no YouTube tab. */
export function shownTab(tab, videoFeatures) {
  return tab === "youtube" && !videoFeatures ? "songs" : tab;
}

/** Whether songs' videos play: both the video features and Show videos have to be on. */
export function videosPlay(videoFeatures, showVideos) {
  return videoFeatures && showVideos;
}

/** The With video filter shows only with video features on and a song that has one. */
export function showsVideoFilter(tracks, videoFeatures) {
  return videoFeatures && tracks.some((t) => t.hasVideo);
}

/**
 * Videos in the cover `spots` (the elements the cover's image sits in);
 * `urlOf(trackId)` gives a video's address. A spot's video loads only while
 * the spot is on screen (the lyrics view's, while that view is open).
 */
export function createCoverVideos(spots, urlOf) {
  const reduceMotion = window.matchMedia?.("(prefers-reduced-motion: reduce)");
  const videos = spots.map((spot) => {
    const video = document.createElement("video");
    video.className = "cover-video";
    video.muted = true;
    video.playsInline = true;
    video.preload = "metadata";
    video.disablePictureInPicture = true;
    video.setAttribute("aria-hidden", "true");
    video.hidden = true;
    spot.append(video);
    return video;
  });
  const seeks = new Map(videos.map((video) => [video, { lead: FIRST_LEAD, began: 0, landed: -Infinity, started: false }]));
  const visible = spots.map(() => true);
  let shown = null; // the address the videos have
  let failed = null; // an address that wouldn't play: its song shows its cover
  let lastPosition = 0;
  let lastPlaying = false;
  let offset = 0; // the shown video's time at the song's start, in ms

  function unload(video) {
    video.pause();
    video.hidden = true;
    video.removeAttribute("src");
    video.load();
  }

  /** Load or unload each video for what's shown and where it's on screen; follow the song. */
  function sync() {
    videos.forEach((video, i) => {
      if (!shown || !visible[i]) {
        if (video.hasAttribute("src")) unload(video);
        return;
      }
      if (video.getAttribute("src") !== shown) {
        video.src = shown;
        video.hidden = false;
        seeks.set(video, { lead: FIRST_LEAD, began: 0, landed: -Infinity, started: false });
      }
      const length = Number.isFinite(video.duration) ? video.duration : Infinity;
      const seek = seeks.get(video);
      const settling = lastPlaying && performance.now() - seek.landed < SETTLE_MS;
      const busy = video.seeking || video.readyState === HTMLMediaElement.HAVE_NOTHING || settling;
      const target = seekTarget(video.currentTime, lastPosition, busy, offset, length, lastPlaying ? seek.lead : 0);
      if (target != null) video.currentTime = target;
      const moving = shouldPlay(lastPlaying, lastPosition, offset, length);
      if (moving && video.paused) video.play().catch(() => {});
      if (!moving && !video.paused) video.pause();
    });
  }

  function hide() {
    shown = null;
    document.documentElement.removeAttribute("data-video");
    document.documentElement.style.removeProperty("--video-aspect");
    sync();
  }

  for (const video of videos) {
    // The full view shows the video in its own shape.
    video.addEventListener("loadedmetadata", () => {
      if (video.videoWidth && video.videoHeight) {
        document.documentElement.style.setProperty("--video-aspect", String(video.videoWidth / video.videoHeight));
      }
      sync();
    });
    video.addEventListener("seeking", () => {
      seeks.get(video).began = performance.now();
    });
    video.addEventListener("seeked", () => {
      const seek = seeks.get(video);
      seek.landed = performance.now();
      seek.lead = seekLead(seek.landed - seek.began);
    });
    video.addEventListener("error", () => {
      if (!shown || video.getAttribute("src") !== shown) return;
      failed = shown;
      hide();
    });
  }

  if (typeof IntersectionObserver === "function") {
    const watch = new IntersectionObserver((entries) => {
      for (const entry of entries) visible[spots.indexOf(entry.target)] = entry.isIntersecting;
      sync();
    });
    for (const spot of spots) watch.observe(spot);
  }

  return {
    /** Show `track`'s video (or its cover), playing or paused; `enabled` is Show videos. */
    show(track, playing, enabled) {
      const url = track?.hasVideo && enabled && !reduceMotion?.matches ? urlOf(track.id) : null;
      lastPlaying = playing;
      offset = track?.videoOffsetMs ?? 0;
      if (!url || url === failed) {
        if (shown) hide();
        return;
      }
      if (url !== shown) {
        shown = url;
        document.documentElement.setAttribute("data-video", "");
      }
      sync();
    },
    /** The song's position changed (playing, or a seek). */
    position(positionMs, playing) {
      lastPosition = positionMs;
      lastPlaying = playing;
      if (shown) sync();
    },
  };
}

/**
 * Videos in mpv's own window (Linux, where the backend finds mpv), with the same
 * calls as createCoverVideos. The backend follows the song; a null id closes the
 * window.
 */
export function createMpvVideo(invoke) {
  const reduceMotion = globalThis.matchMedia?.("(prefers-reduced-motion: reduce)");
  let id = null;

  function send(playing, positionMs) {
    Promise.resolve(invoke("mpv_video", { id, playing, positionMs: Math.max(0, Math.round(positionMs)) })).catch(() => {});
  }

  return {
    /** Show `track`'s video, or close the window; `enabled` is Show videos. */
    show(track, playing, enabled) {
      const next = track?.hasVideo && enabled && !reduceMotion?.matches ? track.id : null;
      if (next === id) return;
      id = next;
      if (id === null) send(playing, 0);
    },
    /** The song's position changed (playing, or a seek). */
    position(positionMs, playing) {
      if (id !== null) send(playing, positionMs);
    },
  };
}
