#!/usr/bin/env bash
# Check (no linking, no running) the code a Linux runner cannot run: Windows and macOS.
#   cross-check.sh windows   core library (not the WinFsp front end, see below), x86_64-pc-windows-gnullvm
#   cross-check.sh macos     the library, sacdfs, sacdfs-nfs and the tests, both Apple targets
# C code in dependencies (aws-lc-sys) is compiled with `zig cc`, which carries its own headers for these
# targets, so no Apple SDK and no MinGW are needed. What this cannot show: that anything links or runs
# (the Apple SDK's frameworks, WinFsp's DLL, the Mac's NFS client); the GitHub runners do that.
set -euo pipefail
cd "$(dirname "$0")/../.."
what=${1:?windows or macos}

wrap_dir=$(mktemp -d)
trap 'rm -rf "$wrap_dir"' EXIT
zigcc() { # <rust target> <zig target>
    local env=${1//-/_}
    # shellcheck disable=SC2016  # the wrapper's own $-expressions are meant to stay literal
    # cc-rs adds --target=arm64-apple-macosx, a name zig does not know: drop it, the -target here decides.
    printf '#!/bin/sh\nfor a; do shift; case "$a" in --target=*) ;; *) set -- "$@" "$a" ;; esac; done\nexec zig cc -target %s "$@"\n' "$2" > "$wrap_dir/cc-$1"
    printf '#!/bin/sh\nexec zig ar "$@"\n' > "$wrap_dir/ar-$1"
    chmod +x "$wrap_dir/cc-$1" "$wrap_dir/ar-$1"
    export "CC_$env=$wrap_dir/cc-$1" "AR_$env=$wrap_dir/ar-$1"
}

case "$what" in
windows)
    t=x86_64-pc-windows-gnullvm
    zigcc "$t" x86_64-windows-gnu
    rustup target add --toolchain 1.99.1 "$t"
    cargo clippy --lib --locked --target "$t" -- -D warnings
    cargo clippy --lib --profile test --locked --target "$t" -- -D warnings
    # Not here: the WinFsp front end (winfsp/). winfsp-sys and winfsp accept only msvc targets, and a
    # cross check for msvc needs a clang-cl compatible C compiler for aws-lc-sys, which this image lacks (zig has
    # none). The GitHub Windows job builds and lints the front end natively (.github/workflows/windows.yml).
    ;;
macos)
    zigcc aarch64-apple-darwin aarch64-macos
    zigcc x86_64-apple-darwin x86_64-macos
    export MACOSX_DEPLOYMENT_TARGET=11.0
    rustup target add --toolchain 1.99.1 aarch64-apple-darwin x86_64-apple-darwin
    for t in aarch64-apple-darwin x86_64-apple-darwin; do
        cargo clippy --all-targets --locked --features nfs --target "$t" -- -D warnings
    done
    ;;
*) echo "usage: $0 windows|macos" >&2; exit 2 ;;
esac
