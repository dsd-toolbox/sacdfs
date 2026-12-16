#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# The 32-bit profile's stage split (#518): builds examples/stage_32bit.rs for x86_64 (as released) and for
# i686 musl static (as released: target-cpu=pentium4; with target-cpu=atom; without overflow checks), then
# runs each on one pinned CPU. No FUSE: DST decoding plus DSF layout, the converter (fast, precise) and a
# memory pass, in CPU seconds per audio second. Run on a lab runner:
#   forge try REPO REF -- "bash scripts/stage_32bit.sh [PASSES] [ONLY]"
set -euo pipefail
passes=${1:-40}
only=${2:-x64,i686,i686-atom,i686-noovf}
i686="i686-unknown-linux-musl"
image="tests/corpus/images/dst-features-2ch-6ch.iso"
lscpu | grep -E 'Model name|MHz'
rustup target add "$i686" >/dev/null 2>&1 || rustup target add "$i686"
static="-C target-feature=+crt-static"
want() { case ",$only," in *",$1,"*) return 0 ;; esac; return 1; }
run() { # NAME TARGET RUSTFLAGS [extra env]
    local name=$1 target=$2 flags=$3 bin
    shift 3
    want "$name" || return 0
    if [ "$target" = host ]; then
        env "$@" RUSTFLAGS="$flags" cargo build --release --locked -q --example stage_32bit --target-dir "target/s-$name"
        bin="target/s-$name/release/examples/stage_32bit"
    else
        env "$@" RUSTFLAGS="$flags" cargo-zigbuild build --release --locked -q --example stage_32bit --target "$target" \
            --target-dir "target/s-$name"
        bin="target/s-$name/$target/release/examples/stage_32bit"
    fi
    echo "== $name ($flags $*)"
    taskset -c 2 "$bin" "$image" "$passes"
}
run x64 host ""
run i686 "$i686" "-C target-cpu=pentium4 $static"
run i686-atom "$i686" "-C target-cpu=atom $static"
run i686-noovf "$i686" "-C target-cpu=pentium4 $static" CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=false
