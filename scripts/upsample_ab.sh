#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Speed of the upsampled view's conversion, a release against this tree (#1210): builds `dsf_upsample` of both,
# then runs scripts/upsample_engine_speed.py on them in turns, so that a change of the machine's load meets both.
# Run in a source tree with /dev/fuse (the input is a track read through a mount):
#   scripts/upsample_ab.sh BASE_TAG [ROUNDS [SECONDS [RATES]]]      for example v0.12.5 5 20 "128 256"
# Each line of the result: rate, CPUs, median times real time of the base and of this tree, and the change of the time.
set -euo pipefail
tag=${1:?base tag}
printf '%s\n' "$tag" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' || { echo "not a vX.Y.Z tag: $tag"; exit 2; }
rounds=${2:-5} seconds=${3:-20} rates=${4:-128 256}
work=$(mktemp -d)
cleanup() {
  fusermount3 -u "$work/mnt" 2>/dev/null || true
  git worktree remove --force "$work/base" 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT
echo "host: $(uname -m), $(nproc) CPUs, $(lscpu | sed -n 's/^Model name: *//p' | head -n 1)"
git rev-parse -q --verify "refs/tags/$tag" >/dev/null || git fetch -q --depth=1 https://github.com/dsd-toolbox/sacdfs "refs/tags/$tag:refs/tags/$tag"
git worktree add -f "$work/base" "$tag" >/dev/null 2>&1
# One build folder for both: what they have in common is compiled once.
export CARGO_TARGET_DIR="$work/target"
(cd "$work/base" && cargo build --release --locked -q --example dsf_upsample --bin sacdfs)
cp "$work/target/release/examples/dsf_upsample" "$work/dsf-base"
cp "$work/target/release/sacdfs" "$work/sacdfs"
cargo build --release --locked -q --example dsf_upsample
cp "$work/target/release/examples/dsf_upsample" "$work/dsf-head"
mkdir "$work/mnt"
"$work/sacdfs" --index-cache off tests/corpus/images/dsd-stereo-mch-2048.iso "$work/mnt"
find "$work/mnt" -path '*/Stereo/*.dsf' | sort | head -n 1 | xargs -d '\n' -I{} cp {} "$work/in.dsf"
[ -s "$work/in.dsf" ] || { echo "no stereo DSF in the mount"; exit 1; }
base="$work/dsf-base" head="$work/dsf-head"
cmp -s "$base" "$head" && { echo "both programs are the same file"; exit 1; }
echo "base $tag, head $(git rev-parse --short HEAD); $rounds rounds of $seconds s of stereo DSD64"
echo "| Output | CPUs | $tag (x real time) | this tree (x real time) | time |"
for rate in $rates; do
  for cpus in "" 0; do
    : > "$work/b"; : > "$work/h"
    for ((i = 0; i < rounds; i++)); do
      for side in b h; do
        bin=$base; [ $side = h ] && bin=$head
        python3 -I scripts/upsample_engine_speed.py "$bin" "$rate" "$seconds" 1 "$cpus" "$work/in.dsf" |
          sed -n 's/^pass 1: .* = \([0-9.]*\) x real time$/\1/p' >> "$work/$side"
      done
    done
    python3 -I - "$work/b" "$work/h" "DSD$rate" "${cpus:-all}" "$rounds" <<'PY'
import statistics, sys
b, h = ([float(x) for x in open(p)] for p in sys.argv[1:3])
n = int(sys.argv[5])
if len(b) != n or len(h) != n:
    sys.exit(f"not every round gave a figure: {b} {h}")
mb, mh = statistics.median(b), statistics.median(h)
cpus = "all" if sys.argv[4] == "all" else "one"
print(f"| {sys.argv[3]} | {cpus} | {mb:.2f} ({min(b):.2f} to {max(b):.2f}) | {mh:.2f} ({min(h):.2f} to {max(h):.2f}) | {(mb / mh - 1) * 100:+.1f} % |", flush=True)
PY
  done
done
