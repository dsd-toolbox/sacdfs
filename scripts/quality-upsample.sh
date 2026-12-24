#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Measure the upsampled view with the Rust dsd-measure (suites/sacdfs-upsample.toml, docs/quality/README.md).
# usage: scripts/quality-upsample.sh PREVIOUS_TAG
# Run from the top of the repository, on a runner (it builds three programs and runs the suite: minutes, not for a small host).
# dsd-measure is built from the pinned commit below (no pip). The commit is the one the dsd-measure lead proves for
# `source = "dsd64"` devices; until it is set to that commit the script stops (fail closed).
set -eu
# Checks that make the script end red, with one sentence, instead of printing figures nobody measured:
#   quality-upsample.sh check-programs OLD NEW   both programs exist, start, and are not the same file
#   quality-upsample.sh check-results DIR        every device has results.json with no errors, nothing not run, all five figures
fail() { echo "quality-upsample: FAIL: $*" >&2; exit 1; }
check_programs() {
  for p in "$1" "$2"; do
    [ -f "$p" ] || fail "the program $p is missing, nothing was measured"
    rc=0; "$p" --help >/dev/null 2>&1 || "$p" >/dev/null 2>&1 || rc=$?
    case $rc in 126|127) fail "the program $p cannot be started, nothing was measured";; esac
  done
  [ "$(sha256sum < "$1")" != "$(sha256sum < "$2")" ] || fail "old and new are the same program file, so a build would be compared with itself"
}
check_results() {
  python3 -I - "$1" <<'PY' || exit 1
import json, pathlib, sys
root = pathlib.Path(sys.argv[1])
want = [f"{b}-DSD{r}" for b in ("old", "new") for r in (128, 256)]
figs = {"SINAD": ("tone_0dbsacd", "sinad_db"), "THD": ("tone_0dbsacd", "thd_db"), "noise floor A-weighted": ("noise", "a_weighted_dbfs"),
        "dynamic range A-weighted": ("dynamic_range", "dr_a_db"), "gain error": ("gain_error_db",)}
def bad(msg):
    print("quality-upsample: FAIL: " + msg, file=sys.stderr); sys.exit(1)
for d in want:
    p = root / d / "results.json"
    if not p.is_file():
        bad(f"device {d} has no results.json, so it was not measured")
    j = json.loads(p.read_text())
    if j.get("errors") or j.get("not_run"):
        bad(f"device {d} reports errors or tests not run, so its figures are not complete")
    for name, path in figs.items():
        v = j.get("metrics", {})
        for k in path:
            v = v.get(k) if isinstance(v, dict) else None
        if not isinstance(v, (int, float)):
            bad(f"device {d} has no {name}, one of the ten figures is missing")
PY
}
case "${1:-}" in check-programs) shift; check_programs "$@"; exit 0;; check-results) shift; check_results "$@"; exit 0;; esac
prev=${1:?usage: quality-upsample.sh PREVIOUS_TAG}
DSD_MEASURE_COMMIT=73e0b52333c16892e27e6496475b72cd181db3c5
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
printf '%s\n' "$prev" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' || { echo "quality-upsample.sh: the previous release must be a vX.Y.Z tag, not $prev" >&2; exit 1; }
# Same source as the gate's quality job: the public repository, no login (a job checkout keeps none).
git rev-parse -q --verify "$prev^{commit}" >/dev/null || git fetch -q --depth 1 https://github.com/dsd-toolbox/sacdfs "refs/tags/$prev:refs/tags/$prev"
[ "$(git show "$prev:Cargo.toml" | sed -n 's/^version = "\(.*\)"$/\1/p' | head -n 1)" = "${prev#v}" ] || { echo "quality-upsample.sh: tag $prev does not carry version ${prev#v} in Cargo.toml, so it is not the release to measure" >&2; exit 1; }
git worktree add --detach "$work/old" "$prev" >/dev/null 2>&1
[ -f "$work/old/examples/dsf_upsample.rs" ] || cp examples/dsf_upsample.rs "$work/old/examples/"
(cd "$work/old" && CARGO_TARGET_DIR=$work/old-target cargo build --locked --release --example dsf_upsample)
cp "$work/old-target/release/examples/dsf_upsample" target/quality/old/
check_programs target/quality/old/dsf_upsample target/quality/new/dsf_upsample
git worktree remove --force "$work/old"
$DM run suites/sacdfs-upsample.toml --only reference_floor,levels,noise -o target/quality/report-upsample
check_results target/quality/report-upsample
python3 -I - <<'PY'
import json, pathlib
for p in sorted(pathlib.Path("target/quality/report-upsample").rglob("results.json")):
    m = json.loads(p.read_text()).get("metrics", {})
    t = m.get("tone_0dbsacd", {})
    print(p.parent.name, "SINAD", t.get("sinad_db"), "THD", t.get("thd_db"),
          "noise", m.get("noise", {}).get("a_weighted_dbfs"), "DR", m.get("dynamic_range", {}).get("dr_a_db"),
          "gain_err", m.get("gain_error_db"))
PY
