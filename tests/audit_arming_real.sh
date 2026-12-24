#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The unmount helper on a kernel that audits system calls (#1038), with the REAL sacdfs binary on a real
# FUSE mount: with any system call rule loaded, opening the mount point asks the file system, so the helper
# can arm only once sacdfs serves. As root on a machine of its own, a virtual machine: the rules are the whole
# kernel's, and this script DELETES the ones that are loaded. `scripts/vm-legs.sh run audit` does that.
#
#   SACDFS_AUDIT_TEST=1 bash tests/audit_arming_real.sh target/debug/sacdfs tests/corpus/images
#
# Ends with `audit_arming_real: N passed, 0 failed`; any other last line is a failure. 0.12.0 fails it.
set -uo pipefail
bin=$(readlink -f "$1")
images=$(readlink -f "$2")
[[ ${SACDFS_AUDIT_TEST:-} == 1 ]] || { echo "deletes this kernel's audit rules: set SACDFS_AUDIT_TEST=1 in a throw-away machine"; exit 2; }
[[ $(id -u) == 0 ]] || { echo "needs root"; exit 2; }
[[ -c /dev/fuse ]] || { echo "needs /dev/fuse"; exit 2; }
command -v auditctl >/dev/null || { echo "needs auditctl"; exit 2; }
work=$(mktemp -d)
mnt=$work/mnt
log=$work/log
mkdir -p "$mnt"
pid=
pass=0 fail=0
ok() { echo "ok   $*"; pass=$((pass + 1)); }
bad() { echo "FAIL $*"; fail=$((fail + 1)); }
check() { local name=$1; shift; if "$@"; then ok "$name"; else bad "$name"; fi; }
mounted() { awk -v m="$mnt" '$5 == m { f = 1 } END { exit !f }' /proc/self/mountinfo; }
unmounted() { ! mounted; }
wait_for() { local i; for ((i = 0; i < ${2:-100}; i++)); do eval "$1" && return 0; sleep 0.1; done; return 1; }
dead() { [[ ! -d /proc/$1 ]] || grep -q '^State:.Z' "/proc/$1/status" 2>/dev/null; }
logged() { grep -q "$1" "$log"; }
not_logged() { ! logged "$1"; }
serves() { [[ -n $(timeout 60 find "$mnt" -name '*.dsf' -print -quit) ]]; }
no_sys_admin() { # in any thread of the daemon
    local t v
    for t in /proc/"$pid"/task/*; do
        v=$(awk '/^CapEff:/ { print $2 }' "$t/status" 2>/dev/null) || continue # it ended
        if ((16#$v & (1 << 21))); then echo "   $t has $v"; return 1; fi
    done
}
outcomes() { grep -c 'dropped CAP_SYS_ADMIN\|keeping CAP_SYS_ADMIN\|could not drop CAP_SYS_ADMIN' "$log"; }
start() {
    local t0=$EPOCHREALTIME
    : > "$log"
    "$bin" -f -vv "$images" "$mnt" 2> "$log" &
    pid=$!
    wait_for "logged ' mounted '" 600 || { echo "FAIL: sacdfs did not mount; log:"; cat "$log"; exit 1; }
    echo "   ready after $(((${EPOCHREALTIME/./} - ${t0/./}) / 1000)) ms"
    grep -i 'unmount helper\|CAP_SYS_ADMIN' "$log" | sed 's/^/   /'
}
cleanup() { auditctl -D >/dev/null 2>&1; [[ -z $pid ]] || kill -9 "$pid" 2>/dev/null; umount -l "$mnt" 2>/dev/null; rm -rf "$work"; }
trap cleanup EXIT

armed_and_dropped() { # NAME
    check "$1: the helper is armed" logged 'unmount helper armed, identity proof level [123]'
    check "$1: arming did not fail" not_logged 'cannot arm'
    [[ $(uname -m) == aarch64 ]] || check "$1: the log says that the capability is dropped" logged 'dropped CAP_SYS_ADMIN'
    check "$1: the log says once how that ended" test "$(outcomes)" = 1
    # On ARM sacdfs keeps the capability by its own choice.
    [[ $(uname -m) == aarch64 ]] || check "$1: no thread of the daemon holds CAP_SYS_ADMIN" no_sys_admin
    check "$1: the mount serves files" serves
}

echo "== kernel $(uname -r)"
auditctl -D >/dev/null || { echo "FAIL: cannot change the audit rules"; exit 1; }

start
armed_and_dropped "no rule"
kill -TERM "$pid"
check "no rule: SIGTERM unmounts" wait_for unmounted
check "no rule: sacdfs exits" wait_for "dead $pid" 150

# A rule that has nothing to do with sacdfs: any system call rule makes the kernel audit every open.
auditctl -a always,exit -F "arch=b$(getconf LONG_BIT)" -S sethostname >/dev/null || { echo "FAIL: cannot load an audit rule"; exit 1; }
start
check "rule: the helper had to wait for the daemon (else this tests nothing)" logged 'serving the mount before it is armed'
armed_and_dropped "rule"
kill -TERM "$pid"
check "rule: SIGTERM unmounts" wait_for unmounted
check "rule: sacdfs exits" wait_for "dead $pid" 150
check "rule: the helper did it" not_logged 'unmounting from here'

start
kill -KILL "$pid"
check "rule: the helper detaches the mount of a killed daemon" wait_for unmounted 50

# Files are read as soon as the mount exists, so threads start and work while the capability goes.
kept=0 unsaid=0
for _ in 1 2 3 4 5; do
    : > "$log"
    "$bin" -f -vv "$images" "$mnt" 2> "$log" &
    pid=$!
    wait_for mounted
    find "$mnt" -type f 2> /dev/null | head -n 40 | xargs -r -P 8 -n 1 head -c 3000000 > /dev/null 2>&1 &
    reader=$!
    wait_for "logged ' mounted '" 200
    wait "$reader"
    [[ $(uname -m) == aarch64 ]] || no_sys_admin || kept=$((kept + 1))
    [[ $(outcomes) == 1 ]] || unsaid=$((unsaid + 1))
    kill -TERM "$pid"
    wait_for unmounted
    wait_for "dead $pid" 150
done
check "rule, under load: no thread holds CAP_SYS_ADMIN (5 starts)" test "$kept" = 0
check "rule, under load: the log says once how it ended (5 starts)" test "$unsaid" = 0

# A helper that never answers: the mount is served all the same, and the log says that the capability stays.
: > "$log"
"$bin" -f -vv "$images" "$mnt" 2> "$log" &
pid=$!
helper=
for ((i = 0; i < 2000; i++)); do
    helper=$(sed -n 's/.*unmount helper started (pid \([0-9]*\)).*/\1/p' "$log")
    [[ -z $helper ]] || { kill -STOP "$helper"; break; }
    sleep 0.005
done
wait_for "logged ' mounted '" 200
grep -i 'unmount helper\|CAP_SYS_ADMIN' "$log" | sed 's/^/   /'
check "stopped helper: the mount serves files" serves
check "stopped helper: the log says that the capability is kept" logged 'keeping CAP_SYS_ADMIN'
check "stopped helper: and says it once" test "$(outcomes)" = 1
kill -TERM "$pid"
check "stopped helper: sacdfs unmounts by itself" wait_for unmounted
kill -KILL "$helper" 2> /dev/null

echo "audit_arming_real: $pass passed, $fail failed"
[[ $fail == 0 ]]
