#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Who may reach the container's shares after deploy/install.sh: the container starts neither share
# without an answer, so an install that leaves it out ends in a container that restarts for ever.
# On a host with Docker Compose, as root, piped into sh as users run it: a fresh install, a second
# run, the options, the Compose file of an install before 0.12.0 (no access settings), and
# settings the container refuses. Plain POSIX sh. Called by deploy/ci-install-test.sh host-compose:
#
#   ci-install-access-steps.sh URL ISO_DIR
#
# Prints "RESULT <step>: pass|FAIL"; its exit status is the number of failures.
# shellcheck disable=SC2317,SC2329 # the *_ok functions and what they use are run by check()
url=$1 iso=$2
file=/opt/sacdfs/compose.yaml
log=/tmp/access.log
fails=0
res() {
    echo "RESULT access-$1: $2"
    case $2 in pass*) ;; *) fails=$((fails + 1)); sed 's/^/    /' "$log" ;; esac
}
install() {
    curl -fsSL "$url/latest/download/install.sh" | SACDFS_RELEASES_URL=$url sh -s -- --iso-dir "$iso" --method compose "$@" >"$log" 2>&1
}
get() { sed -n "s/^ *$1: *\"\{0,1\}\([^\"]*\)\"\{0,1\}\$/\1/p" "$file"; }
health() { docker inspect -f '{{.State.Status}} {{.State.Health.Status}} {{.RestartCount}}' sacdfs 2>/dev/null; }
up() { [ "$(health)" = "running healthy 0" ]; }
mode() { stat -c %a "$file"; }
shown() { sed -n 's/^ *SMB password: *//p' "$log"; }
users() { docker exec sacdfs pdbedit -L 2>/dev/null | cut -d: -f1 | tr '\n' ' '; }
# check NAME CONDITION...: the command's status decides.
check() {
    n=$1
    shift
    if "$@"; then res "$n" pass; else res "$n" "FAIL ($(health))"; fi
}
clean() { install --uninstall >/dev/null 2>&1; }

clean
install --dry-run
dry_ok() { [ ! -e "$file" ] && grep -q 'would make a password' "$log" && [ -z "$(shown)" ]; }
check dry-run-makes-no-password dry_ok

install
rc=$?
pw=$(shown)
fresh_ok() {
    [ "$rc" = 0 ] && up && [ "$(get SMB_USER)" = sacdfs ] && [ "${#pw}" = 20 ] && [ "$(get SMB_PASSWORD)" = "$pw" ] &&
        [ "$(grep -c "$pw" "$log")" = 1 ] && [ "$(mode)" = 600 ] && [ "$(users)" = "sacdfs " ]
}
check fresh-install-has-a-user-and-a-password fresh_ok
net=$(get NFS_CLIENTS)
nfs_ok() {
    case $net in
        10.*/* | 192.168.*/* | 172.*/*) [ "$(get NFS)" = 1 ] ;;
        '') [ "$(get NFS)" = 0 ] && grep -q 'NFS stays off' "$log" ;;
        *) false ;;
    esac
}
check "fresh-install-opens-nfs-to-the-own-network-only (${net:-off})" nfs_ok

cp "$file" /tmp/access.first
install
again_ok() { grep -q 'Nothing changed' "$log" && ! grep -q "$pw" "$log" && cmp -s "$file" /tmp/access.first && up; }
check second-run-keeps-the-password-and-does-not-show-it again_ok

# No copy when nothing changes; a copy when a run replaces a file: the options added by hand are in it,
# it is for root alone, and the output names it.
nocopy_ok() { set -- "$file".saved-*; [ ! -e "$1" ]; }
check unchanged-run-saves-no-copy nocopy_ok
sed -i 's/^\( *\)NFS_CLIENTS: .*/&\n\1MY_HAND_OPTION: "1"/' "$file"
grep -q MY_HAND_OPTION "$file" || res hand-option-added "FAIL (not added)"
install --smb-guest --nfs-clients '*'
set -- "$file".saved-*
saved=$1
saved_ok() {
    [ -f "$saved" ] && [ "$(stat -c %a "$saved")" = 600 ] && grep -q MY_HAND_OPTION "$saved" && ! grep -q MY_HAND_OPTION "$file" &&
        grep -qF "$saved" "$log" && grep -q 'If you added settings to .* yourself, they are not in the new file: copy them over from' "$log"
}
check replaced-file-is-saved-with-the-hand-options saved_ok
guest_ok() { up && [ "$(get SMB_GUEST)" = 1 ] && [ -z "$(get SMB_USER)$(get SMB_PASSWORD)" ] && [ "$(get NFS_CLIENTS)" = '*' ]; }
check guest-access-on-purpose guest_ok
install
check second-run-keeps-guest-access guest_ok

# Only the newest five copies are kept: older ones of the exact name are removed and named, a name of
# another form and a link stay.
for d in 1 2 3 4 5 6; do cp "$file" "$file.saved-2020010$d-000000"; done
cp "$file" "$file.saved-keepme"
ln -s "$file" "$file.saved-20200101-000001"
install --smb-user music
count=$(for f in "$file".saved-[0-9]*-[0-9]*; do [ -f "$f" ] && [ ! -L "$f" ] && echo "$f"; done | wc -l)
prune_ok() {
    [ "$count" = 5 ] && [ ! -e "$file.saved-20200101-000000" ] && [ -f "$file.saved-keepme" ] && [ -L "$file.saved-20200101-000001" ] &&
        grep -qF "removed an older saved copy" "$log" && grep -qF "$file.saved-20200101-000000" "$log"
}
check only-the-newest-five-copies-are-kept prune_ok
user_ok() { up && [ "$(get SMB_USER)" = music ] && [ "$(get SMB_PASSWORD)" = "$(shown)" ] && [ -z "$(get SMB_GUEST)" ] && [ "$(get NFS_CLIENTS)" = '*' ]; }
check another-user user_ok

# A password of the user's own, with what YAML and Compose treat specially: it stays as it is written,
# and the container gets it although the script itself changes nothing in the file.
sed -i 's/^\( *SMB_PASSWORD: \).*/\1"a b$$c#d:e"   # mine/' "$file"
grep SMB_PASSWORD "$file" >/tmp/access.own
install
# shellcheck disable=SC2016 # the $ is part of the password
own_ok() {
    up && grep SMB_PASSWORD "$file" | cmp -s - /tmp/access.own && grep -q 'made the container again' "$log" &&
        docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' sacdfs | grep -qxF 'SMB_PASSWORD=a b$c#d:e'
}
check own-password-is-kept-and-used own_ok

# The file of an install before 0.12.0: open shares, readable by everyone, no access settings.
docker compose -p sacdfs -f "$file" down >/dev/null 2>&1
sed -i '/SMB_USER: \|SMB_PASSWORD: \|SMB_GUEST: \|NFS_CLIENTS: /{/# /!d}' "$file"
sed -i '/# mine/d' "$file"
chmod 0644 "$file"
[ -z "$(get SMB_USER)$(get SMB_GUEST)$(get NFS_CLIENTS)" ] || res old-file-made "FAIL (settings left)"
install
rc=$?
old_ok() { [ "$rc" = 0 ] && up && [ "$(mode)" = 600 ] && [ "$(get SMB_USER)" = sacdfs ] && [ -n "$(shown)" ] && grep -q 'was open to everyone' "$log"; }
check old-install-is-updated-and-told old_ok

# Settings the container refuses: the script says so and leaves nothing that restarts for ever.
sed -i 's|^\( *NFS_CLIENTS: \).*|\1"not a list!"|' "$file"
install
rc=$?
sleep 20
refused_ok() { [ "$rc" != 0 ] && grep -q 'NFS_CLIENTS' "$log" && grep -q 'is stopped' "$log" && case $(health) in running* | restarting*) false ;; esac; }
check refused-settings-end-in-a-message-not-in-restarts refused_ok

install --share smb --smb-guest --nfs-clients 192.0.2.0/24
one_ok() { up && [ "$(get SMB)$(get NFS)$(get SMB_GUEST)" = 101 ] && [ -z "$(get NFS_CLIENTS)" ]; }
check smb-only one_ok
install
check second-run-keeps-smb-only one_ok
install --share both
both_ok() { up && [ "$(get SMB)$(get NFS)" = 11 ] && [ -n "$(get NFS_CLIENTS)" ]; }
check both-servers-again both_ok

# A single $ in a password: refused before anything changes, and the password is not shown.
# shellcheck disable=SC2016 # the $ is part of the password
sed -i '/ SMB_GUEST: /d; s/^\( *\)NFS_CLIENTS: .*/&\n\1SMB_USER: music\n\1SMB_PASSWORD: "Geheim$Teil"/' "$file"
cp "$file" /tmp/access.dollar
install
rc=$?
dollar_ok() { [ "$rc" != 0 ] && grep -q 'holds a single' "$log" && ! grep -q 'Geheim\|Teil' "$log" && cmp -s "$file" /tmp/access.dollar; }
check a-single-dollar-is-refused dollar_ok
clean
# The names that are not of the copies' form are not the installer's, and stay.
[ -f "$file.saved-keepme" ] && [ -L "$file.saved-20200101-000001" ] || res uninstall "FAIL (a file that is no saved copy was removed)"
rm -f "$file.saved-keepme" "$file.saved-20200101-000001"
[ ! -e "$file" ] || res uninstall "FAIL (the file with the password is left)"
nocopy_ok || res uninstall "FAIL (a saved copy of the file with the password is left)"
exit "$fails"
