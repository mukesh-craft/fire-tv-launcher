#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 1 || $# -gt 4 ]]; then
    echo "Usage: $0 <snapshot-label> [samples=10] [interval-seconds=1] [SurfaceFlinger-layer]" >&2
    exit 2
fi
label=$1
samples=${2:-10}
interval=${3:-1}
layer=${4:-}
package=com.example.firetvlauncher
[[ $label =~ ^[a-zA-Z0-9_-]+$ && $samples =~ ^[1-9][0-9]{0,2}$ && $interval =~ ^[0-9]+(\.[0-9]+)?$ ]] || exit 2
adb get-state >/dev/null
if [[ -n $layer ]]; then
    # SurfaceFlinger layer names can contain spaces and punctuation.
    # Quote them for the device shell, which interprets adb shell arguments.
    layer="'${layer//\'/\'\\\'\'}'"
fi
result=$(mktemp -d "${TMPDIR:-/tmp}/firetv-${label}.XXXXXX")
echo "Writing measurements to $result"
{
    echo "start_utc=$(date -u +%FT%TZ)"
    for prop in ro.product.model ro.build.display.id ro.product.cpu.abilist; do
        printf '%s=' "$prop"
        adb shell getprop "$prop"
    done
    adb shell wm size
    adb shell dumpsys package "$package" | awk '/versionCode=|versionName=|primaryCpuAbi=/{print}'
} > "$result/device.txt"

echo "Put the launcher into the chosen scenario before starting the capture."
read -r -p "Press Enter to sample: "
for ((i=1; i<=samples; ++i)); do
    adb shell dumpsys meminfo --package "$package" > "$result/memory-$i.txt"
    adb shell dumpsys cpuinfo | awk -v pkg="$package" 'index($0,pkg)' > "$result/cpu-$i.txt"
    if [[ -n $layer ]]; then
        adb shell dumpsys SurfaceFlinger --latency "$layer" > "$result/surface-$i.txt"
    fi
    if ((i < samples)); then sleep "$interval"; fi
done
echo "Done. Compare total PSS, native and Java heap, and any Graphics/mtrack counters the device reports."
