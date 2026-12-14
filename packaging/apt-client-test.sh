#!/bin/bash
# Runs as root in a clean container of a Debian or Ubuntu release (#74), the way a user adds
# the repository: key into /etc/apt/keyrings, one .sources file with Signed-By, apt install.
#   packaging/apt-client-test.sh SITE_URL SCRATCH_URL VERSION UPGRADE_VERSION IMAGES
# SITE_URL serves the repository with VERSION; SCRATCH_URL a scratch copy that also has
# UPGRADE_VERSION (higher). The sources file is fetched from SITE_URL and its URIs line is
# pointed at the test server (the only change). Smoke test: version, mount a test image,
# read files, unmount.
set -euo pipefail
site=$1 scratch=$2 ver=$3 upver=$4 images=$(cd "$5" && pwd)
fail() { echo "FAIL: $*" >&2; exit 1; }
step() { echo "=== $*"; }
# shellcheck source=/dev/null # the test system's file
. /etc/os-release
echo "$PRETTY_NAME, $(dpkg --print-architecture)"
export DEBIAN_FRONTEND=noninteractive
apt-get update -q >/dev/null
apt-get install -y -q --no-install-recommends ca-certificates curl fuse3 >/dev/null

step "add the repository"
install -d -m 0755 /etc/apt/keyrings
curl -fsSL -o /etc/apt/keyrings/sacdfs-archive-keyring.asc "$site/sacdfs-archive-keyring.asc"
curl -fsSL "$site/sacdfs.sources" | sed "s#^URIs: .*#URIs: $site#" > /etc/apt/sources.list.d/sacdfs.sources
cat /etc/apt/sources.list.d/sacdfs.sources
grep -q '^Signed-By: /etc/apt/keyrings/' /etc/apt/sources.list.d/sacdfs.sources || fail "no Signed-By"

step "without the key, apt refuses the repository"
mv /etc/apt/keyrings/sacdfs-archive-keyring.asc /tmp/key.asc
! apt-get update -q >/tmp/nokey.log 2>&1 || fail "apt accepted the repository without its key"
grep -qi 'not signed\|NO_PUBKEY\|not available' /tmp/nokey.log || fail "unexpected refusal: $(tail -n 5 /tmp/nokey.log)"
mv /tmp/key.asc /etc/apt/keyrings/sacdfs-archive-keyring.asc

step "apt install sacdfs"
apt-get update -q 2>&1 | tail -n 5
apt-cache policy sacdfs
apt-get install -y -q sacdfs >/dev/null
# The package version writes a pre-release with "~" (0.11.0~rc.0-1), the program with "-" (0.11.0-rc.0).
upstream=${ver%-*}; upstream=${upstream//\~/-}
/usr/bin/sacdfs --version | grep -qxF "sacdfs $upstream" || fail "--version: $(/usr/bin/sacdfs --version), want sacdfs $upstream"
[[ $(dpkg-query -W -f '${Version}' sacdfs) == "$ver" ]] || fail "installed version is not $ver"
dpkg --verify sacdfs

step "smoke: mount a test image, read, unmount"
mkdir -p /mnt/t
/usr/bin/sacdfs "$images" /mnt/t 2>/tmp/mount.log || { cat /tmp/mount.log; fail "mount failed"; }
n=$(find /mnt/t -type f | wc -l)
[[ $n -gt 0 ]] || fail "no files served"
# sed reads the whole listing: with `head -n 3`, find is killed by SIGPIPE while it still lists,
# and pipefail then ends the script with 141 and no message.
find /mnt/t -type f | sed -n '1,3p' | while read -r f; do head -c 65536 "$f" >/dev/null; done
umount /mnt/t
echo "$n files served"

step "apt upgrade takes $upver from the scratch copy"
sed -i "s#^URIs: .*#URIs: $scratch#" /etc/apt/sources.list.d/sacdfs.sources
apt-get update -q >/dev/null
apt-get upgrade -y -q >/dev/null
[[ $(dpkg-query -W -f '${Version}' sacdfs) == "$upver" ]] || fail "not upgraded to $upver: $(dpkg-query -W -f '${Version}' sacdfs)"
echo OK
