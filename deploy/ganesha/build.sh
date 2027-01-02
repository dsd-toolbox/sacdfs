#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Fedora's own NFS-Ganesha package, rebuilt with the patches in this folder (#1166): the source
# RPM of the release this runs on, its signature checked, without the parts the image does not use
# (Ceph, Gluster and the other filesystems, the Python tools, the man pages). A patch that no longer
# applies ends the build: look then whether Fedora's package has the fix, and remove the patch.
#
#   deploy/ganesha/build.sh OUTDIR      # as root on Fedora; the packages the image installs go to OUTDIR
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$1"
out=$(cd "$1" && pwd)
top=$(mktemp -d /var/tmp/ganesha.XXXXXX)
trap 'rm -rf "$top"' EXIT

dnf -y --setopt=install_weak_deps=False install rpm-build 'dnf5-command(builddep)' 'dnf5-command(download)'
(cd "$top" && dnf -y download --source nfs-ganesha)
# dnf checks no signature of a package it only downloads.
rpm --import /usr/share/pki/rpm-gpg/RPM-GPG-KEY-fedora-"$(rpm -E %fedora)-$(uname -m)"
rpmkeys --define '_pkgverify_level signature' --checksig "$top"/nfs-ganesha-*.src.rpm

opts=(-D "_topdir $top" -D 'debug_package %{nil}' -D '_unpackaged_files_terminate_build 0')
# qos: only the packaging of a man page depends on it. ceph_fscrypt (16.0): a library that is built
# only with Ceph.
for part in ceph ceph_fscrypt rgw rados_recov rados_urls gluster gpfs saunafs nullfs mem utils gui_utils man_page qos; do
    opts+=(-D "_without_$part --without-$part")
done
rpm "${opts[@]}" -i "$top"/nfs-ganesha-*.src.rpm
spec=$top/SPECS/nfs-ganesha.spec
sed -i 's/^Release:.*/&.sacdfs1/' "$spec"
# Fedora's 16.0 package writes the file that makes the user `ganesha`, but does not install it, and
# then nothing provides the user its own log folder asks for (#1174).
if ! grep -q '_sysusersdir}/nfs-ganesha.conf' "$spec"; then
    sed -i -e '/^cd src$/a install -m0644 -D ../nfs-ganesha.sysusers.conf %{buildroot}%{_sysusersdir}/nfs-ganesha.conf' \
        -e '/^%files$/a %{_sysusersdir}/nfs-ganesha.conf' "$spec"
fi
n=900
for p in "$here"/*.patch; do
    cp "$p" "$top/SOURCES/"
    sed -i "/^Release:/a Patch$n: ${p##*/}" "$spec"
    n=$((n + 1))
done
dnf -y --setopt=install_weak_deps=False builddep "${opts[@]}" "$spec"
rpmbuild "${opts[@]}" -bb "$spec" 2>&1 | tee "$top/build.log"
for p in "$here"/*.patch; do
    grep -q "^+.*rpmuncompress .*/${p##*/}\$" "$top/build.log" || { echo "${p##*/} was not applied"; exit 1; }
done
for p in nfs-ganesha nfs-ganesha-vfs nfs-ganesha-selinux; do
    cp "$top"/RPMS/*/"$p"-[0-9]*.rpm "$out/"
done
# ganesha_monitoring up to 14.1, nfs-ganesha-monitoring in 16.0.
cp "$top"/RPMS/*/*ganesha[_-]monitoring-[0-9]*.rpm "$out/"
ls -l "$out"
