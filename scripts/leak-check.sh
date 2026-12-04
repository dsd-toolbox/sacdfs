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
# that match. BIN_TIMEOUT=SECONDS (default 5400, 0: none) ends one binary that runs longer: it
# becomes a named FAIL line (a hang or a binary too slow for valgrind) and the run goes on; the tail of
# its .out file (the last test started) is printed with it. SHARD=K/N (K from 0) runs in each binary only
# the tests whose position in `--list` is K modulo N, so one binary can be split over several jobs.
set -euo pipefail

OUT=${OUT:-target/leak-check}
mkdir -p "$OUT"
export SACDFS_FUSE_TESTS=1

memcheck() {
    # The test binaries (the test profile: optimised, with debug info for the stacks).
    rm -f "$OUT"/*.log "$OUT"/*.out
    cargo test --locked --no-run --message-format=json 2>/dev/null \
        | python3 -I -c 'import json,sys
for l in sys.stdin:
    m = json.loads(l)
    if m.get("reason") == "compiler-artifact" and m.get("executable") and m["profile"]["test"]:
        print(m["executable"])' | grep -Ev '/(no_growth|upsample_memory)-' | grep -E "${ONLY:-.}" | { grep -Ev "${EXCEPT:-^\$}" || true; } >"$OUT/tests.txt"
    # tests/no_growth.rs is left out: dhat replaces the allocator there (memcheck would see
    # nothing), and its in-process mount hangs under valgrind. So is tests/upsample_memory.rs
    # (the upsampled view's exact heap gate): it is dhat as well, and timed in real time (a
    # 100 ms pace and 100 conversions), which valgrind's slowdown would only make long.
    # The system tools the tests run (mkfifo, ls, df, awk) are not followed: on the CI runner
    # they are uutils coreutils, which leaks at exit (43 KiB from mkfifo alone) and is not ours.
    # The skip is by path, so it would also skip a sacdfs installed in /usr/bin or /bin
    # (/usr/local/bin is fine). The tests run the sacdfs that cargo builds under target/, never
    # an installed one; the check below refuses a build directory under those two, where the
    # test binaries and sacdfs would be skipped and the run would pass without looking.
    if grep -qE '^/(usr/)?bin/' "$OUT/tests.txt"; then
        echo "memcheck: the test binaries are under /usr/bin or /bin, which valgrind is told to skip" >&2
        return 2
    fi
    # No --error-exitcode: it would change the exit status of the sacdfs processes the tests
    # start and check. The verdict comes from the logs instead.
    # shellcheck disable=SC2054 # the commas are inside valgrind's own option values
    local vg=(valgrind --leak-check=full --show-leak-kinds=definite,indirect
        --errors-for-leak-kinds=definite,indirect --trace-children=yes
        "--trace-children-skip=*fusermount3,*/kill,*/sh,*/bash,*/python3,/usr/bin/*,/bin/*"
        --suppressions=scripts/leak-check.supp --num-callers=30)
    local fail=0
    while read -r bin; do
        name=$(basename "$bin")
        echo "== $name"
        # Each test on its own: valgrind serialises threads, and a FUSE test waiting on a
        # mount must not wait behind another test's decoding.
        # A test may fail under valgrind for its timing (it runs some 30 times slower): noted,
        # but the verdict is valgrind's.
        rc=0
        local args=(--test-threads=1)
        if [ -n "${SHARD:-}" ]; then
            local picked
            picked=$("$bin" --list 2>/dev/null | sed -n 's/: test$//p' \
                | awk -v k="${SHARD%/*}" -v n="${SHARD#*/}" '(NR - 1) % n == k')
            if [ -z "$picked" ]; then echo "   (no test of this binary in shard $SHARD)"; continue; fi
            echo "   shard $SHARD:" "${picked//$'\n'/ }"
            mapfile -t names <<<"$picked"
            args+=(--exact "${names[@]}")
        fi
        timeout -k 60 "${BIN_TIMEOUT:-5400}" "${vg[@]}" "--log-file=$OUT/$name.%p.log" "$bin" "${args[@]}" >"$OUT/$name.out" 2>&1 || rc=$?
        if [ $rc = 124 ] || [ $rc = 137 ]; then
            echo "   FAIL: $name did not finish in ${BIN_TIMEOUT:-5400} s under valgrind (hang or too slow), see $OUT/$name.out"
            echo "   last lines of $name.out (the last test started is the one that hangs or is slow):"
            tail -n 15 "$OUT/$name.out" | sed 's/^/   | /'
            fail=1
        elif [ $rc != 0 ]; then
            echo "   (some tests failed under valgrind, see $OUT/$name.out)"
        fi
        if compgen -G "$OUT/$name.*.log" >/dev/null \
            && grep -l "definitely lost: [1-9]\|indirectly lost: [1-9]\|ERROR SUMMARY: [1-9]" "$OUT/$name".*.log; then
            echo "   FAIL: leaks or memory errors in the logs above"
            fail=1
        fi
    done <"$OUT/tests.txt"
    [ $fail = 0 ] && echo "memcheck: no leaks or memory errors"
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
