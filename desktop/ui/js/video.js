// A song's video in place of its cover: a muted <video> over the cover in the
// now-playing panel and the full-window lyrics view, following the player
// (the sound is always the audio file, through the engine).

/** How far the video may drift from the song before it's moved, in seconds. */
const DRIFT = 0.25;

/**
 * Where to move the video, in seconds, or null when it's close enough to the
 * song's position. Paused or playing, a seek is followed.
 */
export function seekTarget(videoTime, positionMs, _playing) {
  const target = positionMs / 1000;
  return Math.abs(videoTime - target) > DRIFT ? target : null;
}

/**
 * Videos in the cover `spots` (the elements the cover's image sits in);
 * `urlOf(trackId)` gives a video's address.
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
  let shown = null; // the address the videos have
  let failed = null; // an address that wouldn't play: its song shows its cover

  function hide() {
    shown = null;
    document.documentElement.removeAttribute("data-video");
    for (const video of videos) {
      video.pause();
      video.hidden = true;
      video.removeAttribute("src");
      video.load();
    }
  }

  for (const video of videos) {
    video.addEventListener("error", () => {
      if (!shown) return;
      failed = shown;
      hide();
    });
  }

  return {
    /** Show `track`'s video (or its cover), playing or paused; `enabled` is Show videos. */
    show(track, playing, enabled) {
      const url = track?.hasVideo && enabled && !reduceMotion?.matches ? urlOf(track.id) : null;
      if (!url || url === failed) {
        if (shown) hide();
        return;
      }
      if (url !== shown) {
        shown = url;
        for (const video of videos) {
          video.src = url;
          video.hidden = false;
        }
        document.documentElement.setAttribute("data-video", "");
      }
      for (const video of videos) {
        if (playing) video.play().catch(() => {});
        else video.pause();
      }
    },
    /** The song's position changed (playing, or a seek). */
    position(positionMs, playing) {
      if (!shown) return;
      for (const video of videos) {
        const target = seekTarget(video.currentTime, positionMs, playing);
        if (target != null) video.currentTime = target;
        if (playing && video.paused) video.play().catch(() => {});
      }
    },
  };
}
