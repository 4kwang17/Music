// Runs before the page draws: switch on the look and accent last used, so the
// window doesn't flash Material Grey first. The settings still win once they arrive
// (main.js). Same rules as applyAppearance in appearance.js, without imports.
(() => {
  let saved = null;
  try {
    saved = JSON.parse(localStorage.getItem("music-player.appearance"));
  } catch {
    // No storage: Material Grey (on in index.html) until the settings arrive.
  }
  const links = [...document.querySelectorAll("link[data-look]")];
  // Japanese Anime became Konosuba. A removed look (Dusk) matches no link, so
  // Material Grey, on in index.html, stays on.
  const look = saved?.look === "anime" ? "konosuba" : saved?.look;
  const chosen = links.find((link) => link.dataset.look === look);
  // Not yet loaded here; main.js checks it arrived once the settings come.
  if (chosen) {
    for (const link of links) link.media = link === chosen ? "all" : "not all";
  }
  document.documentElement.dataset.accent = typeof saved?.accent === "string" ? saved.accent : "own";
  if (look === "konosuba") {
    const character = ["megumin", "aqua", "darkness"].includes(saved?.character) ? saved.character : "megumin";
    document.documentElement.dataset.character = character;
  }
})();
