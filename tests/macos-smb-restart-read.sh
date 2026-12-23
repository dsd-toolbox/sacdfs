#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The first read on a macOS SMB mount right after the container restarts (#15, public 583):
# it must give the file's real bytes or an error, never a short read with no error. Run from
# a Linux test host that can restart the server container and reach the macOS VM over ssh.
#
#   VM=user@mac SHARE=//user@server/share HOST=server \
#       RESTART='ssh server podman restart sacdfs' SERVER_LOG='ssh server podman logs sacdfs' \
#       tests/macos-smb-restart-read.sh OUT
#
# VM       ssh target of the macOS VM; its user holds the share's password in the login
#          keychain (mount_smbfs -N).
# SHARE    the share for mount_smbfs, //user@host/share.
# HOST     the server's address as the VM reaches it (port 445 is probed there).
# RESTART  a command that restarts the server container and returns once it was started.
# SERVER_LOG  optional: a command that prints the server's whole log so far. Run the server
#          with SMB_LOG_LEVEL=3 so that its log shows the client's reopen and read requests.
# FILE     optional: the file to read, relative to the share (default: the first .dsf found).
# ROUNDS   restarts to run (default 20).
#
# Each round: restart, wait from the VM until port 445 answers, then at once: the size the
# client shows (stat), shasum -a 256 with its exit status, the size again, and
# `smbutil statshares`. The round is
#   ok       the real hash;
#   error    shasum failed (an error is an allowed answer);
#   dropped  the mount went away (the known macOS drop, docs/deployment.md "SMB and
#            restarts"); the share is mounted again for the next round;
#   EMPTY    the hash of no data with exit status 0 (the bug);
#   WRONG    any other hash with exit status 0;
#   DOWN     port 445 did not answer within 60 s, so nothing was read;
#   NORESULT the probe ended without a shasum exit status (for example ssh failed).
# Writes OUT/report.txt (one line per round, then the counts) and, per round, what the VM saw
# (round-N.vm.txt) and the server's log since the restart (round-N.server.log). Exits 1 if any
# round was EMPTY, WRONG, DOWN or NORESULT, or if the share cannot be mounted again.
# shellcheck disable=SC2029,SC2329  # remote commands expand here on purpose; cleanup runs from the trap
set -euo pipefail

OUT=${1:?usage: VM=... SHARE=... HOST=... RESTART=... $0 OUT}
: "${VM:?VM: ssh target of the macOS VM}" "${SHARE:?SHARE: //user@host/share}"
: "${HOST:?HOST: the server as the VM reaches it}" "${RESTART:?RESTART: command that restarts the container}"
ROUNDS=${ROUNDS:-20}
EMPTY_SHA=e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855
mkdir -p "$OUT"
report=$OUT/report.txt

remote=$(ssh "$VM" 'mktemp -d /tmp/sacdfs-restart-read.XXXXXX')
mnt=$remote/mnt
cleanup() {
    ssh "$VM" "umount '$mnt' 2> /dev/null; rm -rf '$remote'" || true
}
trap cleanup EXIT

# Mounts the share unless it is mounted; a few tries, as the server may still be starting.
mount_share() {
    local try
    for try in 1 2 3 4 5; do
        ssh "$VM" "mkdir -p '$mnt'; mount | grep -q ' on $mnt ' || mount_smbfs -N '$SHARE' '$mnt'" && return 0
        sleep "$try"
    done
    echo "could not mount $SHARE on the VM" >&2
    return 1
}
mount_share

if [ -z "${FILE:-}" ]; then
    FILE=$(ssh "$VM" "cd '$mnt' && find . -type f -name '*.dsf' | LC_ALL=C sort | head -n 1")
    FILE=${FILE#./}
fi
[ -n "$FILE" ] || { echo "no .dsf file on the share" >&2; exit 2; }
want_size=$(ssh "$VM" "stat -f %z '$mnt/$FILE'")
want=$(ssh "$VM" "shasum -a 256 '$mnt/$FILE'" | cut -d' ' -f1)
[ "$want" != "$EMPTY_SHA" ] || { echo "$FILE reads as empty before any restart" >&2; exit 2; }

{
    echo "macOS $(ssh "$VM" sw_vers -productVersion) ($(ssh "$VM" sw_vers -buildVersion))"
    echo "file: $FILE, $want_size bytes, sha256 $want"
    echo "rounds: $ROUNDS"
} > "$report"

# Runs on the VM: wait for port 445, then read at once. Prints key=value lines.
probe=$(cat << 'PROBE'
host=$1 mnt=$2 file=$3
t0=$(date +%s)
until nc -z -G 1 "$host" 445 2> /dev/null; do
    [ $(( $(date +%s) - t0 )) -lt 60 ] || { echo "port=never"; exit 0; }
    sleep 0.1
done
echo "port_after=$(( $(date +%s) - t0 ))s"
echo "size_before=$(stat -f %z "$mnt/$file" 2>&1)"
sum=$(shasum -a 256 "$mnt/$file" 2>&1); rc=$?
echo "shasum_rc=$rc"
echo "shasum=$sum"
echo "size_after=$(stat -f %z "$mnt/$file" 2>&1)"
if mount | grep -q " on $mnt "; then echo "mounted=yes"; else echo "mounted=no"; fi
echo "--- smbutil statshares"
smbutil statshares -m "$mnt" 2>&1 || true
PROBE
)

declare -A count=([ok]=0 [error]=0 [dropped]=0 [EMPTY]=0 [WRONG]=0 [DOWN]=0 [NORESULT]=0)
for round in $(seq "$ROUNDS"); do
    lines=0
    if [ -n "${SERVER_LOG:-}" ]; then
        lines=$(bash -c "$SERVER_LOG" 2>&1 | wc -l)
    fi
    bash -c "$RESTART" > /dev/null
    seen=$OUT/round-$round.vm.txt
    ssh "$VM" "bash -s -- '$HOST' '$mnt' '$FILE'" <<< "$probe" > "$seen" 2>&1 || true
    if [ -n "${SERVER_LOG:-}" ]; then
        bash -c "$SERVER_LOG" 2>&1 | tail -n +"$((lines + 1))" > "$OUT/round-$round.server.log"
    fi
    rc=$(sed -n 's/^shasum_rc=//p' "$seen")
    got=$(sed -n 's/^shasum=//p' "$seen" | cut -d' ' -f1)
    if grep -qx 'port=never' "$seen"; then
        verdict=DOWN
    elif [ -z "$rc" ]; then
        verdict=NORESULT
    elif grep -qx 'mounted=no' "$seen"; then
        verdict=dropped
    elif [ "$rc" != 0 ]; then
        verdict=error
    elif [ "$got" = "$want" ]; then
        verdict=ok
    elif [ "$got" = "$EMPTY_SHA" ]; then
        verdict=EMPTY
    else
        verdict=WRONG
    fi
    count[$verdict]=$((count[$verdict] + 1))
    echo "round $round: $verdict ($(grep -E '^(port_after|port|size_before|size_after)=' "$seen" | tr '\n' ' '))" >> "$report"
    [ "$verdict" != dropped ] || ssh "$VM" "umount '$mnt' 2> /dev/null" || true
    if ! mount_share; then
        echo "stopped after round $round: the share could not be mounted again" >> "$report"
        cat "$report"
        exit 1
    fi
done

echo "ok ${count[ok]}, error ${count[error]}, dropped ${count[dropped]}, EMPTY ${count[EMPTY]}, WRONG ${count[WRONG]}, DOWN ${count[DOWN]}, NORESULT ${count[NORESULT]}" >> "$report"
cat "$report"
[ $((count[EMPTY] + count[WRONG] + count[DOWN] + count[NORESULT])) -eq 0 ]
