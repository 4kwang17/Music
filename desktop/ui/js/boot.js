// Runs before the page draws: switch on the look and accent last used, so the
// window doesn't flash Dusk first. The settings still win once they arrive
// (main.js). Same rules as applyAppearance in appearance.js, without imports.
(() => {
  let saved = null;
  try {
    saved = JSON.parse(localStorage.getItem("music-player.appearance"));
  } catch {
    // No storage: Dusk until the settings arrive.
  }
  const links = [...document.querySelectorAll("link[data-look]")];
  const chosen = links.find((link) => link.dataset.look === saved?.look);
  // Not yet loaded here; main.js checks it arrived once the settings come.
  if (chosen) {
    for (const link of links) link.media = link === chosen ? "all" : "not all";
  }
  document.documentElement.dataset.accent = typeof saved?.accent === "string" ? saved.accent : "own";
})();
