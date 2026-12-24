#!/bin/bash
# Which commit made plain DSD reads slower (#1034)? Builds several commits of the public repository with one compiler, in one
# and the same folder, and measures them in turns in one run (scripts/read_cost.py: cost per mount, per opened file, per byte).
#   forge try REPO REF -- "perf: bash scripts/read_cost_commits.sh ROUNDS COMMIT..."      full commit ids, oldest first
# The first commit is the base; it is measured a second time as "control", which shows the error of the method itself.
# Limits: 8 CPUs; stops itself after 35 minutes; about 5 GB in ./read-cost-work, which is always removed.
set -euo pipefail
[ -n "${RCC_BOUNDED:-}" ] || exec env RCC_BOUNDED=1 timeout --signal=TERM --kill-after=60 35m bash "$0" "$@"
rounds=${1:?rounds}; shift
[ $# -ge 2 ] || { echo "at least two commits, to compare them"; exit 2; }
for c in "$@"; do printf '%s\n' "$c" | grep -Eq '^[0-9a-f]{40}$' || { echo "not a full commit id: $c"; exit 2; }; done
for c in cargo rustc python3 taskset fusermount3; do command -v "$c" >/dev/null || { echo "$c is missing"; exit 2; }; done
cd "$(dirname "$0")/.."
work=$PWD/read-cost-work
# shellcheck disable=SC2329
cleanup() {
    rc=$?
    trap - EXIT
    while read -r m; do fusermount3 -uz "$m" || true; done < <(cut -d' ' -f2 /proc/self/mounts | grep "^$work/" || true)
    if grep -q " $work/" /proc/self/mounts; then echo "WARNING: something is still mounted below $work, it stays"; else rm -rf "$work"; fi
    exit "$rc"
}
[ ! -e "$work" ] || { echo "$work exists already"; exit 2; }
trap cleanup EXIT
trap 'echo "STOPPED before the end: what is printed above is incomplete"; exit 143' INT TERM
mkdir -p "$work/tmp" "$work/src" "$work/disc"
export TMPDIR=$work/tmp CARGO_BUILD_JOBS=8 CARGO_TARGET_DIR=$work/target
step() { printf '== %s  %s\n' "$(date +%T)" "$1"; }
cpus=$(python3 -I -c 'import os; print(",".join(map(str, sorted(os.sched_getaffinity(0))[:8])))')
pin=(taskset -c "$cpus")
RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-$(rustup show active-toolchain 2>/dev/null | cut -d' ' -f1)}
if [ -n "$RUSTUP_TOOLCHAIN" ]; then export RUSTUP_TOOLCHAIN; else unset RUSTUP_TOOLCHAIN; fi

step "building $# commits"
lscpu | grep -E '^Model name'; echo "CPUs used: $cpus"; rustc -V
git init -q "$work/src"
args=() i=0
for c in "$@"; do
    git -C "$work/src" fetch -q --depth=1 https://github.com/dsd-toolbox/sacdfs "$c"
    git -C "$work/src" checkout -q --detach FETCH_HEAD
    (cd "$work/src" && "${pin[@]}" cargo build --release --locked -q)
    name=$i-${c:0:8}; cp "$CARGO_TARGET_DIR/release/sacdfs" "$work/sacdfs-$name"; args+=("$name=$work/sacdfs-$name")
    echo "$(date +%T) $name: $(git -C "$work/src" log -1 --format=%s | cut -c1-90)"
    i=$((i + 1))
done
rm -rf "$CARGO_TARGET_DIR"
first=${args[0]#*=}; cp "$first" "$work/sacdfs-control"; args+=("control=$work/sacdfs-control")

step "writing the discs"
cp tests/corpus/images/dsd-stereo-mch-2048.iso "$work/disc/tiny.iso"
"${pin[@]}" python3 -I scripts/play-disc.py "$work/disc/many.iso" --stereo --first 1 --others 1 --tracks 90
"${pin[@]}" python3 -I scripts/play-disc.py "$work/disc/long.iso" --stereo --first 2400 --others 1 --tracks 2
cat "$work"/disc/*.iso > /dev/null # in memory before the first read

step "measuring, $rounds rounds"
"${pin[@]}" python3 -I scripts/read_cost.py "$rounds" "$work/disc/tiny.iso" "$work/disc/many.iso" "$work/disc/long.iso" "${args[@]}"
step "done"
