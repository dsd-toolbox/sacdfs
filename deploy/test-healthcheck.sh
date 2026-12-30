#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Test of the NFSv4 request in deploy/healthcheck.sh (#1166): the function is cut out of the script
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
exit "$fail"
