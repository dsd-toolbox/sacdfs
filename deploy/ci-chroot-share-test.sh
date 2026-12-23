#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The share test for a container image that cannot run as a container (the lab's arm64 board:
# rootless podman inside a job, where crun cannot mount proc). The image's files are exported
# into a directory; this script runs the image's own entry point in a chroot of it (SMB, guest
# access), copies the whole share over the loopback with smbclient and checks every track's
# hashes in the copy against the corpus manifest, as deploy/ci-share-test.sh does on a mount.
#
#   deploy/ci-chroot-share-test.sh ROOT
#
# smbclient, not the kernel's SMB client: the board's kernel has no cifs module loaded, and a job of
# a rootless runner can neither load one nor mount cifs. GitHub's test covers the kernel clients and NFS.
#
# Run from the repository root as root, in a job with /dev/fuse, CAP_SYS_ADMIN, samba-client and
# python3. The server has a mount namespace of its own: its mounts (the corpus, /dev, /proc, /sys and
# sacdfs) are never visible under ROOT outside it, and go when it exits.
set -euo pipefail

root=$1
[ -x "$root/usr/local/bin/entrypoint.sh" ] || { echo "$root is not an exported image"; exit 1; }
repo=$PWD
work=$(mktemp -d /tmp/sacdfs-share.XXXXXX)
log=$work/server.log
pid=

cleanup() {
    status=$?
    if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
        kill -TERM "$pid" 2>/dev/null || true
        for _ in $(seq 30); do kill -0 "$pid" 2>/dev/null || break; sleep 1; done
        kill -KILL "$pid" 2>/dev/null || true
    fi
    if [ "$status" -ne 0 ] && [ -r "$log" ]; then
        echo "--- server log (last 100 lines)"; tail -n 100 "$log"
    fi
    rm -rf "$work"
    exit "$status"
}
trap cleanup EXIT

in_image() { nsenter --target "$pid" --mount chroot "$root" env SMB=1 NFS=0 "$@"; }
# The names hold UTF-8. A read that fails shows as a missing or short file in the check below.
smb() { LC_ALL=C.UTF-8 timeout 900 smbclient //127.0.0.1/sacd -U guest% -m SMB3_11 -t 120 "$@"; }

echo "::group::Start the server (the image's entry point, in a chroot)"
mkdir -p "$root/images"
# The caller's mktemp -d makes ROOT 0700, and it is the server's /: smbd serves guests as nobody, who must get through it.
chmod 755 "$root"
# rbind: in a container, /dev/fuse and /dev/null can be mounts of their own on /dev.
# setsid: a stop signal the server sends to its process group must not reach this script.
# shellcheck disable=SC2016  # expanded by the inner shell
setsid unshare --mount --propagation private bash -euc '
    mount --bind "$2" "$1/images"
    for d in dev proc sys; do mount --rbind "/$d" "$1/$d"; done
    exec chroot "$1" env SMB=1 NFS=0 SMB_GUEST=1 /usr/local/bin/entrypoint.sh
' _ "$root" "$repo/tests/corpus/images" >"$log" 2>&1 &
pid=$!
for _ in $(seq 120); do
    kill -0 "$pid" 2>/dev/null || { echo "the server stopped"; exit 1; }
    in_image /usr/local/bin/healthcheck.sh >/dev/null 2>&1 && break
    sleep 1
done
in_image /usr/local/bin/healthcheck.sh
echo "::endgroup::"

echo "::group::Read the corpus over SMB"
smb -c 'recurse ON; ls' >"$work/list" 2>&1 || { tail -n 20 "$work/list"; echo "the listing failed"; exit 1; }
if grep NT_STATUS_ "$work/list"; then echo "the listing has errors"; exit 1; fi
# The share has the size of its images, all of it used, and is never 0 bytes (#62, #217).
read -r size avail < <(sed -n 's/^[[:space:]]*\([0-9]*\) blocks of size [0-9]*\. \([0-9]*\) blocks available.*/\1 \2/p' "$work/list" | tail -n 1) ||
    { tail -n 5 "$work/list"; echo "the listing reports no share size"; exit 1; }
echo "share: $size blocks, $avail available"
[ "$size" -gt 0 ] || { echo "the share reports size 0"; exit 1; }
[ "$avail" -eq 0 ] || { echo "the share reports free space: $avail blocks"; exit 1; }
# Every file has the read-only attribute (#217). A line: name, attributes, size, date (5 fields).
awk '/^  / && $NF ~ /^[0-9][0-9][0-9][0-9]$/ && $(NF-6) !~ /D/ {
         files++
         if ($(NF-6) !~ /^[A-Z]*R[A-Z]*$/) { print "not read-only: " $0; bad++ }
     }
     END { print files + 0 " files listed, " bad + 0 " not read-only"; exit !(files > 0 && !bad) }' "$work/list"
mkdir "$work/copy"
(cd "$work/copy" && smb -c 'prompt OFF; recurse ON; mget *') >"$work/get" 2>&1 || { tail -n 20 "$work/get"; echo "the copy failed"; exit 1; }
grep NT_STATUS_ "$work/get" | head -n 20 || true
du -sh "$work/copy"
python3 -I "$repo/deploy/check-share.py" "$repo/tests/corpus/manifest.json" "$work/copy" --min 400 --wav
echo "::endgroup::"
echo "share test passed (SMB, chroot of the image)"
