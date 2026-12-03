#!/bin/bash
# Tests the apt repository (#74) on a runner: builds it with a throwaway key from this
# build's .deb, makes a scratch copy with a higher version, serves both, and runs
# packaging/apt-client-test.sh in a clean container of each DOCKER_IMAGE.
#   packaging/test-apt-repo.sh DEBDIR IMAGES DOCKER_IMAGE...
# DEBDIR holds this build's sacdfs_<version>-1_<arch>.deb for the runner's architecture.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
debdir=$(cd "$1" && pwd) images=$(cd "$2" && pwd)
shift 2
work=$(mktemp -d)
trap 'kill ${http1:-} ${http2:-} 2>/dev/null || :; rm -rf "$work"' EXIT
export GNUPGHOME=$work/gnupg
mkdir -m 700 "$GNUPGHOME"
gpg --batch --quiet --passphrase '' --quick-generate-key "sacdfs apt test" ed25519 sign never
key=$(gpg --batch --list-secret-keys --with-colons | awk -F: '/^fpr/ {print $10; exit}')

cur=$(find "$debdir" -maxdepth 1 -name "sacdfs_*.deb" | sort | head -n 1)
ver=$(dpkg-deb -f "$cur" Version)
arch=$(dpkg-deb -f "$cur" Architecture)
upver="${ver%-*}-2"
mkdir "$work/debs" "$work/up"
cp "$cur" "$work/debs/"
dpkg-deb -R "$cur" "$work/up/x"
sed -i "s/^Version: .*/Version: $upver/" "$work/up/x/DEBIAN/control"
dpkg-deb -Zxz -b "$work/up/x" "$work/up/sacdfs_${upver}_$arch.deb" >/dev/null

APT_URL=http://127.0.0.1:18080 "$here/apt-repo.sh" "$work/site" "$work/debs" "$key"
cp -r "$work/site" "$work/scratch"
APT_URL=http://127.0.0.1:18081 "$here/apt-repo.sh" "$work/scratch" "$work/up" "$key"
python3 -m http.server 18080 --bind 127.0.0.1 -d "$work/site" >/dev/null 2>&1 & http1=$!
python3 -m http.server 18081 --bind 127.0.0.1 -d "$work/scratch" >/dev/null 2>&1 & http2=$!
sleep 1

rc=0
for img in "$@"; do
    echo "##### $img"
    docker run --rm --network host --privileged --device /dev/fuse \
        -v "$here/..:/src:ro" -v "$images:/images:ro" "$img" \
        bash /src/packaging/apt-client-test.sh http://127.0.0.1:18080 http://127.0.0.1:18081 "$ver" "$upver" /images || rc=1
done
exit $rc
