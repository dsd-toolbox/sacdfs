#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The text of a release's notes on GitHub that is not from CHANGELOG.md (release.yml):
#
#     release-notes.sh full NOTES_MD     the whole notes: NOTES_MD (the CHANGELOG.md section, from
#                                        changelog-notes.py), then the downloads, with the macOS
#                                        files announced to follow if MACOS_RELEASE is "true"
#     release-notes.sh arm-later NOTES_MD RUN
#                                        NOTES_MD (the notes of a release as published, which say that
#                                        the Linux aarch64 files follow) with that line and the
#                                        image's arm64 mark replaced by the aarch64 files, added by
#                                        run RUN (job "release-arm"); exit 1 if the notes do not
#                                        have the line
#     release-notes.sh packages-later    the package lines, for a release that gets its packages
#                                        from a later run (job "packages-publish")
#     release-notes.sh macos-added       the macOS lines, for a release that gets its macOS archives
#                                        from its own run after it is out (job "release-macos")
#     release-notes.sh macos-replace NOTES_MD LINES_MD
#                                        NOTES_MD with the line saying that the macOS files follow
#                                        replaced by LINES_MD; exit 1 if the notes do not have it
#     release-notes.sh macos-later RUN   the macOS lines, for a release that gets its macOS
#                                        archives from its release run RUN (job "macos-publish")
#
# To standard output. Reads VERSION (0.7.0, 0.7.0-rc.1) and GitHub's GITHUB_REPOSITORY; `full`
# also WINDOWS_SIGNING ("required" or "off"), IMAGE and GITHUB_SHA; the other two
# GITHUB_SERVER_URL and GITHUB_RUN_ID. Each line of text is here once, so the notes of a release and of assets added to it later say the same.
set -euo pipefail

: "${VERSION:?}" "${GITHUB_REPOSITORY:?}"

# The line of the notes of a release that has no aarch64 file yet (job "release") and the
# words of the image line that go with it; job "release-arm" replaces both. Written here once.
ARM_PENDING="Linux aarch64 (64-bit ARM) files follow: the archive, the \`.rpm\` and \`.deb\` packages, the apt repository and the arm64 image come for this version in a later step, from the same tag and with the same tests, checksums and attestations. This line goes away when they are published."
IMAGE_PENDING="generic CPU; amd64; arm64 follows"
IMAGE_DONE="generic CPU; amd64 and arm64"

# The line of the notes of a release that has no macOS file yet (job "release"); replaced when they are out.
MACOS_PENDING="macOS files follow: the archives for Apple Silicon and Intel come for this version in a later step, from the same tag, signed and notarised by Apple. This line goes away when they are published. Until then the previous release has them."

# packages [x86_64]: the package lines; with x86_64, without the aarch64 files.
packages() {
    local v=${VERSION/-/.} arch=${1:-all}
    if [[ $arch == x86_64 ]]; then
        echo "Linux packages of the binaries above, x86_64 (\`/usr/bin/sacdfs\` and a systemd unit, not enabled; they need fuse3; not signed with a package key: check the \`.sha256\` and the attestation; [packages guide](https://github.com/$GITHUB_REPOSITORY/blob/main/docs/install/packages.md)):"
        echo
        echo "- \`sacdfs-$v-1.x86_64.rpm\`: Fedora, RHEL 9 and 10."
        echo "- \`sacdfs_$v-1_amd64.deb\`: Debian 12 and 13, Ubuntu 22.04 and 24.04."
        echo "- \`sacdfs-$v-1.src.rpm\`: the source RPM, which rebuilds offline with the distribution's own Rust."
        echo
        return
    fi
    echo "Linux packages of the binaries above, x86_64 and aarch64 (\`/usr/bin/sacdfs\` and a systemd unit, not enabled; they need fuse3; not signed with a package key: check the \`.sha256\` and the attestation; [packages guide](https://github.com/$GITHUB_REPOSITORY/blob/main/docs/install/packages.md)):"
    echo
    echo "- \`sacdfs-$v-1.x86_64.rpm\`, \`sacdfs-$v-1.aarch64.rpm\`: Fedora, RHEL 9 and 10."
    echo "- \`sacdfs_$v-1_amd64.deb\`, \`sacdfs_$v-1_arm64.deb\`: Debian 12 and 13, Ubuntu 22.04 and 24.04."
    echo "- \`sacdfs-$v-1.src.rpm\`: the source RPM, which rebuilds offline with the distribution's own Rust."
    echo
}

macos() {
    echo "macOS 11 or later, mounted by the Mac's own NFS client with nothing else installed (\`sacdfs-nfs\`; [macOS guide](https://github.com/$GITHUB_REPOSITORY/blob/main/docs/install/macos.md)). Signed with a Developer ID and notarised by Apple."
    echo
    echo "- \`sacdfs-$VERSION-aarch64-macos.tar.gz\`: Apple Silicon."
    echo "- \`sacdfs-$VERSION-x86_64-macos.tar.gz\`: Intel."
    echo
}

case ${1:-} in
    full)
        : "${IMAGE:?}" "${GITHUB_SHA:?}"
        cat "${2:?NOTES_MD}"
        echo
        echo "## Downloads"
        echo
        echo "Linux binaries, glibc 2.17 or later (RHEL 7 era and later), needing FUSE and, as a user other than root, FUSE 3's \`fusermount3\` (package fuse3) or FUSE 2's \`fusermount\`; root needs neither:"
        echo
        echo "- \`sacdfs-$VERSION-x86_64-linux.tar.gz\`: generic x86-64, for any x86_64 CPU."
        echo "- \`sacdfs-$VERSION-x86_64-v3-linux.tar.gz\`: x86-64-v3 (AVX2, most Intel and AMD CPUs since about 2015): about 20 % less CPU for WAV files. It stops with an illegal-instruction error on older CPUs."
        echo "- \`sacdfs-$VERSION-i686-linux.tar.gz\`: 32-bit x86 (Pentium 4, Atom and later), static: it needs no C library. Install it by hand ([binary guide](https://github.com/$GITHUB_REPOSITORY/blob/main/docs/install/binary.md#32-bit-x86)); the installer and the image are 64-bit only."
        echo
        packages x86_64
        echo "$ARM_PENDING"
        echo
        echo "Windows (x86_64, Windows 10 or 11): \`sacdfs-$VERSION-x86_64-windows.zip\`, \`sacdfs-win.exe\`, which needs [WinFsp](https://winfsp.dev) 2.1 or later ([Windows guide](https://github.com/$GITHUB_REPOSITORY/blob/main/docs/install/windows.md)). It uses WinFsp - Windows File System Proxy, Copyright (C) Bill Zissimopoulos, https://github.com/winfsp/winfsp. $( [[ "${WINDOWS_SIGNING:-}" == required ]] && echo "Code-signed (Authenticode, timestamped)." || echo "Not code-signed." )"
        echo
        echo "Windows setup: \`sacdfs-$VERSION-x86_64-windows-setup.exe\` installs WinFsp (WinFsp's own signed installer, unmodified, only when it is missing or older than 2.1) and sacdfs in one step, with one administrator prompt. $( [[ "${WINDOWS_SIGNING:-}" == required ]] && echo "Code-signed (Authenticode, timestamped)." || echo "It is not code-signed: Windows warns before it runs." ) Uninstall it in Apps; WinFsp stays. WinFsp - Windows File System Proxy, Copyright (C) Bill Zissimopoulos, https://github.com/winfsp/winfsp."
        echo
        if [[ "${MACOS_RELEASE:-}" == true ]]; then echo "$MACOS_PENDING"; echo; fi
        echo "Container image for a NAS (SMB and NFS): \`$IMAGE:$VERSION\` ($IMAGE_PENDING)."
        echo
        echo "Installer: \`install.sh\` finds the system (a NAS or Linux computer) and sets sacdfs up ([install guide](https://github.com/$GITHUB_REPOSITORY/blob/main/docs/install/README.md)). Over SSH:"
        echo
        echo '```sh'
        echo "curl -fsSL https://github.com/$GITHUB_REPOSITORY/releases/latest/download/install.sh \\"
        echo "  | sudo sh -s -- --iso-dir /path/to/images"
        echo '```'
        echo
        echo "Verify a download: \`sha256sum -c <asset>.sha256\` and \`gh attestation verify <asset> -R $GITHUB_REPOSITORY\`; the image: \`gh attestation verify oci://$IMAGE:$VERSION -R $GITHUB_REPOSITORY\`. See the README, \"Install\"."
        echo
        echo "Built from $GITHUB_SHA."
        ;;
    arm-later)
        : "${GITHUB_SERVER_URL:?}" "${GITHUB_RUN_ID:?}"
        notes=${2:?NOTES_MD} run=${3:?RUN}
        [[ $(grep -cxF "$ARM_PENDING" "$notes") == 1 ]] || { echo "release-notes.sh: no line saying that the aarch64 files follow" >&2; exit 1; }
        [[ $(grep -cF "($IMAGE_PENDING)" "$notes") == 1 ]] || { echo "release-notes.sh: no image line with \"$IMAGE_PENDING\"" >&2; exit 1; }
        # The files' own lines: the archive, then the packages, in place of the line.
        added() {
            local v=${VERSION/-/.}
            echo "Linux aarch64 (64-bit ARM), added after the release from the same tag, with the same tests, checksums and attestations (run $GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$run):"
            echo
            echo "- \`sacdfs-$VERSION-aarch64-linux.tar.gz\`: aarch64 (64-bit ARM), glibc 2.17 or later."
            echo "- \`sacdfs-$v-1.aarch64.rpm\`: Fedora, RHEL 9 and 10."
            echo "- \`sacdfs_$v-1_arm64.deb\`: Debian 12 and 13, Ubuntu 22.04 and 24.04, also from the apt repository (final versions)."
        }
        added > "$notes.added"
        awk -v pending="$ARM_PENDING" -v ip="($IMAGE_PENDING)" -v id="($IMAGE_DONE)" -v addf="$notes.added" '
            $0 == pending { while ((getline l < addf) > 0) print l; next }
            { i = index($0, ip); if (i > 0) $0 = substr($0, 1, i - 1) id substr($0, i + length(ip)); print }' "$notes"
        rm -f "$notes.added"
        ;;
    packages-later)
        : "${GITHUB_SERVER_URL:?}" "${GITHUB_RUN_ID:?}"
        packages
        echo "The packages were added after the release, from its published archives and its tag's source, by a later run on \`main\` ($GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID), which their attestation names."
        echo
        ;;
    macos-added)
        : "${GITHUB_SERVER_URL:?}" "${GITHUB_RUN_ID:?}"
        macos
        echo "The macOS archives were added after the release, from the same tag and run ($GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID)."
        ;;
    macos-replace)
        notes=${2:?NOTES_MD} lines=${3:?LINES_MD}
        [[ -s $lines ]] || { echo "release-notes.sh: $lines is empty" >&2; exit 1; }
        [[ $(grep -cxF "$MACOS_PENDING" "$notes") == 1 ]] || { echo "release-notes.sh: no line saying that the macOS files follow" >&2; exit 1; }
        awk -v pending="$MACOS_PENDING" -v addf="$lines" '
            $0 == pending { while ((getline l < addf) > 0) print l; next } { print }' "$notes"
        ;;
    macos-later)
        : "${GITHUB_SERVER_URL:?}" "${GITHUB_RUN_ID:?}"
        RUN=${2:?RUN}
        macos
        echo "The macOS archives were added after the release, from this tag's release run ($GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$RUN); their attestation names the later run on \`main\` that published them ($GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID)."
        echo
        ;;
    *)
        echo "usage: release-notes.sh full NOTES_MD | arm-later NOTES_MD RUN | packages-later | macos-added | macos-replace NOTES_MD LINES_MD | macos-later RUN" >&2
        exit 2
        ;;
esac
