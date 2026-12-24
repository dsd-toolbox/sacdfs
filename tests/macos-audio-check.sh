#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# macOS's own audio stack reads the corpus through a sacdfs-nfs mount (#21, public 625): no
# desktop session and no permission are needed, so it runs in any macOS clone. It is the part of
# the player check that does not need the Music app.
#
#   tests/macos-audio-check.sh SACDFS-NFS OUT
#
# The corpus is served by `sacdfs-nfs` and mounted by the Mac's own NFS client (as in
# tests/macos-nfs.sh, which compares the bytes with Linux). Then, for every file of EXT
# (default .wav): `afinfo` must read it, and the channel count and sample rate it reports must
# be the ones in the file's own header. Three short files are played with `afplay -v 0` (volume
# zero, 1 second each), so that nothing is heard. Writes report.txt to OUT and prints it. Exits 1
# if any file fails. SOURCE (default tests/corpus/images), PORT and EXT may be set.
# Bash 3.2 compatible.
# shellcheck disable=SC2329  # cleanup runs from the trap
set -euo pipefail

SERVER=$(cd "$(dirname "${1:?usage: $0 SACDFS-NFS OUT}")" && pwd)/$(basename "$1")
OUT=${2:?usage: $0 SACDFS-NFS OUT}
SOURCE=${SOURCE:-tests/corpus/images}
PORT=${PORT:-$((20000 + $(id -u) % 10000))}
EXT=${EXT:-.wav}

if [ "$(uname)" != Darwin ]; then
    echo "this check is for macOS" >&2
    exit 2
fi

mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
report=$OUT/report.txt
work=$(mktemp -d /tmp/sacdfs-audio.XXXXXX)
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
    if mounted; then
        echo "the mount is still there; leaving $work alone" >&2
        return
    fi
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

# The channel count and sample rate in the header of a WAV or RF64 file (the `fmt ` chunk lies
# in the first 128 bytes). Prints "CHANNELS RATE", or nothing.
header() {
    local at
    at=$(head -c 128 "$1" | LC_ALL=C grep -abo 'fmt ' | head -n 1 | cut -d: -f1)
    [ -n "$at" ] || return 0
    echo "$(od -An -tu2 -j $((at + 10)) -N2 "$1" | tr -d ' ') $(od -An -tu4 -j $((at + 12)) -N4 "$1" | tr -d ' ')"
}

total=0
bad=0
played=0
: > "$work/bad.txt"
while IFS= read -r f; do
    total=$((total + 1))
    want=$(header "$f")
    info=$(afinfo "$f" 2>&1) || { bad=$((bad + 1)); echo "afinfo failed: ${f#"$mnt"/}" >> "$work/bad.txt"; continue; }
    got=$(echo "$info" | sed -n 's/^Data format: *\([0-9]*\) ch, *\([0-9]*\) Hz.*/\1 \2/p' | head -n 1)
    if [ -z "$want" ] || [ "$got" != "$want" ]; then
        bad=$((bad + 1))
        echo "header says '${want:-none}', afinfo says '${got:-none}': ${f#"$mnt"/}" >> "$work/bad.txt"
        continue
    fi
    if [ "$played" -lt 3 ]; then
        afplay -v 0 -t 1 "$f" 2>&1 || { bad=$((bad + 1)); echo "afplay failed: ${f#"$mnt"/}" >> "$work/bad.txt"; }
        played=$((played + 1))
    fi
done < <(find "$mnt" -type f -name "*$EXT" | LC_ALL=C sort)

{
    echo "macOS $(sw_vers -productVersion) ($(sw_vers -buildVersion)), $(uname -m)"
    echo "sacdfs-nfs $("$SERVER" --version 2> /dev/null | head -n 1), mounted by the Mac's NFS client"
    echo "files ($EXT): $total, afinfo read and header equal: $((total - bad)), failed: $bad; played at volume 0: $played"
    head -n 20 "$work/bad.txt"
} > "$report"
cat "$report"
[ "$total" -gt 0 ] && [ "$bad" -eq 0 ]
