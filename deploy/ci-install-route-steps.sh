#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Which route deploy/install.sh takes where Docker or Podman answers (the container, shared on
# ports 10445 and 12049) and where the system could also run sacdfs directly (shared on port 445,
# which Roon and a Windows drive letter need): with a terminal it asks, without one it takes the
# container and says how to take the other, and --method decides without asking. With "switch"
# (as root, on a host with systemd and a container engine) it also moves from the container to
# the systemd route and back as docs/install/installer.md says (--uninstall, then --method), and
# from an install in an old folder to the other route, both ways, with --method alone.
# Plain POSIX sh. Called by deploy/ci-install-test.sh host-compose:
#
#   ci-install-route-steps.sh URL ISO_DIR [switch]
#
# SACDFS_TTY=FILE stands in for the terminal (the installer reads the answer from FILE).
# Prints "RESULT <step>: pass|FAIL"; its exit status is the number of failures.
# shellcheck disable=SC2317,SC2329 # the *_ok functions are run by check()
url=$1 iso=$2 switch=${3:-}
log=/tmp/route.log
ans=/tmp/route.answer
fails=0
res() {
    echo "RESULT route-$1: $2"
    case $2 in pass*) ;; *) fails=$((fails + 1)); sed 's/^/    /' "$log" ;; esac
}
check() {
    n=$1
    shift
    if "$@"; then res "$n" pass; else res "$n" FAIL; fi
}
# install ARGS...: the one-liner, output to $log, no terminal (SACDFS_TTY unset).
install() {
    curl -fsSL "$url/latest/download/install.sh" | SACDFS_RELEASES_URL=$url sh -s -- --iso-dir "$iso" "$@" >"$log" 2>&1
}
# asked ANSWER ARGS...: the same with the answer typed on a terminal.
asked() {
    printf '%s\n' "$1" >"$ans"
    shift
    curl -fsSL "$url/latest/download/install.sh" | SACDFS_TTY=$ans SACDFS_RELEASES_URL=$url sh -s -- --iso-dir "$iso" "$@" >"$log" 2>&1
}
container_route() { grep -q '^Route: container' "$log"; }
direct_route() { grep -q '^Route: release binary' "$log"; }

install --dry-run
rc=$?
quiet_ok() {
    [ "$rc" = 0 ] && container_route && grep -q 'No terminal to ask on: taking 1, the container' "$log" &&
        grep -Eq 'run this again with --method (systemd|ctl)' "$log" && grep -q 'port 445' "$log" &&
        grep -q 'changing-the-route-later' "$log"
}
check no-terminal-takes-the-container-and-says-how-to-change quiet_ok

asked 2 --dry-run
rc=$?
two_ok() { [ "$rc" = 0 ] && direct_route && ! container_route && grep -q 'Which one?' "$log"; }
check answer-2-takes-the-direct-route two_ok

asked 1 --dry-run
rc=$?
one_ok() { [ "$rc" = 0 ] && container_route && grep -q 'Which one?' "$log"; }
check answer-1-takes-the-container one_ok

asked '' --dry-run
rc=$?
check enter-takes-the-container one_ok

asked 7 --dry-run
rc=$?
bad_ok() { [ "$rc" = 0 ] && container_route && grep -q 'Type 1 or 2' "$log"; }
check a-wrong-answer-asks-again bad_ok

asked 2 --dry-run --method compose
rc=$?
method_ok() { [ "$rc" = 0 ] && container_route && ! grep -q 'Which one?' "$log"; }
check --method-compose-does-not-ask method_ok

asked 2 --dry-run --smb-guest
rc=$?
check a-container-only-option-does-not-ask method_ok

asked 2 --dry-run --share nfs
rc=$?
check --share-does-not-ask method_ok

[ "$switch" = switch ] || exit "$fails"

# The switch, both ways, for real: container, remove, systemd, remove, container, remove.
engine=docker
command -v docker >/dev/null 2>&1 || engine=podman
container_up() { [ -n "$("$engine" ps -q --filter name=sacdfs 2>/dev/null)" ]; }
unit_active() { systemctl is-active sacdfs >/dev/null 2>&1; }
files_gone() { [ ! -e /opt/sacdfs/compose.yaml ] && [ ! -e /etc/systemd/system/sacdfs.service ] && [ ! -e /etc/default/sacdfs ]; }

install --uninstall
install --method compose
rc=$?
to_compose_ok() { [ "$rc" = 0 ] && [ -f /opt/sacdfs/compose.yaml ] && container_up && ! unit_active; }
check switch-start-on-the-container to_compose_ok

# A run without --method keeps the route that is there and asks nothing, whatever would be answered.
asked 2
rc=$?
kept_compose_ok() { to_compose_ok && container_route && ! grep -q 'Which one?' "$log" && grep -q '^Nothing changed' "$log" && [ ! -e /etc/systemd/system/sacdfs.service ]; }
check second-run-keeps-the-container kept_compose_ok

# The other route on purpose: a warning that both are there now.
install --dry-run --method systemd
rc=$?
beside_ok() { [ "$rc" = 0 ] && direct_route && grep -q 'also installed here by another route: the container' "$log" && grep -q -- '--uninstall' "$log"; }
check --method-beside-the-container-warns beside_ok

install --uninstall
rc=$?
gone_ok() { [ "$rc" = 0 ] && ! container_up && files_gone; }
check switch-remove-the-container gone_ok

asked 2
rc=$?
to_systemd_ok() { [ "$rc" = 0 ] && unit_active && [ -f /etc/default/sacdfs ] && ! container_up && [ ! -e /opt/sacdfs/compose.yaml ]; }
check switch-container-to-systemd to_systemd_ok

kept_systemd_ok() { to_systemd_ok && direct_route && ! grep -q 'Which one?' "$log" && grep -q '^Nothing changed' "$log"; }
install
rc=$?
check second-run-without-a-terminal-keeps-systemd kept_systemd_ok
asked ''
rc=$?
check second-run-with-enter-keeps-systemd kept_systemd_ok

install --uninstall
rc=$?
check switch-remove-systemd gone_ok
unit_gone_ok() { ! unit_active; }
check switch-systemd-stopped unit_gone_ok

install --method compose
rc=$?
check switch-systemd-to-container to_compose_ok

install --uninstall
rc=$?
check switch-end-clean gone_ok

# An install in an old folder, and --method for the other route (#1138). On ASUSTOR the start-at-boot
# script names the old folder, so --platform asustor makes the installer find it on any system. The
# folders are given: ASUSTOR's defaults are on the volume of the images, here /tmp, which is refused.
oldf=/opt/sacdfs-old
hook=/usr/local/etc/init.d/S99sacdfs
mkdir -p /usr/local/etc/init.d
asustor() { install --platform asustor --mount /srv/sacd "$@"; }
running_exe() { readlink "/proc/$(cat /var/run/sacdfs.pid 2>/dev/null)/exe" 2>/dev/null; }

install --method compose --prefix "$oldf"
rc=$?
printf "#!/bin/sh\nexport SACDFS_CONF='%s/sacdfs.conf'\n" "$oldf" >"$hook"
old_compose_ok() { [ "$rc" = 0 ] && [ -f "$oldf/compose.yaml" ] && container_up; }
check old-folder-start-on-the-container old_compose_ok
asustor --prefix /opt/sacdfs --method ctl
rc=$?
no_container() { [ -z "$("$engine" ps -aq --filter name=sacdfs 2>/dev/null)" ]; }
old_to_ctl_ok() { [ "$rc" = 0 ] && no_container && [ "$(running_exe)" = /opt/sacdfs/sacdfs ] && [ ! -e "$oldf" ] && ! grep -q "$oldf" "$hook"; }
check old-folder-container-to-ctl-leaves-no-container old_to_ctl_ok
asustor --prefix /opt/sacdfs --uninstall
rc=$?
old_end_ok() { [ "$rc" = 0 ] && no_container && [ -z "$(running_exe)" ] && [ ! -e /opt/sacdfs ] && [ ! -e "$oldf" ] && [ ! -e "$hook" ]; }
check old-folder-between-clean old_end_ok

asustor --prefix "$oldf" --method ctl
rc=$?
old_ctl_ok() { [ "$rc" = 0 ] && [ "$(running_exe)" = "$oldf/sacdfs" ]; }
check old-folder-start-on-ctl old_ctl_ok
asustor --prefix /opt/sacdfs --method compose
rc=$?
old_to_compose_ok() { [ "$rc" = 0 ] && container_up && [ -z "$(running_exe)" ] && [ ! -e "$oldf" ] && [ ! -e "$hook" ]; }
check old-folder-ctl-to-container-stops-sacdfs old_to_compose_ok
asustor --prefix /opt/sacdfs --uninstall
rc=$?
check old-folder-end-clean old_end_ok
exit "$fails"
