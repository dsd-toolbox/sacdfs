#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Test of how deploy/entrypoint.sh turns environment variables into sacdfs options: the block
# that builds `args` is cut out of the entry point and run on its own, as test-exposure-warnings.sh
# does with warn_exposure, so no container, mount or capability is needed.
#
#   bash deploy/test-entrypoint-options.sh
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
src=$here/entrypoint.sh
fail=0

block=$(sed -n '/^# --- sacdfs options/,/^# How long sacdfs may take/p' "$src" | sed '$d')
[ -n "$block" ] || { echo "FAIL: the options block is not in $src"; exit 1; }
helpers=$(sed -n '/^log() /p;/^die() /p;/^warn_setting() /p;/^on() /p' "$src")

# run ENV... -> the options sacdfs would get, one line
run() {
    env -i PATH="$PATH" SACDFS_SOURCE=/ SACDFS_INDEX_CACHE=off SACDFS_VERBOSE=0 "$@" bash -c "
        set -euo pipefail
        $helpers
        $block
        echo \"ARGS \${args[*]}\"" 2>&1
}
expect() { # expect NAME PATTERN ENV...
    local name=$1 want=$2 out
    shift 2
    out=$(run "$@")
    if grep -q -- "$want" <<<"$out"; then echo "ok   $name"; else echo "FAIL $name: wanted /$want/, got: $out"; fail=1; fi
}
refuse() { # refuse NAME ENV...: the options are not printed (the block stopped)
    local name=$1 out
    shift
    out=$(run "$@")
    if grep -q '^ARGS' <<<"$out"; then echo "FAIL $name: it went on: $out"; fail=1; else echo "ok   $name"; fi
}

expect "no setting: no --areas" '^ARGS -f --allow-other --format dsf,wav --index-cache off$'
expect "SACDFS_AREAS=stereo" ' --areas stereo' SACDFS_AREAS=stereo
expect "SACDFS_AREAS=multichannel" ' --areas multichannel' SACDFS_AREAS=multichannel
expect "SACDFS_AREAS=both" ' --areas both' SACDFS_AREAS=both
expect "SACDFS_SIDECARS" ' --sidecars none' SACDFS_SIDECARS=none
expect "SACDFS_FLATTEN" ' --flatten' SACDFS_FLATTEN=1
refuse "a source that is not there" SACDFS_SOURCE=/nonexistent-for-the-test
exit "$fail"
