#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# A macOS player's library import of a sacdfs SMB share (#625), run from a Linux test host:
# the player's tracks, titles, artists, albums and pictures against the files' own tags, and
# the FUSE requests the import caused on the server.
#
#   VM=user@mac SHARE=//user@server/share SERVER_LOG='ssh server podman logs sacdfs' \
#       tests/macos-player-import.sh OUT
#
# VM     ssh target of the macOS VM: its user is logged in to the desktop (automatic login),
#        holds the share's password in the login keychain (mount_smbfs -N), and has granted
#        Automation (Music, System Events) and Accessibility to sshd-keygen-wrapper.
# SHARE  the share for mount_smbfs, //user@host/share.
# SERVER_LOG  a command that prints the server's whole log so far; the server runs with
#        RUST_LOG=info,fuser::request=debug (or SACDFS_REQUESTS=no to skip the count).
# PLAYER music (default; Music.app, which comes with macOS). EXT .wav (default).
#
# Writes to OUT: expect.json, PLAYER.json, report.txt (the comparison, the macOS and player
# versions and the FUSE requests per kind). Exits 1 if the player's library differs from the
# share. Never run against a machine with speakers on; the VM's output is muted.
# shellcheck disable=SC2029,SC2329  # remote commands expand here on purpose; cleanup runs from the trap
set -euo pipefail

OUT=${1:?usage: VM=... SHARE=... SERVER_LOG=... $0 OUT}
: "${VM:?VM: ssh target of the macOS VM}" "${SHARE:?SHARE: //user@host/share}"
PLAYER=${PLAYER:-music}
EXT=${EXT:-.wav}
here=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$OUT"
report=$OUT/report.txt

remote=$(ssh "$VM" 'mktemp -d /tmp/sacdfs-players.XXXXXX')
cleanup() {
    ssh "$VM" "umount '$remote/mnt' 2> /dev/null; rm -rf '$remote'" || true
}
trap cleanup EXIT

scp -q "$here/scripts/player_import.py" "$VM:$remote/"
ssh "$VM" "mkdir '$remote/mnt' && mount_smbfs -N '$SHARE' '$remote/mnt'"

{
    echo "macOS $(ssh "$VM" sw_vers -productVersion) ($(ssh "$VM" sw_vers -buildVersion))"
    if [ "$PLAYER" = music ]; then
        echo "Music $(ssh "$VM" defaults read /System/Applications/Music.app/Contents/Info CFBundleShortVersionString)"
    fi
} > "$report"

lines=
if [ -n "${SERVER_LOG:-}" ] && [ "${SACDFS_REQUESTS:-yes}" != no ]; then
    lines=$(bash -c "$SERVER_LOG" 2>&1 | wc -l)
fi

status=0
ssh "$VM" "cd '$remote' && python3 -I player_import.py run '$remote/mnt' --player '$PLAYER' --ext '$EXT' --out '$remote/out' 2>&1" \
    >> "$report" || status=$?

if [ -n "$lines" ]; then
    bash -c "$SERVER_LOG" 2>&1 | tail -n +"$((lines + 1))" | python3 -I "$here/scripts/fuse_requests.py" count - >> "$report"
fi
scp -q "$VM:$remote/out/*.json" "$OUT/"
cat "$report"
exit "$status"
