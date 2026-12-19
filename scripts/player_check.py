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
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import player_import

USER, PASSWORD = "gate", "gate-pass-0"
USERS_API = "Users"  # Jellyfin API path segment
MUSIC = "/music/"  # where the containers see the share
ART_NAMES = ("cover", "folder", "front", "albumart")
PLAYERS = ["Jellyfin", "Navidrome", "Lyrion (LMS)", "MPD", "MinimServer", "Windows Explorer", "Plex", "Roon"]
NOT_RUN = {
    "Plex": "needs a plex.tv account; run by hand with the owner's account",
    "Roon": "needs a licence and a NAS install; run by hand",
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


def jellyfin(base):
    auth = 'MediaBrowser Client="gate", Device="gate", DeviceId="gate", Version="1"'
    h = {"X-Emby-Authorization": auth}
    # first-run wizard; refused on a configured server
    attempt(
        f"{base}/Startup/Configuration",
        {"UICulture": "en-US", "MetadataCountryCode": "US", "PreferredMetadataLanguage": "en"},
        h,
    )
    attempt(f"{base}/Startup/User", {"Name": USER, "Password": PASSWORD}, h)
    attempt(f"{base}/Startup/Complete", {}, h, method="POST")
    tok = http(f"{base}/{USERS_API}/AuthenticateByName", {"Username": USER, "Pw": PASSWORD}, h)
    h = {"X-Emby-Authorization": f'{auth}, Token="{tok["AccessToken"]}"'}
    uid = tok["User"]["Id"]
    attempt(
        f"{base}/Library/VirtualFolders?name=Music&collectionType=music&refreshLibrary=true",
        {"LibraryOptions": {"PathInfos": [{"Path": MUSIC.rstrip("/")}], "EnableRealtimeMonitor": False}},
        h,
    )

    def items():
        r = http(f"{base}/Users/{uid}/Items?Recursive=true&IncludeItemTypes=Audio&Fields=Path&Limit=100000", headers=h)
        return r.get("Items", [])

    settle(lambda: len(items()))
    return {
        rel(i["Path"]): {
            "title": i.get("Name", ""),
            "artist": (i.get("Artists") or [""])[0],
            "album": i.get("Album", ""),
            "album_id": i.get("AlbumId"),
            "art": bool(i.get("AlbumPrimaryImageTag") or (i.get("ImageTags") or {}).get("Primary")),
        }
        for i in items()
    }


def lms(base):
    def rpc(*cmd):
        return http(f"{base}/jsonrpc.js", {"id": 1, "method": "slim.request", "params": ["", list(cmd)]})["result"]

    rpc("rescan")
    time.sleep(5)
    while rpc("rescanprogress").get("rescan"):
        time.sleep(5)

    def titles():
        return rpc("titles", 0, 100000, "tags:alKu").get("titles_loop", [])

    settle(lambda: len(titles()))
    return {
        rel(t["url"]): {
            "title": t.get("title", ""),
            "artist": t.get("artist", ""),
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


def judge(want: dict, got: dict, player: str, version: str = "", release: str = "") -> dict:
    """Compare the share's tags (want) with what the player shows (got); returns the result record."""
    diffs = {"title": [], "artist": [], "album": [], "art": []}
    missing = sorted(set(want) - set(got))
    extra = sorted(set(got) - set(want))
    checked = {f: any(got[k].get(f) is not None for k in got) for f in ("art",)}
    for k in sorted(set(want) & set(got)):
        for f in ("title", "artist", "album"):
            if want[k][f] != player_import.nfc(got[k].get(f, "")):
                diffs[f].append(k)
        if checked["art"] and want[k]["art"] != bool(got[k].get("art")):
            diffs["art"].append(k)
    # an album the player holds as one thing but whose tracks sit in more than one folder
    by_id = {}
    for k, v in got.items():
        if v.get("album_id"):
            by_id.setdefault(v["album_id"], set()).add(os.path.dirname(k))
    merged = None if not by_id else sorted(i for i, d in by_id.items() if len(d) > 1)
    albums_share = len({(os.path.dirname(k), v["album"]) for k, v in want.items()})
    albums_player = len(by_id) if by_id else None
    notes = []
    if not checked["art"]:
        notes.append("art not checked: the player does not report it")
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
