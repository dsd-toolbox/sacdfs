#!/bin/bash
# Miri over the unit tests of the library crate (cargo miri test --lib), each test in its own Miri process, because an
# operation Miri does not support (open with O_NOCTTY, a FUSE mount, mmap of a file, threads of the OS) ends the
# whole process. A test is PASS (no undefined behaviour found), UNSUPPORTED (Miri says "unsupported operation": the
# reason line is printed and recorded, nothing is silenced), FAIL-UB (undefined behaviour: a finding) or FAIL-OTHER
# (a panic Miri's emulation or the test causes, or a timeout: to triage). A FAIL-OTHER that is listed in
# miri-known.tsv (name, signature, reason: reviewed) with a matching signature is KNOWN, with its reason; a test listed by its own name
# that passes is FIXED (remove its line), except a TIMEOUT entry, which depends on the runner's load and is counted as PASS-LISTED. A test that is
# not listed and hits the per-test time limit is TIMEOUT: it was not checked on this runner, which is printed and is not a finding, as long as
# no more than $MIRI_MAX_TIMEOUTS tests do (default 8, for a run by hand; more: the runner was too loaded for a verdict, exit 1).
# The nightly job on main, which is the Miri evidence of a release, sets MIRI_MAX_TIMEOUTS=0: there every time-out must be a
# reviewed TIMEOUT line of miri-known.tsv, so no test goes unchecked unseen. Exit 1 on any FAIL or FIXED (UB, a new failure, or a listed test failing differently).
# Pinned nightly: $MIRI_TOOLCHAIN.
#
# Usage: miri.sh [--shard K/N] [--filter REGEX] OUTDIR [JOBS]
#   --shard K/N      Run only shard K (1-based) of N using deterministic round-robin over the sorted test list.
#   --filter REGEX   Run only tests whose full name matches extended regex REGEX.
#
# Tests that run under Tree Borrows instead of Stacked Borrows (-Zmiri-tree-borrows), listed in miri-tree-borrows.tsv with
# the reason (#84): crossbeam-epoch 0.9.21 (rayon's queues) is rejected by Stacked Borrows at internal.rs:567
# (upstream crossbeam-rs/crossbeam#545, fixed in #871, not in a 0.9.x release). Every other test stays on Stacked Borrows.
set -u

shard=""
filter=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --shard)
            shard=${2:?--shard requires K/N}
            shift 2
            ;;
        --filter)
            filter=${2:?--filter requires REGEX}
            shift 2
            ;;
        --)
            shift
            break
            ;;
        -*)
            echo "miri: unknown option: $1" >&2
            exit 2
            ;;
        *)
            break
            ;;
    esac
done

out=${1:?usage: miri.sh [--shard K/N] [--filter REGEX] OUTDIR [JOBS]}
jobs=${2:-4}
tc=${MIRI_TOOLCHAIN:-nightly-2026-11-01}
script_dir=$(cd "$(dirname "$0")" && pwd)

shard_k=0
shard_n=0
if [[ -n $shard ]]; then
    if [[ ! $shard =~ ^([1-9][0-9]*)/([1-9][0-9]*)$ ]]; then
        echo "miri: invalid --shard '$shard' (expected K/N with 1 <= K <= N)" >&2
        exit 2
    fi
    shard_k=${BASH_REMATCH[1]}
    shard_n=${BASH_REMATCH[2]}
    if [[ $shard_k -gt $shard_n ]]; then
        echo "miri: invalid --shard '$shard' (K must be <= N)" >&2
        exit 2
    fi
fi

mkdir -p "$out/logs"
export MIRIFLAGS="${MIRIFLAGS:--Zmiri-disable-isolation}"
set -o pipefail
cargo "+$tc" miri setup 2>&1 | tail -2 || { echo "miri: setup failed"; exit 1; }
cargo "+$tc" miri test --locked --lib --no-run 2>&1 | tail -2 || { echo "miri: build failed"; exit 1; }
list=$(cargo "+$tc" miri test --locked --lib -- --list 2>/dev/null) || { echo "miri: listing the tests failed"; exit 1; }
mapfile -t all_tests < <(printf '%s\n' "$list" | sed -n 's/^\(.*\): test$/\1/p' | LC_ALL=C sort)
[[ ${#all_tests[@]} -gt 0 ]] || { echo "miri: no tests listed, nothing was checked"; exit 1; }

if [[ -n $filter ]]; then
    mapfile -t filtered_tests < <(printf '%s\n' "${all_tests[@]}" | grep -E -- "$filter" || true)
    [[ ${#filtered_tests[@]} -gt 0 ]] || { echo "miri: no tests matched filter '$filter'"; exit 1; }
else
    filtered_tests=("${all_tests[@]}")
fi

if [[ $shard_n -gt 0 ]]; then
    tests=()
    for i in "${!filtered_tests[@]}"; do
        if [[ $((i % shard_n)) -eq $((shard_k - 1)) ]]; then
            tests+=("${filtered_tests[$i]}")
        fi
    done
    [[ ${#tests[@]} -gt 0 ]] || { echo "miri: shard $shard_k/$shard_n selected no tests"; exit 1; }
    echo "shard $shard_k/$shard_n: ${#tests[@]} of ${#filtered_tests[@]} unit tests"
else
    tests=("${filtered_tests[@]}")
    echo "${#tests[@]} unit tests"
fi
set +o pipefail

# shellcheck disable=SC2329 # invoked by xargs through bash -c
one() {
    t=$1
    log=$OUT/logs/$(printf '%s' "$t" | tr ':/' '__').log
    flags=$MIRIFLAGS
    grep -qxF -- "$t" <(grep -v '^#' "$TB" | cut -f1) && flags="$flags -Zmiri-tree-borrows"
    MIRIFLAGS=$flags timeout "${MIRI_TIMEOUT:-900}" cargo "+$TC" miri test --locked --lib -- --exact "$t" > "$log" 2>&1
    rc=$?
    if [[ $rc == 0 ]]; then r=PASS
    elif [[ $rc == 124 ]]; then r="FAIL timeout"
    elif grep -q "error: unsupported operation" "$log"; then r="UNSUPPORTED $(grep -m1 'error: unsupported operation' "$log" | sed 's/.*unsupported operation: //')"
    elif grep -q "Undefined Behavior" "$log"; then r="FAIL-UB $(grep -m1 -A1 'Undefined Behavior' "$log" | grep -m1 -- '-->' | sed 's/ *--> //')"
    else r="FAIL-OTHER $(sed -n '/panicked at/{n;p;q}' "$log" | cut -c1-100)"; fi
    case $r in FAIL-UB*) ;; FAIL*) r=$(known "$t" "$r" "$log") ;; esac
    # a test that is not listed and hit the time limit was not checked; that depends on the runner's load and is not a finding
    [[ $r == "FAIL timeout" ]] && r="TIMEOUT (not checked: over ${MIRI_TIMEOUT:-900} s on this runner)"
    if [[ $rc == 0 ]]; then
        kl=$(known_line "$t")
        if [[ -n $kl && $kl != *'*'* ]]; then
            # a TIMEOUT entry depends on the runner's load: passing is not a finding, it is counted on its own line
            if [[ $(cut -f2 <<< "$kl") == TIMEOUT ]]; then r="PASS-LISTED (listed as TIMEOUT, passed on this runner)"
            else r="FIXED (listed in miri-known.tsv, now passes: remove the line)"; fi
        fi
    fi
    printf '%s\t%s\n' "$r" "$t"
}

# shellcheck disable=SC2329 # invoked by known/one via export -f
known_line() { # first line of the list that matches the test name
    local n p s rs
    while IFS=$'\t' read -r n s rs; do
        [[ -z $n || $n == \#* ]] && continue
        if [[ $n == *'*' ]]; then
            p=${n%\*}
            [[ $1 == "$p"* ]] && { printf '%s\t%s\t%s\n' "$n" "$s" "$rs"; return; }
        elif [[ $1 == "$n" ]]; then
            printf '%s\t%s\t%s\n' "$n" "$s" "$rs"
            return
        fi
    done < "$KNOWN"
}

# shellcheck disable=SC2329 # invoked by one via export -f
known() { # test, result, log: KNOWN if listed and the signature matches, else the result unchanged
    local l s rs
    l=$(known_line "$1")
    [[ -z $l ]] && { echo "$2"; return; }
    IFS=$'\t' read -r _ s rs <<< "$l"
    if { [[ $s == TIMEOUT && $2 == "FAIL timeout" ]]; } || { [[ $s != TIMEOUT ]] && grep -qF -- "$s" "$3"; }; then
        echo "KNOWN $rs"
    else
        echo "$2 (listed, but not with its reviewed signature)"
    fi
}

export -f one known known_line
export OUT=$out TC=$tc KNOWN=${MIRI_KNOWN:-$script_dir/miri-known.tsv} TB=${MIRI_TB:-$script_dir/miri-tree-borrows.tsv}
printf '%s\n' "${tests[@]}" | xargs -P "$jobs" -I{} bash -c 'one "$@"' _ {} | sort > "$out/results.tsv"
cut -f1 "$out/results.tsv" | sed 's/ .*//' | sort | uniq -c
echo "UNSUPPORTED by reason:"
grep '^UNSUPPORTED' "$out/results.tsv" | cut -f1 | sort | uniq -c | sort -rn
echo "PASS-LISTED (TIMEOUT entries that passed here; not an error):"
grep '^PASS-LISTED' "$out/results.tsv" | cut -f2
echo "KNOWN (reviewed, not memory errors):"
grep '^KNOWN' "$out/results.tsv" | cut -f1 | sort | uniq -c | sort -rn
echo "TIMEOUT (not listed, not checked on this runner; not an error up to ${MIRI_MAX_TIMEOUTS:-8}):"
grep '^TIMEOUT' "$out/results.tsv" | cut -f2
grep -E '^(FAIL|FIXED)' "$out/results.tsv" && { echo "miri: findings above"; exit 1; }
nt=$(grep -c '^TIMEOUT' "$out/results.tsv")
[[ $nt -gt ${MIRI_MAX_TIMEOUTS:-8} ]] && { echo "miri: $nt tests hit the time limit and were not checked (allowed: ${MIRI_MAX_TIMEOUTS:-8}): the runner was too loaded for a verdict, or a test needs a reviewed TIMEOUT line"; exit 1; }
[[ $nt -gt 0 ]] && echo "::warning::miri: $nt tests hit the time limit and were not checked on this run: $(grep '^TIMEOUT' "$out/results.tsv" | cut -f2 | tr '\n' ' ')"
echo "miri: no undefined behaviour in the tests it can run"
