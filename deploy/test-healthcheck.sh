#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Test of the NFSv4 request in deploy/healthcheck.sh (#1166), and of what the entry point logs about a
# server that hangs or ends (#1186, below). The request: the function is cut out of the script
# and run against a stand-in server on a free port, so no container, mount or NFS server is needed. The stand-in
# reads the call strictly and answers it, refuses it, answers nothing, or closes the connection.
#
#   bash deploy/test-healthcheck.sh
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
nfs=$(sed -n '/^nfs4_answers() {/,/^}/p' "$here/healthcheck.sh")
[[ $nfs == *'/127.0.0.1/2049'* ]] || { echo "FAIL: nfs4_answers is not in healthcheck.sh"; exit 1; }
fail=0

check() { # check NAME WANTED(ok|bad) SERVER_MODE SHARE_NAME
    local port got=ok
    coproc SERVER { exec python3 -I "$here/ci-nfs4-stand-in.py" "$3" "$4"; }
    local pid=$SERVER_PID
    read -r port <&"${SERVER[0]}"
    SHARE_NAME=$4 timeout 2 bash -c "${nfs/\/2049/\/$port}"$'\nnfs4_answers' 2>/dev/null || got=bad
    kill "$pid" 2>/dev/null
    wait "$pid" 2>/dev/null
    if [ "$got" = "$2" ]; then echo "ok   $1"; else echo "FAIL $1: wanted $2, got $got"; fail=1; fi
}
for share in sacd a ab abc my-Share_1.x; do check "answered, share $share" ok answer "$share"; done
check "a refusal is an answer" ok refuse sacd
check "connected, but no answer" bad silent sacd
check "the connection is closed" bad close sacd
check "the call is not accepted" bad denied sacd

# The entry point's watch_nfs and its last lines, cut out as well. The stand-in is stopped with
# kill -STOP, as a hung NFS-Ganesha is; the waits are shortened.
tmp=$(mktemp -d)
server=
watcher=
trap 'kill -KILL $server $watcher 2>/dev/null; rm -rf "$tmp"' EXIT
expect() { # expect NAME WANTED GOT
    if [ "$2" = "$3" ]; then echo "ok   $1"; else printf 'FAIL %s: wanted\n%s\ngot\n%s\n' "$1" "$2" "$3"; fail=1; fi
}
watch=$(sed -n '/^watch_nfs() {/,/^}/p' "$here/entrypoint.sh")
[[ $watch == *'/usr/local/bin/healthcheck.sh nfs'* ]] || { echo "FAIL: watch_nfs is not in entrypoint.sh"; exit 1; }
watch=${watch//\/usr\/local\/bin\/healthcheck.sh/bash \"$tmp/healthcheck.sh\"}
watch=$(sed -E 's/sleep [0-9]+/sleep 0.2/' <<<"$watch")
start_watch() { # a stand-in and the watcher, which logs to $tmp/log
    coproc SERVER { exec python3 -I "$here/ci-nfs4-stand-in.py" serve sacd; }
    server=$SERVER_PID
    read -r port <&"${SERVER[0]}"
    sed -e "s,/2049,/$port," -e 's/timeout 5/timeout 1/' "$here/healthcheck.sh" >"$tmp/healthcheck.sh"
    [ -z "${1:-}" ] || kill -STOP "$server"
    : >"$tmp/log"
    NFS=1 SHARE_NAME=sacd bash -c 'log() { echo "$*"; }'$'\n'"$watch"$'\nwatch_nfs' >"$tmp/log" &
    watcher=$!
}
stop_watch() {
    kill -KILL "$watcher" "$server" 2>/dev/null
    wait "$watcher" "$server" 2>/dev/null
}
lines() { # lines N: wait until the log has N lines, at most 20 s, then long enough for one too many
    for _ in $(seq 100); do [ "$(wc -l <"$tmp/log")" -ge "$1" ] && break; sleep 0.2; done
    sleep 4
    sed 's/: clients cannot.*//' "$tmp/log"
}
start_watch
sleep 2
expect "NFS answers: nothing in the log" "" "$(cat "$tmp/log")"
kill -STOP "$server"
hung="warning: NFS stopped answering"
expect "NFS hangs: one line" "$hung" "$(lines 1)"
kill -CONT "$server"
expect "NFS answers again: one line" "$hung"$'\n'"NFS answers again" "$(lines 2)"
kill -STOP "$server"
expect "NFS hangs a second time" "$hung"$'\n'"NFS answers again"$'\n'"$hung" "$(lines 3)"
stop_watch
start_watch hung
expect "NFS never answered" "warning: NFS has not answered since the start" "$(lines 1)"
stop_watch
server='' watcher=''

last=$(sed -n '/^wait -n /,$p' "$here/entrypoint.sh")
[[ $last == *stop_all* ]] || { echo "FAIL: the end of entrypoint.sh was not found"; exit 1; }
killed() { # killed INDEX: the end of the entry point, with the program of that index killed
    bash -c 'log() { echo "$*"; }; stop_all() { kill "${pids[@]}" 2>/dev/null; }
        names=(sacdfs "smbd (SMB)" "ganesha.nfsd (NFS)") pids=()
        for _ in 0 1 2; do sleep 30 & pids+=($!); done
        kill -KILL "${pids['"$1"']}"'$'\n'"$last" 2>/dev/null
    echo "exit $?"
}
i=0
for name in sacdfs "smbd (SMB)" "ganesha.nfsd (NFS)"; do
    expect "$name killed: the log names it" "$name stopped (status 137), so the container stops"$'\nexit 137' "$(killed "$i")"
    i=$((i + 1))
done
exit "$fail"
