#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Test of how deploy/entrypoint.sh turns environment variables into sacdfs options: the block
# that builds `args` is cut out of the entry point and run on its own, as test-exposure-warnings.sh
# does with warn_exposure, so no container, mount or capability is needed. Then add_smb_user, the same
# way, with stand-ins for smbpasswd and rm.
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

# add_smb_user (#1132): smbpasswd runs without flushes, and once more on new databases when it fails.
adduser=$(sed -n '/^add_smb_user() {/,/^}/p' "$src")
[ -n "$adduser" ] || { echo "FAIL: add_smb_user is not in $src"; exit 1; }
# smb_user FAILURES -> what was called, when smbpasswd fails that many times
smb_user() {
    env -i PATH="$PATH" FAILURES="$1" bash -c "
        set -euo pipefail
        $helpers
        calls=\$(mktemp)
        trap 'command rm -f \"\$calls\"' EXIT
        smbpasswd() {
            echo \"smbpasswd \$* nofsync=\${TDB_NO_FSYNC:-} input=\$(tr '\n' ,)\" >&2
            echo x >>\"\$calls\"
            [ \"\$(wc -l <\"\$calls\")\" -gt \"\$FAILURES\" ]
        }
        rm() { echo \"rm \$*\"; }
        $adduser
        add_smb_user bob 'p w'
        echo ADDED" 2>&1
}
check() { # check NAME WANTED GOT
    if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1: wanted $2, got: $3"; fail=1; fi
}
count() { grep -c -- "$1" <<<"$2"; }
out=$(smb_user 0)
check "SMB user: one call, without flushes" 1 "$(count '^smbpasswd -s -a bob nofsync=1 input=p w,p w,$' "$out")"
check "SMB user: nothing removed" 0 "$(count '^rm ' "$out")"
check "SMB user: added" 1 "$(count '^ADDED$' "$out")"
out=$(smb_user 1)
check "damaged database: a second call" 2 "$(count '^smbpasswd ' "$out")"
check "damaged database: removed once" 1 "$(count '^rm -f .*/passdb.tdb .*/secrets.tdb ' "$out")"
check "damaged database: added" 1 "$(count '^ADDED$' "$out")"
out=$(smb_user 9)
check "smbpasswd fails twice: no third call" 2 "$(count '^smbpasswd ' "$out")"
check "smbpasswd fails twice: the container stops" 0 "$(count '^ADDED$' "$out")"
check "smbpasswd fails twice: with a message" 1 "$(count "error: SMB: could not add the user 'bob'" "$out")"
exit "$fail"
