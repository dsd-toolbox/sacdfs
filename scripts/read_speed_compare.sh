#!/bin/bash
# Read speed of a release against this tree (#528, #1034), all in one job: builds both with the same compiler and options,
# writes long synthetic discs, reads them in turns through mounts of both (scripts/read_speed.py), and cleans up.
#   forge try REPO REF -- "perf: bash scripts/read_speed_compare.sh v0.11.1"
#   read_speed_compare.sh BASE_TAG [PASSES] [MINUTES]     defaults: 5 passes, discs of 20 minutes; "3 1" is a quick trial
# BASE_TAG is a vX.Y.Z tag of the public repository; the other build is the tree this script is in.
# Limits: 8 CPUs; it plans for 15 minutes of reading, with fewer passes (never under 3) if the host
# is slow, and stops itself 40 minutes after its start, the builds included; about 5 GB in ./read-speed-work, which is always removed.
set -euo pipefail
LIMIT=2400 READING=900 # seconds
[ -n "${RSC_BOUNDED:-}" ] || exec env RSC_BOUNDED=1 timeout --signal=TERM --kill-after=60 $LIMIT bash "$0" "$@"
tag=${1:?base tag} passes=${2:-5} minutes=${3:-20}
printf '%s\n' "$tag" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' || { echo "not a vX.Y.Z tag: $tag"; exit 2; }
for c in cargo rustc python3 taskset fusermount3; do command -v "$c" >/dev/null || { echo "$c is missing"; exit 2; }; done
cd "$(dirname "$0")/.."
root=$PWD work=$PWD/read-speed-work
# shellcheck disable=SC2329
cleanup() {
    rc=$?
    trap - EXIT
    # a mount left over by a stopped read; only below this folder
    while read -r m; do fusermount3 -uz "$m" || true; done < <(cut -d' ' -f2 /proc/self/mounts | grep "^$work/" || true)
    git worktree remove --force "$work/base" 2>/dev/null || true
    if grep -q " $work/" /proc/self/mounts; then echo "WARNING: something is still mounted below $work, it stays"; else rm -rf "$work"; fi
    exit "$rc"
}
trap cleanup EXIT
trap 'echo "STOPPED before the end: what is printed above is incomplete"; exit 143' INT TERM
[ ! -e "$work" ] || { echo "$work exists already"; trap - EXIT; exit 2; }
mkdir -p "$work/tmp"
export TMPDIR=$work/tmp CARGO_BUILD_JOBS=8
step() { printf '== %s  %s\n' "$(date +%T)" "$1"; }
cpus=$(python3 -I -c 'import os; print(",".join(map(str, sorted(os.sched_getaffinity(0))[:8])))')
pin=(taskset -c "$cpus")

step "building $tag and $(git rev-parse --short HEAD)"
lscpu | grep -E '^(Model name|CPU\(s\)|Thread|Core)'
echo "CPUs used: $cpus"
git rev-parse -q --verify "refs/tags/$tag" >/dev/null || git fetch -q --depth=1 https://github.com/dsd-toolbox/sacdfs "refs/tags/$tag:refs/tags/$tag"
git worktree add -q -f "$work/base" "$tag"
RUSTUP_TOOLCHAIN=${RUSTUP_TOOLCHAIN:-$(rustup show active-toolchain 2>/dev/null | cut -d' ' -f1)}
if [ -n "$RUSTUP_TOOLCHAIN" ]; then export RUSTUP_TOOLCHAIN; else unset RUSTUP_TOOLCHAIN; fi
rustc -V
for b in base head; do
    dir=$root; [ $b = base ] && dir=$work/base
    (cd "$dir" && CARGO_TARGET_DIR=$work/target-$b "${pin[@]}" cargo build --release --locked -q)
    cp "$work/target-$b/release/sacdfs" "$work/sacdfs-$b"; rm -rf "$work/target-$b"
done
echo "A = $tag: $("$work/sacdfs-base" --version); B = this tree: $("$work/sacdfs-head" --version)"

step "writing three discs of $minutes minutes"
disc() { "${pin[@]}" python3 -I scripts/play-disc.py "$work/$1.iso" --first $((minutes * 5)) --others $((minutes * 5)) --tracks 12 "${@:2}"; }
disc plain --stereo
echo -n "stereo: "; disc dst2 --dst-stereo --music-like
echo -n "6 channels: "; disc dst6 --music-like
echo "Real discs for comparison: 0.35 to 0.48 of plain DSD (16 areas of the lab's library, stereo and 6 channels). How the decoding work was matched: MUSIC_FRAMES in play-disc.py."
stat -c '%n %s' "$work"/*.iso | awk '{sub(".*/", "", $1); printf "%s: %.2f GB\n", $1, $2 / 1e9}'

step "how fast is this host?"
# The discs are in memory before the first read, so the figures are sacdfs's own and not the disk's.
cat "$work"/*.iso > /dev/null
# How long will it take? One 6-channel track, the slowest case, read once; the other cases count by their amount of audio.
mkdir "$work/probe"
"${pin[@]}" "$work/sacdfs-head" --index-cache off --format dsf "$work/dst6.iso" "$work/probe" 2> "$work/probe.log" || { cat "$work/probe.log"; exit 1; }
start=$(date +%s%N)
"${pin[@]}" cat "$work"/probe/dst6/Multichannel/01*.dsf > /dev/null
one=$((($(date +%s%N) - start) / 1000000)) # ms for 1 of 12 tracks
fusermount3 -u "$work/probe"
# per pass: 2 builds; as DSF 12 tracks of 6 channels and a third of that for DST stereo; WAV not quite twice the time of DSF; plain DSD
# little: together 4 times the 6-channel DSF, and a tenth on top: 12 * 2 * 4.4 = 106 tracks a pass
estimate() { echo $((one * 106 * $1 / 1000)); }
left=$((LIMIT - 120 - SECONDS)) wanted=$passes
[ "$left" -lt "$READING" ] || left=$READING
while [ "$passes" -gt 3 ] && [ "$(estimate "$passes")" -gt "$left" ]; do passes=$((passes - 1)); done
echo "one track in $((one / 1000)).$(printf %03d $((one % 1000))) s; $passes passes take about $(estimate "$passes") s, the limit is $left s"
[ "$passes" = "$wanted" ] || echo "NOTE: $passes passes, not $wanted: this host is too slow for more within the limit"
step "reading, $passes passes, builds in turns"
echo "The discs lie in memory (page cache) while they are read: the speeds are sacdfs's own, not those of a disk or a network."
"${pin[@]}" python3 -I scripts/read_speed.py "$work/sacdfs-base,$work/sacdfs-head" "$passes" --cold-only --where "image in memory" \
    "plain DSD stereo=Stereo:$work/plain.iso" "DST stereo=Stereo:$work/dst2.iso" "DST 6-channel=Multichannel:$work/dst6.iso"
step "done"
