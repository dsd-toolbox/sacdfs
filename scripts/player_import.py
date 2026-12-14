#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""A macOS player's library import of a sacdfs share, compared with the files' own tags (#625).

  scripts/player_import.py expect MOUNT [--ext .wav] > EXPECT.json
  scripts/player_import.py music MOUNT [--ext .wav] > GOT.json
  scripts/player_import.py compare EXPECT.json GOT.json
  scripts/player_import.py run MOUNT [--player music] [--ext .wav] [--out DIR]

`expect` reads every file's tags from the mount itself (the server's answer): title, artist,
album, and whether a picture is embedded (ID3v2 in DSF, the `id3 ` chunk of WAV and RF64,
else the LIST INFO chunk, Windows-1252).

`music` imports MOUNT into Music.app, the player that comes with macOS (it imports WAV, not
DSF), through its scripting interface, and prints what its library then holds for the files
under MOUNT. First-run sheets are dismissed through accessibility (AX, by System Events).
Earlier imports of MOUNT are removed from the library first, so a run starts clean. Files are
added in place: the "Copy files to Music Media folder" setting must stay off (it is by
default); a track whose file is not on the mount counts as a failure.

`compare` prints the track count, and every title, artist, album and picture that differs,
and exits 1 if anything differs.

`run` does all three, with the output muted, and writes the JSON files to DIR.

Runs on macOS 15 and later with the Command Line Tools' python3, as the logged-in user of a
VM's desktop session (Music needs a window server). The process that runs it (sshd-keygen-
wrapper or Terminal) needs the Automation permission for Music and System Events and the
Accessibility permission; a VM image grants them once (docs/test-plan.md, macOS players).
Never run it by hand on a machine with speakers on: it mutes the output, but run it in a VM.
"""

import argparse
import json
import os
import struct
import subprocess
import sys
import time
import unicodedata

TEXT = {"TIT2": "title", "TPE1": "artist", "TALB": "album"}
INFO = {b"INAM": "title", b"IART": "artist", b"IPRD": "album"}


def nfc(s: str) -> str:
    return unicodedata.normalize("NFC", s or "").strip()


def text_frame(data: bytes) -> str:
    if not data:
        return ""
    enc, raw = data[0], data[1:]
    if enc == 0:
        s = raw.decode("latin-1")
    elif enc == 1:
        s = raw.decode("utf-16", "replace")
    elif enc == 2:
        s = raw.decode("utf-16-be", "replace")
    else:
        s = raw.decode("utf-8", "replace")
    # Several values are separated by NUL; a player shows the first.
    return s.split("\0")[0]


def id3(block: bytes) -> dict:
    """Title, artist, album and picture from an ID3v2.3 or v2.4 tag."""
    out = {}
    if len(block) < 10 or block[:3] != b"ID3" or block[3] not in (3, 4):
        return out
    major, flags = block[3], block[5]
    size = sum((b & 0x7F) << (7 * (3 - i)) for i, b in enumerate(block[6:10]))
    end = min(10 + size, len(block))
    pos = 10
    if flags & 0x40:  # extended header
        ext = struct.unpack(">I", block[10:14])[0]
        if major == 4:
            ext = sum((b & 0x7F) << (7 * (3 - i)) for i, b in enumerate(block[10:14]))
            pos += ext
        else:
            pos += 4 + ext
    while pos + 10 <= end:
        fid = block[pos : pos + 4]
        if not fid.strip(b"\0"):
            break
        raw = block[pos + 4 : pos + 8]
        if major == 4:
            n = sum((b & 0x7F) << (7 * (3 - i)) for i, b in enumerate(raw))
        else:
            n = struct.unpack(">I", raw)[0]
        data = block[pos + 10 : pos + 10 + n]
        name = fid.decode("latin-1")
        if name in TEXT and TEXT[name] not in out:
            out[TEXT[name]] = text_frame(data)
        elif name == "APIC":
            out["art"] = True
        pos += 10 + n
    return out


def read_tags(path: str) -> dict:
    with open(path, "rb") as f:
        head = f.read(12)
        size = os.fstat(f.fileno()).st_size
        if head[:4] == b"DSD ":
            f.seek(20)
            meta = struct.unpack("<Q", f.read(8))[0]
            if 0 < meta < size:
                f.seek(meta)
                return id3(f.read(size - meta))
            return {}
        if head[:4] not in (b"RIFF", b"RF64") or head[8:12] != b"WAVE":
            return {}
        tags, info, ds64_data, off = {}, {}, None, 12
        while off + 8 <= size:
            f.seek(off)
            cid, n = struct.unpack("<4sI", f.read(8))
            if cid == b"ds64":
                ds64_data = struct.unpack("<Q", f.read(16)[8:16])[0]
                f.seek(off + 8)
            if cid == b"data":
                if n == 0xFFFFFFFF and ds64_data is not None:
                    n = ds64_data
            elif cid in (b"id3 ", b"ID3 "):
                tags = id3(f.read(n))
            elif cid == b"LIST":
                body = f.read(n)
                if body[:4] == b"INFO":
                    p = 4
                    while p + 8 <= len(body):
                        sid, sn = struct.unpack("<4sI", body[p : p + 8])
                        if sid in INFO:
                            info[INFO[sid]] = body[p + 8 : p + 8 + sn].split(b"\0")[0].decode("cp1252", "replace")
                        p += 8 + sn + (sn & 1)
            off += 8 + n + (n & 1)
        return {**info, **tags}


def files(mount: str, ext: str) -> list:
    out = []
    for d, dirs, names in os.walk(mount):
        dirs.sort()
        for name in sorted(names):
            if name.lower().endswith(ext) and not name.startswith("._"):
                out.append(os.path.join(d, name))
    return out


def key(mount: str, path: str) -> str:
    return nfc(os.path.relpath(path, mount))


def expect(mount: str, ext: str) -> dict:
    out = {}
    for p in files(mount, ext):
        t = read_tags(p)
        out[key(mount, p)] = {
            "title": nfc(t.get("title", "")),
            "artist": nfc(t.get("artist", "")),
            "album": nfc(t.get("album", "")),
            "art": bool(t.get("art")),
        }
    return out


def osascript(lang: str, script: str, *args: str, timeout: int = 3600) -> str:
    r = subprocess.run(
        ["osascript", "-l", lang, "-", *args],
        check=False,
        input=script,
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    if r.returncode != 0:
        raise RuntimeError(f"osascript failed: {r.stderr.strip()}")
    return r.stdout


# Clicks away Music's first-run sheets (welcome, agreement, "what's new") by AX.
DISMISS = """
tell application "Music" to activate
delay 3
tell application "System Events"
    tell process "Music"
        repeat 5 times
            set clicked to false
            repeat with w in windows
                repeat with s in (sheets of w) & {w}
                    repeat with b in buttons of s
                        if name of b is in {"Continue", "Agree", "Not Now", "OK", "Get Started"} then
                            click b
                            set clicked to true
                            delay 1
                        end if
                    end repeat
                end repeat
            end repeat
            if not clicked then exit repeat
        end repeat
    end tell
end tell
"""

# The library's file tracks under argv[0] (as JSON), and with argv[1] == "delete", removes them.
DUMP = """
function run(argv) {
    const prefix = argv[0], del = argv[1] === "delete";
    const Music = Application("Music");
    const lib = Music.libraryPlaylists[0];
    const tracks = lib.fileTracks;
    const n = tracks.length;
    if (n === 0) return "[]";
    const loc = tracks.location(), name = tracks.name(), artist = tracks.artist(), album = tracks.album();
    const out = [];
    for (let i = n - 1; i >= 0; i--) {
        const p = loc[i] ? loc[i].toString() : "";
        if (!p.normalize("NFC").startsWith(prefix.normalize("NFC") + "/")) continue;
        if (del) { Music.delete(tracks[i]); continue; }
        out.push({path: p, title: name[i], artist: artist[i], album: album[i], art: tracks[i].artworks.length});
    }
    return JSON.stringify(out);
}
"""

ADD = """
on run argv
    with timeout of 3600 seconds
        tell application "Music" to add (POSIX file (item 1 of argv)) to library playlist 1
    end timeout
end run
"""


def desktop_session(console: str = "/dev/console") -> str:
    """Empty if this user owns the desktop session, else why Music cannot start here."""
    try:
        owner = os.stat(console).st_uid
    except OSError as e:
        return f"no console ({e})"
    if owner == os.getuid():
        return ""
    who = "nobody is logged in" if owner == 0 else f"another user (uid {owner}) is logged in"
    return (
        f"no desktop session for uid {os.getuid()}: {who} at the console, so Music cannot start "
        "(osascript error -10810); the VM needs automatic login to the desktop (docs/test-plan.md, macOS players)"
    )


def music(mount: str, ext: str) -> dict:
    mount = os.path.realpath(mount)
    why = desktop_session()
    if why:
        raise SystemExit(f"player_import: {why}")
    osascript("AppleScript", DISMISS)
    osascript("JavaScript", DUMP, mount, "delete")
    t0 = time.monotonic()
    osascript("AppleScript", ADD, mount)
    # Music reads tags and pictures after `add` returns: wait until nothing changes for 15 s.
    last, same_since = None, time.monotonic()
    while True:
        got = json.loads(osascript("JavaScript", DUMP, mount))
        if got != last:
            last, same_since = got, time.monotonic()
        elif time.monotonic() - same_since >= 15:
            break
        if time.monotonic() - t0 > 3600:
            break
        time.sleep(3)
    out = {}
    for t in last or []:
        k = key(mount, t["path"])
        if not k.lower().endswith(ext):
            continue
        out[k] = {
            "title": nfc(t["title"]),
            "artist": nfc(t["artist"]),
            "album": nfc(t["album"]),
            "art": t["art"] > 0,
        }
    print(f"import: {len(out)} tracks, {time.monotonic() - t0:.0f} s", file=sys.stderr)
    return out


PLAYERS = {"music": music}


def compare(want: dict, got: dict) -> int:
    bad = 0
    print(f"tracks: {len(got)} imported of {len(want)} on the share")
    for k in sorted(set(want) - set(got)):
        print(f"  missing: {k}")
        bad += 1
    for k in sorted(set(got) - set(want)):
        print(f"  extra: {k}")
        bad += 1
    diffs = {"title": 0, "artist": 0, "album": 0, "art": 0}
    for k in sorted(set(want) & set(got)):
        for field in diffs:
            if want[k][field] != got[k][field]:
                diffs[field] += 1
                print(f"  {field}: {k}: player {got[k][field]!r}, share {want[k][field]!r}")
    print(", ".join(f"{f}s differing: {n}" for f, n in diffs.items()))
    with_art = sum(1 for v in want.values() if v["art"])
    print(f"pictures: {sum(1 for v in got.values() if v['art'])} shown, {with_art} embedded on the share")
    return 1 if bad or any(diffs.values()) else 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("expect", "music", "run"):
        p = sub.add_parser(name)
        p.add_argument("mount")
        p.add_argument("--ext", default=".wav")
        if name == "run":
            p.add_argument("--player", default="music", choices=sorted(PLAYERS))
            p.add_argument("--out", default=".")
    p = sub.add_parser("compare")
    p.add_argument("expect")
    p.add_argument("got")
    a = ap.parse_args()
    if a.cmd == "expect":
        json.dump(expect(a.mount, a.ext.lower()), sys.stdout, indent=1, ensure_ascii=False)
        return 0
    if a.cmd == "music":
        json.dump(music(a.mount, a.ext.lower()), sys.stdout, indent=1, ensure_ascii=False)
        return 0
    if a.cmd == "compare":
        with open(a.expect) as f, open(a.got) as g:
            return compare(json.load(f), json.load(g))
    subprocess.run(["osascript", "-e", "set volume with output muted"], check=False)
    want = expect(a.mount, a.ext.lower())
    got = PLAYERS[a.player](a.mount, a.ext.lower())
    os.makedirs(a.out, exist_ok=True)
    for name, data in (("expect", want), (a.player, got)):
        with open(os.path.join(a.out, f"{name}.json"), "w") as f:
            json.dump(data, f, indent=1, ensure_ascii=False)
    return compare(want, got)


if __name__ == "__main__":
    sys.exit(main())
