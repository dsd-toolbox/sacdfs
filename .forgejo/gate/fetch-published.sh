#!/bin/bash
# The published x86_64 binary of the version in Cargo.toml from the public release, verified against its
# SHA256SUMS; written as OUTDIR/sacdfs-published. Nothing is written when the version is not published.
# usage: fetch-published.sh OUTDIR     (run in the source tree)
set -u
out=$1; ver=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
base=https://github.com/dsd-toolbox/sacdfs/releases/download/v$ver
t=$(mktemp -d)
curl -sSfL -o "$t/SHA256SUMS" "$base/SHA256SUMS" || { echo "NOT PUBLISHED: no release v$ver"; exit 0; }
a=sacdfs-$ver-x86_64-linux.tar.gz
curl -sSfL -o "$t/$a" "$base/$a" || { echo "NOT PUBLISHED: no $a"; exit 0; }
(cd "$t" && grep " $a\$" SHA256SUMS | sha256sum -c -) || { echo "FAIL: the published archive does not match SHA256SUMS"; exit 1; }
tar -C "$t" -xzf "$t/$a"; install -m 0755 "$(find "$t" -name sacdfs -type f | head -n 1)" "$out/sacdfs-published"
sha256sum "$out/sacdfs-published" | tee "$out/published.txt"; "$out/sacdfs-published" --version | tee -a "$out/published.txt"
