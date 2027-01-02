#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# A long soak (#189): the candidate gate's soak (same images, induced stalls, remounts) for
# HOURS hours, then the memory curve (scripts/soak_curve.py). It tells a leak, which keeps
# climbing, from steps that end in a plateau. Run from the repository root on a quiet host with
# FUSE, for example through the try lane: forge try REPO REF -- "soak: bash scripts/soak_long.sh 6"
#
# With HEAP_COUNTS=1 it builds the counting sacdfs (#1127) and ends with the block sizes that rise.
#
#   scripts/soak_long.sh [HOURS] [OUT_DIR]
set -euo pipefail
hours=${1:-6}
out=${2:-target/soak-long}
case $hours in ''|*[!0-9.]*) echo "HOURS must be a number" >&2; exit 2 ;; esac
uname -r; grep -m1 'model name' /proc/cpuinfo || true; nproc; cat /proc/loadavg
build=() soak=()
if [ "${HEAP_COUNTS:-0}" = 1 ]; then build=(--features count-heap) soak=(--heap-counts); fi
cargo build --locked --release ${build[@]+"${build[@]}"} --bins --example stallfs
mkdir -p target/soak-images "$out"
for i in dsd-stereo-mch-2048 dst-features-2ch-6ch dst-features-4ch album-set-disc-2-of-3; do
  ln -sf "$PWD/tests/corpus/images/$i.iso" target/soak-images/
done
rc=0
python3 -I scripts/soak.py --sacdfs target/release/sacdfs --images target/soak-images --work "$out/work" \
  --sample-paths --hours "$hours" --interval 60 --warmup 600 ${soak[@]+"${soak[@]}"} --out "$out/soak.tsv" > "$out/soak.log" 2>&1 || rc=$?
# The per-sample lines stay in the file; the job log gets the verdict and the curve.
{ grep -v '^[0-9:]* rss ' "$out/soak.log" || [ $? -eq 1 ]; } | tail -n 60
python3 -I scripts/soak_curve.py "$out/soak.tsv" --warmup 600 --bucket 1800
cat /proc/loadavg
exit "$rc"
