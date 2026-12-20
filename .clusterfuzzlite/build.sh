#!/bin/bash -eu
# Build all cargo-fuzz targets defined in fuzz/Cargo.toml for ClusterFuzzLite.
cd "$SRC/sacdfs"
cargo fuzz build -O
mapfile -t targets < <(cargo fuzz list)
for t in "${targets[@]}"; do
    cp "fuzz/target/x86_64-unknown-linux-gnu/release/$t" "$OUT/$t"
done
