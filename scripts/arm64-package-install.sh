#!/bin/bash
# Installs, upgrades and removes the arm64 .rpm and .deb in userland containers on the aarch64 board
# (docs/arm64-test-plan.md, "Packages"). One result line per image; exit 1 if any image failed.
#   scripts/arm64-package-install.sh --bin PATH --prev-tag vX.Y.Z --work DIR [--images DIR] [IMAGE-NAME...]
# --bin       the candidate's native release binary, linked against glibc 2.17 as release.yml does (cargo zigbuild
#             --release --locked --target ARCH-unknown-linux-gnu.2.17): a plain build fails on the older userlands
# --prev-tag  the previous final release, whose published aarch64 archive is packed for the upgrade step
# --work      an empty scratch directory (kept; the caller removes it)
# --images    the test corpus (default tests/corpus/images)
# IMAGE-NAME  names from the list below, to run only those (default: all)
# Needs root with CAP_SYS_ADMIN and /dev/fuse, and on PATH: skopeo, python3, curl, tar, unshare, sha256sum, and nfpm
# (NFPM=PATH, else it is downloaded and checked against its SHA-256). No container engine: a container cannot be started
# inside the board's job container (crun may not mount proc there), so each image is fetched with skopeo, unpacked and
# entered with chroot in a mount namespace of its own. The work per image is packaging/test-packages.sh: install,
# version, same files served as the archive's binary, removal leaves nothing, then the previous package upgraded to this
# one. Run from the repository root; the images run one after the other. On x86-64 it does the same with the x86-64
# packages: a way to try a change to this script without the board, not a proof for arm64.
set -uo pipefail

nfpm_version=2.48.0
case $(uname -m) in
    aarch64) arch=aarch64 nfpm_arch=arm64 nfpm_sha256=a9a75213763783b7669719e505474c748c5ad7dc66591a195619deb50f85c2f4 ;;
    x86_64) arch=x86_64 nfpm_arch=x86_64 nfpm_sha256=6d7f9a28b2f397934403950fcbba83f598b08d02edbe79a0815b3b4897341750 ;;
    *) echo "arm64-package-install: no packages for $(uname -m)" >&2; exit 2 ;;
esac
repo_url=https://github.com/dsd-toolbox/sacdfs

# name|image, pinned by digest (the multi-arch indexes of the release workflow's package test)
images_table=(
    "UBI-9|registry.access.redhat.com/ubi9/ubi@sha256:1e9f0ed9fceafb40878bc1705ff124aa150e3fed873f18c42cdc2dded319e0a8"
    "UBI-10|registry.access.redhat.com/ubi10/ubi@sha256:9eb2c13b59afb3323196fce465fdb9a5c36234f6de3cf3c687798f16fe995184"
    "Fedora-44|registry.fedoraproject.org/fedora@sha256:98b558564d3510363f0f706a44b1ee9de461b030373d741c5729ae3f24d8cb26"
    "Debian-12|docker.io/library/debian@sha256:268fb24c39bca92d326dd83ea3abebe4a3f7751c804ffef23bb6d857dd343ff8"
    "Debian-13|docker.io/library/debian@sha256:9c6e381421d0f48d1b8133e573f33c185ee16cbf505eda9c4a8a4791b25ea8a6"
    "Ubuntu-22.04|docker.io/library/ubuntu@sha256:9abcaffc92a5279fff3a6a41635c0800ea33e528425fb389658806476e7defde"
    "Ubuntu-24.04|docker.io/library/ubuntu@sha256:73b999393d07f2bf65a40373778a44dc9a6d54ad7718d29247d8ff9413c4d6a8"
)

die() { echo "arm64-package-install: $*" >&2; exit 2; }

bin='' prev='' work='' corpus=tests/corpus/images only=()
while (($#)); do
    case $1 in
        --bin) bin=${2:?}; shift 2 ;;
        --prev-tag) prev=${2:?}; shift 2 ;;
        --work) work=${2:?}; shift 2 ;;
        --images) corpus=${2:?}; shift 2 ;;
        -*) die "unknown option $1" ;;
        *) only+=("$1"); shift ;;
    esac
done
[[ -x $bin ]] || die "--bin: no executable $bin"
[[ $prev =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || die "--prev-tag must be a vX.Y.Z tag"
[[ -n $work && -d $work ]] || die "--work: no directory $work"
[[ -z $(ls -A "$work") ]] || die "--work: $work is not empty"
[[ -d $corpus ]] || die "--images: no directory $corpus"
[[ -f packaging/pack-linux.sh ]] || die "run from the repository root"
((EUID == 0)) || die "run as root"
for t in skopeo python3 curl tar unshare; do
    command -v "$t" >/dev/null || die "$t is not installed"
done
work=$(cd "$work" && pwd)
corpus=$(cd "$corpus" && pwd)
bin=$(cd "$(dirname "$bin")" && pwd)/$(basename "$bin")

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
"$bin" --version | grep -qx "sacdfs $version" || die "$bin is not version $version"

# nfpm
nfpm=${NFPM:-}
if [[ -z $nfpm ]]; then
    curl -sSfL --proto =https --tlsv1.2 -o "$work/nfpm.tar.gz" \
        "https://github.com/goreleaser/nfpm/releases/download/v$nfpm_version/nfpm_${nfpm_version}_Linux_${nfpm_arch}.tar.gz" || die "nfpm download failed"
    echo "$nfpm_sha256  $work/nfpm.tar.gz" | sha256sum -c --status || die "nfpm checksum mismatch"
    mkdir "$work/nfpm-bin"
    tar -C "$work/nfpm-bin" -xzf "$work/nfpm.tar.gz" nfpm
    nfpm=$work/nfpm-bin/nfpm
fi
PATH=$(dirname "$nfpm"):$PATH
export PATH

# The candidate's archive: the files the release workflow's Package step puts in it that the packages use.
pkg=sacdfs-$version-$arch-linux
mkdir -p "$work/cand/$pkg/man" "$work/pk" "$work/tar"
install -m 0755 "$bin" "$work/cand/$pkg/sacdfs"
install -m 0644 COPYING THIRD-PARTY-LICENSES README.md CHANGELOG.md deploy/systemd/sacdfs.service deploy/sacdfs.conf.example "$work/cand/$pkg/"
install -m 0755 deploy/sacdfs-ctl "$work/cand/$pkg/"
install -m 0644 man/sacdfs.1 man/sacdfs-ctl.8 "$work/cand/$pkg/man/"
tar -C "$work/cand" -czf "$work/cand/$pkg.tar.gz" "$pkg"
packaging/pack-linux.sh "$work/cand/$pkg.tar.gz" "$work/pk" || die "packing the candidate failed"
tar -C "$work/tar" -xzf "$work/cand/$pkg.tar.gz"

# The previous release's published archive, packed the same way, for the upgrade step.
pv=${prev#v}
curl -sSfL --proto =https --tlsv1.2 -o "$work/sacdfs-$pv-$arch-linux.tar.gz" \
    "$repo_url/releases/download/$prev/sacdfs-$pv-$arch-linux.tar.gz" || die "no $arch archive published for $prev"
mkdir "$work/prev"
packaging/pack-linux.sh "$work/sacdfs-$pv-$arch-linux.tar.gz" "$work/prev" || die "packing $prev failed"
cp "$work/prev/"* "$work/pk/"
ls -l "$work/pk"

# Unpacks IMAGE (skopeo picks this processor's from the index) into the new directory ROOT.
fetch_root() { # IMAGE ROOT
    local image=$1 root=$2 oci=$2.image layers layer
    skopeo copy -q "docker://$image" "dir:$oci" || return 1
    layers=$(python3 -I -c 'import json,sys
for l in json.load(open(sys.argv[1]))["layers"]: print(l["digest"].split(":")[1])' "$oci/manifest.json") || return 1
    [[ -n $layers ]] || return 1
    mkdir "$root"
    for layer in $layers; do
        tar -C "$root" --numeric-owner --exclude='dev/*' --exclude='./dev/*' -xpf "$oci/$layer" || return 1
    done
    rm -rf "$oci"
    # A whiteout (a file one layer deletes from another) would need more than unpacking in order.
    [[ -z $(find "$root" -name '.wh.*' -print -quit) ]] || { echo "whiteout files in $image"; return 1; }
    mkdir -p "$root"/{proc,sys,dev,src,pk,tar,images} && rm -f "$root/etc/resolv.conf" &&
        cp -L /etc/resolv.conf "$root/etc/resolv.conf"
}

# Runs the package test in ROOT. The mounts are in a private namespace and go away with it.
run_in_root() { # ROOT
    # shellcheck disable=SC2016 # expanded by the inner shell
    unshare --mount --propagation private bash -euc '
        root=$1
        for d in proc sys dev; do mount --rbind "/$d" "$root/$d"; done
        bindro() { mount --bind "$1" "$root/$2"; mount -o remount,bind,ro "$root/$2"; }
        bindro "$2" src; bindro "$3" pk; bindro "$4" tar; bindro "$5" images
        cd /
        exec env -i PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin HOME=/root container=chroot \
            chroot "$root" bash /src/packaging/test-packages.sh /pk /tar /images
    ' _ "$1" "$PWD" "$work/pk" "$work/tar/$pkg" "$corpus"
}

failed=0 ran=0
for row in "${images_table[@]}"; do
    name=${row%%|*} image=${row#*|}
    if ((${#only[@]})); then
        [[ " ${only[*]} " == *" $name "* ]] || continue
    fi
    ran=$((ran + 1))
    log=$work/$name.log
    root=$work/root-$name
    if { fetch_root "$image" "$root" && run_in_root "$root"; } >"$log" 2>&1; then
        echo "arm64-package-install: PASS $name ($(grep -m1 '^this build' "$log"))"
    else
        echo "arm64-package-install: FAIL $name (log tail follows)"
        tail -n 25 "$log" | sed 's/^/    /'
        failed=$((failed + 1))
    fi
    rm -rf --one-file-system "$root" "$root.image"
done
((ran)) || die "no image named: ${only[*]}"
echo "arm64-package-install: $((ran - failed)) of $ran images passed"
((failed == 0))
