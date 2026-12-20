#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Virtual-machine harness (#810): boots one guest under QEMU (KVM when /dev/kvm exists), runs a command
# inside it (normally the FUSE mount tests) and returns the command's exit status. One guest at a time.
#
#   scripts/vm-fuse-test.sh --image GUEST.qcow2 [--arch aarch64|x86_64] [--share DIR] [--mem MIB]
#       [--cpus N] [--timeout SECONDS] [--kernel K --initrd I --append ARGS]
#       [--min-kernel 6.12] [--page-size 65536] [--dry-run] -- COMMAND...
#
# The guest image is a cloud image (cloud-init, 9p support in its kernel). The harness never modifies
# it: the guest runs on a throw-away overlay. DIR (default: the current directory) is shared into the
# guest, read-write, at /mnt/share, and is the guest command's working directory; put the test binaries
# there (for example `cargo test --no-run` output, or a release build). The guest writes its results to
# DIR/.vm-result/: `uname`, `pagesize`, `status` (the command's exit status), `log`.
#
# Exit status: the guest command's own; 2 usage; 3 the guest did not finish (time out, no result);
# 4 the guest does not match what the leg asked for (--min-kernel, --page-size); 5 a tool is missing.
set -euo pipefail

usage() { sed -n '3,15p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }

image="" arch="$(uname -m)" share="$PWD" mem=2048 cpus=2 timeout_s=3600
kernel="" initrd="" append="" min_kernel="" page_size="" dry=0
while [ $# -gt 0 ]; do
    case $1 in
        --image) image=${2:?}; shift 2 ;;
        --arch) arch=${2:?}; shift 2 ;;
        --share) share=${2:?}; shift 2 ;;
        --mem) mem=${2:?}; shift 2 ;;
        --cpus) cpus=${2:?}; shift 2 ;;
        --timeout) timeout_s=${2:?}; shift 2 ;;
        --kernel) kernel=${2:?}; shift 2 ;;
        --initrd) initrd=${2:?}; shift 2 ;;
        --append) append=${2:?}; shift 2 ;;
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
case $arch in aarch64|x86_64) ;; *) echo "vm-fuse-test: unsupported --arch $arch" >&2; exit 2 ;; esac
case $mem$cpus$timeout_s in *[!0-9]*) echo "vm-fuse-test: --mem, --cpus and --timeout are numbers" >&2; exit 2 ;; esac

# The QEMU command line, as one word per line (the dry run prints it; the tests read it).
qemu_args() { # SEED OVERLAY
    local seed=$1 overlay=$2 native=0
    [ "$arch" = "$(uname -m)" ] && [ -w /dev/kvm ] && native=1
    if [ "$arch" = aarch64 ]; then
        printf '%s\n' "qemu-system-aarch64" -machine "virt,gic-version=max"
        [ $native = 1 ] && printf '%s\n' -accel kvm -cpu host || printf '%s\n' -accel tcg -cpu max
        [ -n "$kernel" ] || printf '%s\n' -bios "${QEMU_EFI:-/usr/share/AAVMF/AAVMF_CODE.fd}"
    else
        printf '%s\n' "qemu-system-x86_64" -machine q35
        [ $native = 1 ] && printf '%s\n' -accel kvm -cpu host || printf '%s\n' -accel tcg -cpu max
    fi
    printf '%s\n' -m "$mem" -smp "$cpus" -nographic -no-reboot -serial "file:$share/.vm-result/console"
    printf '%s\n' -drive "file=$overlay,if=virtio,format=qcow2" -drive "file=$seed,if=virtio,format=raw,readonly=on"
    printf '%s\n' -netdev user,id=n0 -device virtio-net-pci,netdev=n0
    printf '%s\n' -virtfs "local,path=$share,mount_tag=share,security_model=none,id=share"
    [ -z "$kernel" ] || printf '%s\n' -kernel "$kernel"
    [ -z "$initrd" ] || printf '%s\n' -initrd "$initrd"
    [ -z "$kernel" ] || printf '%s\n' -append "${append:-root=LABEL=cloudimg-rootfs rw console=ttyAMA0 console=ttyS0}"
}

# The guest's script (cloud-init runcmd): mount the share, record the kernel, run the command, power off.
guest_script() {
    local q c=""
    for q in "$@"; do c+=" $(printf '%q' "$q")"; done
    cat <<EOS
#!/bin/sh
mkdir -p /mnt/share && mount -t 9p -o trans=virtio,version=9p2000.L share /mnt/share || exit 1
r=/mnt/share/.vm-result
uname -r > \$r/uname
getconf PAGESIZE > \$r/pagesize
modprobe fuse 2>/dev/null
cd /mnt/share
$c > \$r/log 2>&1
echo \$? > \$r/status.tmp && mv \$r/status.tmp \$r/status
sync
poweroff -f
EOS
}

version_ge() { [ "$(printf '%s\n%s\n' "$2" "$1" | sort -V | head -n1)" = "$2" ]; }

if [ $dry = 1 ]; then
    qemu_args SEED.img OVERLAY.qcow2
    exit 0
fi

for t in "qemu-img" "qemu-system-$arch"; do
    command -v "$t" >/dev/null || { echo "vm-fuse-test: $t not found" >&2; exit 5; }
done
[ -f "$image" ] || { echo "vm-fuse-test: no such image: $image" >&2; exit 2; }
seedtool=""
for t in cloud-localds genisoimage xorriso; do command -v "$t" >/dev/null && { seedtool=$t; break; }; done
[ -n "$seedtool" ] || { echo "vm-fuse-test: need cloud-localds, genisoimage or xorriso" >&2; exit 5; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
rm -rf "$share/.vm-result"; mkdir -p "$share/.vm-result"
qemu-img create -q -f qcow2 -b "$(realpath "$image")" -F qcow2 "$work/overlay.qcow2"

guest_script "$@" > "$work/run.sh"
{
    echo "#cloud-config"
    echo "write_files:"
    echo "  - path: /usr/local/bin/vm-run.sh"
    echo "    permissions: '0755'"
    echo "    encoding: b64"
    echo "    content: $(base64 -w0 "$work/run.sh")"
    echo "runcmd:"
    echo "  - [ /usr/local/bin/vm-run.sh ]"
} > "$work/user-data"
printf 'instance-id: vm-%s\nlocal-hostname: vmtest\n' "$$" > "$work/meta-data"
case $seedtool in
    cloud-localds) cloud-localds "$work/seed.img" "$work/user-data" "$work/meta-data" ;;
    *) "$seedtool" -output "$work/seed.img" -volid cidata -joliet -rock "$work/user-data" "$work/meta-data" 2>/dev/null
       ;;
esac

mapfile -t args < <(qemu_args "$work/seed.img" "$work/overlay.qcow2")
rc=0
timeout "$timeout_s" "${args[@]}" || rc=$?
[ $rc = 124 ] && echo "vm-fuse-test: the guest did not finish in ${timeout_s}s" >&2

r="$share/.vm-result"
[ -f "$r/status" ] || { echo "vm-fuse-test: the guest left no result (see $r/console)" >&2; exit 3; }
echo "guest kernel $(cat "$r/uname"), page size $(cat "$r/pagesize")"
if [ -n "$min_kernel" ] && ! version_ge "$(cat "$r/uname")" "$min_kernel"; then
    echo "vm-fuse-test: guest kernel is older than $min_kernel" >&2; exit 4
fi
if [ -n "$page_size" ] && [ "$(cat "$r/pagesize")" != "$page_size" ]; then
    echo "vm-fuse-test: guest page size is not $page_size" >&2; exit 4
fi
tail -n 50 "$r/log"
exit "$(cat "$r/status")"
