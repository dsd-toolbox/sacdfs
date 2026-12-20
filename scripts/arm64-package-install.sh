#!/bin/bash
# Installs, upgrades and removes the arm64 .rpm and .deb in userland containers on the aarch64 board
# (docs/arm64-test-plan.md, "Packages"). One result line per image; exit 1 if any image failed.
#   scripts/arm64-package-install.sh --bin PATH --prev-tag vX.Y.Z --work DIR [--images DIR] [IMAGE-NAME...]
# --bin       the candidate's native release binary (cargo build --release --locked)
# --prev-tag  the previous final release, whose published aarch64 archive is packed for the upgrade step
# --work      an empty scratch directory (kept; the caller removes it)
# --images    the test corpus (default tests/corpus/images)
# IMAGE-NAME  names from the list below, to run only those (default: all)
# Needs on PATH: podman (or CONTAINER_ENGINE), curl, tar, sha256sum, and nfpm (NFPM=PATH, else it is downloaded
# and checked against its SHA-256). The work per image is packaging/test-packages.sh: install, version, same
# files served as the archive's binary, removal leaves nothing, then the previous package upgraded to this one.
# Run from the repository root. Each image runs privileged with /dev/fuse, one after the other.
set -uo pipefail

engine=${CONTAINER_ENGINE:-podman}
nfpm_version=2.48.0
nfpm_sha256=a9a75213763783b7669719e505474c748c5ad7dc66591a195619deb50f85c2f4 # nfpm_2.48.0_Linux_arm64.tar.gz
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
[[ $(uname -m) == aarch64 ]] || die "this runs on aarch64 only (this is $(uname -m))"
work=$(cd "$work" && pwd)
corpus=$(cd "$corpus" && pwd)
bin=$(cd "$(dirname "$bin")" && pwd)/$(basename "$bin")

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
"$bin" --version | grep -qx "sacdfs $version" || die "$bin is not version $version"

# nfpm
nfpm=${NFPM:-}
if [[ -z $nfpm ]]; then
    curl -sSfL --proto =https --tlsv1.2 -o "$work/nfpm.tar.gz" \
        "https://github.com/goreleaser/nfpm/releases/download/v$nfpm_version/nfpm_${nfpm_version}_Linux_arm64.tar.gz" || die "nfpm download failed"
    echo "$nfpm_sha256  $work/nfpm.tar.gz" | sha256sum -c --status || die "nfpm checksum mismatch"
    mkdir "$work/nfpm-bin"
    tar -C "$work/nfpm-bin" -xzf "$work/nfpm.tar.gz" nfpm
    nfpm=$work/nfpm-bin/nfpm
fi
PATH=$(dirname "$nfpm"):$PATH
export PATH

# The candidate's archive: the files the release workflow's Package step puts in it that the packages use.
pkg=sacdfs-$version-aarch64-linux
mkdir -p "$work/cand/$pkg/man" "$work/pk" "$work/tar"
install -m 0755 "$bin" "$work/cand/$pkg/sacdfs"
install -m 0644 COPYING THIRD-PARTY-LICENSES README.md CHANGELOG.md deploy/systemd/sacdfs.service deploy/sacdfs.conf.example "$work/cand/$pkg/"
install -m 0755 deploy/sacdfs-ctl "$work/cand/$pkg/"
install -m 0644 man/sacdfs.1 man/sacdfs-ctl.8 "$work/cand/$pkg/man/"
tar -C "$work/cand" -czf "$work/cand/$pkg.tar.gz" "$pkg"
packaging/pack-linux.sh "$work/cand/$pkg.tar.gz" "$work/pk" || die "packing the candidate failed"
tar -C "$work/tar" -xzf "$work/cand/$pkg.tar.gz"

# The previous release's published aarch64 archive, packed the same way, for the upgrade step.
pv=${prev#v}
curl -sSfL --proto =https --tlsv1.2 -o "$work/sacdfs-$pv-aarch64-linux.tar.gz" \
    "$repo_url/releases/download/$prev/sacdfs-$pv-aarch64-linux.tar.gz" || die "no aarch64 archive published for $prev"
mkdir "$work/prev"
packaging/pack-linux.sh "$work/sacdfs-$pv-aarch64-linux.tar.gz" "$work/prev" || die "packing $prev failed"
cp "$work/prev/"* "$work/pk/"
ls -l "$work/pk"

failed=0 ran=0
for row in "${images_table[@]}"; do
    name=${row%%|*} image=${row#*|}
    if ((${#only[@]})); then
        [[ " ${only[*]} " == *" $name "* ]] || continue
    fi
    ran=$((ran + 1))
    log=$work/$name.log
    if "$engine" run --rm --privileged --device /dev/fuse \
        -v "$PWD:/src:ro" -v "$work/pk:/pk:ro" -v "$work/tar/$pkg:/tar:ro" -v "$corpus:/images:ro" \
        "$image" bash /src/packaging/test-packages.sh /pk /tar /images >"$log" 2>&1; then
        echo "arm64-package-install: PASS $name ($(grep -m1 '^this build' "$log"))"
    else
        echo "arm64-package-install: FAIL $name (log tail follows)"
        tail -n 25 "$log" | sed 's/^/    /'
        failed=$((failed + 1))
    fi
done
((ran)) || die "no image named: ${only[*]}"
echo "arm64-package-install: $((ran - failed)) of $ran images passed"
((failed == 0))
