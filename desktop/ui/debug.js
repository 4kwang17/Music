// Temporary page for checking the backend; replaced by the real UI.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

async function refresh() {
  const lib = await invoke("get_library");
  document.getElementById("library").textContent =
    `${lib.tracks.length} tracks · root: ${lib.root} · scanning: ${lib.scanning} · audioError: ${lib.audioError}`;
  try {
    document.getElementById("state").textContent = JSON.stringify(await invoke("get_state"));
  } catch (e) {
    document.getElementById("state").textContent = `state error: ${e}`;
  }
}

listen("library-changed", refresh);
listen("player-state", refresh);
refresh();
