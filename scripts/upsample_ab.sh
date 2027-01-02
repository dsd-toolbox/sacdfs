#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Speed of the upsampled view's conversion, a release against this tree (#1210): builds `dsf_upsample` of both,
# then runs scripts/upsample_engine_speed.py on them in turns, so that a change of the machine's load meets both.
# Two inputs, because the cost depends on the audio: "music" (tones, below the limit of the converter's input, as
# DSD from a disc is) and "square" (full scale: the converter's limiter works all the time, the worst case).
# Run in a source tree; it needs no FUSE:
#   scripts/upsample_ab.sh BASE_TAG [ROUNDS [SECONDS [RATES]]]      for example v0.12.5 5 8 "128 256"
# Each line of the result: rate, input, CPUs, median times real time of the base and of this tree, and the change of the time.
set -euo pipefail
tag=${1:?base tag}
printf '%s\n' "$tag" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' || { echo "not a vX.Y.Z tag: $tag"; exit 2; }
rounds=${2:-5} seconds=${3:-8} rates=${4:-128 256}
work=$(mktemp -d)
cleanup() {
  git worktree remove --force "$work/base" 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT
echo "host: $(uname -m), $(nproc) CPUs, $(lscpu | sed -n 's/^Model name: *//p' | head -n 1)"
git rev-parse -q --verify "refs/tags/$tag" >/dev/null || git fetch -q --depth=1 https://github.com/dsd-toolbox/sacdfs "refs/tags/$tag:refs/tags/$tag"
git worktree add -f "$work/base" "$tag" >/dev/null 2>&1
# One build folder for both: what they have in common is compiled once.
export CARGO_TARGET_DIR="$work/target"
(cd "$work/base" && cargo build --release --locked -q --example dsf_upsample)
cp "$work/target/release/examples/dsf_upsample" "$work/dsf-base"
cargo build --release --locked -q --example dsf_upsample
cp "$work/target/release/examples/dsf_upsample" "$work/dsf-head"
python3 -I - "$work" <<'PY'
# One second of stereo DSD64 each, whole blocks; upsample_engine_speed.py repeats it.
import math, struct, sys
RATE, BLOCK = 2_822_400, 4096
n = RATE // 8 // BLOCK * BLOCK * 8
def dsf(path, ch):
    body = b"".join(ch[i:i + BLOCK] * 2 for i in range(0, len(ch), BLOCK))
    fmt = struct.pack("<QIIIIIIQII", 52, 1, 0, 2, 2, RATE, 1, len(ch) * 8, BLOCK, 0)
    with open(path, "wb") as f:
        f.write(b"DSD " + struct.pack("<QQQ", 28, 92 + len(body), 0) + b"fmt " + fmt)
        f.write(b"data" + struct.pack("<Q", 12 + len(body)) + body)
# Eight tones, up to 30 % modulation, through a second-order modulator.
tones = [(f, 0.3 / 8, k) for k, f in enumerate((55, 110, 220, 440, 1000, 2500, 6000, 12000))]
out, a, b, u, acc = bytearray(), 0.0, 0.0, 0.0, 0
for i in range(n):
    if i % 32 == 0:
        u = sum(g * math.sin(2 * math.pi * f * i / RATE + p) for f, g, p in tones)
    bit = b >= 0
    v = 1.0 if bit else -1.0
    a += u - v
    b += a - v
    acc |= bit << (i % 8)
    if i % 8 == 7:
        out.append(acc)
        acc = 0
dsf(sys.argv[1] + "/music.dsf", bytes(out))
half = RATE // 8 // 1000 // 2
dsf(sys.argv[1] + "/square.dsf", ((b"\xff" * half + b"\x00" * half) * 1100)[:n // 8])
PY
base="$work/dsf-base" head="$work/dsf-head"
cmp -s "$base" "$head" && { echo "both programs are the same file"; exit 1; }
echo "base $tag, head $(git rev-parse --short HEAD); $rounds rounds of $seconds s of stereo DSD64"
echo "| Output | Input | CPUs | $tag (x real time) | this tree (x real time) | time |"
for rate in $rates; do
  for input in music square; do
    for cpus in "" 0; do
      : > "$work/b"; : > "$work/h"
      for ((i = 0; i < rounds; i++)); do
        for side in b h; do
          bin=$base; [ $side = h ] && bin=$head
          python3 -I scripts/upsample_engine_speed.py "$bin" "$rate" "$seconds" 1 "$cpus" "$work/$input.dsf" |
            sed -n 's/^pass 1: .* = \([0-9.]*\) x real time$/\1/p' >> "$work/$side"
        done
      done
      python3 -I - "$work/b" "$work/h" "DSD$rate | $input" "${cpus:-all}" "$rounds" <<'PY'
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
done
