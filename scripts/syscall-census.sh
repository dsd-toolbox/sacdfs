#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Syscall census (#803): which system calls do the tests and the soak make, and does any of
# them appear in the seccomp deny-list of src/deny_list.rs? See docs/development.md.
#
#   scripts/syscall-census.sh [-o DIR] run [--] COMMAND [ARG...]
#       Runs COMMAND under `strace -f -c` and keeps the summary as DIR/run-N.txt.
#   scripts/syscall-census.sh [-o DIR] report
#       Adds up every DIR/run-*.txt, writes DIR/census.tsv (calls, name; most calls first)
#       and DIR/deny-list.txt, and prints the calls that are in both. Exit 1 on an overlap.
#   scripts/syscall-census.sh [-o DIR] [--] COMMAND [ARG...]
#       Both steps; the usual form. Run the command more than once (the tests, then the soak)
#       with `run`, and finish with `report`.
#
# DIR is target/syscall-census by default. The calls of the policy that only apply with the
# capability drop (umount2, umount) are in the list too. Needs strace; run it in the test
# container, where the mount tests work (`--device /dev/fuse --cap-add SYS_ADMIN`, and
# `--cap-add SYS_PTRACE` or a seccomp profile that lets strace trace).
# The filter itself is not changed by this script.
set -euo pipefail

OUT=target/syscall-census
while getopts o: opt; do
    case $opt in
    o) OUT=$OPTARG ;;
    *) echo "usage: $0 [-o DIR] [run|report] [--] COMMAND..." >&2; exit 2 ;;
    esac
done
shift $((OPTIND - 1))

mode=both
case ${1:-} in
run | report) mode=$1; shift ;;
esac
[ "${1:-}" = "--" ] && shift

mkdir -p "$OUT"

run() {
    [ $# -gt 0 ] || { echo "syscall-census: no command given" >&2; exit 2; }
    command -v strace >/dev/null || { echo "syscall-census: strace is not installed" >&2; exit 2; }
    local n=1
    while [ -e "$OUT/run-$n.txt" ]; do n=$((n + 1)); done
    echo "syscall-census: run $n: $*" >&2
    # The command's own status is kept: a suite that fails has not made all its calls.
    local rc=0
    strace -f -c -o "$OUT/run-$n.txt" -- "$@" || rc=$?
    echo "syscall-census: run $n ended with status $rc" >&2
    return "$rc"
}

# The names of the calls the filter refuses, from the source: every `libc::SYS_name`
# (clone with a namespace flag is a clone call; clone3 is refused outright).
deny_names() {
    local src
    src=$(dirname "$0")/../src/deny_list.rs
    # Only the code above the tests; `seccomp` is the call that installs the filter.
    sed '/^#\[cfg(test)\]/q' "$src" | grep -o 'libc::SYS_[a-z0-9_]*' | sed 's/^libc::SYS_//' |
        grep -vxE 'clone|seccomp' | sort -u
}

report() {
    local runs=("$OUT"/run-*.txt)
    [ -e "${runs[0]}" ] || { echo "syscall-census: no run-N.txt in $OUT" >&2; exit 2; }
    # strace -c rows: % time, seconds, usecs/call, calls, [errors,] syscall. The header, the
    # dashed lines and the total have a non-numeric calls column or a "total" name.
    awk '$4 ~ /^[0-9]+$/ && $NF != "total" && $1 ~ /^[0-9.]+$/ { n[$NF] += $4 }
         END { for (k in n) printf "%d\t%s\n", n[k], k }' "${runs[@]}" |
        sort -t$'\t' -k1,1nr -k2,2 >"$OUT/census.tsv"
    deny_names >"$OUT/deny-list.txt"
    local total
    total=$(wc -l <"$OUT/census.tsv")
    echo "syscall-census: $total distinct calls in ${#runs[@]} run(s); list in $OUT/census.tsv"
    [ "$total" -gt 0 ] || { echo "syscall-census: the census is empty" >&2; exit 2; }
    local overlap
    overlap=$(awk -F'\t' 'NR == FNR { deny[$1] = 1; next } ($2 in deny) { print $1 "\t" $2 }' \
        "$OUT/deny-list.txt" "$OUT/census.tsv")
    if [ -n "$overlap" ]; then
        echo "syscall-census: calls in the census AND in the deny-list (calls, name):"
        echo "$overlap"
        return 1
    fi
    echo "syscall-census: no overlap with the deny-list ($(wc -l <"$OUT/deny-list.txt") names)"
}

case $mode in
run) run "$@" ;;
report) report ;;
both)
    rc=0
    run "$@" || rc=$?
    report || rc=1
    exit "$rc"
    ;;
esac
