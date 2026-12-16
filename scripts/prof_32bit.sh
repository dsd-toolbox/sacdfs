#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Function-level profile of the 32-bit stage split (#518), without perf or valgrind: builds
# examples/stage_32bit.rs for x86_64 and for i686 musl static as released (target-cpu=pentium4), with
# line tables so that inlined functions can be named, then runs each stage of each build on one pinned
# CPU under the example's own sampling profiler (STAGE_PROFILE) and names the samples by function and
# crate (scripts/prof_32bit.py). Run on a CI runner:
#   forge try REPO REF -- "bash scripts/prof_32bit.sh [DST_PASSES] [PCM_PASSES] [STAGES]"
set -euo pipefail
dst_passes=${1:-200}
pcm_passes=${2:-800}
stages=${3:-dst+dsf,pcm-fast,pcm-precise}
i686="i686-unknown-linux-musl"
image="tests/corpus/images/dst-features-2ch-6ch.iso"
out="target/prof-32bit"
mkdir -p "$out"
lscpu | grep -E 'Model name|MHz'
rustup target add "$i686" >/dev/null 2>&1 || rustup target add "$i686"
sym=""
if rustup component add llvm-tools >/dev/null 2>&1; then
    sym=$(find "$(rustc --print sysroot)" -name llvm-addr2line -type f | head -1)
fi
[ -n "$sym" ] || sym=$(command -v addr2line || true)
[ -n "$sym" ] || { echo "no addr2line or llvm-addr2line"; exit 1; }
echo "symbolizer: $sym"
export CARGO_PROFILE_RELEASE_DEBUG=line-tables-only CARGO_PROFILE_RELEASE_STRIP=none
RUSTFLAGS="" cargo build --release --locked -q --example stage_32bit --target-dir target/p-x64
RUSTFLAGS="-C target-cpu=pentium4 -C target-feature=+crt-static" \
    cargo-zigbuild build --release --locked -q --example stage_32bit --target "$i686" --target-dir target/p-i686
declare -A bin=([x64]=target/p-x64/release/examples/stage_32bit [i686]=target/p-i686/$i686/release/examples/stage_32bit)
for stage in ${stages//,/ }; do
    passes=$pcm_passes
    [ "$stage" = dst+dsf ] && passes=$dst_passes
    specs=()
    for b in x64 i686; do
        log="$out/$b-$stage.txt"
        STAGE_PROFILE=$stage STAGE_PROFILE_OUT="$out/$b-$stage.samples" taskset -c 2 "${bin[$b]}" "$image" "$passes" | tee "$log"
        cpu=$(awk -v s="$stage" '$1 == s { print $3 }' "$log")
        specs+=("$b=$out/$b-$stage.samples=${bin[$b]}=$cpu")
    done
    python3 scripts/prof_32bit.py "$sym" "$stage" "${specs[@]}"
done
