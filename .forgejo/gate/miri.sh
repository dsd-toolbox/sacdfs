#!/bin/bash
# Miri over the unit tests of the library crate (cargo miri test --lib), each test in its own Miri process, because an
# operation Miri does not support (open with O_NOCTTY, a FUSE mount, mmap of a file, threads of the OS) ends the
# whole process. A test is PASS (no undefined behaviour found), UNSUPPORTED (Miri says "unsupported operation": the
# reason line is printed and recorded, nothing is silenced), FAIL-UB (undefined behaviour: a finding) or FAIL-OTHER
# (a panic Miri's emulation or the test causes, or a timeout: to triage). Exit 1 on any FAIL. Pinned nightly: $MIRI_TOOLCHAIN. usage: miri.sh OUTDIR [JOBS]
set -u
out=$1 jobs=${2:-4}; tc=${MIRI_TOOLCHAIN:-nightly-2026-11-01}; mkdir -p "$out/logs"
export MIRIFLAGS="${MIRIFLAGS:--Zmiri-disable-isolation}"
set -o pipefail
cargo "+$tc" miri setup 2>&1 | tail -2 || { echo "miri: setup failed"; exit 1; }
cargo "+$tc" miri test --locked --lib --no-run 2>&1 | tail -2 || { echo "miri: build failed"; exit 1; }
list=$(cargo "+$tc" miri test --locked --lib -- --list 2>/dev/null) || { echo "miri: listing the tests failed"; exit 1; }
mapfile -t tests < <(printf '%s\n' "$list" | sed -n 's/^\(.*\): test$/\1/p')
[[ ${#tests[@]} -gt 0 ]] || { echo "miri: no tests listed, nothing was checked"; exit 1; }
set +o pipefail
echo "${#tests[@]} unit tests"
one() {
    t=$1; log=$OUT/logs/$(echo "$t" | tr ':/' '__').log
    timeout "${MIRI_TIMEOUT:-900}" cargo "+$TC" miri test --locked --lib -- --exact "$t" > "$log" 2>&1; rc=$?
    if [[ $rc == 0 ]]; then r=PASS; elif [[ $rc == 124 ]]; then r="FAIL timeout"
    elif grep -q "error: unsupported operation" "$log"; then r="UNSUPPORTED $(grep -m1 'error: unsupported operation' "$log" | sed 's/.*unsupported operation: //')"
    elif grep -q "Undefined Behavior" "$log"; then r="FAIL-UB $(grep -m1 -A1 'Undefined Behavior' "$log" | grep -m1 -- '-->' | sed 's/ *--> //')"
    else r="FAIL-OTHER $(sed -n '/panicked at/{n;p;q}' "$log" | cut -c1-100)"; fi
    printf '%s\t%s\n' "$r" "$t"
}
export -f one; export OUT=$out TC=$tc
printf '%s\n' "${tests[@]}" | xargs -P "$jobs" -I{} bash -c 'one "$@"' _ {} | sort > "$out/results.tsv"
cut -f1 "$out/results.tsv" | sed 's/ .*//' | sort | uniq -c
echo "UNSUPPORTED by reason:"; grep '^UNSUPPORTED' "$out/results.tsv" | cut -f1 | sort | uniq -c | sort -rn
grep '^FAIL' "$out/results.tsv" && { echo "miri: findings above"; exit 1; }
echo "miri: no undefined behaviour in the tests it can run"
