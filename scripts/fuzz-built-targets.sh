#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Runs fuzz targets that are built already (the ClusterFuzzLite build), each for the same time, and fails unless every one of them ran.
#
#   fuzz-built-targets.sh BUILD CORPUS SECONDS CRASHES
#
# BUILD: the folder with the built targets. CORPUS: one folder per target, read and grown. SECONDS: the time of all targets together on one CPU;
# as many run side by side as there are CPUs. CRASHES: inputs that made a target fail.
#
# Why not the run step of ClusterFuzzLite (#978): it looks for its last corpus in the list of all stored files of the repository, once per target, and turns
# pages until it has seen as many as were counted at the start. If one is deleted meanwhile it never stops: 4992 pages, 30 minutes, then GitHub refused.
#
# FUZZ_TARGETS: the folder with the sources, one .rs a target (default fuzz/fuzz_targets). FUZZ_RUN: a command put before each target (a container).
set -uo pipefail
[ $# = 4 ] || { sed -n '3,8p' "$0"; exit 2; }
build=$1 corpus=$2 seconds=$3 crashes=$4
sources=${FUZZ_TARGETS:-fuzz/fuzz_targets}
case $seconds in '' | *[!0-9]* | 0) echo "SECONDS must be a positive number, not '$seconds'" >&2; exit 2 ;; esac
mapfile -t targets < <(find "$sources" -maxdepth 1 -name '*.rs' -printf '%f\n' | sed 's/\.rs$//' | sort)
[ "${#targets[@]}" -gt 0 ] || { echo "no targets in $sources" >&2; exit 2; }
mkdir -p "$corpus" "$crashes"
jobs=${FUZZ_JOBS:-$(nproc)}
each=$((seconds * jobs / ${#targets[@]}))
[ "$each" -ge 10 ] || each=10
[ "$each" -le "$seconds" ] || each=$seconds
echo "${#targets[@]} targets, $each s each, $jobs side by side"

one() {
    local t=$1 log=$crashes/$1.log rc runs
    mkdir -p "$corpus/$t"
    [ -x "$build/$t" ] || { echo "FAIL $t: not built"; return 1; }
    # The limit is for a target that does not stop by itself; libFuzzer ends at -max_total_time.
    # shellcheck disable=SC2086 # FUZZ_RUN is a command with its arguments
    timeout -k 30 $((each + 300)) ${FUZZ_RUN:-} "$build/$t" -max_total_time="$each" -timeout=60 -rss_limit_mb=2560 -print_final_stats=1 \
        -artifact_prefix="$crashes/$t-" "$corpus/$t" > "$log" 2>&1
    rc=$?
    runs=$(sed -n 's/^stat::number_of_executed_units: *//p' "$log" | tail -1)
    if [ "$rc" != 0 ]; then
        echo "FAIL $t: exit $rc, ${runs:-no} inputs"; tail -40 "$log" | sed 's/^/    /'
        return 1
    fi
    [ "${runs:-0}" -gt 0 ] || { echo "FAIL $t: ended well but ran no input"; return 1; }
    echo "ok   $t: $runs inputs, corpus $(find "$corpus/$t" -type f | wc -l)"
}

running=0 bad=0
for t in "${targets[@]}"; do
    if [ "$running" -ge "$jobs" ]; then wait -n || bad=$((bad + 1)); running=$((running - 1)); fi
    one "$t" &
    running=$((running + 1))
done
while [ "$running" -gt 0 ]; do wait -n || bad=$((bad + 1)); running=$((running - 1)); done
echo "$((${#targets[@]} - bad)) of ${#targets[@]} targets ran clean"
# The inputs of all targets together, from libFuzzer's own counts: the release page reads this line from the job log.
if [ "$bad" = 0 ]; then
    echo "release-figure: fuzz_inputs=$(for t in "${targets[@]}"; do sed -n 's/^stat::number_of_executed_units: *//p' "$crashes/$t.log" | tail -n 1; done \
        | awk '{ n += $1 } END { printf "%.0f", n }')"
fi
[ "$bad" = 0 ]
