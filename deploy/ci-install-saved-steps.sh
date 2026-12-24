#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The settings file of the systemd route (/etc/default/sacdfs) when a run of deploy/install.sh
# replaces it: the old file is saved beside it, for root alone, with the options added by hand, and
# the output names it; a run that changes nothing saves nothing; --uninstall removes the copy and
# names it. On a host with systemd, as root, piped into sh as users run it. Plain POSIX sh.
# Called by deploy/ci-install-test.sh host-systemd:
#
#   ci-install-saved-steps.sh URL ISO_DIR
#
# Prints "RESULT <step>: pass|FAIL"; its exit status is the number of failures.
# shellcheck disable=SC2317,SC2329 # the *_ok functions are run by check()
url=$1 iso=$2
conf=/etc/default/sacdfs
log=/tmp/saved.log
fails=0
res() {
    echo "RESULT saved-$1: $2"
    case $2 in pass*) ;; *) fails=$((fails + 1)); sed 's/^/    /' "$log" ;; esac
}
install() {
    curl -fsSL "$url/latest/download/install.sh" | SACDFS_RELEASES_URL=$url sh -s -- --iso-dir "$iso" --method systemd "$@" >"$log" 2>&1
}
copies() { set -- "$conf".saved-*; [ -e "$1" ] && echo "$@"; }
count() { set -- "$conf".saved-*; if [ -e "$1" ]; then echo $#; else echo 0; fi; }
check() {
    n=$1
    shift
    if "$@"; then res "$n" pass; else res "$n" FAIL; fi
}

install --uninstall >/dev/null 2>&1
install
rc=$?
first_ok() { [ "$rc" = 0 ] && [ -f "$conf" ] && [ "$(count)" = 0 ] && ! grep -q 'saved the old file' "$log"; }
check the-first-install-saves-nothing first_ok

echo "SACDFS_MY_OWN_OPTION='1'" >>"$conf"
install
rc=$?
saved=$(copies)
saved_ok() {
    [ "$rc" = 0 ] && [ "$(count)" = 1 ] && [ -f "$saved" ] && [ "$(stat -c %a "$saved")" = 600 ] &&
        grep -q SACDFS_MY_OWN_OPTION "$saved" && ! grep -q SACDFS_MY_OWN_OPTION "$conf" ||
        return 1
    grep -qF "$saved" "$log" && grep -q 'If you added settings to .* yourself, they are not in the new file: copy them over from' "$log"
}
check the-replaced-file-is-saved-and-named saved_ok

# Nothing to change: the options the installer writes are the same as in the file now.
install
rc=$?
same_ok() { [ "$rc" = 0 ] && [ "$(count)" = 1 ] && ! grep -q 'saved the old file' "$log"; }
check a-run-that-changes-nothing-saves-nothing same_ok

install --uninstall
rc=$?
gone_ok() { [ "$rc" = 0 ] && [ "$(count)" = 0 ] && [ ! -e "$conf" ] && grep -qF "removed: $saved" "$log"; }
check uninstall-removes-and-names-the-copy gone_ok
exit "$fails"
