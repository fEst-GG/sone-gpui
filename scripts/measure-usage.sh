#!/usr/bin/env bash
# Prints the CPU, memory and GPU memory a running SONE uses, summed over its process tree.
#
#   scripts/measure-usage.sh [PID|NAME] [SECONDS]
#
# NAME defaults to sone-gpui (the native app); use `sone` for the Tauri app, whose WebKit
# processes are its children and are counted with it. SECONDS defaults to 10.
set -euo pipefail

target=${1:-sone-gpui}
duration=${2:-10}

if [[ $target =~ ^[0-9]+$ ]]; then
    root=$target
else
    root=$(pgrep -o -x "$target" || true)
fi
if [[ -z $root || ! -d /proc/$root ]]; then
    echo "no running process: $target" >&2
    exit 1
fi

collect_tree() {
    local pid=$1
    echo "$pid"
    for child in $(cat /proc/"$pid"/task/*/children 2>/dev/null); do
        collect_tree "$child"
    done
}

read_cpu_ticks() {
    for pid in "$@"; do
        awk '{print $14 + $15}' /proc/"$pid"/stat 2>/dev/null || true
    done | awk '{sum += $1} END {print sum + 0}'
}

read_pss_kib() {
    for pid in "$@"; do
        awk '/^Pss:/ {print $2}' /proc/"$pid"/smaps_rollup 2>/dev/null || true
    done | awk '{sum += $1} END {print sum + 0}'
}

# DRM drivers that publish fdinfo (amdgpu, i915, xe, nouveau, msm, ...) report memory per client;
# each client is counted once even when several file descriptors share it.
read_drm_kib() {
    for pid in "$@"; do
        for info in /proc/"$pid"/fdinfo/*; do
            awk '/^drm-client-id:/ {id = $2}
                 /^drm-(total|resident)-[a-z0-9]+:/ && $3 == "KiB" {kib += $2}
                 /^drm-(total|resident)-[a-z0-9]+:/ && $3 == "MiB" {kib += $2 * 1024}
                 END {if (id != "") print id, kib}' "$info" 2>/dev/null || true
        done
    done | sort -u -k1,1 | awk '{sum += $2} END {print sum + 0}'
}

# The proprietary NVIDIA driver publishes no fdinfo memory; nvidia-smi lists it per process.
read_nvidia_mib() {
    command -v nvidia-smi >/dev/null || { echo 0; return; }
    local pids=" $* "
    nvidia-smi 2>/dev/null | awk -v pids="$pids" '
        /MiB \|$/ && $5 ~ /^[0-9]+$/ && index(pids, " " $5 " ") {
            value = $(NF - 1); sub("MiB", "", value); sum += value
        }
        END {print sum + 0}'
}

mapfile -t pids < <(collect_tree "$root")
ticks_per_second=$(getconf CLK_TCK)
start_ticks=$(read_cpu_ticks "${pids[@]}")
sleep "$duration"
end_ticks=$(read_cpu_ticks "${pids[@]}")

cpu=$(awk -v a="$start_ticks" -v b="$end_ticks" -v hz="$ticks_per_second" -v s="$duration" \
    'BEGIN {printf "%.1f", (b - a) * 100 / hz / s}')
pss_mib=$(( $(read_pss_kib "${pids[@]}") / 1024 ))
gpu_mib=$(( $(read_drm_kib "${pids[@]}") / 1024 + $(read_nvidia_mib "${pids[@]}") ))
names=$(for pid in "${pids[@]}"; do cat /proc/"$pid"/comm 2>/dev/null; done | sort | uniq -c |
    awk '{printf "%s%s×%s", sep, $2, $1; sep = ", "}')

echo "processes:  $names"
echo "CPU:        $cpu % of one core (average over $duration s)"
echo "memory:     $pss_mib MB (PSS)"
echo "GPU memory: $gpu_mib MB"
