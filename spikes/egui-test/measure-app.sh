#!/usr/bin/env bash
# The app (WebKit) in the full lyrics view of the test song, measured by itself:
# it starts, plays the song, opens the view, and after it settles, counts CPU
# per process and WebKit's busiest threads, then quits.
#   ./measure-app.sh            the usual way (the Intel GPU)
#   ./measure-app.sh nvidia     drawn by the NVIDIA GPU (render offload)
#   ./measure-app.sh intel lite without the costly blurs (CSS put in by the test)
#   ./measure-app.sh intel full novideo   with Show videos off for the run (settings restored after)
cd "$(dirname "$0")/../.."
log=${TMPDIR:-/tmp}/measure-app.log
extra=()
if [[ ${1:-} == nvidia ]]; then
  extra=(__NV_PRIME_RENDER_OFFLOAD=1 __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/10_nvidia.json)
fi
if [[ ${3:-} == novideo ]]; then
  settings=~/.config/com.musicplayer.desktop/settings.json
  cp "$settings" "$settings.measure-backup"
  trap 'mv "$settings.measure-backup" "$settings"' EXIT
  python3 -c 'import json,sys; p=sys.argv[1]; d=json.load(open(p)); d["showVideos"]=False; json.dump(d, open(p,"w"), indent=2)' "$settings"
fi
lite=""
if [[ ${2:-} == lite ]]; then
  # The moving cover without its 72px blur (as if pre-blurred), no frosted blur over
  # moving or hidden content (the pane, and the Glass look's panels and page).
  lite='.lv-backdrop::before{filter:none!important} .lv-glass,.lv-stage,.panel,.player,.menu,.dialog{backdrop-filter:none!important} body::before{filter:none!important}'
fi
read -r -d '' js <<'EOF'
(async () => {
  const lite = "__LITE__";
  if (lite) { const s = document.createElement("style"); s.textContent = lite; document.head.append(s); }
  const invoke = window.__TAURI__.core.invoke;
  const library = await invoke("get_library");
  const song = library.tracks.find((t) => t.file.includes("LdysS4v7aoY") && !t.file.includes(".video."));
  await invoke("play_context", { trackIds: [song.id], startIndex: 0 });
  setTimeout(() => document.getElementById("lyrics-expand").click(), 1500);
  // Count the page's own frames each 5 s (what the eye sees), after the view has opened.
  await new Promise((r) => setTimeout(r, 4000));
  let times = [];
  let last = performance.now();
  const frame = (now) => { times.push(now - last); last = now; requestAnimationFrame(frame); };
  requestAnimationFrame(frame);
  setInterval(() => {
    const t = times; times = [];
    const sorted = [...t].sort((a, b) => a - b);
    const median = sorted[sorted.length >> 1] || 0;
    const total = t.reduce((a, b) => a + b, 0);
    const fps = total ? (t.length * 1000) / total : 0;
    const dropped = t.filter((ms) => ms > 1.5 * median).length;
    invoke("perf_log", { line: `${fps.toFixed(1)} fps, median ${median.toFixed(1)} ms, worst ${(sorted.at(-1) || 0).toFixed(1)} ms, ${dropped} dropped, view open: ${document.getElementById("lyrics-view")?.hidden === false}` });
  }, 5000);
})();
EOF
# The app needs the test hook: git apply spikes/egui-test/perf-hook.patch (undo with git apply -R).
cargo build --release -p music-desktop 2>&1 | tail -1
js=${js/__LITE__/$lite}
env "${extra[@]}" MUSIC_PERF_JS="$js" ./target/release/music-desktop >"$log" 2>&1 &
app=$!
sleep 14
spikes/egui-test/measure.sh 20
web=$(pgrep -x WebKitWebProces | head -1)
if [[ -n $web ]]; then
  echo "WebKit's busiest threads:"
  top -H -b -d 3 -n 2 -p "$web" | awk '/^top -/{n++} n==2' | sed -n 8,12p | awk '{printf "  %-20s %s%%\n", $12, $9}'
  echo "WebKit's GPU device: $(ls -l /proc/$web/fd 2>/dev/null | grep -o '/dev/dri/renderD[0-9]*' | sort -u | tr '\n' ' ')"
fi
echo "the page's own frame rate (each 5 s):"
grep "^PERF" "$log" | tail -5 | sed 's/^PERF /  /' || true
grep -q "^PERF" "$log" || { echo "  (none; the log says:)"; tail -5 "$log"; }
kill "$app" 2>/dev/null
wait "$app" 2>/dev/null
