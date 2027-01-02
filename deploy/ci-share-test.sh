#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The container share test (CI): serve the corpus from an image of the Containerfile and read
# it back over SMB and NFS from a client container with kernel mounts, checking every track's
# hashes against the corpus manifest; NFSv4 clients that are killed; the health check and the log on programs
# that hang or are killed; keep reading open files across a server restart, under
# Docker and Podman (deploy/ci-restart-test.sh); a player container on the same host reading the
# mount directly (deploy/ci-same-host-test.sh); then user access, DSF only, flattened.
#
#   deploy/ci-share-test.sh IMAGE
#
# Run from the repository root on a Docker host that can load the cifs and nfs modules (a
# GitHub runner). Used by container.yml on every pull request and by release.yml on the image
# it is about to publish. Leaves the server container `sacdfs` for the caller's log step.
set -euo pipefail

image=$1
# The client: Fedora 44, for mount.cifs and mount.nfs4 (pinned like the image's bases).
client_image=${CLIENT_IMAGE:-registry.fedoraproject.org/fedora:44@sha256:98b558564d3510363f0f706a44b1ee9de461b030373d741c5729ae3f24d8cb26}
here=$(cd "$(dirname "$0")" && pwd)
# shellcheck source=deploy/ci-caps.sh
. "$here/ci-caps.sh"

group() { echo "::group::$*"; }
endgroup() { echo "::endgroup::"; }

server() {
    docker run -d --name sacdfs --network sacdfs-ci "${SERVER_OPTS[@]}" \
        "$@" -v "$PWD/tests/corpus/images:/images:ro" "$image"
    "$here/ci-wait-healthy.sh" sacdfs
}

group "Client image (kernel SMB and NFS clients)"
sudo modprobe -a cifs nfs nfsv4
docker network create sacdfs-ci
docker run --name client-build "$client_image" \
    dnf -y -q --setopt=install_weak_deps=False install cifs-utils nfs-utils python3 attr
docker commit client-build sacdfs-client:ci
docker rm client-build
endgroup

group "Start the server on the corpus (guest access)"
server "${OPEN_ACCESS[@]}"
endgroup

group "Read the corpus over SMB and NFS"
docker run --rm --network sacdfs-ci --privileged \
    -v "$PWD:/repo:ro" sacdfs-client:ci bash -euxc '
      # The share has the size of its images, all of it used, and is never 0 bytes (#62, #217).
      full() {
        read -r size avail < <(df -B1 --output=size,avail "$1" | tail -n 1)
        echo "$1: size $size, available $avail"
        [ "$size" -gt 0 ] && [ "$avail" -eq 0 ]
      }
      # A long listing prints no error, and over NFS neither does an xattr dump (#174: every
      # entry of `ls -l` on the NFS export said "Unknown error 524" while sacdfs answered
      # xattr requests with ENOSYS). SMB has no xattrs (ea support = no): getfattr fails there.
      quiet() {
        ls -lR "$1" >/dev/null 2>/tmp/err || { head -n 5 /tmp/err; return 1; }
        if [ -n "${2:-}" ]; then
          getfattr -R -d "$1" >/dev/null 2>>/tmp/err || { head -n 5 /tmp/err; return 1; }
        fi
        [ ! -s /tmp/err ] || { head -n 5 /tmp/err; return 1; }
        echo "$1: no errors"
      }
      mkdir -p /mnt/smb /mnt/nfs
      mount -t cifs //sacdfs/sacd /mnt/smb -o ro,guest,vers=3.1.1
      full /mnt/smb
      # Files carry the read-only attribute (map readonly = yes, #217): no write bit.
      [ -z "$(find /mnt/smb -type f -perm /222 -print -quit)" ]
      quiet /mnt/smb
      python3 /repo/deploy/check-share.py /repo/tests/corpus/manifest.json /mnt/smb --min 400 --wav
      umount /mnt/smb
      mount -t nfs4 sacdfs:/sacd /mnt/nfs -o ro,vers=4.2
      full /mnt/nfs
      quiet /mnt/nfs xattrs
      python3 /repo/deploy/check-share.py /repo/tests/corpus/manifest.json /mnt/nfs --min 400 --wav
      umount /mnt/nfs'
endgroup

# Clients that are killed while they read, and clients that close a file after their lease has run
# out, which stopped a NAS's NFS for hours (deploy/ganesha has the fix); a new client must be served
# all the time (#1166). About 90 s, side by side: both wait for the end of the 60 s lease.
group "NFSv4 clients that die without a goodbye, or close too late"
dir=dst-features-2ch-6ch/Stereo
track=$(docker exec sacdfs ls "/srv/sacd/$dir" | grep -m1 '^01.*dsf$')
nfs4_clients() {
    docker run --rm --network sacdfs-ci -v "$PWD:/repo:ro" sacdfs-client:ci \
        python3 -I /repo/deploy/ci-nfs4-dead-clients.py sacdfs 2049 "sacd/$dir/$track" --mode "$1"
}
idle_log=$(mktemp)
nfs4_clients idle >"$idle_log" 2>&1 &
idle=$!
rc=0
nfs4_clients kill || rc=$?
wait "$idle" || rc=$?
cat "$idle_log"
rm "$idle_log"
[ "$rc" = 0 ]
endgroup

# A program that hangs is unhealthy, though it runs and its port is open (#1166).
group "The health check notices a hung NFS server and a hung sacdfs"
for p in ganesha.nfsd sacdfs; do
    docker exec sacdfs /usr/local/bin/healthcheck.sh
    docker exec sacdfs pkill -STOP -x "$p"
    if out=$(docker exec sacdfs /usr/local/bin/healthcheck.sh); then rc=0; else rc=$?; fi
    docker exec sacdfs pkill -CONT -x "$p"
    echo "$p stopped: status $rc, $out"
    [ "$rc" = 1 ] || { echo "the health check did not notice it"; exit 1; }
done
"$here/ci-wait-healthy.sh" sacdfs
endgroup

# The log says so too, once, and names a server that ended (#1186). The entry point asks NFS every 30 s.
group "The log tells of a hung NFS server and of a killed one"
in_log() { # in_log TEXT: how many of the entry point's lines have TEXT
    docker logs sacdfs 2>&1 | grep -c " entrypoint: .*$1" || true
}
wait_log() { # wait_log TEXT: until the log has it, at most 90 s
    for _ in $(seq 90); do [ "$(in_log "$1")" = 0 ] || return 0; sleep 1; done
    echo "not in the log: $1"
    docker logs sacdfs 2>&1 | tail -n 60
    return 1
}
docker exec sacdfs pkill -STOP -x ganesha.nfsd
wait_log "NFS stopped answering"
sleep 40
docker exec sacdfs pkill -CONT -x ganesha.nfsd
wait_log "NFS answers again"
docker logs sacdfs 2>&1 | grep " entrypoint: .*NFS "
[ "$(in_log "NFS stopped answering")" = 1 ]
[ "$(in_log "NFS answers again")" = 1 ]
docker exec sacdfs pkill -KILL -x ganesha.nfsd
[ "$(docker wait sacdfs)" = 137 ]
[ "$(in_log "ganesha.nfsd (NFS) stopped (status 137)")" = 1 ]
docker start sacdfs
"$here/ci-wait-healthy.sh" sacdfs
endgroup

# Clients keep files open across a server restart (a NAS reboot, an image update), under both
# runtimes the deployment guide covers. A failure here stops the script with the server's log.
group "Keep reading across a server restart (Docker)"
"$here/ci-restart-test.sh" docker "$image"
endgroup

group "Keep reading across a server restart (Podman)"
command -v podman >/dev/null || sudo apt-get install -y -q --no-install-recommends podman
podman_image=$(docker save "$image" | sudo podman load -q | sed -n 's/^Loaded image[^:]*: //p' | head -n 1)
RUNTIME="sudo podman" "$here/ci-restart-test.sh" "sudo podman" "$podman_image"
endgroup

# A stop does not wait for files that stay open (#276).
group "Stop with files held open (Docker)"
"$here/ci-held-stop-test.sh" docker "$image"
endgroup

group "Stop with files held open (Podman)"
RUNTIME="sudo podman" "$here/ci-held-stop-test.sh" "sudo podman" "$podman_image"
endgroup

group "Players on the same host read the mount directly (#186)"
"$here/ci-same-host-test.sh" "$image"
endgroup

group "User access, DSF only, flattened"
docker rm -f sacdfs
server -e SMB_USER=listener -e SMB_PASSWORD=ci-only-password -e NFS=0 \
    -e SACDFS_FORMATS=dsf -e SACDFS_FLATTEN=1
docker run --rm --network sacdfs-ci --privileged \
    -v "$PWD:/repo:ro" sacdfs-client:ci bash -euxc '
      mkdir -p /mnt/smb
      if mount -t cifs //sacdfs/sacd /mnt/smb -o ro,guest,vers=3.1.1; then
        echo "guest access was not refused"; exit 1
      fi
      mount -t cifs //sacdfs/sacd /mnt/smb -o ro,username=listener,password=ci-only-password,vers=3.1.1
      test -z "$(find /mnt/smb -name "*.wav" -print -quit)"
      python3 /repo/deploy/check-share.py /repo/tests/corpus/manifest.json /mnt/smb --min 400
      umount /mnt/smb'
endgroup

# A new container makes the SMB user at its first start. The share must not wait for that (#1132), also
# where no DNS server answers (192.0.2.1 is a documentation address). A runner's disk is too fast to show
# the wait for flushes: deploy/test-entrypoint-options.sh checks that smbpasswd is told not to make any.
group "The share follows the mount within 3 seconds, without a DNS answer"
docker rm -f sacdfs
server --dns 192.0.2.1 -e SMB_USER=listener -e SMB_PASSWORD=ci-only-password -e NFS=0
start_log=$(docker logs sacdfs 2>&1)
log_time() { # log_time TEXT: when the entry point logged the first line with TEXT, in seconds
    local stamp
    stamp=$(sed -n "s/^\([^ ]*Z\) entrypoint: $1.*/\1/p" <<<"$start_log" | head -n 1)
    [ -n "$stamp" ] || { echo "no line '$1' in the log: $start_log" >&2; return 1; }
    date -d "$stamp" +%s
}
mounted=$(log_time mounted)
shared=$(log_time "SMB: share")
echo "mounted to SMB share: $((shared - mounted)) s"
[ $((shared - mounted)) -lt 3 ] || { echo "$start_log"; exit 1; }
endgroup

group "The image refuses open access that was not asked for (#795)"
if out=$(docker run --rm -e NFS=0 "$image" 2>&1); then echo "SMB started with no user and no SMB_GUEST=1"; exit 1; fi
grep -q "SMB: neither SMB_USER nor SMB_GUEST=1 is set" <<<"$out" || { echo "$out"; exit 1; }
if out=$(docker run --rm -e SMB=0 "$image" 2>&1); then echo "NFS started without NFS_CLIENTS"; exit 1; fi
grep -q "NFS: NFS_CLIENTS is not set" <<<"$out" || { echo "$out"; exit 1; }
endgroup
group "A bad SACDFS_MOUNT_TIMEOUT stops the container with a message"
for v in abc 0 99999; do
    if out=$(docker run --rm -e SACDFS_MOUNT_TIMEOUT="$v" "$image" 2>&1); then
        echo "SACDFS_MOUNT_TIMEOUT=$v was accepted"; exit 1
    fi
    grep -q "SACDFS_MOUNT_TIMEOUT must be a whole number of seconds" <<<"$out" || { echo "$out"; exit 1; }
done
endgroup
echo "share test passed: $image"
