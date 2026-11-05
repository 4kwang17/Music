#!/usr/bin/env bash
# CPU used by each app's processes over N seconds, in % of one core (as top counts).
#   ./measure.sh 20            # the app (WebKit + mpv) and the egui test, whichever runs
set -euo pipefail
seconds=${1:-20}
names=(music-desktop WebKitWebProcess WebKitGPUProcess WebKitNetworkProcess mpv egui-test)
tick=$(getconf CLK_TCK)

sample() {
  for name in "${names[@]}"; do
    # The kernel keeps 15 characters of a process name (WebKitWebProcess → WebKitWebProces).
    for pid in $(pgrep -x "${name:0:15}" 2>/dev/null || true); do
      stat=$(cat "/proc/$pid/stat" 2>/dev/null) || continue
      rest=${stat##*) }
      read -ra f <<<"$rest"
      echo "$name $pid $(( f[11] + f[12] ))"
    done
  done
}

before=$(sample)
sleep "$seconds"
after=$(sample)

echo "CPU over ${seconds}s (% of one core):"
join <(echo "$before" | awk '{print $1":"$2, $3}' | sort) <(echo "$after" | awk '{print $1":"$2, $3}' | sort) |
  awk -v s="$seconds" -v t="$tick" '{split($1, k, ":"); used[k[1]] += ($3 - $2) / t / s * 100}
       END {for (n in used) {printf "  %-22s %5.1f%%\n", n, used[n]; total += used[n]} printf "  %-22s %5.1f%%\n", "total", total}'
