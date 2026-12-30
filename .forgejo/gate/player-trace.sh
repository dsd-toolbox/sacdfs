#!/bin/bash
# Records one player's read trace of a sacdfs mount (#507, docs/notes/trace-replay.md at v0.12.0): mounts the test corpus with the
# candidate at -vv, lets the player scan it and play one track, and keeps sacdfs's trace and the player's own log.
# The anonymised trace is written to OUTDIR/PLAYER.trace.gz and printed as base64 (a try run's log is what a Developer can read;
# `base64 -d | tee tests/fixtures/traces/player-NAME.trace.gz` puts it back).
# Players: lms (Lyrion 9.1.1 with squeezelite, two containers on one network) and kodi (under Xvfb, software GL, audio to the null sink).
# usage: player-trace.sh BINARY IMAGES_DIR OUTDIR PLAYER [SECONDS]      SECONDS = how long the track plays (default 20)
set -u
# Own time bound: the 45-minute limit below is the only real bound (the rpc calls have 60 s (LMS) and 120 s (Kodi) timeouts each and the
# rescan loops run up to 240 and 120 rounds, so the waits can add up to more); the job's 60-minute limit is the outer one. A stall ends
# here, with the cleanup; TERM first, KILL 120 s later so that the cleanup (containers, network, unmount) can finish.
[ -n "${PTRACE_BOUNDED:-}" ] || exec env PTRACE_BOUNDED=1 timeout --signal=TERM --kill-after=120 45m "$0" "$@"
bin=$(readlink -f "$1") imgs=$(readlink -f "$2") out=$3 player=$4 secs=${5:-20}
mkdir -p "$out"; out=$(readlink -f "$out")
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d); mnt=$work/mnt; mkdir -p "$mnt"
names=(); net=""
# ms=mounted | free | unknown, from /proc/self/mountinfo (field 5 is the mount point, spaces written as \040); needs no tool that may be missing
mount_state() {
    local mp f
    mp=$(readlink -f "$mnt") || { ms=unknown; return; }
    [ -r /proc/self/mountinfo ] || { ms=unknown; return; }
    ms=free
    while read -r -a f; do
        if [ "${f[4]//\\040/ }" = "$mp" ]; then ms=mounted; return; fi
    done < /proc/self/mountinfo
}
# shellcheck disable=SC2329
cleanup() {
    for n in "${names[@]}"; do podman rm -f "$n" >/dev/null 2>&1; done
    [ -z "$net" ] || podman network rm -f "$net" >/dev/null 2>&1
    # the mount point is inside $work: remove the folder only when the state is known to be "not mounted", never through a live mount
    # (fail closed: when the state cannot be read, $work stays in place)
    mount_state
    if [ "$ms" = mounted ]; then
        fusermount3 -u "$mnt" 2>/dev/null || fusermount3 -uz "$mnt" 2>/dev/null; sleep 1
        mount_state
    fi
    if [ "$ms" = free ]; then
        rm -rf "$work"
    else
        echo "WARNING: $mnt is $ms; $work left in place"
    fi
}
trap cleanup EXIT
trap 'echo "STOPPED: signal received (the 45-minute bound or a cancel); cleaning up"; exit 143' INT TERM
command -v podman >/dev/null 2>&1 || { echo "NOT RUN $player: no container engine on the runner"; exit 3; }
# Images are pinned by digest as in examples/player_check; the Debian one gets its player from the mirror at run time.
LMS_IMG=docker.io/lmscommunity/lyrionmusicserver:9.1.1@sha256:f7bb1d01d54c7eae0f382414491a5b98290014f0e9877b2cbb7484e0538ce1a4
DEB_IMG=docker.io/library/debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0

# The corpus, and one disc whose first track lasts a minute: the corpus's tracks end after a second or two, before a player
# shows how it reads. Stereo, because squeezelite plays no more than two channels.
lib=$work/lib; mkdir -p "$lib"; ln -s "$imgs"/*.iso "$lib/"
python3 -I "$root/scripts/play-disc.py" --stereo "$lib/play.iso" || { echo "FAIL: the long disc could not be made"; exit 1; }
"$bin" -vv --log-file "$out/sacdfs.log" --index-cache off --format dsf "$lib" "$mnt" 2> "$out/sacdfs.stderr" || { echo "FAIL: the mount did not start"; exit 1; }
for ((i = 0; i < 100; i++)); do [ -n "$(ls "$mnt" 2>/dev/null)" ] && break; sleep 0.2; done
[ -n "$(ls "$mnt")" ] || { echo "FAIL: the mount is empty"; exit 1; }
# the track to play: the longest file the mount shows
track=$(find "$mnt" -name '*.dsf' -printf '%s\t%P\n' | sort -rn | head -1 | cut -f2-)
echo "player $player plays /music/$track"

rpc_lms() { # PORT JSON
    python3 -I -c 'import sys, urllib.request as u; print(u.urlopen(u.Request("http://127.0.0.1:%s/jsonrpc.js" % sys.argv[1], sys.argv[2].encode(), {"Content-Type": "application/json"}), timeout=60).read().decode())' "$@"
}
hostport() { podman port "$1" "$2" | head -1 | sed 's/.*://'; }
# an HTTP answer, not an open port: podman's port forwarder accepts a connection before the program in the container listens
wait_port() { # PORT [SECONDS]: 1 when nothing answered in time; ends the script when curl itself is the trouble, which says nothing about the player
    local code rc end=$((SECONDS + ${2:-600}))
    while :; do
        rc=0; code=$(curl -sS --noproxy '*' -o /dev/null -w '%{http_code}' --max-time 10 "http://127.0.0.1:$1/" 2>"$work/curl.err") || rc=$?
        case $rc in
            0) [ "$code" -lt 500 ] && return 0 ;; # 5xx: still starting
            7 | 18 | 28 | 52 | 56) ;; # refused, cut off, no answer in time, closed without an answer, reset
            *) echo "NOT RUN $player: curl failed with $rc: $(cat "$work/curl.err")"; exit 3 ;;
        esac
        [ "$SECONDS" -lt "$end" ] || return 1
        sleep 2
    done
}
# Installing is no fault of a player, and it can take ten minutes on a busy host: a wait of its own, which says so when it is too long or fails.
wait_installed() { # CONTAINER WHAT [SECONDS]: returns when the container has made /installed, else ends the script
    local end=$((SECONDS + ${3:-1500}))
    until podman exec "$1" test -e /installed 2>/dev/null; do
        if [ "$(podman inspect -f '{{.State.Running}}' "$1" 2>/dev/null)" != true ]; then
            podman logs "$1" 2>&1 | tail -20; echo "NOT RUN $player: $2 could not be installed or stopped at once"; exit 3
        fi
        if [ "$SECONDS" -ge "$end" ]; then
            podman logs "$1" 2>&1 | tail -20; echo "NOT RUN $player: installing $2 took longer than ${3:-1500} s"; exit 3
        fi
        sleep 5
    done
}

case $player in
lms)
    net=ptrace-$$; podman network create "$net" >/dev/null || { echo "NOT RUN lms: no container network"; exit 3; }
    names+=(ptrace-lms-$$ ptrace-sq-$$)
    # the user and the music folder: see examples/player_check/check.rs
    mkdir -p "$work/lms/prefs"; printf -- '---\nmediadirs:\n  - /music\nwizardDone: 1\n' > "$work/lms/prefs/server.prefs"
    podman run -d --name ptrace-lms-$$ --network "$net" --network-alias lms -p 127.0.0.1::9000 --security-opt label=disable \
        -e PUID=0 -e PGID=0 -e EXTRA_ARGS="--user root" -v "$mnt:/music:ro,rslave" -v "$work/lms:/config" "$LMS_IMG" >/dev/null || { echo "NOT RUN lms: the container did not start"; exit 3; }
    p=$(hostport ptrace-lms-$$ 9000); wait_port "$p" || { echo "FAIL: LMS did not answer"; exit 1; }
    # the sound server gives the player a clock: writing to a pipe, squeezelite took a minute of audio in two seconds
    podman run -d --name ptrace-sq-$$ --network "$net" --security-opt label=disable "$DEB_IMG" sh -c \
        'echo force-unsafe-io > /etc/dpkg/dpkg.cfg.d/throw-away; apt-get update -qq && apt-get install -y -qq --no-install-recommends squeezelite-pulseaudio pulseaudio >/dev/null \
        && touch /installed && pulseaudio --daemonize=yes --exit-idle-time=-1 -n -L "module-null-sink sink_name=n" -L module-native-protocol-unix && exec squeezelite-pulseaudio -s lms -n trace' >/dev/null || { echo "NOT RUN lms: squeezelite did not start"; exit 3; }
    rpc() { rpc_lms "$p" "{\"id\":1,\"method\":\"slim.request\",\"params\":[\"$1\",$2]}"; }
    rpc "" '["rescan"]' >/dev/null; sleep 5
    for ((i = 0; i < 240; i++)); do rpc "" '["rescanprogress"]' | grep -q '"rescan": *"\?1' || break; sleep 5; done
    wait_installed ptrace-sq-$$ squeezelite
    mac=""
    for ((i = 0; i < 24; i++)); do mac=$(rpc "" '["players",0,10]' | python3 -I -c 'import json, sys; l = json.load(sys.stdin)["result"].get("players_loop", []); print(l[0]["playerid"] if l else "")'); [ -n "$mac" ] && break; sleep 5; done
    [ -n "$mac" ] || { podman logs ptrace-sq-$$ 2>&1 | tail -20; echo "FAIL: squeezelite is installed, but did not connect to LMS in 2 minutes"; exit 1; }
    echo "== LMS player $mac"
    rpc "$mac" "[\"playlist\",\"play\",\"file:///music/$track\"]" | head -c 300; echo
    sleep "$secs"; rpc "$mac" '["status","-",1,"tags:u"]' | head -c 600; echo
    rpc "$mac" '["stop"]' >/dev/null
    podman logs ptrace-lms-$$ > "$out/lms.container.log" 2>&1; podman exec ptrace-lms-$$ sh -c 'cat /config/logs/server.log' > "$out/lms.server.log" 2>&1
    podman logs ptrace-sq-$$ > "$out/squeezelite.log" 2>&1
    ;;
kodi)
    names+=(ptrace-kodi-$$)
    sh=$work/kodi.sh
    cat > "$sh" <<'KODI'
set -e
export DEBIAN_FRONTEND=noninteractive
echo force-unsafe-io > /etc/dpkg/dpkg.cfg.d/throw-away # no wait for the disk after each file
apt-get update -qq && apt-get install -y -qq --no-install-recommends kodi xvfb xauth pulseaudio >/dev/null
d=$HOME/.kodi/userdata; mkdir -p "$d"
cat > "$d/guisettings.xml" <<'X'
<settings version="2"><setting id="services.webserver">true</setting><setting id="services.webserverport">8080</setting><setting id="services.webserverauthentication">false</setting><setting id="services.esenabled">false</setting></settings>
X
cat > "$d/sources.xml" <<'X'
<sources><music><default pathversion="1"/><source><name>sacdfs</name><path pathversion="1">/music/</path><allowsharing>true</allowsharing></source></music></sources>
X
export LIBGL_ALWAYS_SOFTWARE=1 KODI_AE_SINK=PULSE
# a sound server whose output goes nowhere, but at the right speed: without one Kodi reads a second of audio and stops
pulseaudio --daemonize=yes --exit-idle-time=-1 -n -L "module-null-sink sink_name=n" -L module-native-protocol-unix
# no exec: as process 1 xvfb-run waits for ever for the signal that its display is up; no -p: it moves the settings out of $HOME
xvfb-run -a -s "-screen 0 1280x720x24" kodi --standalone
KODI
    podman run -d --name ptrace-kodi-$$ -p 127.0.0.1::8080 --security-opt label=disable -v "$mnt:/music:ro,rslave" -v "$sh:/kodi.sh:ro" "$DEB_IMG" bash /kodi.sh >/dev/null \
        || { echo "NOT RUN kodi: the container did not start"; exit 3; }
    # half an hour: about 300 packages are installed first, which took over ten minutes on a busy host
    p=$(hostport ptrace-kodi-$$ 8080); wait_port "$p" 1800 || { podman logs ptrace-kodi-$$ 2>&1 | tail -20; echo "FAIL: Kodi did not answer"; exit 1; }
    sleep 10
    rpc() { python3 -I -c 'import sys, urllib.request as u; print(u.urlopen(u.Request("http://127.0.0.1:%s/jsonrpc" % sys.argv[1], sys.argv[3].encode(), {"Content-Type": "application/json"}), timeout=120).read().decode()[:400])' "$p" x "$1"; }
    rpc '{"jsonrpc":"2.0","id":1,"method":"AudioLibrary.Scan","params":{"directory":"/music/"}}'
    sleep 5
    for ((i = 0; i < 120; i++)); do rpc '{"jsonrpc":"2.0","id":2,"method":"XBMC.GetInfoBooleans","params":{"booleans":["Library.IsScanningMusic"]}}' | grep -q '"Library.IsScanningMusic":true' || break; sleep 5; done
    rpc '{"jsonrpc":"2.0","id":3,"method":"AudioLibrary.GetSongs","params":{"limits":{"end":3},"properties":["file","duration"]}}'
    rpc "{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"Player.Open\",\"params\":{\"item\":{\"file\":\"/music/$track\"}}}"
    sleep "$secs"
    rpc '{"jsonrpc":"2.0","id":5,"method":"Player.GetProperties","params":{"playerid":0,"properties":["time","totaltime","speed"]}}'
    podman exec ptrace-kodi-$$ sh -c 'cat /root/.kodi/temp/kodi.log' > "$out/kodi.log" 2>&1
    rpc '{"jsonrpc":"2.0","id":6,"method":"Application.Quit"}' || true
    sleep 3
    podman logs ptrace-kodi-$$ > "$out/kodi.container.log" 2>&1
    ;;
*) echo "no driver for $player"; exit 2 ;;
esac
tail -5 "$out/sacdfs.stderr"
fusermount3 -u "$mnt" 2>/dev/null; sleep 1
# --round 0: the corpus is synthetic, so its exact sizes give nothing away, and its files are too short to round
python3 -I "$root/scripts/trace-replay.py" "$out/sacdfs.log" --round 0 --anonymise "$out/$player.trace.gz" || { echo "FAIL: the trace could not be anonymised"; exit 1; }
ls -l "$out/$player.trace.gz"
echo "-----BEGIN TRACE $player-----"; base64 -w 100 "$out/$player.trace.gz"; echo "-----END TRACE $player-----"
