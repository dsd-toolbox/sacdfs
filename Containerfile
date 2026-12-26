# SPDX-License-Identifier: GPL-3.0-or-later
#
# sacdfs for a NAS: the FUSE mount and the servers that share it (Samba for SMB,
# NFS-Ganesha for NFS) in one container. See docs/deployment.md.
#
#   podman build -t sacdfs .
#
# Why two bases (docs/deployment.md, "Image"): sacdfs is built on UBI 10 with RHEL's Rust
# toolchain. UBI's repositories carry neither Samba nor an NFS server, RHEL's full
# repositories need a subscription (so neither this public image nor CI can use them), and
# NFS-Ganesha is not in RHEL at all; the runtime stage is therefore Fedora, which has all
# three. sacdfs links only glibc and libgcc_s, which Fedora's newer glibc runs.

# Build stage: UBI 10 and RHEL's Rust (AppStream).
FROM registry.access.redhat.com/ubi10/ubi:latest@sha256:ed981255cbea5a1bab30f599846805f28e16c15eb56a8c3d780978cf2fa0c552 AS build
RUN dnf -y --setopt=install_weak_deps=False install cargo gcc && dnf clean all
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY .cargo .cargo
COPY src src
COPY benches benches
COPY examples examples
# Cargo.toml declares these tests' targets (no libtest harness, #334), and cargo wants the file of
# every declared target, even to build only the binary.
COPY tests/stop_signals.rs tests/unmount_helper.rs tests/unmount_helper_fuse.rs tests/drop_caps.rs tests/deny_list.rs tests/
# Generic x86-64 by default, set explicitly: RHEL 10's Rust targets x86-64-v3 (AVX2) unless
# told otherwise, and many NAS CPUs (Atom, Celeron, Pentium Silver) have no AVX2. The PCM
# converter still uses AVX2 where the CPU has it (runtime dispatch, #23). Pass
# --build-arg RUSTFLAGS="-C target-cpu=x86-64-v3" for an AVX2 NAS (about 20 % less CPU for PCM).
# On arm64 (aarch64) the default is empty: the converter takes its portable path there (#43),
# and an x86 target-cpu would not build.
ARG RUSTFLAGS=""
RUN if [ -z "$RUSTFLAGS" ] && [ "$(uname -m)" = x86_64 ]; then RUSTFLAGS="-C target-cpu=x86-64"; fi \
 && RUSTFLAGS="$RUSTFLAGS" cargo build --release --locked --bin sacdfs \
 && install -D -m 0755 target/release/sacdfs /out/sacdfs

# NFS-Ganesha stage: Fedora's package with a fix that neither Fedora nor upstream has yet (#1166):
# a client that closed a file after its lease had run out could stop NFS for everybody.
# The same base as the runtime stage.
FROM registry.fedoraproject.org/fedora:44@sha256:98b558564d3510363f0f706a44b1ee9de461b030373d741c5729ae3f24d8cb26 AS ganesha
COPY deploy/ganesha /ganesha
RUN dnf -y --refresh --setopt=install_weak_deps=False upgrade \
 && /ganesha/build.sh /out \
 && dnf clean all

# Runtime stage: Fedora, for Samba, NFS-Ganesha and fusermount3; util-linux for setpriv, with
# which the entry point gives each program only the capabilities it needs (#386).
# Everything runs as root with chosen capabilities (deploy/entrypoint.sh), so no program
# needs a setuid or setgid bit: they are cleared.
# The digest pins the starting point; `dnf upgrade` then brings the packages the base already
# has up to Fedora 44's updates at build time (#399), as the installs below are.
FROM registry.fedoraproject.org/fedora:44@sha256:98b558564d3510363f0f706a44b1ee9de461b030373d741c5729ae3f24d8cb26
COPY --from=ganesha /out /tmp/ganesha
RUN dnf -y --refresh --setopt=install_weak_deps=False upgrade \
 && dnf -y --setopt=install_weak_deps=False install \
        samba /tmp/ganesha/*.rpm fuse3 procps-ng util-linux \
 && rpm -q nfs-ganesha | grep -F .sacdfs \
 && dnf clean all \
 && rm -rf /tmp/ganesha /var/cache/dnf /var/cache/libdnf5 /var/log/dnf* \
 && mkdir -p /images /srv/sacd /cache /var/lib/nfs/ganesha /run/ganesha \
 && find / -xdev -perm /6000 -type f -exec chmod a-s {} +
COPY --from=build /out/sacdfs /usr/local/bin/sacdfs
COPY deploy/entrypoint.sh deploy/healthcheck.sh /usr/local/bin/
COPY COPYING THIRD-PARTY-LICENSES deploy/ganesha/*.patch /usr/share/licenses/sacdfs/
COPY man/sacdfs.1 /usr/share/man/man1/sacdfs.1

# All settings are environment variables; see docs/deployment.md.
ENV SACDFS_SOURCE=/images \
    SACDFS_FORMATS=dsf,wav \
    SACDFS_INDEX_CACHE=/cache \
    SMB=1 \
    NFS=1 \
    SHARE_NAME=sacd

LABEL org.opencontainers.image.title="sacdfs" \
      org.opencontainers.image.description="SACD images as DSF and WAV files, shared over SMB and NFS" \
      org.opencontainers.image.source="https://github.com/dsd-toolbox/sacdfs" \
      org.opencontainers.image.licenses="GPL-3.0-or-later"

EXPOSE 445/tcp 2049/tcp
VOLUME ["/cache"]
HEALTHCHECK --interval=30s --timeout=10s --start-period=300s --retries=3 \
    CMD ["/usr/local/bin/healthcheck.sh"]
STOPSIGNAL SIGTERM
ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]
