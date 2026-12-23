#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The share test for a container image that cannot run as a container (the lab's arm64 board:
# rootless podman inside a job, where crun cannot mount proc). The image's files are exported
# into a directory; this script runs the image's own entry point in a chroot of it (SMB, guest
# access), mounts the share over the loopback with the kernel's SMB client and checks every
# track's hashes against the corpus manifest, as deploy/ci-share-test.sh does.
#
#   deploy/ci-chroot-share-test.sh ROOT
#
# Run from the repository root as root, in a privileged job with cifs-utils and python3 and a
# kernel that has the cifs module. NFS is left to GitHub's test. Removes what it mounts and starts.
set -euo pipefail

root=$1
[ -d "$root/usr/local/bin" ] || { echo "$root is not an exported image"; exit 1; }
repo=$PWD
mnt=$(mktemp -d /var/tmp/sacdfs-share.XXXXXX)
pid=

cleanup() {
    status=$?
    mountpoint -q "$mnt" && umount "$mnt" || true
    if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
        kill -TERM "$pid" 2>/dev/null || true
        for _ in $(seq 30); do kill -0 "$pid" 2>/dev/null || break; sleep 1; done
        kill -KILL "$pid" 2>/dev/null || true
    fi
    if [ "$status" -ne 0 ] && [ -r "$root/tmp/server.log" ]; then
        echo "--- server log (last 100 lines)"; tail -n 100 "$root/tmp/server.log"
    fi
    # A mount that stays is reported and fails the run: the caller's rm -rf must not reach it.
    for m in sys proc dev images; do
        if mountpoint -q "$root/$m"; then
            umount "$root/$m" 2>/dev/null || umount -l "$root/$m" 2>/dev/null || true
            if mountpoint -q "$root/$m"; then
                echo "ERROR: $root/$m is still mounted after the unmount"
                [ "$status" -ne 0 ] || status=1
            fi
        fi
    done
    rmdir "$mnt" 2>/dev/null || true
    exit "$status"
}
trap cleanup EXIT

modprobe cifs 2>/dev/null || true
grep -qw cifs /proc/filesystems || { echo "the kernel has no cifs client"; exit 1; }

mkdir -p "$root/images" "$root/tmp"
mount --bind "$repo/tests/corpus/images" "$root/images"
mount --bind /dev "$root/dev"
mount -t proc proc "$root/proc"
mount --bind /sys "$root/sys"

echo "::group::Start the server (the image's entry point, in a chroot)"
chroot "$root" env SMB=1 NFS=0 SMB_GUEST=1 /usr/local/bin/entrypoint.sh >"$root/tmp/server.log" 2>&1 &
pid=$!
for _ in $(seq 120); do
    kill -0 "$pid" 2>/dev/null || { echo "the server stopped"; exit 1; }
    chroot "$root" env SMB=1 NFS=0 /usr/local/bin/healthcheck.sh >/dev/null 2>&1 && break
    sleep 1
done
chroot "$root" env SMB=1 NFS=0 /usr/local/bin/healthcheck.sh
echo "::endgroup::"

echo "::group::Read the corpus over SMB"
mount -t cifs //127.0.0.1/sacd "$mnt" -o ro,guest,vers=3.1.1
read -r size avail < <(df -B1 --output=size,avail "$mnt" | tail -n 1)
echo "share: size $size, available $avail"
[ "$size" -gt 0 ] || { echo "the share reports size 0"; exit 1; }
[ "$avail" -eq 0 ] || { echo "the share reports free space: $avail"; exit 1; }
writable=$(find "$mnt" -type f -perm /222 -print -quit)
[ -z "$writable" ] || { echo "a file on the share is writable: $writable"; exit 1; }
python3 "$repo/deploy/check-share.py" "$repo/tests/corpus/manifest.json" "$mnt" --min 400 --wav
echo "::endgroup::"
echo "share test passed (SMB, chroot of the image)"
