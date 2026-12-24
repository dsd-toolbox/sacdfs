#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Virtual-machine harness (#810): boots one guest under QEMU, runs a command inside it (normally the FUSE
# mount tests) and returns the command's exit status. One guest at a time.
#
#   scripts/vm-fuse-test.sh --image GUEST.qcow2 [--arch aarch64|x86_64] [--share DIR] [--exclude PATTERN]...
#       [--mem MIB] [--cpus N] [--timeout SECONDS] [--require-kvm] [--kernel-package NAME]
#       [--min-kernel 6.12] [--page-size 65536] [--dry-run] -- COMMAND...
#
# The guest image is a cloud image with cloud-init. The harness never modifies it: the guest runs on a
# throw-away overlay. DIR (default: the current directory) is copied into the guest at the same path, less the
# tar PATTERNs, and is the command's working directory; nothing is written back to it but DIR/.vm-result/:
# `uname`, `pagesize`, `log`, `status` (the command's exit status) and `console`. Files travel on two raw disks
# that hold tar archives, because the enterprise kernels have no 9p. --kernel-package installs that package in the
# guest, makes its kernel the default and reboots into it before the command (kernel-64k: 64K pages).
# --require-kvm refuses to fall back to emulation.
#
# Exit status: the guest command's own; 2 usage; 3 the guest did not finish (time out, no result);
# 4 the guest does not match what the leg asked for (--min-kernel, --page-size); 5 a tool or KVM is missing.
set -euo pipefail

usage() { sed -n '3,19p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
die() { echo "vm-fuse-test: $2" >&2; exit "$1"; }

image="" arch="$(uname -m)" share="$PWD" mem=2048 cpus=2 timeout_s=3600
kernel_package="" min_kernel="" page_size="" dry=0 require_kvm=0 excludes=()
while [ $# -gt 0 ]; do
    case $1 in
        --image) image=${2:?}; shift 2 ;;
        --arch) arch=${2:?}; shift 2 ;;
        --share) share=${2:?}; shift 2 ;;
        --exclude) excludes+=("--exclude=${2:?}"); shift 2 ;;
        --mem) mem=${2:?}; shift 2 ;;
        --cpus) cpus=${2:?}; shift 2 ;;
        --timeout) timeout_s=${2:?}; shift 2 ;;
        --require-kvm) require_kvm=1; shift ;;
        --kernel-package) kernel_package=${2:?}; shift 2 ;;
        --min-kernel) min_kernel=${2:?}; shift 2 ;;
        --page-size) page_size=${2:?}; shift 2 ;;
        --dry-run) dry=1; shift ;;
        --) shift; break ;;
        -h|--help) usage ;;
        *) echo "vm-fuse-test: unknown option $1" >&2; usage ;;
    esac
done
[ -n "$image" ] && [ $# -gt 0 ] || usage
case $arch in arm64) arch=aarch64 ;; amd64) arch=x86_64 ;; esac
case $arch in aarch64|x86_64) ;; *) die 2 "unsupported --arch $arch" ;; esac
case $mem$cpus$timeout_s in *[!0-9]*) die 2 "--mem, --cpus and --timeout are numbers" ;; esac
case $kernel_package in *[!A-Za-z0-9._+-]*) die 2 "--kernel-package is one package name" ;; esac
share=$(realpath -m "$share")
r=$share/.vm-result

kvm=0
[ "$arch" = "$(uname -m)" ] && [ -w /dev/kvm ] && kvm=1

# The enterprise distributions ship QEMU as qemu-kvm, outside PATH.
qemu=qemu-system-$arch
if ! command -v "$qemu" >/dev/null && [ "$arch" = "$(uname -m)" ] && [ -x /usr/libexec/qemu-kvm ]; then
    qemu=/usr/libexec/qemu-kvm
fi

firmware() { # the aarch64 UEFI image: the caller's, or the first of the usual places
    local f
    for f in ${QEMU_EFI:+"$QEMU_EFI"} /usr/share/edk2/aarch64/QEMU_EFI.fd /usr/share/qemu-efi-aarch64/QEMU_EFI.fd; do
        [ -f "$f" ] && { echo "$f"; return; }
    done
    echo "${QEMU_EFI:-QEMU_EFI.fd}"
}

# The QEMU command line, as one word per line (the dry run prints it; the tests read it).
qemu_args() { # DIR (holds overlay.qcow2, seed.iso, share.tar and result.tar)
    local d=$1 disk
    printf '%s\n' "$qemu"
    if [ "$arch" = aarch64 ]; then
        printf '%s\n' -machine "virt,gic-version=max" -bios "$(firmware)"
    else
        printf '%s\n' -machine q35
    fi
    if [ $kvm = 1 ]; then printf '%s\n' -accel kvm -cpu host; else printf '%s\n' -accel tcg -cpu max; fi
    printf '%s\n' -m "$mem" -smp "$cpus" -display none -monitor none -serial "file:$r/console"
    # Without another kernel to boot into, a reboot is a guest in trouble.
    [ -n "$kernel_package" ] || printf '%s\n' -no-reboot
    # Named as the boot disk: QEMU gives the -device disks below the first slots, and the x86 BIOS tries only one disk.
    printf '%s\n' -drive "file=$d/overlay.qcow2,if=none,id=root,format=qcow2" -device virtio-blk-pci,drive=root,bootindex=1
    printf '%s\n' -drive "file=$d/seed.iso,if=virtio,format=raw,readonly=on"
    for disk in share result; do
        printf '%s\n' -drive "file=$d/$disk.tar,if=none,id=$disk,format=raw$([ $disk = result ] || echo ,readonly=on)"
        printf '%s\n' -device "virtio-blk-pci,drive=$disk,serial=vm$disk"
    done
    printf '%s\n' -netdev user,id=n0 -device virtio-net-pci,netdev=n0
}

# The guest's script, run as root: unpack the share, record the kernel, run the command, hand the results
# back and power off, also when a step fails.
guest_script() {
    local dir cmd
    dir=$(printf '%q' "$share")
    cmd=$(printf ' %q' "$@")
    cat <<EOS
#!/bin/bash
r=\$(mktemp -d)
finish() {
    tar -cf /dev/disk/by-id/virtio-vmresult -C "\$r" .
    sync
    systemctl poweroff --force --force
}
trap finish EXIT
# The harness checks the kernel and the file system, not the guest's policy for a boot script.
setenforce 0 2>/dev/null
uname -r > "\$r/uname"
getconf PAGESIZE > "\$r/pagesize"
modprobe fuse 2>/dev/null
mkdir -p $dir && tar -xpf /dev/disk/by-id/virtio-vmshare -C $dir && cd $dir || exit 1
export HOME=/root
$cmd > "\$r/log" 2>&1
echo \$? > "\$r/status"
EOS
}

# cloud-init's part: run the script at once, or after a reboot into the other kernel.
user_data() {
    local script unit
    script=$(guest_script "$@" | base64 -w0)
    unit=$(printf '%s\n' '[Unit]' 'After=network-online.target' 'Wants=network-online.target' '[Service]' \
        'Type=oneshot' 'ExecStart=/usr/local/bin/vm-run.sh' '[Install]' 'WantedBy=multi-user.target' | base64 -w0)
    cat <<EOS
#cloud-config
write_files:
  - {path: /usr/local/bin/vm-run.sh, permissions: '0755', encoding: b64, content: $script}
  - {path: /etc/systemd/system/vm-run.service, encoding: b64, content: $unit}
runcmd:
EOS
    if [ -z "$kernel_package" ]; then
        echo "  - [ /usr/local/bin/vm-run.sh ]"
    else
        # A failed install powers off without a result: exit 3, and the console says why.
        cat <<EOS
  - |
    dnf -y install $kernel_package > /dev/console 2>&1 &&
      k=\$(rpm -ql $kernel_package-core | grep -m1 '^/lib/modules/[^/]*/vmlinuz\$') &&
      grubby --set-default "/boot/vmlinuz-\$(basename "\$(dirname "\$k")")" > /dev/console 2>&1 &&
      systemctl enable vm-run.service && sync && systemctl reboot || systemctl poweroff --force --force
EOS
    fi
}

version_ge() { [ "$(printf '%s\n%s\n' "$2" "$1" | sort -V | head -n1)" = "$2" ]; }

if [ $dry = 1 ]; then
    qemu_args WORK
    user_data "$@"
    exit 0
fi

[ $require_kvm = 0 ] || [ $kvm = 1 ] || die 5 "no usable /dev/kvm for $arch, and --require-kvm forbids emulation"
for t in "$qemu" qemu-img xorriso; do
    command -v "$t" >/dev/null || die 5 "$t not found"
done
[ -f "$image" ] || die 2 "no such image: $image"
[ -d "$share" ] || die 2 "no such directory: $share"

work=$(mktemp -d "${TMPDIR:-/var/tmp}/vm-fuse-test.XXXXXX")
trap 'rm -rf "$work"' EXIT
rm -rf "$r"; mkdir -p "$r"
qemu-img create -q -f qcow2 -b "$(realpath "$image")" -F qcow2 "$work/overlay.qcow2" 20G
tar -cf "$work/share.tar" --exclude=./.vm-result ${excludes[@]+"${excludes[@]}"} -C "$share" .
truncate -s 64M "$work/result.tar"
user_data "$@" > "$work/user-data"
printf 'instance-id: vm-%s\nlocal-hostname: vmtest\n' "$$" > "$work/meta-data"
xorriso -as mkisofs -quiet -output "$work/seed.iso" -volid cidata -joliet -rock "$work/user-data" "$work/meta-data"

mapfile -t args < <(qemu_args "$work")
rc=0
timeout "$timeout_s" "${args[@]}" || rc=$?
[ $rc != 124 ] || echo "vm-fuse-test: the guest did not finish in ${timeout_s}s" >&2

tar -xf "$work/result.tar" -C "$r" --no-same-owner 2>/dev/null || true
if [ -f "$r/uname" ]; then echo "guest kernel $(cat "$r/uname"), page size $(cat "$r/pagesize")"; fi
if [ ! -f "$r/status" ]; then
    tail -n 40 "$r/console" >&2 || true
    die 3 "the guest left no result (its console is above, and in $r/console)"
fi
cat "$r/log"
if [ -n "$min_kernel" ] && ! version_ge "$(cat "$r/uname")" "$min_kernel"; then
    die 4 "guest kernel is older than $min_kernel"
fi
if [ -n "$page_size" ] && [ "$(cat "$r/pagesize")" != "$page_size" ]; then
    die 4 "guest page size is not $page_size"
fi
exit "$(cat "$r/status")"
