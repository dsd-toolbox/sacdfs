#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# NFSv4 clients that die without a goodbye (#1166): libnfs clients read tracks from the container's
# NFS export and are killed (SIGKILL) at a random moment, ROUNDS times, PARALLEL at once. After each
# tenth of the rounds, and once more after the lease of the last ones has run out, a new client must
# mount, list the share and read a whole track within 20 s.
#
#   deploy/ci-nfs-killed-clients-test.sh RUNTIME IMAGE [ROUNDS]     # RUNTIME: "docker" or "sudo podman"
#
# Run from the repository root. libnfs is the client of Kodi, VLC and fuse-nfs; it runs in user
# space, so this needs no NFS module and each client is a process that can really be killed.
set -euo pipefail

read -r -a rt <<<"$1"
image=$2
rounds=${3:-300}
parallel=${PARALLEL:-6}
lease_wait=${LEASE_WAIT:-130}   # Ganesha's lease is 60 s; its reaper runs in between
client_base=${CLIENT_IMAGE:-registry.fedoraproject.org/fedora:44@sha256:98b558564d3510363f0f706a44b1ee9de461b030373d741c5729ae3f24d8cb26}
here=$(cd "$(dirname "$0")" && pwd)
# shellcheck source=deploy/ci-caps.sh
. "$here/ci-caps.sh"
srv=sacdfs-killed cli=sacdfs-killed-client net=sacdfs-killed
lib=$(mktemp -d)

cleanup() {
    local rc=$?
    set +e
    if [ "$rc" != 0 ]; then
        echo "--- server: threads (name, state, kernel wait), connections, log"
        # shellcheck disable=SC2016 # expanded by the bash inside the container
        "${rt[@]}" exec "$srv" bash -c 'for t in /proc/[0-9]*/task/*; do
            echo "${t#/proc/} $(cat "$t/comm") $(sed -n "s/^State:[[:space:]]*//p" "$t/status") $(cat "$t/wchan")"; done 2>/dev/null
            cat /proc/net/tcp /proc/net/tcp6'
        "${rt[@]}" logs "$srv" 2>&1 | grep -v ' INFO  sacdfs::' | tail -n 60
    fi
    "${rt[@]}" rm -f "$cli" "$srv" >/dev/null 2>&1
    "${rt[@]}" network rm "$net" >/dev/null 2>&1
    rm -rf "$lib"
    exit "$rc"
}
trap cleanup EXIT

# The corpus's tracks end after a second or two; one longer disc, so that a kill lands in a read.
cp tests/corpus/images/*.iso "$lib/"
python3 -I scripts/play-disc.py --stereo "$lib/play.iso"
chmod 755 "$lib"

"${rt[@]}" network create "$net" >/dev/null
"${rt[@]}" run -d --name "$srv" --network "$net" "${SERVER_OPTS[@]}" "${OPEN_ACCESS[@]}" \
    --security-opt label=disable -v "$lib:/images:ro" "$image" >/dev/null
RUNTIME="${rt[*]}" "$here/ci-wait-healthy.sh" "$srv"

"${rt[@]}" run -d --name "$cli" --network "$net" "$client_base" sleep infinity >/dev/null
"${rt[@]}" exec "$cli" dnf -y -q --setopt=install_weak_deps=False install libnfs-utils findutils >/dev/null
addr=$("${rt[@]}" exec "$cli" getent hosts "$srv" | awk '{print $1; exit}')

"${rt[@]}" exec -i "$cli" bash -s "$addr" "$rounds" "$parallel" "$lease_wait" <<'CLIENT'
set -euo pipefail
base=nfs://$1/sacd rounds=$2 parallel=$3 lease_wait=$4
fresh() { # a new client: list everything, read one whole track
    local t0=$SECONDS bytes
    timeout -k 1 20 nfs-ls -R "$base?version=4" >/tmp/list || { echo "FAIL after $1: a new client cannot list the share"; return 1; }
    bytes=$(timeout -k 1 20 nfs-cat "$base/${tracks[0]}?version=4" | wc -c) || { echo "FAIL after $1: a new client cannot read"; return 1; }
    [ "$bytes" -gt 1000000 ] || { echo "FAIL after $1: only $bytes bytes read"; return 1; }
    echo "after $1: a new client listed the share and read $bytes bytes in $((SECONDS - t0)) s"
}
timeout 60 nfs-ls -R "$base?version=4" >/tmp/first
head -n 5 /tmp/first
mapfile -t tracks < <(sed -n 's/^-.* [0-9][0-9]* \(play\/.*\.dsf\)$/\1/p' /tmp/first)
[ "${#tracks[@]}" -gt 0 ] || { echo "no track of the long disc in the listing"; exit 1; }
fresh "0 kills"
killed=0 ended=0
for ((r = 1; r <= rounds; r++)); do
    pids=()
    for ((p = 0; p < parallel; p++)); do
        nfs-cat "$base/${tracks[RANDOM % ${#tracks[@]}]}?version=4" >/dev/null 2>&1 &
        pids+=($!)
    done
    for pid in "${pids[@]}"; do
        sleep "0.0$((RANDOM % 90 + 10))"
        if kill -KILL "$pid" 2>/dev/null; then killed=$((killed + 1)); else ended=$((ended + 1)); fi
    done
    wait 2>/dev/null || true
    if ((r % (rounds / 10 > 0 ? rounds / 10 : 1) == 0)); then fresh "$killed kills ($ended ended before)"; fi
done
[ "$killed" -ge "$rounds" ] || { echo "only $killed clients were killed: nothing was tested"; exit 1; }
sleep "$lease_wait"
fresh "$killed kills and the end of their leases"
CLIENT
"${rt[@]}" exec "$srv" /usr/local/bin/healthcheck.sh
echo "killed NFSv4 clients test passed: ${rt[*]}"
