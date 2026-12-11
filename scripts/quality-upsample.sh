#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Measure the upsampled view with dsd-measure (suites/sacdfs-upsample.toml, docs/quality/README.md).
# usage: scripts/quality-upsample.sh PREVIOUS_TAG [DSD_MEASURE_REF]
# Run from the top of the repository, on a runner (it builds twice and runs the suite: minutes, not for a small host).
# DSD_MEASURE_REF is the dsd-measure tag or commit to install (default: the commit pinned in the suite file).
# Prints one line per device with the metrics the page carries, from each device's results.json.
set -eu
prev=${1:?usage: quality-upsample.sh PREVIOUS_TAG [DSD_MEASURE_REF]}
pin=${2:-$(sed -n 's/^#   pipx install git+.*@\([0-9a-f]\{40\}\)$/\1/p' suites/sacdfs-upsample.toml)}
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
PIPX_HOME=$work/pipx PIPX_BIN_DIR=$work/bin pipx install "git+https://github.com/dsd-toolbox/dsd-measure@$pin" >/dev/null
PATH=$work/bin:$PATH; export PATH
dsd-measure --version 2>&1 | head -n 1 || true
cargo build --locked --release --example dsf_upsample
mkdir -p target/quality/new target/quality/old
cp target/release/examples/dsf_upsample target/quality/new/
git rev-parse -q --verify "$prev^{commit}" >/dev/null || git fetch -q --depth 1 origin "refs/tags/$prev:refs/tags/$prev"
git worktree add --detach "$work/old" "$prev" >/dev/null 2>&1
[ -f "$work/old/examples/dsf_upsample.rs" ] || cp examples/dsf_upsample.rs "$work/old/examples/"
(cd "$work/old" && CARGO_TARGET_DIR=$work/old-target cargo build --locked --release --example dsf_upsample)
cp "$work/old-target/release/examples/dsf_upsample" target/quality/old/
git worktree remove --force "$work/old"
dsd-measure run suites/sacdfs-upsample.toml --only reference_floor levels noise
python3 -I - <<'PY'
import json, pathlib
for p in sorted(pathlib.Path("target/quality/report-upsample").rglob("results.json")):
    m = json.loads(p.read_text()).get("metrics", {})
    g = lambda *k: next(iter([m[k[0]]] if len(k) == 1 and k[0] in m else []), None)
    t = m.get("tone_0dbsacd", {})
    print(p.parent.name, "SINAD", t.get("sinad_db"), "THD", t.get("thd_db"),
          "noise", m.get("noise", {}).get("a_weighted_dbfs"), "DR", m.get("dynamic_range", {}).get("dr_a_db"),
          "gain_err", m.get("gain_error_db"))
PY
