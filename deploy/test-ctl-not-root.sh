#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# sacdfs-ctl start, stop and restart as a normal user fail at once and say "run as root", not
# after two minutes with a lock that does not exist. status still works for any user. Needs no
# root, no mount and no sacdfs binary; as root the test says so and passes nothing.
#
#   sh deploy/test-ctl-not-root.sh
here=$(cd "$(dirname "$0")" && pwd)
fails=0
if [ "$(id -u)" = 0 ]; then
    echo "SKIP: run as a normal user"
    exit 0
fi
dir=$(mktemp -d) || exit 1
trap 'rm -rf "$dir"' EXIT
mkdir "$dir/images" "$dir/mnt"
# The lock folder is where a normal user cannot make one: a folder that does not exist.
cat >"$dir/conf" <<EOF
SACDFS_IMAGES='$dir/images'
SACDFS_MOUNT='$dir/mnt'
SACDFS_PIDFILE='$dir/no-such-folder/sacdfs.pid'
SACDFS_BIN='/bin/true'
EOF
for cmd in start stop restart; do
    t0=$(date +%s)
    out=$(SACDFS_CONF=$dir/conf sh "$here/sacdfs-ctl" "$cmd" 2>&1)
    rc=$?
    t1=$(date +%s)
    if [ "$rc" = 1 ] && [ $((t1 - t0)) -lt 5 ] && printf '%s' "$out" | grep -q 'must be run as root' &&
        ! printf '%s' "$out" | grep -q 'held'; then
        echo "RESULT ctl-$cmd-not-root: pass"
    else
        echo "RESULT ctl-$cmd-not-root: FAIL (status $rc, $((t1 - t0)) s): $out"
        fails=$((fails + 1))
    fi
done
out=$(SACDFS_CONF=$dir/conf sh "$here/sacdfs-ctl" status 2>&1)
rc=$?
if [ "$rc" = 3 ] && printf '%s' "$out" | grep -q 'not running'; then
    echo "RESULT ctl-status-not-root: pass"
else
    echo "RESULT ctl-status-not-root: FAIL (status $rc): $out"
    fails=$((fails + 1))
fi
exit "$fails"
