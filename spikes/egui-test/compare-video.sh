#!/usr/bin/env bash
# The big video four ways, 20 s each: drawn by the Intel or the NVIDIA GPU,
# with mpv's default or fast profile. Keep each window in front while it runs.
#   ./compare-video.sh          all four
#   ./compare-video.sh NVIDIA   only the runs whose name has "NVIDIA"
cd "$(dirname "$0")"
bin=./target/release/egui-test
only=${1:-}
# Render offload: the NVIDIA GPU draws, the Intel one shows it (as on any hybrid laptop)
nvidia=(env __NV_PRIME_RENDER_OFFLOAD=1 __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/10_nvidia.json)

run() {
  [[ -n $only && $1 != *"$only"* ]] && return
  echo "== $1"
  shift
  "$@" --video --seconds 20 2>&1 | grep -E "window drawn by|mpv:|final:|Error" | tail -3
}

run "Intel, default"  "$bin"
run "Intel, fast"     "$bin" --fast
run "NVIDIA, default" "${nvidia[@]}" "$bin"
run "NVIDIA, fast"    "${nvidia[@]}" "$bin" --fast
