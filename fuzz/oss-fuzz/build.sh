#!/bin/bash -eu
# SPDX-License-Identifier: GPL-3.0-or-later
# OSS-Fuzz build script for sacdfs's cargo-fuzz targets (fuzz/README.md).
# Copy this directory (project.yaml, Dockerfile, build.sh) to projects/sacdfs/
# in google/oss-fuzz when applying, after replacing primary_contact in project.yaml.

cd "$SRC/sacdfs"

# Generate seed corpora from the synthetic test corpus (examples/fuzz_seeds.rs).
corpus_dir=$(mktemp -d)
trap 'rm -rf "$corpus_dir"' EXIT
cargo run --locked --example fuzz_seeds -- "$corpus_dir"

# Build every cargo-fuzz target in release mode (fuzz/Cargo.toml keeps overflow-checks = true).
cargo fuzz build -O

target_triple="${ARCHITECTURE:-x86_64}-unknown-linux-gnu"
target_dir="$SRC/sacdfs/fuzz/target/$target_triple/release"

while IFS= read -r target; do
    cp "$target_dir/$target" "$OUT/$target"
    if [ -d "$corpus_dir/$target" ]; then
        (cd "$corpus_dir/$target" && zip -q -r "$OUT/${target}_seed_corpus.zip" .)
    fi
done < <(cargo fuzz list)
