#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# The 32-bit profile's stage split (#518): builds examples/stage_32bit.rs for x86_64 (as released) and for
# i686 musl static (as released: target-cpu=pentium4; with target-cpu=atom; without overflow checks), then
# runs each on one pinned CPU. No FUSE: DST decoding plus DSF layout, the converter (fast, precise) and a
# memory pass, in CPU seconds per audio second. Run on a CI runner:
#   forge try REPO REF -- "bash scripts/stage_32bit.sh [PASSES] [ONLY] [ROUNDS]"
# All builds first, then ROUNDS rounds (default 1) that run each build in turn, so that a slow round
# (a busy SMT sibling, the clock) shows as a spread across rounds, not as a difference between builds.
set -euo pipefail
passes=${1:-40}
only=${2:-x64,i686,i686-atom,i686-noovf}   # also x64-cgu, i686-cgu: dsd2pcm in one codegen unit; i686-pgo: profile-guided (#622)
rounds=${3:-1}
i686="i686-unknown-linux-musl"
image="tests/corpus/images/dst-features-2ch-6ch.iso"
lscpu | grep -E 'Model name|MHz'
rustup target add "$i686" >/dev/null 2>&1 || rustup target add "$i686"
static="-C target-feature=+crt-static"
want() { case ",$only," in *",$1,"*) return 0 ;; esac; return 1; }
bins=()
cfg=""   # extra cargo arguments for the next build() calls (#622: --config for one package)
cgu1="--config profile.release.package.dsd2pcm.codegen-units=1"
build() { # NAME TARGET RUSTFLAGS [extra env]
    local name=$1 target=$2 flags=$3 bin
    shift 3
    want "$name" || return 0
    if [ "$target" = host ]; then
        # shellcheck disable=SC2086 # $cfg is deliberately split into words
        env "$@" RUSTFLAGS="$flags" cargo build --release --locked -q $cfg --example stage_32bit --target-dir "target/s-$name"
        bin="target/s-$name/release/examples/stage_32bit"
    else
        # shellcheck disable=SC2086
        env "$@" RUSTFLAGS="$flags" cargo-zigbuild build --release --locked -q $cfg --example stage_32bit --target "$target" \
            --target-dir "target/s-$name"
        bin="target/s-$name/$target/release/examples/stage_32bit"
    fi
    bins+=("$name=$bin")
}
build x64 host ""
build i686 "$i686" "-C target-cpu=pentium4 $static"
build i686-atom "$i686" "-C target-cpu=atom $static"
build i686-noovf "$i686" "-C target-cpu=pentium4 $static" CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=false
cfg="$cgu1"
build x64-cgu host ""
build i686-cgu "$i686" "-C target-cpu=pentium4 $static"
if want i686-pgo; then
    # PGO (#622): instrumented i686 build, trained on the 6-channel image (DST decode, DSF layout, fast and
    # precise converter), merged with llvm-profdata from the toolchain's llvm-tools, then rebuilt with the profile.
    rustup component add llvm-tools >/dev/null 2>&1 || rustup component add llvm-tools-preview
    prof=$(find "$(rustc --print sysroot)" -name llvm-profdata -type f | head -n1)
    [ -n "$prof" ] || { echo "no llvm-profdata in the toolchain"; exit 1; }
    pgo_dir="$PWD/target/pgo-data"
    rm -rf "$pgo_dir"
    cfg=""
    only_save=$only
    only="i686-pgo-gen"
    build i686-pgo-gen "$i686" "-C target-cpu=pentium4 $static -C profile-generate=$pgo_dir"
    unset 'bins[-1]'   # the instrumented build is for training only, not timed
    "target/s-i686-pgo-gen/$i686/release/examples/stage_32bit" "$image" 4 >/dev/null
    "$prof" merge -o "$pgo_dir/merged.profdata" "$pgo_dir"
    only="i686-pgo"
    build i686-pgo "$i686" "-C target-cpu=pentium4 $static -C profile-use=$pgo_dir/merged.profdata"
    only=$only_save
fi
for r in $(seq 1 "$rounds"); do
    for b in "${bins[@]}"; do
        echo "== round $r: ${b%%=*}"
        taskset -c 2 "${b#*=}" "$image" "$passes"
    done
done
