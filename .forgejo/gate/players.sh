#!/bin/bash
# Player check of a release candidate (docs/test-plan.md, "Player check"): mount the test corpus with the
# candidate, give it to each Tier 1 player that runs in a container, and compare what the player shows with
# the files' own tags (scripts/player_check.py). One result file per player in OUTDIR; the page
# compatibility.md (a snapshot to copy into docs/ by pull request) is generated from them. `mount-copy` is no player:
# it gives the mount and a plain copy of its files, with covers, to a Jellyfin each and compares the two
# (scripts/player_mount_copy.py). Budget: at most 45 minutes a player, its start included; together they take about
# 15 minutes on a quiet host.
# Exit 0: everything asked for ran and passed. 1: something differs. 3: nothing differs, but something could not run
# (its result says "not run" and why): that is no pass, and the job is red.
# usage: players.sh BINARY IMAGES_DIR OUTDIR RELEASE [PLAYER|mount-copy...]   (default: all four and mount-copy)
set -u
bin=$(readlink -f "$1") imgs=$(readlink -f "$2") out=$3 release=$4; shift 4
here=$(cd "$(dirname "$0")" && pwd); pc=$here/../../scripts/player_check.py
[ -f "$pc" ] || pc=$PWD/scripts/player_check.py
mkdir -p "$out"; out=$(readlink -f "$out")
players=("$@"); [ ${#players[@]} -gt 0 ] || players=(jellyfin navidrome lms mpd mount-copy)
work=$(mktemp -d); parent=$work/parent; mnt=$parent/mnt; mkdir -p "$mnt"; fail=0 unrun=0
names=()
# shellcheck disable=SC2329
cleanup() { for n in "${names[@]}"; do podman rm -f "$n" >/dev/null 2>&1; done; fusermount3 -u "$mnt" 2>/dev/null; rm -rf "$work"; }
trap cleanup EXIT
trap 'exit 143' INT TERM   # a stopped job still runs cleanup through the EXIT trap
label() { case $1 in jellyfin) echo Jellyfin;; navidrome) echo Navidrome;; lms) echo "Lyrion (LMS)";; mpd) echo MPD;; *) echo "$1";; esac; }
notrun() { # PLAYER REASON (written with a JSON encoder: the release comes from a tag name or a dispatch input)
    python3 -I -c 'import json, sys; print(json.dumps({"player": sys.argv[1], "version": "", "release": sys.argv[2], "result": "not run", "notes": [sys.argv[3]]}, ensure_ascii=False))' "$(label "$1")" "$release" "$2" > "$out/$1.result.json"
    echo "NOT RUN $1: $2"; unrun=1
}
if ! command -v podman >/dev/null 2>&1; then for p in "${players[@]}"; do notrun "$p" "no container engine on the runner"; done; exit 3; fi
"$bin" --index-cache off --format dsf "$imgs" "$mnt" 2> "$out/sacdfs.log" || { echo "FAIL: the mount did not start"; exit 1; }
for ((i = 0; i < 100; i++)); do [ -n "$(ls "$mnt" 2>/dev/null)" ] && break; sleep 0.2; done
[ -n "$(ls "$mnt")" ] || { echo "FAIL: the mount is empty"; exit 1; }
# image, container port, and the container's way to see the share at /music
# Images are pinned by digest (the tag is kept for the reader); a digest is the image index, so every runner gets the same bits.
# To update: read the new digest from the registry, change it here, and say so in the pull request.
# Docker Hub has no jellyfin tag 12.4.0; 12.4 is the 12.4 line (build 20261026-211555), hence its version below.
declare -A IMAGE=(
    [jellyfin]=docker.io/jellyfin/jellyfin:12.4@sha256:fea863d0cd9ec445985d9c75fc6ed64e38a1d2766cf0c250a33d553f4fc1b771
    [navidrome]=docker.io/deluan/navidrome:0.64.2@sha256:38dc2727bfcfd5ede290f8ada114fc90368146f265ae4701ddddbcbe2a44ee52
    [lms]=docker.io/lmscommunity/lyrionmusicserver:9.1.1@sha256:f7bb1d01d54c7eae0f382414491a5b98290014f0e9877b2cbb7484e0538ce1a4
    [mpd]=docker.io/library/debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0)
# MPD comes from the Debian mirror at run time: the package version is pinned too. When the mirror no longer holds it the
# player shows as "not run" (the container does not start), never as a different MPD.
MPD_PKG=0.24.4-1
declare -A PORT=([jellyfin]=8096 [navidrome]=4533 [lms]=9000 [mpd]=6600)
declare -A VERSION=([jellyfin]=12.4 [navidrome]=0.64.2 [lms]=9.1.1 [mpd]="")
for p in "${players[@]}"; do
    if [ "$p" = mount-copy ]; then
        echo "== mount-copy: the mount against a plain copy of its files, covers included"
        timeout 2700 python3 -I "$(dirname "$pc")/player_mount_copy.py" "$bin" "$imgs" "$out/mount-copy"
        case $? in 0) ;; 1) fail=1 ;; *) notrun "$p" "the comparison could not be made (see the log)" ;; esac
        continue
    fi
    img=${IMAGE[$p]:-}; [ -n "$img" ] || { notrun "$p" "no driver"; continue; }
    name=player-check-$p-$$; names+=("$name")
    # the library is the mount's parent bound read-only and rslave, as in the hand runs of the client tests
    args=(-d --name "$name" -p "127.0.0.1::${PORT[$p]}" --security-opt label=disable)
    case $p in
        # no name resolution: some of its online lookups go on although they are switched off
        jellyfin) args+=(-v "$mnt:/music:ro,rslave" --dns 127.0.0.1) ;;
        # by default its API gives paths made up from the tags, not the files' own
        navidrome) args+=(-v "$mnt:/music:ro,rslave" -e ND_SUBSONIC_DEFAULTREPORTREALPATH=true -e ND_ENABLEEXTERNALSERVICES=false) ;;
        # as docs/clients.md says: LMS drops to a user that cannot read the mount unless told not to; and it scans nothing
        # until its music folder is set, which its interface for programs cannot do
        lms) mkdir -p "$work/lms/prefs"; printf -- '---\nmediadirs:\n  - /music\nwizardDone: 1\n' > "$work/lms/prefs/server.prefs"
            args+=(-v "$mnt:/music:ro,rslave" -v "$work/lms:/config" -e PUID=0 -e PGID=0 -e EXTRA_ARGS="--user root") ;;
        mpd) args+=(-v "$mnt:/music:ro,rslave") ;;
    esac
    if [ "$p" = mpd ]; then
        podman run "${args[@]}" "$img" sh -c 'apt-get update -qq && apt-get install -y -qq mpd='$MPD_PKG' >/dev/null && printf "music_directory \"/music\"\nbind_to_address \"0.0.0.0\"\nport \"6600\"\ndb_file \"/tmp/db\"\nstate_file \"/tmp/state\"\naudio_output {\ntype \"null\"\nname \"n\"\n}\n" > /etc/mpd.conf && exec mpd --no-daemon /etc/mpd.conf' > /dev/null || { notrun "$p" "the container did not start"; continue; }
    else
        podman run "${args[@]}" "$img" > /dev/null || { notrun "$p" "the container did not start"; continue; }
    fi
    hostport=$(podman port "$name" "${PORT[$p]}" | head -1 | sed 's/.*://')
    url=http://127.0.0.1:$hostport; [ "$p" = mpd ] && url=mpd://127.0.0.1:$hostport
    # `fetch` waits until the player answers: the port alone is open before anything listens in the container
    echo "== $p at $url"
    if timeout 2700 python3 -I "$pc" fetch "$p" "$url" > "$out/$p.got.json" 2> "$out/$p.fetch.log"; then
        ver=${VERSION[$p]}; [ "$p" = mpd ] && ver=$(podman exec "$name" sh -c 'mpd --version | head -1 | grep -o "[0-9][0-9.]*" | head -1')
        python3 -I "$pc" compare "$mnt" "$out/$p.got.json" --player "$(label "$p")" --version "$ver" --release "$release" --out "$out/$p.result.json" || fail=1
        # the digest the run used goes into the result file
        python3 -I -c 'import json, sys; f = sys.argv[1]; d = json.load(open(f)); d["image"] = sys.argv[2]; open(f, "w").write(json.dumps(d, indent=1, ensure_ascii=False) + "\n")' "$out/$p.result.json" "$img" || fail=1
    else
        tail -5 "$out/$p.fetch.log"; notrun "$p" "the player's library could not be read (see its fetch log)"
    fi
    podman logs "$name" > "$out/$p.container.log" 2>&1
    podman rm -f "$name" >/dev/null 2>&1
done
python3 -I "$pc" page "$out" --release "$release" ${PREVIOUS_PAGE:+--previous "$PREVIOUS_PAGE"} > "$out/compatibility.md"
[ "$fail" = 0 ] || exit 1
[ "$unrun" = 0 ] || { echo "NOT RUN: at least one check could not run, so this is no pass"; exit 3; }
