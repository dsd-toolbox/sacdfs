#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The upsampled view (--upsample) over the NFS front end on a Mac (#177, #23), end to end:
#
#   tests/macos-upsample.sh SACDFS-NFS DSF-UPSAMPLE-EXAMPLE
#
# 1. Mounts SOURCE (default tests/corpus/images) with `--upsample dsd128` as the current
#    user and lists the view: every disc that has a `Stereo` folder with DSF files has a
#    `Stereo [DSD128]` folder with the same file names.
# 2. Reads one file of the view whole, and compares its SHA-256 with the engine's own
#    conversion (examples/dsf_upsample.rs) of the plain DSF of the same mount.
# 3. Prints the wall time of the first read (the render) and of a second one (the cache),
#    the highest resident size sampled for the server while it read, and the converter's own
#    peak (`/usr/bin/time -l`), so that they can be read beside the Linux test plan's figures.
# 4. Stops the server with SIGTERM and checks that it unmounted.
#
# macOS only (the mount is the helper's, as in tests/macos-nfs.sh). Bash 3.2 compatible.
set -euo pipefail

SERVER=$(cd "$(dirname "${1:?usage: $0 SACDFS-NFS DSF-UPSAMPLE-EXAMPLE}")" && pwd)/$(basename "$1")
CONVERT=$(cd "$(dirname "${2:?usage: $0 SACDFS-NFS DSF-UPSAMPLE-EXAMPLE}")" && pwd)/$(basename "$2")
SOURCE=${SOURCE:-tests/corpus/images}
PORT=${PORT:-$((20000 + $(id -u) % 10000))}
RATE=128

if [ "$(uname)" != Darwin ]; then
    echo "this check is for macOS" >&2
    exit 2
fi

work=$(mktemp -d /tmp/sacdfs-up.XXXXXX)
mnt=$work/mnt
mkdir -p "$mnt"
pid=
sampler=

mounted() {
    [ -n "$(ls -A "$mnt" 2> /dev/null)" ]
}

unmount() {
    for _ in 1 2 3 4 5 6 7 8 9; do
        umount "$mnt" 2> /dev/null && return
        sleep 1
    done
    umount "$mnt"
}

cleanup() {
    if [ -n "$sampler" ]; then kill "$sampler" 2> /dev/null || true; fi
    if mounted; then unmount || true; fi
    if [ -n "$pid" ]; then kill "$pid" 2> /dev/null || true; fi
    sleep 0.2
    # For the CI artifact: keep the server's log when asked to.
    if [ -n "${SERVER_LOG_COPY:-}" ]; then cp "$work/server.log" "$SERVER_LOG_COPY" 2> /dev/null || true; fi
    rm -rf "$work"
}
trap cleanup EXIT

# The cache folder is made by sacdfs (mode 0700); a folder made here by hand is refused.
"$SERVER" --port "$PORT" --upsample "dsd$RATE" --upsample-cache "$work/cache" \
    "$SOURCE" "$mnt" > "$work/server.log" 2>&1 &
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
echo "mounted on $mnt with --upsample dsd$RATE"

# 1. List the view.
discs=0
files=0
smallest=
smallest_view=
smallest_size=0
for d in "$mnt"/*/; do
    [ -d "${d}Stereo" ] || continue
    plain=$(cd "${d}Stereo" && find . -maxdepth 1 -name '*.dsf' | LC_ALL=C sort)
    [ -n "$plain" ] || continue
    view=$(cd "${d}Stereo [DSD$RATE]" && find . -maxdepth 1 -name '*.dsf' | LC_ALL=C sort)
    if [ "$plain" != "$view" ]; then
        echo "FAIL: ${d}: the view's names differ from the plain DSF names" >&2
        exit 1
    fi
    discs=$((discs + 1))
    while IFS= read -r name; do
        files=$((files + 1))
        size=$(wc -c < "${d}Stereo/$name" | tr -d ' ')
        if [ -z "$smallest" ] || [ "$size" -lt "$smallest_size" ]; then
            smallest=${d}Stereo/${name#./}
            smallest_view="${d}Stereo [DSD$RATE]/${name#./}"
            smallest_size=$size
        fi
    done << EOF
$plain
EOF
done
if [ "$discs" -eq 0 ] || [ -z "$smallest" ]; then
    echo "FAIL: no disc with DSF files in the mount" >&2
    exit 1
fi
echo "view: $discs discs, $files DSD128 files with the plain names"
view_file=$smallest_view
echo "file: ${view_file#"$mnt"/}"
# Through a file, not a pipe: head closing the pipe early would SIGPIPE ls and abort under pipefail.
# shellcheck disable=SC2012
ls -l "$(dirname "$view_file")" > "$work/listing"
head -n 5 "$work/listing"

# 2. The engine's own output for the plain DSF of the same mount.
cp "$smallest" "$work/plain.dsf"
# The converter asserts a DSD64 input with no modulator reset (examples/dsf_upsample.rs): a corpus file it
# refuses fails this step for that reason, not because of the view. time(1) reports on stderr.
if ! /usr/bin/time -l "$CONVERT" --rate "$RATE" "$work/plain.dsf" "$work/oracle.dsf" 2> "$work/convert.time"; then
    echo "FAIL: the converter refused $smallest" >&2
    cat "$work/convert.time" >&2
    exit 1
fi
want=$(shasum -a 256 "$work/oracle.dsf" | cut -d' ' -f1)
oracle_size=$(wc -c < "$work/oracle.dsf" | tr -d ' ')

# 3. Read the view file whole, twice, sampling the server's resident size meanwhile.
: > "$work/rss"
(
    while kill -0 "$pid" 2> /dev/null; do
        ps -o rss= -p "$pid" >> "$work/rss" 2> /dev/null || true
        sleep 0.2
    done
) &
sampler=$!
start=$(date +%s)
got=$(shasum -a 256 "$view_file" | cut -d' ' -f1)
first=$(($(date +%s) - start))
start=$(date +%s)
again=$(shasum -a 256 "$view_file" | cut -d' ' -f1)
second=$(($(date +%s) - start))
kill "$sampler" 2> /dev/null || true
sampler=
size=$(wc -c < "$view_file" | tr -d ' ')
if [ "$size" != "$oracle_size" ]; then
    echo "FAIL: the view file is $size bytes, the converter's output $oracle_size" >&2
    exit 1
fi
if [ "$got" != "$want" ] || [ "$again" != "$want" ]; then
    echo "FAIL: SHA-256 of the view file $got (second read $again), the converter's $want" >&2
    exit 1
fi
peak_kb=$(LC_ALL=C sort -n "$work/rss" | tail -n 1 | tr -d ' ')
conv_peak=$(awk '/maximum resident set size/ { print $1 }' "$work/convert.time")
echo "read: $size bytes, SHA-256 identical to the converter's output"
echo "time: first read $first s (render), second read $second s (cache)"
echo "memory: server peak resident ${peak_kb:-?} KiB (sampled); converter alone ${conv_peak:-?} bytes"

# 4. SIGTERM unmounts.
kill -TERM "$pid"
wait "$pid"
pid=
if mounted; then
    echo "FAIL: still mounted after SIGTERM" >&2
    exit 1
fi
echo "SIGTERM: unmounted and stopped"
echo "all upsampled view checks passed"
