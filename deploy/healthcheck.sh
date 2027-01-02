#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Container health: the sacdfs mount answers, and every server the entry point started is
# still running and answers. Cheap: one stat of the mount root (no decoding), a few kill -0, one
# connection to smbd and one NFSv4 request. `healthcheck.sh nfs` makes only the NFSv4 request: the
# entry point's watch_nfs runs that.
set -u
if [ "${1:-}" != nfs ]; then
    timeout 5 mountpoint -q /srv/sacd
    case $? in
        0) ;;
        124) echo "the mount does not answer"; exit 1 ;;
        *) echo "sacdfs is not mounted"; exit 1 ;;
    esac
    # --cached=never: the kernel would answer from its cache while sacdfs hangs (#1166).
    timeout 5 stat --cached=never -t /srv/sacd >/dev/null || { echo "the mount does not answer"; exit 1; }
    [ -r /run/sacdfs-pids ] || { echo "starting"; exit 1; }
    while read -r p; do
        kill -0 "$p" 2>/dev/null || { echo "process $p is gone"; exit 1; }
    done </run/sacdfs-pids
    case "${SMB:-1}" in 1 | yes | true | on)
        timeout 5 bash -c '</dev/tcp/127.0.0.1/445' 2>/dev/null || { echo "smbd is not listening"; exit 1; } ;;
    esac
fi
# An NFSv4 request, not only an open port (#1166): NFS-Ganesha went on accepting connections, and
# answering the empty call that rpcinfo makes, while no client could mount any more. This is one call
# with what a mount asks for: a client id (never confirmed, and the same one each time, so nothing
# adds up), the root, the share and its type. Any answer counts, also a refusal: NFS_CLIENTS need not
# contain the container itself.
# shellcheck disable=SC2329 # run by the bash below
nfs4_answers() {
    local LC_ALL=C name=${SHARE_NAME:-sacd} zeros='\0\0\0' call length mark
    words() { # 32-bit numbers as printf escapes
        local w
        for w; do printf '\\x%02x\\x%02x\\x%02x\\x%02x' $((w >> 24 & 255)) $((w >> 16 & 255)) $((w >> 8 & 255)) $((w & 255)); done
    }
    # Call number, CALL, RPC 2, NFS (100003) version 4, COMPOUND; AUTH_SYS as nobody; no verifier.
    call=$(words 0x5acdf5 0 2 100003 4 1 1 20 0 0 65534 65534 0 0 0)
    call+=$(words 0 0 4) # no tag, NFSv4.0, four operations
    # SETCLIENTID: verifier, name, and a callback address that is none.
    call+=$(words 35 0 1 16)'sacdfs-container'$(words 0 3)'tcp\0'$(words 11)'0.0.0.0.0.0\0'$(words 0)
    # PUTROOTFH, LOOKUP of the share (the entry point allows only A-Z a-z 0-9 . _ -), GETATTR of its type.
    call+=$(words 24 15 ${#name})$name${zeros:0:$(((-${#name} & 3) * 2))}$(words 9 1 2)
    length=$(printf '%b' "$call" | wc -c)
    exec 3<>/dev/tcp/127.0.0.1/2049 || return 1
    printf '%b' "$(words $((0x80000000 | length)))$call" >&3
    mark=$(head -c 4 <&3 | od -An -v -tx1 | tr -d ' \n')
    [ ${#mark} = 8 ] || return 1
    # The whole reply is read, so that the connection ends without an error in the server's log.
    # It starts with the call number, REPLY, accepted, no verifier (2 words), success.
    [[ $(head -c $((0x$mark & 0x7fffffff)) <&3 | od -An -v -tx1 | tr -d ' \n') =~ ^005acdf5000000010{32} ]]
}
case "${NFS:-1}" in 1 | yes | true | on)
    export -f nfs4_answers
    timeout 5 bash -c nfs4_answers 2>/dev/null || { echo "NFS accepts no NFSv4 request, or does not answer it"; exit 1; } ;;
esac
exit 0
