#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Leak checks off PR CI (#151); see docs/development.md. Run inside the container of
# scripts/leak-check.Containerfile (cargo, valgrind, fusermount3), from the repository root:
#
#   podman run --rm --device /dev/fuse --cap-add SYS_ADMIN -v "$PWD":/src:z -w /src \
#       sacdfs-leak scripts/leak-check.sh memcheck
#
#   memcheck            every test binary under valgrind memcheck, one test at a time,
#                       following the sacdfs processes the FUSE tests start. Fails on any
#                       definite or indirect leak, or on a memory error.
#   massif IMAGES MIN   a soak segment of MIN minutes (scripts/soak.py on the .iso files in
#                       IMAGES, plus any options in $SOAK_ARGS) with the mounted sacdfs
#                       under valgrind massif; prints the heap over time, the allocation
#                       sites still live at the end, and the growth between the first
#                       snapshot after the warm-up and the last.
#
# Output goes to $OUT (default target/leak-check). ONLY=REGEX (memcheck) runs only the test
# binaries whose path matches, for example ONLY='/(mount|stall)-'; EXCEPT=REGEX leaves out those
# that match. Each test runs as its own process under valgrind with TEST_TIMEOUT=SECONDS (default 2400):
# a test that runs longer is a FAIL line that names it (a hang, or too slow for valgrind) and the run goes
# on. A test that fails under valgrind is a FAIL as well, and so is a valgrind that ends on an error of its
# own: either stops before the end of the test, so the memory after that point was never looked at.
# Tests named in scripts/leak-check.skip (binary, test, reason; tab-separated) are not run, and say so.
# The tests get SACDFS_TEST_TIME_SCALE (default 10): those that set a short request timeout multiply
# their time limits by it, because sacdfs runs some 30 times slower here.
# A target with `harness = false` runs whole, with BIN_TIMEOUT=SECONDS (default 5400). SHARD=K/N (K from 0)
# runs in each binary only the tests whose position in `--list` is K modulo N (a whole-binary target: in
# shard 0), so one binary can be split over several jobs.
set -euo pipefail

OUT=${OUT:-target/leak-check}
mkdir -p "$OUT"
export SACDFS_FUSE_TESTS=1
export SACDFS_TEST_TIME_SCALE=${SACDFS_TEST_TIME_SCALE:-10}

memcheck() {
    # Say a FAIL line and keep it for the recap at the end.
    note() { echo "$1"; echo "$1" >>"$OUT/fail-recap.txt"; }
    # The test binaries (the test profile: optimised, with debug info for the stacks).
    rm -f "$OUT"/*.log "$OUT"/*.out
    cargo test --locked --no-run --message-format=json 2>/dev/null \
        | python3 -I -c 'import json,sys
for l in sys.stdin:
    m = json.loads(l)
    if m.get("reason") == "compiler-artifact" and m.get("executable") and m["profile"]["test"]:
        print(m["executable"])' | grep -Ev '/(no_growth|no_growth_in_mount|upsample_memory|deny_list)-' | grep -E "${ONLY:-.}" | { grep -Ev "${EXCEPT:-^\$}" || true; } >"$OUT/tests.txt"
    # tests/no_growth.rs is left out: dhat replaces the allocator there (memcheck would see
    # nothing), and its in-process mount hangs under valgrind. So is tests/no_growth_in_mount.rs (dhat
    # as well, 8,000 albums added and removed). So is tests/upsample_memory.rs
    # (the upsampled view's exact heap gate): it is dhat as well, and timed in real time (a
    # 100 ms pace and 100 conversions), which valgrind's slowdown would only make long.
    # tests/deny_list.rs is left out: its cases install a seccomp filter in a child process, and
    # valgrind does not support seccomp filters (the install fails with ENOSYS and the case panics).
    # The system tools the tests run (mkfifo, ls, df, awk) are not followed: on the CI runner
    # they are uutils coreutils, which leaks at exit (43 KiB from mkfifo alone) and is not ours.
    # The skip is by path, so it would also skip a sacdfs installed in /usr/bin or /bin
    # (/usr/local/bin is fine). The tests run the sacdfs that cargo builds under target/, never
    # an installed one; the check below refuses a build directory under those two, where the
    # test binaries and sacdfs would be skipped and the run would pass without looking.
    # fpcalc is skipped by name: the stand-in of tests/acoustid.rs is a `#!/bin/sh` script in a
    # temporary folder, so the path that is started is the script's and none of the patterns for the
    # shell matched it; valgrind followed the shell and reported the shell's own blocks (gate run 7323,
    # rest-0: 16 to 48 bytes in make_group_command and make_simple_command of /usr/bin/bash). The real
    # fpcalc is Chromaprint's, not ours either. smbd is skipped by name as well: a unit test copies
    # /bin/sleep to a file of that name to have a process called smbd, and under valgrind the process
    # is called after valgrind instead.
    # --sim-hints=fuse-compatible: several tests serve a FUSE mount of their own from the test process
    # (a stand-in for a stalled or failing disk) and read it from another thread. Without the hint
    # valgrind keeps its one lock during a stat of that mount, the serving thread never runs, and the
    # test waits for ever (gate runs 7319 and 7323; thread states in #157).
    # --fair-sched=try: threads take turns. Without it the thread that gives the lock up mostly takes it
    # again, and a healthy request waited behind a client that retried (the stall tests).
    # --max-threads: tests/concurrent.rs starts four threads per disc of the corpus, more than the 500
    # valgrind allows by default; it then ended with "Max number of threads is too low".
    if grep -qE '^/(usr/)?bin/' "$OUT/tests.txt"; then
        echo "memcheck: the test binaries are under /usr/bin or /bin, which valgrind is told to skip" >&2
        return 2
    fi
    # No --error-exitcode: it would change the exit status of the sacdfs processes the tests
    # start and check. The verdict comes from the logs instead.
    # shellcheck disable=SC2054 # the commas are inside valgrind's own option values
    local vg=(valgrind --leak-check=full --show-leak-kinds=definite,indirect
        --errors-for-leak-kinds=definite,indirect --trace-children=yes
        --sim-hints=fuse-compatible --fair-sched=try --max-threads=4000
        "--trace-children-skip=*fusermount3,*/kill,*/sh,*/bash,*/python3,*/fpcalc,*/smbd,/usr/bin/*,/bin/*"
        --suppressions=scripts/leak-check.supp --num-callers=30)
    local fail=0 passed=0
    : >"$OUT/fail-recap.txt"
    while read -r bin; do
        name=$(basename "$bin")
        echo "== $name"
        # Each test on its own: valgrind serialises threads, and a FUSE test waiting on a
        # mount must not wait behind another test's decoding.
        # A test that fails under valgrind is a FAIL: it stopped early, and what it would have done
        # after that was not checked. One that cannot pass here is listed in leak-check.skip with its reason.
        local short=${name%-*} tests="" t reason
        # A target with harness = false has no --list (it would run whole, without valgrind): it is run
        # whole, in shard 0 only.
        if ! grep -B6 '^harness = false' Cargo.toml | grep -qx "name = \"$short\""; then
            local listing
            if ! listing=$("$bin" --list 2>/dev/null); then note "   FAIL: $name could not list its tests (a listing that fails is not a pass)"; fail=1; continue; fi
            tests=$(sed -n 's/: test$//p' <<<"$listing")
            if [ -z "$tests" ]; then echo "   (no test in this binary)"; continue; fi
        fi
        if [ -n "${SHARD:-}" ]; then
            if [ -z "$tests" ]; then
                if [ "${SHARD%/*}" != 0 ]; then echo "   (runs whole in shard 0, not here)"; continue; fi
            else
                tests=$(awk -v k="${SHARD%/*}" -v n="${SHARD#*/}" '(NR - 1) % n == k' <<<"$tests")
                if [ -z "$tests" ]; then echo "   (no test of this binary in shard $SHARD)"; continue; fi
            fi
        fi
        : >"$OUT/$name.out"
        if [ -z "$tests" ]; then
            rc=0
            timeout -k 60 "${BIN_TIMEOUT:-5400}" "${vg[@]}" "--log-file=$OUT/$name.%p.log" "$bin" >>"$OUT/$name.out" 2>&1 || rc=$?
            if [ $rc = 124 ] || [ $rc = 137 ]; then
                note "   FAIL: $name did not finish in ${BIN_TIMEOUT:-5400} s under valgrind (hang or too slow)"
                tail -n 15 "$OUT/$name.out" | sed 's/^/   | /'
                fail=1
            elif [ $rc != 0 ]; then
                note "   FAIL: $name failed under valgrind (exit $rc)"
                tail -n 15 "$OUT/$name.out" | sed 's/^/   | /'
                fail=1
            fi
        else
            # One process per test, each with its own limit: a test that hangs under valgrind is named
            # and costs TEST_TIMEOUT, not the whole binary's time. scripts/leak-check.skip lists the
            # tests that are not run here, each with its reason (binary, test, reason; tab-separated).
            while read -r t; do
                reason=$(awk -F'\t' -v b="$short" -v t="$t" '$1 == b && $2 == t {print $3; exit}' scripts/leak-check.skip 2>/dev/null || true)
                if [ -n "$reason" ]; then echo "   skip $t: $reason"; continue; fi
                rc=0; SECONDS=0
                timeout -k 30 "${TEST_TIMEOUT:-2400}" "${vg[@]}" "--log-file=$OUT/$name.%p.log" "$bin" --exact "$t" --test-threads=1 >>"$OUT/$name.out" 2>&1 || rc=$?
                if [ $rc = 124 ] || [ $rc = 137 ]; then
                    note "   FAIL: test $t of $short did not finish in ${TEST_TIMEOUT:-2400} s under valgrind (hang or too slow)"
                    tail -n 8 "$OUT/$name.out" | sed 's/^/   | /'
                    fail=1
                elif [ $rc != 0 ]; then
                    note "   FAIL: test $t of $short failed under valgrind after $SECONDS s (exit $rc)"
                    grep -v '^$' "$OUT/$name.out" | tail -n 12 | cut -c1-300 | sed 's/^/   | /'
                    fail=1
                else
                    echo "   ok $t ($SECONDS s)"
                fi
            done <<<"$tests"
        fi
        # What the tests report themselves; their output is in the .out file, not in the job log.
        passed=$((passed + $(sed -n 's/^test result: ok\. \([0-9][0-9]*\) passed;.*/\1/p' "$OUT/$name.out" | awk '{ n += $1 } END { print n + 0 }')))
        if compgen -G "$OUT/$name.*.log" >/dev/null \
            && grep -l "the 'impossible' happened\|Valgrind: FATAL\|valgrind: Fatal" "$OUT/$name".*.log; then
            note "   FAIL: valgrind itself ended on an error in the logs above (no verdict for that process)"
            fail=1
        fi
        if compgen -G "$OUT/$name.*.log" >/dev/null \
            && grep -l "definitely lost: [1-9]\|indirectly lost: [1-9]\|ERROR SUMMARY: [1-9]" "$OUT/$name".*.log; then
            note "   FAIL: leaks or memory errors in the logs above"
            # the records themselves, so the job log names the cause
            grep -l "definitely lost: [1-9]\|indirectly lost: [1-9]\|ERROR SUMMARY: [1-9]" "$OUT/$name".*.log | head -3 | while read -r lf; do
                grep -v "^==[0-9]*== *$" "$lf" | grep -A34 -m1 "Invalid \|uninitialised\|are definitely lost\|are indirectly lost\|Syscall param" | cut -c1-220 | sed 's/^/   | /'
            done
            fail=1
        fi
    done <"$OUT/tests.txt"
    if [ $fail = 0 ]; then
        echo "memcheck: no leaks or memory errors"
        # The release page reads this line from the job log.
        [ "$passed" = 0 ] || echo "release-figure: tests=$passed"
    else
        # The job log is read from its end: name what failed again there, so the last lines say why the run is red.
        echo "memcheck: FAILED. The FAIL lines above, again:"
        cut -c1-300 "$OUT/fail-recap.txt"
    fi
    return $fail
}

massif() {
    local images=$1 minutes=$2
    cargo build --locked --release
    local hours
    hours=$(python3 -I -c "print($minutes / 60)")
    # The watchdog's timeout is longer under valgrind, which runs the decoder ~30x slower.
    # shellcheck disable=SC2086 # SOAK_ARGS is a list of options, split on purpose
    python3 -I scripts/soak.py --sacdfs target/release/sacdfs --images "$images" --hours "$hours" \
        --interval 30 --warmup 120 --readers 2 --read-pause 0.5 --request-timeout 60 \
        --stall-every 240 --remount-every 300 --out "$OUT/massif-soak.tsv" ${SOAK_ARGS:-} \
        --wrap "valgrind --tool=massif --threshold=0.5 --detailed-freq=4 --max-snapshots=200 --time-unit=ms --massif-out-file=$OUT/massif.out" \
        || true  # the soak's verdict does not apply under valgrind
    # ms_print (the full trees) is not in UBI; massif-summary.py is the report.
    if command -v ms_print >/dev/null; then ms_print "$OUT/massif.out" >"$OUT/massif.txt"; fi
    python3 -I scripts/massif-summary.py "$OUT/massif.out"
}

case ${1:-} in
    memcheck) memcheck ;;
    massif) massif "${2:?IMAGES}" "${3:?MINUTES}" ;;
    *) sed -n '3,20p' "$0"; exit 2 ;;
esac
