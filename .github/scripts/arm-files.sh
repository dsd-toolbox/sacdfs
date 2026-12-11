#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The file lists of the two steps of a release (release.yml): the main release, which has no
# Linux aarch64 file, and the aarch64 step that adds them to it. Each list is checked exactly,
# so that neither step publishes a file it should not, or leaves one out.
#
#     arm-files.sh main VERSION DIR        the Linux files in DIR (names with linux, .rpm or .deb)
#                                          are exactly the main release's
#     arm-files.sh arm VERSION DIR         DIR holds exactly the aarch64 step's files
#     arm-files.sh sums OLD DIR OUT        OUT is the release's SHA256SUMS (OLD) with the line of
#                                          install.sh replaced by the one in DIR/install.sh.sha256
#                                          and the aarch64 files' three lines appended
#
# VERSION is the release's (0.10.5, 0.11.0-rc.1). The package files are named as GitHub
# publishes them: the "-" of a pre-release is "." there (0.11.0.rc.1).
set -euo pipefail

fail() { echo "arm-files.sh: $*" >&2; exit 1; }
sorted() { LC_ALL=C sort; }

mode=${1:-}
case $mode in
    main | arm)
        [[ $# == 3 ]] || fail "usage: arm-files.sh $mode VERSION DIR"
        version=$2 dir=$3
        [[ $version =~ ^[0-9A-Za-z.+-]+$ ]] || fail "bad version: $version"
        [[ -d $dir ]] || fail "$dir is not a folder"
        v=${version/-/.}
        if [[ $mode == main ]]; then
            want=$({
                printf '%s\n' "sacdfs-$version-"{x86_64,x86_64-v3,i686}-linux.tar.gz{,.sha256}
                printf '%s\n' "sacdfs-$v-1."{x86_64,src}.rpm{,.sha256} "sacdfs_$v-1_amd64.deb"{,.sha256}
            } | sorted)
            have=$(find "$dir" -mindepth 1 -maxdepth 1 -printf '%f\n' | { grep -E 'linux|\.rpm|\.deb' || true; } | sorted)
        else
            want=$({
                printf '%s\n' "sacdfs-$version-aarch64-linux.tar.gz"{,.sha256}
                printf '%s\n' "sacdfs-$v-1.aarch64.rpm"{,.sha256} "sacdfs_$v-1_arm64.deb"{,.sha256}
            } | sorted)
            have=$(find "$dir" -mindepth 1 -maxdepth 1 -printf '%f\n' | sorted)
        fi
        if [[ $have != "$want" ]]; then
            diff <(echo "$want") <(echo "$have") >&2 || true
            fail "the files in $dir are not the expected ones for '$mode' (< expected, > found)"
        fi
        echo "arm-files.sh: the $mode list is exact ($(wc -l <<< "$want") files)"
        ;;
    sums)
        [[ $# == 4 ]] || fail "usage: arm-files.sh sums OLD DIR OUT"
        old=$2 dir=$3 out=$4
        [[ -f $old && -f $dir/install.sh.sha256 ]] || fail "no $old or $dir/install.sh.sha256"
        [[ $(grep -c '  install\.sh$' "$old") == 1 ]] || fail "$old has not one install.sh line"
        [[ $(grep -c '  install\.sh$' "$dir/install.sh.sha256") == 1 && $(wc -l < "$dir/install.sh.sha256") == 1 ]] \
            || fail "$dir/install.sh.sha256 is not one install.sh line"
        ! grep -qE 'aarch64-linux|aarch64\.rpm|arm64\.deb' "$old" || fail "$old has the aarch64 files already"
        tars=("$dir"/sacdfs-*-aarch64-linux.tar.gz.sha256)
        rpms=("$dir"/sacdfs-*.aarch64.rpm.sha256)
        debs=("$dir"/sacdfs_*_arm64.deb.sha256)
        [[ ${#tars[@]} == 1 && ${#rpms[@]} == 1 && ${#debs[@]} == 1 && -f ${tars[0]} && -f ${rpms[0]} && -f ${debs[0]} ]] \
            || fail "$dir does not hold the three .sha256 files"
        while IFS= read -r line; do
            if [[ $line == *'  install.sh' ]]; then cat "$dir/install.sh.sha256"; else printf '%s\n' "$line"; fi
        done < "$old" > "$out"
        cat "${tars[0]}" "${rpms[0]}" "${debs[0]}" >> "$out"
        # Every published line stays, but the one of install.sh; three lines follow.
        cmp <(grep -v '  install\.sh$' "$old") <(grep -v '  install\.sh$' "$out" | head -n "$(grep -vc '  install\.sh$' "$old")") \
            || fail "a published line of SHA256SUMS changed"
        [[ $(wc -l < "$out") == $(( $(wc -l < "$old") + 3 )) ]] || fail "SHA256SUMS does not have three more lines"
        [[ $(grep -c '  install\.sh$' "$out") == 1 ]] || fail "not one install.sh line in the result"
        echo "arm-files.sh: $out has the install.sh line replaced and three lines added"
        ;;
    *)
        fail "usage: arm-files.sh main VERSION DIR | arm VERSION DIR | sums OLD DIR OUT"
        ;;
esac
