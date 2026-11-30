#!/bin/bash
# The stop checks of docs/test-plan.md ("Stop checks": #276, #334, #333), on a given sacdfs binary:
#   held   SIGTERM with a file held open: the mount leaves the mount table at once, sacdfs exits 0 after the
#          grace (default 10 s), the holder's next read fails, a remount lists and reads
#   early  SIGTERM 0 to 40 ms after the start: every trial exits within 5 s and leaves no mount
#   outside  `fusermount3 -u` from outside while idle: sacdfs exits within 5 s and leaves no mount
# usage: stop-checks.sh BINARY IMAGES_DIR OUT.tsv      (HELD_RUNS=20 EARLY_RUNS=200 OUTSIDE_RUNS=100)
set -u
bin=$(readlink -f "$1") imgs=$(readlink -f "$2") out=$3
HELD_RUNS=${HELD_RUNS:-20} EARLY_RUNS=${EARLY_RUNS:-200} OUTSIDE_RUNS=${OUTSIDE_RUNS:-100}
work=$(mktemp -d); src=$work/src; mnt=$work/mnt; mkdir -p "$src" "$mnt"
cp "$imgs/dsd-stereo-mch-2048.iso" "$imgs/dst-stereo-5ch-2054.iso" "$src/"
: > "$out"; fail=0
mounted() { awk -v m="$mnt" '{ for (i = 7; i <= NF && $i != "-"; i++); if ($5 == m && $(i + 1) ~ /^fuse/) f = 1 } END { exit !f }' /proc/self/mountinfo; }
now() { date +%s.%N; }
wait_mounted() { local i; for ((i = 0; i < 100; i++)); do mounted && return 0; sleep 0.1; done; return 1; }
wait_unmounted() { local i; for ((i = 0; i < ${1:-50}; i++)); do mounted || return 0; sleep 0.1; done; return 1; }
wait_exit() { local i; for ((i = 0; i < $(($2 * 10)); i++)); do kill -0 "$1" 2>/dev/null || return 0; sleep 0.1; done; return 1; }
rec() { printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$4" >> "$out"; [[ $3 == ok ]] || fail=$((fail + 1)); }
start() { "$bin" -f "$src" "$mnt" 2> "$work/err" & pid=$!; }
cleanup() { mounted && fusermount3 -uz "$mnt" 2>/dev/null; kill -9 "$pid" 2>/dev/null; wait "$pid" 2>/dev/null; }

for ((n = 1; n <= HELD_RUNS; n++)); do
    start; if ! wait_mounted; then rec held $n FAIL "no mount"; cleanup; continue; fi
    f=$(find "$mnt" -name '*.dsf' | head -n 1); exec 3< "$f"
    t0=$(now); kill -TERM "$pid"
    wait_unmounted 20; gone=$?; t1=$(now)
    wait_exit "$pid" 30; hung=$?; t2=$(now); wait "$pid"; rc=$?
    dd bs=4096 count=1 <&3 > /dev/null 2> "$work/dd"; rd=$?; exec 3<&-
    ex=$(awk -v a="$t2" -v b="$t0" 'BEGIN{printf "%.2f", a-b}'); un=$(awk -v a="$t1" -v b="$t0" 'BEGIN{printf "%.2f", a-b}')
    ok=ok; why="unmounted after ${un}s, exit $rc after ${ex}s, holder read status $rd"
    [[ $gone == 0 ]] || { ok=FAIL; why="$why; mount stayed"; }
    [[ $hung == 0 ]] || { ok=FAIL; why="$why; did not exit"; }
    [[ $rc == 0 ]] || { ok=FAIL; why="$why; exit status not 0"; }
    awk -v x="$ex" 'BEGIN{exit !(x > 8 && x < 13)}' || { ok=FAIL; why="$why; exit time not about the 10 s grace"; }
    [[ $rd != 0 ]] || { ok=FAIL; why="$why; holder read succeeded"; }
    mounted && { ok=FAIL; why="$why; mount left"; cleanup; }
    rec held "$n" "$ok" "$why"
done
# A remount lists and reads.
start
if wait_mounted; then
    f=$(find "$mnt" -name '*.dsf' | head -n 1); n=$(head -c 65536 "$f" 2> /dev/null | wc -c)
    if [[ -n $f && $n -ge 4096 ]]; then rec remount 1 ok "lists and reads $n bytes"; else rec remount 1 FAIL "file '$f' read $n bytes"; fi
else rec remount 1 FAIL "no mount"; fi
kill -TERM "$pid"; wait_exit "$pid" 20; cleanup

for ((n = 1; n <= EARLY_RUNS; n++)); do
    start; sleep "$(printf '0.%03d' $((RANDOM % 41)))"; kill -TERM "$pid" 2>/dev/null
    if wait_exit "$pid" 5; then
        wait "$pid" 2>/dev/null; rc=$?
        if wait_unmounted 20; then rec early "$n" ok "exit $rc"; else rec early "$n" FAIL "exit $rc, mount left"; cleanup; fi
    else rec early "$n" FAIL "did not stop in 5 s: $(tail -c 300 "$work/err" | tr '\n' ' ')"; cleanup; fi
done

for ((n = 1; n <= OUTSIDE_RUNS; n++)); do
    start; if ! wait_mounted; then rec outside "$n" FAIL "no mount"; cleanup; continue; fi
    sleep 0.3; fusermount3 -u "$mnt" 2> "$work/fu"; fu=$?
    if wait_exit "$pid" 5; then
        wait "$pid" 2>/dev/null; rc=$?
        if ! mounted && [[ $fu == 0 ]]; then rec outside "$n" ok "exit $rc"; else rec outside "$n" FAIL "exit $rc, fusermount3 $fu: $(cat "$work/fu")"; cleanup; fi
    else rec outside "$n" FAIL "did not exit in 5 s after the outside unmount"; cleanup; fi
done

for k in held remount early outside; do
    printf '%-8s %s of %s ok\n' "$k" "$(grep -c "^$k.*ok" "$out")" "$(grep -c "^$k" "$out")"
done
rm -rf "$work"
[[ $fail == 0 ]] || { echo "stop-checks: $fail trial(s) failed"; grep -v $'\tok\t' "$out" | head -20; exit 1; }
echo "stop-checks: every trial passed"
