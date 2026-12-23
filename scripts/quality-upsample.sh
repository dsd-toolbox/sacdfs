#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Measure the upsampled view with the Rust dsd-measure (suites/sacdfs-upsample.toml, docs/quality/README.md).
# usage: scripts/quality-upsample.sh PREVIOUS_TAG
# Run from the top of the repository, on a runner (it builds three programs and runs the suite: minutes, not for a small host).
# dsd-measure is built from the pinned commit below (no pip). The commit is the one the dsd-measure lead proves for
# `source = "dsd64"` devices; until it is set to that commit the script stops (fail closed).
set -eu
prev=${1:?usage: quality-upsample.sh PREVIOUS_TAG}
DSD_MEASURE_COMMIT=UNSET
[ "$DSD_MEASURE_COMMIT" != UNSET ] || { echo "quality-upsample.sh: DSD_MEASURE_COMMIT is not pinned yet (waiting for the proven Rust dsd-measure commit)" >&2; exit 1; }
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
git init -q "$work/dm"
git -C "$work/dm" fetch -q --depth 1 https://github.com/dsd-toolbox/dsd-measure "$DSD_MEASURE_COMMIT"
git -C "$work/dm" checkout -q FETCH_HEAD
[ "$(git -C "$work/dm" rev-parse HEAD)" = "$DSD_MEASURE_COMMIT" ]
dir=$work/dm; [ -f "$dir/rust/Cargo.toml" ] && dir=$dir/rust
(cd "$dir" && CARGO_TARGET_DIR=$work/dm-target cargo build --locked --release -p dsd-measure)
DM=$work/dm-target/release/dsd-measure
$DM --version
cargo build --locked --release --example dsf_upsample
mkdir -p target/quality/new target/quality/old
cp target/release/examples/dsf_upsample target/quality/new/
git rev-parse -q --verify "$prev^{commit}" >/dev/null || git fetch -q --depth 1 origin "refs/tags/$prev:refs/tags/$prev"
git worktree add --detach "$work/old" "$prev" >/dev/null 2>&1
[ -f "$work/old/examples/dsf_upsample.rs" ] || cp examples/dsf_upsample.rs "$work/old/examples/"
(cd "$work/old" && CARGO_TARGET_DIR=$work/old-target cargo build --locked --release --example dsf_upsample)
cp "$work/old-target/release/examples/dsf_upsample" target/quality/old/
git worktree remove --force "$work/old"
$DM run suites/sacdfs-upsample.toml --only reference_floor,levels,noise -o target/quality/report-upsample
python3 -I - <<'PY'
import json, pathlib
for p in sorted(pathlib.Path("target/quality/report-upsample").rglob("results.json")):
    m = json.loads(p.read_text()).get("metrics", {})
    t = m.get("tone_0dbsacd", {})
    print(p.parent.name, "SINAD", t.get("sinad_db"), "THD", t.get("thd_db"),
          "noise", m.get("noise", {}).get("a_weighted_dbfs"), "DR", m.get("dynamic_range", {}).get("dr_a_db"),
          "gain_err", m.get("gain_error_db"))
PY
