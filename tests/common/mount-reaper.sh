#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Ends what a test program leaves when it is killed (#1133): mount-reaper.sh PID DIR
#
# tests/common/mod.rs starts it beside every test program that mounts, with the program's PID and the
# folder that holds all its temporary folders. It waits until the program is gone or dying, however that
# came about, then kills every process with a path below DIR on its command line (the sacdfs that a test
# started), aborts and detaches every FUSE mount below DIR, and removes DIR. After a clean run it finds
# only the empty folder and says nothing.
#
# "Dying" matters: a program that serves a FUSE mount and reads it itself, killed in the middle of a
# request, waits for its own answer beyond the reach of SIGKILL, and so never closes the connection
# whose end would free it. Only the abort does that, so it must not wait for the program to be gone.

pid=$1
dir=$2
[ -n "$pid" ] && [ -d "$dir" ] || exit 2
# What ends the test run must not end this. A child inherits it, hence `timeout -s KILL` below.
trap '' HUP INT TERM

# Sets `state` and `start` (the start time: with the PID, the process's identity).
look() {
    { read -r stat <"/proc/$pid/stat"; } 2>/dev/null || return 1
    # The name, in parentheses, may hold anything; the fields after it are plain.
    # shellcheck disable=SC2086 # split into fields on purpose
    set -- ${stat##*") "}
    state=$1
    start=${20}
}

# Whether SIGKILL is pending: the program's first thread is stuck in the kernel.
killed() {
    while read -r key value; do
        case $key in
        SigPnd: | ShdPnd:)
            case $value in *[13579bdf]??) return 0 ;; esac
            ;;
        esac
    done 2>/dev/null <"/proc/$pid/status"
    return 1
}

running() {
    look && [ "$start" = "$first" ] && [ "$state" != Z ] && [ "$state" != X ] && ! killed
}

start=
look
first=$start
while running; do sleep 0.5; done 2>/dev/null

tries=0
while :; do
    found=
    # The programs first: a sacdfs that loses its mount starts to exit, and a kill in the middle of that
    # cuts off its coverage profile (#127).
    # shellcheck disable=SC2062 # the glob names the files; the pattern comes from standard input
    for f in $(printf '%s/\n' "$dir" | grep -lF -f - /proc/[0-9]*/cmdline 2>/dev/null); do
        p=${f#/proc/}
        p=${p%/cmdline}
        kill -KILL "$p" 2>/dev/null || continue
        found=1
        echo "mount-reaper: killed process $p, left by test program $pid" >&2
    done
    other=
    while read -r _ _ dev _ at rest; do
        case $at in "$dir"/*) ;; *) continue ;; esac
        case $rest in *" - fuse"*) ;; *) other=1 && continue ;; esac
        found=1
        # The kernel writes a space in a path as \040; a % is no format here.
        # shellcheck disable=SC2059 # the path is the format, for its octal escapes
        path=$(printf "$(printf '%s' "$at" | sed 's/%/%%/g')")
        { echo 1 >"/sys/fs/fuse/connections/${dev#*:}/abort"; } 2>/dev/null
        timeout -s KILL 10 fusermount3 -u -z -- "$path" >/dev/null 2>&1 ||
            timeout -s KILL 10 umount -l "$path" >/dev/null 2>&1
        echo "mount-reaper: ended the mount $at, left by test program $pid" >&2
    done </proc/self/mountinfo
    [ -n "$found" ] || break
    tries=$((tries + 1))
    if [ "$tries" -ge 40 ]; then
        echo "mount-reaper: could not end all that test program $pid left below $dir" >&2
        exit 1
    fi
    sleep 0.5
done
# Never through a mount that is not ours to end.
[ -n "$other" ] || rm -rf -- "$dir" 2>/dev/null
