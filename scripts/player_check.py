#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""What a music server shows of a sacdfs share, compared with the files' own tags (#454).

  scripts/player_check.py fetch PLAYER URL [--ext .dsf] > GOT.json
  scripts/player_check.py compare MOUNT GOT.json --player NAME [--version V] [--release R] [--ext .dsf] --out RESULT.json
  scripts/player_check.py page RESULTS_DIR --release R [--previous docs/compatibility.md] > docs/compatibility.md

`fetch` talks to a running server (jellyfin, navidrome, lms, mpd) that has the share as its
library, waits for its scan to settle and prints one record per track: path relative to the
share, title, artist, album, album id, art (true, false, or null when the player cannot say).
The containers are started by .forgejo/gate/players.sh; this file only speaks to their APIs,
with the standard library, using the fixed throw-away account the script creates.

`compare` reads the share's own tags (scripts/player_import.py) and writes a result file:
tracks found against expected, titles, artists, albums and art that differ, and albums that
the player merged across folders (a stereo and a multichannel area must stay apart). A field
the player cannot show is "not checked", never a pass. Exit 0 when nothing differs.

`page` writes docs/compatibility.md from the result files of one release candidate. A player
with no result file keeps its row from the previous page, marked as not run in this release.
"""

import argparse
import json
import os
import re
import socket
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from http.client import HTTPException
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import player_import

USER, PASSWORD = "gate", "gate-pass-0"
USERS_API = "Users"  # Jellyfin API path segment
JELLYFIN_READY = f"/{USERS_API}/Public"  # answers only when the whole API does
ONLINE = ["MusicBrainz", "TheAudioDB"]  # Jellyfin's names of its online sources for music
EMBEDDED = ["Image Extractor"]  # and of its reader of the pictures inside the files
MUSIC = "/music/"  # where the containers see the share
ART_NAMES = ("cover", "folder", "front", "albumart")
PLAYERS = ["Jellyfin", "Navidrome", "Lyrion (LMS)", "MPD", "MinimServer", "Windows Explorer", "Plex", "Roon"]
NOT_RUN = {
    "Plex": "not tested here: needs a plex.tv account, which the automatic checks do not have; earlier hand runs: [clients.md](clients.md#plex)",
    "Roon": "not tested here: needs a licence and a NAS install; earlier hand runs: [clients.md](clients.md#roon)",
    "Windows Explorer": "runs in the Windows jobs of the gate, not here",
    "MinimServer": "no driver yet: the library is read over UPnP",
}


def http(url, data=None, headers=None, method=None, timeout=60):
    body = None
    h = dict(headers or {})
    if data is not None:
        body = json.dumps(data).encode()
        h.setdefault("Content-Type", "application/json")
    req = urllib.request.Request(url, data=body, headers=h, method=method)
    with urllib.request.urlopen(req, timeout=timeout) as r:
        raw = r.read()
    return json.loads(raw) if raw.strip()[:1] in (b"{", b"[") else raw


def attempt(*args, **kw):
    """http() for a step that a configured server refuses (first-run setup done already): says so, goes on."""
    try:
        return http(*args, **kw)
    except urllib.error.URLError as e:
        print(f"note: {args[0]}: {e}", file=sys.stderr)
        return None


def rel(path: str) -> str:
    """Path inside the container to the path relative to the share."""
    p = urllib.parse.unquote(path)
    p = re.sub(r"^file://", "", p)
    p = p.removeprefix(MUSIC)
    return player_import.nfc(p.lstrip("/"))


def settle(count, interval=10.0, stable=3, limit=1800.0, sleep=time.sleep, clock=time.monotonic):
    """Call count() until it has returned the same non-zero number `stable` times in a row."""
    end, last, n = clock() + limit, -1, 0
    while clock() < end:
        c = count()
        n = n + 1 if (c == last and c > 0) else 1
        last = c
        if n >= stable:
            return c
        sleep(interval)
    raise TimeoutError(f"the library did not settle (last count {last})")


def wait_ready(base, limit=600.0, interval=2.0, sleep=time.sleep, clock=time.monotonic):
    """Wait until the player itself answers. An open port is no proof: podman's port forwarder accepts a
    connection before the program in the container listens, and then closes it."""
    end = clock() + limit
    while True:
        try:
            if base.startswith("mpd://"):
                host, _, port = base.removeprefix("mpd://").partition(":")
                with socket.create_connection((host, int(port or 6600)), timeout=10) as s:
                    if s.makefile("rb").readline().startswith(b"OK MPD"):
                        return
            else:
                with urllib.request.urlopen(base, timeout=10):
                    return
        except urllib.error.HTTPError as e:
            if e.code < 500:  # 5xx: still starting (Jellyfin answers 503)
                return
        except (OSError, HTTPException):
            pass
        if clock() >= end:
            raise TimeoutError(f"{base} did not answer within {limit:.0f} s")
        sleep(interval)


# --- drivers: each returns {relpath: {title, artist, album, album_id, art}} ---------------------


def navidrome(base):
    attempt(f"{base}/auth/createAdmin", {"username": USER, "password": PASSWORD})
    q = urllib.parse.urlencode({"u": USER, "p": PASSWORD, "v": "1.16.1", "c": "gate", "f": "json"})
    http(f"{base}/rest/startScan?{q}&fullScan=true")

    def songs():
        r = http(f"{base}/rest/search3?{q}&query=&songCount=100000&artistCount=0&albumCount=0")
        return r["subsonic-response"].get("searchResult3", {}).get("song", [])

    def scanning():
        return http(f"{base}/rest/getScanStatus?{q}")["subsonic-response"]["scanStatus"].get("scanning")

    while scanning():
        time.sleep(5)
    settle(lambda: len(songs()))
    return {
        rel(s["path"]): {
            "title": s.get("title", ""),
            "artist": s.get("artist", ""),
            "album": s.get("album", ""),
            "album_id": s.get("albumId"),
            "art": bool(s.get("coverArt")),
        }
        for s in songs()
    }


def jellyfin_scanned(base):
    """Sets a fresh Jellyfin up, lets it read MUSIC to the end, and returns (request headers, its audio items)."""
    auth = 'MediaBrowser Client="gate", Device="gate", DeviceId="gate", Version="1"'
    h = {"Authorization": auth}
    # first-run wizard; refused on a configured server
    attempt(
        f"{base}/Startup/Configuration",
        {"UICulture": "en-US", "MetadataCountryCode": "US", "PreferredMetadataLanguage": "en"},
        h,
    )
    attempt(f"{base}/Startup/User", headers=h)  # makes the first user, which the next call renames
    attempt(f"{base}/Startup/User", {"Name": USER, "Password": PASSWORD}, h)
    attempt(f"{base}/Startup/Complete", {}, h, method="POST")
    tok = http(f"{base}/{USERS_API}/AuthenticateByName", {"Username": USER, "Pw": PASSWORD}, h)
    h = {"Authorization": f'{auth}, Token="{tok["AccessToken"]}"'}
    uid = tok["User"]["Id"]
    # No online source: it would show the web's titles in place of the files' own, and it makes the scan slow. Artists have
    # no folder here, so theirs is a setting of the server, not of the library.
    config = http(f"{base}/System/Configuration", headers=h)
    kinds = ("MusicArtist", "MusicAlbum", "Audio")
    config["MetadataOptions"] = [o for o in config.get("MetadataOptions", []) if o.get("ItemType") not in kinds] + [
        {"ItemType": k, "DisabledMetadataFetchers": ONLINE, "DisabledImageFetchers": ONLINE} for k in kinds
    ]
    http(f"{base}/System/Configuration", config, h, method="POST")
    offline = [
        {
            "Type": t,
            "MetadataFetchers": [],
            "MetadataFetcherOrder": [],
            "ImageFetchers": EMBEDDED,
            "ImageFetcherOrder": EMBEDDED,
        }
        for t in kinds
    ]
    path = MUSIC.rstrip("/")
    options = {"PathInfos": [{"Path": path}], "EnableRealtimeMonitor": False, "TypeOptions": offline}
    attempt(
        f"{base}/Library/VirtualFolders?name=Music&collectionType=music&refreshLibrary=false",
        {"LibraryOptions": options},
        h,
    )
    folders = http(f"{base}/Library/VirtualFolders", headers=h)
    if not any(path in f.get("Locations", []) for f in folders):
        raise RuntimeError(f"Jellyfin did not take the music folder {path}; it has {[f.get('Locations') for f in folders]}")

    def items():
        r = http(f"{base}/Users/{uid}/Items?Recursive=true&IncludeItemTypes=Audio&Fields=Path&Limit=100000", headers=h)
        return r.get("Items", [])

    # Jellyfin lists every file under its file name first and reads the tags later in the same scan, so a steady number of
    # files proves nothing: a scan of our own is started, and the library is read when it has ended.
    def scanning():
        return next(t["State"] for t in http(f"{base}/ScheduledTasks", headers=h) if t["Key"] == "RefreshLibrary") != "Idle"

    def wait_idle():
        while scanning():
            time.sleep(5)

    time.sleep(5)
    wait_idle()  # a scan from the start of the server may still run, and a second one would not be queued
    http(f"{base}/Library/Refresh", {}, h, method="POST")
    time.sleep(5)
    wait_idle()
    settle(lambda: len(items()))
    return h, items()


def jellyfin(base):
    return {
        rel(i["Path"]): {
            "title": i.get("Name", ""),
            "artist": (i.get("Artists") or [""])[0],
            "album": i.get("Album", ""),
            "album_id": i.get("AlbumId"),
            "art": bool(i.get("AlbumPrimaryImageTag") or (i.get("ImageTags") or {}).get("Primary")),
        }
        for i in jellyfin_scanned(base)[1]
    }


def lms(base):
    def rpc(*cmd):
        return http(f"{base}/jsonrpc.js", {"id": 1, "method": "slim.request", "params": ["", list(cmd)]})["result"]

    rpc("rescan")
    time.sleep(5)
    while rpc("rescanprogress").get("rescan"):
        time.sleep(5)

    def titles():
        return rpc("titles", 0, 100000, "tags:AelKu").get("titles_loop", [])

    settle(lambda: len(titles()))
    return {
        rel(t["url"]): {
            "title": t.get("title", ""),
            # by role: "artist" alone would be any one of the performer, the composer and the album's artist
            "artist": t.get("trackartist") or t.get("artist", ""),
            "album": t.get("album", ""),
            "album_id": t.get("album_id"),
            "art": bool(t.get("artwork_url") or t.get("coverid")),
        }
        for t in titles()
    }


def mpd_parse(text: str) -> dict:
    """Output of `listallinfo`: blocks that start with `file:`."""
    out, cur = {}, None
    for line in text.splitlines():
        k, _, v = line.partition(": ")
        if k == "file":
            cur = out[player_import.nfc(v)] = {"title": "", "artist": "", "album": "", "album_id": None, "art": None}
        elif cur is not None and k in ("Title", "Artist", "Album"):
            cur[k.lower()] = v
    return out


def mpd(base):
    host, _, port = base.replace("mpd://", "").partition(":")

    def ask(cmd):
        with socket.create_connection((host, int(port or 6600)), timeout=60) as s:
            f = s.makefile("rwb")
            f.readline()  # OK MPD x.y.z
            f.write(cmd.encode() + b"\n")
            f.flush()
            lines = []
            for raw in f:
                line = raw.decode("utf-8", "replace").rstrip("\n")
                if line == "OK":
                    break
                if line.startswith("ACK"):
                    raise RuntimeError(line)
                lines.append(line)
            return "\n".join(lines)

    ask("update")
    time.sleep(3)
    while "updating_db" in ask("status"):
        time.sleep(5)
    settle(lambda: len(mpd_parse(ask("listallinfo"))))
    return mpd_parse(ask("listallinfo"))


DRIVERS = {"navidrome": navidrome, "jellyfin": jellyfin, "lms": lms, "mpd": mpd}


# --- comparison ----------------------------------------------------------------------------------


def folder_art(mount, key):
    d = os.path.dirname(os.path.join(mount, key))
    try:
        names = os.listdir(d)
    except OSError:
        return False
    return any(
        n.lower().rsplit(".", 1)[0] in ART_NAMES and n.lower().endswith((".jpg", ".jpeg", ".png")) for n in names
    )


# Characters after which a player cuts a text (seen on the corpus's discs with texts of about 2000 characters).
TEXT_LIMIT = {"Navidrome": 1024}


def judge(want: dict, got: dict, player: str, version: str = "", release: str = "") -> dict:
    """Compare the share's tags (want) with what the player shows (got); returns the result record."""
    diffs = {"title": [], "artist": [], "album": [], "art": []}
    empty = {"title": 0, "artist": 0, "album": 0}
    limit, cut = TEXT_LIMIT.get(player), 0
    missing = sorted(set(want) - set(got))
    extra = sorted(set(got) - set(want))
    checked = {f: any(got[k].get(f) is not None for k in got) for f in ("art",)}
    for k in sorted(set(want) & set(got)):
        for f in ("title", "artist", "album"):
            shown = got[k].get(f) or ""
            w, g = want[k][f], player_import.nfc(shown)
            if not w:  # the file says nothing, and a player may show what it likes ("Unknown Artist")
                empty[f] += 1
            elif limit and len(shown) == limit:  # cut by the player: the length is the player's, the start is ours
                cut += 1
                if not w.startswith(g.strip()) and g.strip():
                    diffs[f].append(k)
            elif w != g:
                diffs[f].append(k)
        if checked["art"] and want[k]["art"] and not got[k].get("art"):
            diffs["art"].append(k)
    # one album of the player that holds tracks of more than one folder: wrong when the folders belong to one disc (its
    # stereo and multichannel areas) or carry different album tags; right when two images carry the same tags
    by_id = {}
    for k, v in got.items():
        if v.get("album_id"):
            by_id.setdefault(v["album_id"], set()).add(os.path.dirname(k))
    album_of = {}
    for k, v in want.items():
        album_of.setdefault(os.path.dirname(k), set()).add(v["album"])

    def wrong(dirs):
        full = set().union(*(album_of.get(d, set()) for d in dirs))
        tags = {t[:limit] for t in full}
        if len(tags) == 1 and len(full) > 1:
            return False  # the names differ only in what the player cuts off
        return len({os.path.dirname(d) for d in dirs}) < len(dirs) or len(tags) > 1

    several = [i for i, d in by_id.items() if len(d) > 1]
    merged = None if not by_id else sorted(i for i in several if wrong(by_id[i]))
    albums_share = len({(os.path.dirname(k), v["album"]) for k, v in want.items()})
    albums_player = len(by_id) if by_id else None
    notes = []
    if not checked["art"]:
        notes.append("art not checked: the player does not report it")
    elif want and not any(v["art"] for v in want.values()):
        notes.append("no file has a cover, so covers were not tested")
    notes += [f"{n} files have no {f}, which is not compared" for f, n in empty.items() if n]
    if cut:
        notes.append(f"{cut} very long texts are cut by the player at {limit} characters")
    if merged is not None and len(several) > len(merged):
        notes.append(f"{len(several) - len(merged)} times discs with the same tags are shown as one album")
    if merged is None:
        notes.append("albums not checked: the player gives no album id")
    bad = bool(missing or extra or any(diffs.values()) or merged or not want)
    return {
        "player": player,
        "version": version,
        "release": release,
        "result": "fail" if bad else "pass",
        "tracks_expected": len(want),
        "tracks_shown": len(got),
        "missing": missing,
        "extra": extra,
        "differing": {f: len(v) for f, v in diffs.items()},
        "examples": {f: v[:5] for f, v in diffs.items() if v},
        "albums_on_share": albums_share,
        "albums_in_player": albums_player,
        "merged_albums": merged,
        "notes": notes,
    }


def expect(mount: str, ext: str) -> dict:
    want = player_import.expect(mount, ext)
    for k, v in want.items():
        v["art"] = bool(v["art"]) or folder_art(mount, k)
    return want


# --- the page ------------------------------------------------------------------------------------

HEAD = """[sacdfs](../README.md) › [Documentation](README.md) › Compatibility: what each player shows

# Compatibility: what each player shows

This page is written by the candidate gate's `players` job (`scripts/player_check.py page`); do not edit it by hand. On each release candidate the job imports the CC0 test corpus into each player and compares what the player shows (tracks, titles, artists, albums, art, and stereo and multichannel areas kept apart) with the files' own tags; a field a player cannot show is "not checked" and a player that was not run is "not run", never a pass.

| Player | Version | Release tested | Result | Known issues |
|---|---|---|---|---|
"""

TAIL = """
## See also

- [Clients](clients.md)
- [Test plan](test-plan.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
"""


def row(rec: dict) -> str:
    res = rec["result"]
    if res == "pass":
        issues = "; ".join(rec.get("notes", [])) or "none"
        res = f"pass ({rec['tracks_shown']} of {rec['tracks_expected']} tracks)"
    elif res == "fail":
        d = rec.get("differing", {})
        bits = [f"{rec['tracks_shown']} of {rec['tracks_expected']} tracks"]
        bits += [f"{n} differing {f}" for f, n in d.items() if n]
        if rec.get("merged_albums"):
            bits.append(f"{len(rec['merged_albums'])} albums merged across folders")
        issues = "; ".join(bits + rec.get("notes", []))
    else:
        issues = "; ".join(rec.get("notes", []))
    return f"| {rec['player']} | {rec.get('version') or '-'} | {rec.get('release') or '-'} | {res} | {issues or '-'} |"


def previous_rows(path):
    """The rows of an earlier page, by player: the cells of each."""
    out = {}
    if path and os.path.exists(path):
        for line in Path(path).read_text().splitlines():
            c = [x.strip() for x in line.strip().strip("|").split("|")]
            if line.startswith("|") and len(c) == 5 and c[0] in PLAYERS:
                out[c[0]] = c
    return out


def page(results: list, release: str, previous: str | None = None) -> str:
    have = {r["player"]: r for r in results}
    old = previous_rows(previous)
    lines = []
    for p in PLAYERS:
        if p in have:
            lines.append(row(have[p]))
        elif p in old and old[p][3] != "not run":
            c = old[p]
            issues = re.sub(r"^not run in [^;]*; ", "", c[4])
            lines.append(f"| {p} | {c[1]} | {c[2]} | {c[3]} | not run in {release}; {issues} |")
        else:
            lines.append(
                row(
                    {
                        "player": p,
                        "version": "",
                        "release": release,
                        "result": "not run",
                        "notes": [NOT_RUN.get(p, "not run in this release")],
                    }
                )
            )
    return HEAD + "\n".join(lines) + "\n" + TAIL


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("fetch")
    p.add_argument("player", choices=sorted(DRIVERS))
    p.add_argument("url")
    p = sub.add_parser("compare")
    p.add_argument("mount")
    p.add_argument("got")
    p.add_argument("--player", required=True)
    p.add_argument("--version", default="")
    p.add_argument("--release", default="")
    p.add_argument("--ext", default=".dsf")
    p.add_argument("--out", required=True)
    p = sub.add_parser("page")
    p.add_argument("results")
    p.add_argument("--release", required=True)
    p.add_argument("--previous")
    a = ap.parse_args()
    if a.cmd == "fetch":
        # Jellyfin's start page and /System/Info/Public answer 200 while the rest of its API still answers 503
        wait_ready(a.url + (JELLYFIN_READY if a.player == "jellyfin" else ""))
        json.dump(DRIVERS[a.player](a.url), sys.stdout, indent=1, ensure_ascii=False)
        return 0
    if a.cmd == "page":
        recs = [json.loads(f.read_text()) for f in sorted(Path(a.results).glob("*.result.json"))]
        sys.stdout.write(page(recs, a.release, a.previous))
        return 0
    got = json.loads(Path(a.got).read_text())
    rec = judge(expect(a.mount, a.ext.lower()), got, a.player, a.version, a.release)
    Path(a.out).write_text(json.dumps(rec, indent=1, ensure_ascii=False) + "\n")
    print(
        f"{a.player}: {rec['result']}; tracks {rec['tracks_shown']} of {rec['tracks_expected']}; differing {rec['differing']}; "
        f"merged albums {rec['merged_albums']}; {'; '.join(rec['notes'])}"
    )
    for k in rec["missing"][:10]:
        print(f"  missing: {k}")
    for k in rec["extra"][:10]:
        print(f"  extra: {k}")
    for f, v in rec["examples"].items():
        for k in v:
            print(f"  {f}: {k}")
    return 0 if rec["result"] == "pass" else 1


if __name__ == "__main__":
    sys.exit(main())
