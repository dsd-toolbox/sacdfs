#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# A macOS player's library import of a sacdfs mount (#625), run on the Mac itself: the
# corpus served by `sacdfs-nfs` and mounted by the Mac's own NFS client (as in
# tests/macos-nfs.sh), then imported by the player and compared with the files' own tags
# (scripts/player_import.py: tracks, titles, artists, albums, pictures).
#
#   tests/macos-player-import-nfs.sh SACDFS-NFS OUT
#
# For a share served from a Linux sacdfs over SMB, with the FUSE request counts, use
# tests/macos-player-import.sh from the Linux side instead.
#
# Runs as the user logged in to the Mac's desktop (Music needs a window server); the process
# that runs it needs Automation (Music, System Events) and Accessibility, as for
# player_import.py. SOURCE (default tests/corpus/images), PORT, PLAYER (default music) and
# EXT (default .wav) may be set. Writes expect.json, PLAYER.json and report.txt to OUT and
# prints the report. Exits 1 if the player's library differs from the mount. The output is
# muted; run it in a VM, never on a machine with speakers on. Bash 3.2 compatible.
# shellcheck disable=SC2329  # cleanup runs from the trap
set -euo pipefail

SERVER=$(cd "$(dirname "${1:?usage: $0 SACDFS-NFS OUT}")" && pwd)/$(basename "$1")
OUT=${2:?usage: $0 SACDFS-NFS OUT}
SOURCE=${SOURCE:-tests/corpus/images}
PORT=${PORT:-$((20000 + $(id -u) % 10000))}
PLAYER=${PLAYER:-music}
EXT=${EXT:-.wav}
here=$(cd "$(dirname "$0")/.." && pwd)

if [ "$(uname)" != Darwin ]; then
    echo "this check is for macOS" >&2
    exit 2
fi

mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
report=$OUT/report.txt
work=$(mktemp -d /tmp/sacdfs-players.XXXXXX)
mnt=$work/mnt
mkdir -p "$mnt"
pid=

mounted() {
    [ -n "$(ls -A "$mnt" 2> /dev/null)" ]
}

cleanup() {
    if mounted; then
        for _ in 1 2 3 4 5 6 7 8 9; do
            umount "$mnt" 2> /dev/null && break
            sleep 1
        done
    fi
    if [ -n "$pid" ]; then kill "$pid" 2> /dev/null || true; fi
    sleep 0.2
    rm -rf "$work"
}
trap cleanup EXIT

"$SERVER" --port "$PORT" "$SOURCE" "$mnt" > "$work/server.log" 2>&1 &
pid=$!
for _ in $(seq 300); do
    if mounted; then break; fi
    kill -0 "$pid" 2> /dev/null || { echo "the server exited; its log:" >&2; cat "$work/server.log" >&2; exit 1; }
    sleep 0.1
done
if ! mounted; then
    echo "timed out waiting for the mount; server log:" >&2
    cat "$work/server.log" >&2
    exit 1
fi

{
    echo "macOS $(sw_vers -productVersion) ($(sw_vers -buildVersion)), $(uname -m)"
    echo "sacdfs-nfs $("$SERVER" --version 2> /dev/null | head -n 1), mounted by the Mac's NFS client"
    if [ "$PLAYER" = music ]; then
        echo "Music $(defaults read /System/Applications/Music.app/Contents/Info CFBundleShortVersionString)"
    fi
    echo "files on the mount ($EXT): $(find "$mnt" -type f -name "*$EXT" | wc -l | tr -d ' ')"
} > "$report"

status=0
python3 -I "$here/scripts/player_import.py" run "$mnt" --player "$PLAYER" --ext "$EXT" --out "$OUT" \
    >> "$report" 2>&1 || status=$?
echo "requests: not counted (the NFS front end logs no request lines; the SMB run counts them)" >> "$report"
cat "$report"
exit "$status"
