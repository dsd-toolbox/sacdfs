#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# The guest legs of docs/arm64-test-plan.md (#810): the test suite, built once on the host, run in guests with
# other kernels through scripts/vm-fuse-test.sh. From the repository's root:
#
#   scripts/vm-legs.sh build      builds the tests (as the user who has cargo) and lists them
#   scripts/vm-legs.sh run LEG    boots LEG's guest and runs its tests (needs QEMU and /dev/kvm)
#   scripts/vm-legs.sh tests [SOURCE]     runs the built tests here, or only SOURCE's (tests/mount.rs)
#   scripts/vm-legs.sh guest suite|root|audit   what `run` starts inside the guest, as root
#
# LEG  new     Fedora's kernel (6.12 or later), the suite as a normal user
#      el9     AlmaLinux 9's own kernel, the same
#      el10    AlmaLinux 10's own kernel, the same
#      64k     AlmaLinux 9 with kernel-64k (aarch64 only), the same
#      nfs     Fedora: the file handle tests as real root, then an export mounted by an NFS client
#      audit   AlmaLinux 10 with an audit rule loaded: the unmount helper arms (tests/audit_arming_real.sh, #1038). It needs
#              only the program, $SACDFS_BIN or target/debug/sacdfs, built for glibc 2.39 or older, and runs without KVM
#              where VM_ALLOW_TCG=1 (slow; x86_64). The candidate gate runs it so.
#
# Build on the oldest userland of the guests (AlmaLinux 9): a newer glibc's binaries do not start there.
# The images are pinned: a new one is a new file name and checksum in image() below, from the CHECKSUM file
# next to it. They are kept in $VM_IMAGE_DIR (default: target/vm-images).
set -euo pipefail
shopt -s inherit_errexit

list=target/vm-tests.tsv

image() { # NAME ARCH -> SHA256 URL
    local fedora=https://download.fedoraproject.org/pub/fedora/linux/releases/44/Cloud
    local alma=https://repo.almalinux.org/almalinux
    case $1-$2 in
        fedora-aarch64) echo 55c60a3b80d3616a08705afd0459e75fe9f03c54aba7a46e4002a41a72fa0d5b "$fedora/aarch64/images/Fedora-Cloud-Base-Generic-44-1.7.aarch64.qcow2" ;;
        el9-aarch64) echo 8ca1c56cf119a8ace6e3cd2cbde42b9e71de6c60a2dd973ccce522137c00a0a2 "$alma/9/cloud/aarch64/images/AlmaLinux-9-GenericCloud-9.9-20261130.aarch64.qcow2" ;;
        el10-aarch64) echo 9c852bb1b5cedd205e267f160fb2ecfedcd179b68df78dfda69b1d291b5c8135 "$alma/10/cloud/aarch64/images/AlmaLinux-10-GenericCloud-10.3-20261207.0.aarch64.qcow2" ;;
        el10-x86_64) echo b8efabfc602bc911b9345a004906b4bcc42e8ef164f9f207076ccd3305020c78 "$alma/10/cloud/x86_64/images/AlmaLinux-10-GenericCloud-10.3-20261207.0.x86_64.qcow2" ;;
        *) echo "vm-legs: no image for $1 on $2" >&2; return 2 ;;
    esac
}

fetch() { # NAME -> the path of the checked image
    local dir=${VM_IMAGE_DIR:-target/vm-images} line sum url file
    line=$(image "$1" "$(uname -m)")
    read -r sum url <<<"$line"
    file=$dir/${url##*/}
    mkdir -p "$dir"
    if ! echo "$sum  $file" | sha256sum -c --status 2>/dev/null; then
        curl -sSfL --proto =https --proto-redir =https,http --retry 3 -o "$file.part" "$url"
        echo "$sum  $file.part" | sha256sum -c --status || { echo "vm-legs: $url does not match its pinned checksum" >&2; return 1; }
        mv "$file.part" "$file"
    fi
    echo "$file"
}

build() {
    export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
    cargo build --locked --bins
    cargo test --locked --no-run --message-format=json > target/vm-tests.json
    python3 -I - target/vm-tests.json > "$list" <<'PY'
import json, os, sys

for line in open(sys.argv[1], encoding="utf-8"):
    m = json.loads(line)
    if m.get("reason") == "compiler-artifact" and m["profile"]["test"] and m.get("executable"):
        src = os.path.relpath(m["target"]["src_path"])
        kind = "" if m["target"]["kind"] == ["test"] else "unittests "
        print(kind + src, os.path.relpath(m["executable"]), sep="\t")
PY
    [ -s "$list" ] || { echo "vm-legs: cargo listed no test binaries" >&2; return 1; }
    echo "$(wc -l < "$list") test binaries"
}

# As `cargo test` would: from the package's root, with the lines scripts/check_skips.py reads.
run_tests() { # [SOURCE]: only this one
    local src bin rc=0
    while IFS=$'\t' read -r src bin; do
        [ $# = 0 ] || [ "$src" = "$1" ] || continue
        echo "     Running $src ($bin)"
        "$bin" </dev/null || { rc=1; echo "vm-legs: FAILED: $src"; }
    done < "$list"
    return $rc
}

guest() {
    local out=/var/tmp/test-output.txt
    export SACDFS_FUSE_TESTS=1 CARGO_MANIFEST_DIR=$PWD
    case $1 in
        suite)
            dnf -y -q --setopt=install_weak_deps=False install fuse3 python3 util-linux procps-ng
            useradd -m ci
            chown -R ci: .
            install -o ci /dev/null "$out"
            runuser -u ci -- env HOME="$(getent passwd ci | cut -d: -f6)" "$0" tests 2>&1 | tee "$out"
            python3 -I scripts/check_skips.py --job tests-arm64 "$out"
            ;;
        root)
            dnf -y -q --setopt=install_weak_deps=False install fuse3 python3 util-linux procps-ng findutils nfs-utils rpcbind
            chown -R root: .
            SACDFS_EXPORT_TESTS=1 run_tests tests/export.rs 2>&1 | tee "$out"
            python3 -I scripts/check_skips.py --job nfs-arm64 "$out"
            modprobe nfsd
            tests/nfs-loopback.sh target/debug/sacdfs
            ;;
        audit)
            # No fusermount3: the mount is root's.
            command -v auditctl >/dev/null || dnf -y -q --setopt=install_weak_deps=False install /usr/sbin/auditctl
            SACDFS_AUDIT_TEST=1 bash tests/audit_arming_real.sh target/debug/sacdfs tests/corpus/images
            ;;
        *) echo "vm-legs: unknown guest part $1" >&2; return 2 ;;
    esac
}

# Where QEMU is not installed and nothing can be (no root): Fedora's packages, unpacked, first in PATH.
tools() {
    local dir=$PWD/target/vm-tools rpm
    if ! command -v qemu-system-x86_64 >/dev/null; then
        if [ ! -x "$dir/usr/bin/qemu-system-x86_64" ]; then
            mkdir -p "$dir/rpms"
            dnf -y -q --setopt=install_weak_deps=False download --resolve --arch x86_64 --arch noarch --destdir "$dir/rpms" \
                qemu-system-x86-core qemu-img xorriso
            for rpm in "$dir"/rpms/*.rpm; do rpm2archive - < "$rpm" | tar -xzf - --no-same-owner -C "$dir"; done
        fi
        export PATH=$dir/usr/bin:$PATH LD_LIBRARY_PATH=$dir/usr/lib64
    fi
}

leg() {
    local image part=suite share=. bin=${SACDFS_BIN:-target/debug/sacdfs} opts=() kvm=(--require-kvm)
    case $1 in
        new) image=fedora; opts=(--min-kernel 6.12) ;;
        el9|el10) image=$1 ;;
        64k) image=el9; opts=(--kernel-package kernel-64k --page-size 65536) ;;
        nfs) image=fedora part=root ;;
        audit) image=el10 part=audit; [ "${VM_ALLOW_TCG:-}" != 1 ] || { kvm=(); tools; } ;;
        *) echo "vm-legs: unknown leg $1" >&2; return 2 ;;
    esac
    [ "$part" = audit ] || [ -s "$list" ] || { echo "vm-legs: run '$0 build' first" >&2; return 2; }
    [ "$part" != audit ] || [ -x "$bin" ] || { echo "vm-legs: no program $bin" >&2; return 2; }
    image=$(fetch "$image")
    if [ "$part" = audit ]; then # only what it needs: an emulated guest is slow to unpack a build folder
        share=target/vm-audit
        rm -rf "$share"
        mkdir -p "$share/scripts" "$share/target/debug" "$share/tests/corpus"
        cp scripts/vm-legs.sh "$share/scripts/"
        cp "$bin" "$share/target/debug/sacdfs"
        cp tests/audit_arming_real.sh "$share/tests/"
        cp -r tests/corpus/images "$share/tests/corpus/"
    fi
    scripts/vm-fuse-test.sh --image "$image" --share "$share" ${kvm[@]+"${kvm[@]}"} --mem 3072 --cpus 4 --timeout "${VM_LEG_TIMEOUT:-3600}" \
        --exclude ./.git --exclude ./target/vm-images --exclude ./target/release --exclude '*/incremental' \
        --exclude '*/.fingerprint' --exclude ./target/debug/build --exclude '*.rlib' --exclude '*.rmeta' --exclude '*.o' \
        ${opts[@]+"${opts[@]}"} -- scripts/vm-legs.sh guest "$part"
}

case ${1:-} in
    build) build ;;
    run) leg "${2:?LEG}" ;;
    guest) guest "${2:?suite or root}" ;;
    tests) shift; run_tests "$@" ;;
    *) sed -n '3,22p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2 ;;
esac
