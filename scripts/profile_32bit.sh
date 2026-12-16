#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# 32-bit profile of 6-channel DST reads (#518): builds sacdfs for x86_64 (glibc, as released), x86_64 musl
# static (to tell the 32-bit cost from musl's), i686 musl static as released (target-cpu=pentium4, SSE2),
# i686 with target-cpu=atom (Bonnell: SSSE3, MOVBE, the in-order Atom's scheduling model) and i686 without
# overflow checks (measurement only), then runs scripts/profile_32bit.py on them, pinned to two cores and
# their SMT siblings as a stand-in for a 2-core Atom with Hyper-Threading. Run on the performance runner:
#   forge try REPO REF -- "perf: bash scripts/profile_32bit.sh 3"
#   profile_32bit.sh [ROUNDS] [ONLY]    ONLY: a comma list of build names to build and measure (default all)
# On the 20-minute lab-fuse lane, split it: for example "PROFILE_ARGS=--no-profile bash scripts/profile_32bit.sh 3 x64,i686"
# (timing) and "PROFILE_ARGS=--no-timing bash scripts/profile_32bit.sh 1 x64,i686" (callgrind).
set -euo pipefail
rounds=${1:-3}
only=${2:-x64,x64-musl,i686,i686-atom,i686-noovf}
i686="i686-unknown-linux-musl"
x64m="x86_64-unknown-linux-musl"
lscpu | grep -E 'Model name|^CPU\(s\)|Thread|Core|Socket|MHz|L1d|L2|L3'
command -v perf >/dev/null && perf --version || echo "no perf"
rustup target add "$i686" "$x64m" >/dev/null 2>&1 || rustup target add "$i686" "$x64m"
static="-C target-feature=+crt-static"
want() { case ",$only," in *",$1,"*) return 0 ;; esac; return 1; }
builds=()
build() { # NAME TARGET RUSTFLAGS [extra env]
    local name=$1 target=$2 flags=$3
    shift 3
    want "$name" || return 0
    local t0=$SECONDS
    if [ "$target" = host ]; then
        env "$@" RUSTFLAGS="$flags" cargo build --release --locked -q --bin sacdfs --target-dir "target/p-$name"
        cp "target/p-$name/release/sacdfs" "target/p-$name/sacdfs"
    else
        env "$@" RUSTFLAGS="$flags" cargo-zigbuild build --release --locked -q --bin sacdfs --target "$target" \
            --target-dir "target/p-$name"
        cp "target/p-$name/$target/release/sacdfs" "target/p-$name/sacdfs"
    fi
    echo "built $name in $((SECONDS - t0)) s: $(file -b "target/p-$name/sacdfs" | cut -c1-60)"
    builds+=("$name=target/p-$name/sacdfs")
}
build x64 host ""
build x64-musl "$x64m" "$static"
build i686 "$i686" "-C target-cpu=pentium4 $static"
build i686-atom "$i686" "-C target-cpu=atom $static"
build i686-noovf "$i686" "-C target-cpu=pentium4 $static" CARGO_PROFILE_RELEASE_OVERFLOW_CHECKS=false
echo "commit $(git rev-parse HEAD)"
# PROFILE_ARGS: more options of profile_32bit.py, such as --no-timing, --no-profile or --passes N.
read -ra extra <<< "${PROFILE_ARGS:-}"
python3 -I scripts/profile_32bit.py --rounds "$rounds" "${extra[@]}" "${builds[@]}"
