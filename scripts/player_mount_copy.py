#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Does a player show the same library from the sacdfs mount as from a plain copy of the same files?

  scripts/player_mount_copy.py SACDFS_BINARY IMAGES_DIR OUTDIR [--spoil title|cover]

Mounts every image of IMAGES_DIR as DSF and WAV, copies all files off the mount, and gives each side to a Jellyfin of its
own (two servers, because one server keeps an embedded cover per album and artist and would show the same one for both).
Then title, artist, album, album artist, track number, length and the cover's bytes of every file must be equal on both
sides, and title, artist and album must be what the file says. The corpus has no covers, so a tags folder gives the discs
one picture each, shared by all files of the disc; each picture is another one, all are of the same length.

--spoil changes one title or one cover in the copy before Jellyfin sees it. The check must then fail; that shows it can.
Exit 0: equal. 1: a difference (listed in OUTDIR/result.json). 2: the check could not be made.
"""

import argparse
import concurrent.futures
import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import traceback
import urllib.error
import zlib
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

import player_check as pc

SIDE = 160  # pixels; stored without compression, about 77 kB a picture


def image_name() -> str:
    """The Jellyfin image players.sh pins."""
    text = (Path(__file__).resolve().parents[1] / ".forgejo" / "gate" / "players.sh").read_text()
    return re.search(r"\[jellyfin\]=(\S+)", text).group(1)


def picture(n: int) -> bytes:
    """PNG number `n`: a colour gradient of its own, always the same number of bytes."""

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    a, b, c = (n * 53) % 256, (n * 97 + 80) % 256, (n * 151 + 160) % 256
    rows = b"".join(b"\0" + b"".join(bytes([(x + a) % 256, (y + b) % 256, c]) for x in range(SIDE)) for y in range(SIDE))
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", SIDE, SIDE, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(rows, 0))
        + chunk(b"IEND", b"")
    )


def run(*cmd, **kw):
    return subprocess.run(cmd, check=True, capture_output=True, text=True, **kw).stdout


def make_tags(binary: str, images: list, tags: Path) -> int:
    """One tags file and one picture per disc; returns the number of discs (copies of one disc share theirs)."""
    keys = {}
    for p in images:
        r = subprocess.run([binary, "tags", "key", str(p)], capture_output=True, text=True, check=False)
        if r.returncode == 0:
            keys.setdefault(r.stdout.split()[0], len(keys))
    for key, n in keys.items():
        (tags / f"cover-{n}.png").write_bytes(picture(n))
        (tags / f"{key}.toml").write_text(f'[album]\nart = "cover-{n}.png"\n')
    return len(keys)


def spoil(what: str, copy: Path) -> str:
    """Changes one title or one cover in the middle of the copy, in place and with the same length."""
    files = sorted(p for p in copy.rglob("*.dsf"))
    for p in files[len(files) // 2 :] + files:
        data = p.read_bytes()
        if what == "cover":
            at = data.find(b"\x89PNG\r\n\x1a\n")
            size = len(picture(0))
            if at < 0:
                continue
            old = data[at : at + size]
            new = next(x for x in (picture(200), picture(201)) if x != old)
            data = data[:at] + new + data[at + size :]
        else:
            title = pc.player_import.read_tags(str(p)).get("title", "")
            at = next((i for i in (data.rfind(title.encode(e)) for e in ("utf-8", "utf-16-le")) if i >= 0), -1)
            if not re.match(r"[A-Za-z]", title) or at < 0:
                continue
            data = data[:at] + (b"X" if data[at : at + 1] != b"X" else b"Y") + data[at + 1 :]
        os.chmod(p, 0o644)
        p.write_bytes(data)
        return str(p.relative_to(copy))
    raise RuntimeError("nothing to spoil")


def look(base: str) -> dict:
    """What a fresh Jellyfin at `base` shows of each file; the cover as the hash of its bytes."""
    pc.wait_ready(base + pc.JELLYFIN_READY)
    h, items = pc.jellyfin_scanned(base)

    def cover(item_id):
        try:
            with pc.urllib.request.urlopen(
                pc.urllib.request.Request(f"{base}/Items/{item_id}/Images/Primary", headers=h), timeout=60
            ) as r:
                return hashlib.sha256(r.read()).hexdigest()[:16]
        except urllib.error.HTTPError as e:
            if e.code == 404:
                return None
            raise

    out = {}
    for i in items:
        out[pc.rel(i["Path"])] = {
            "title": i.get("Name", ""),
            "artist": (i.get("Artists") or [""])[0],
            "album": i.get("Album") or "",
            "album_artist": i.get("AlbumArtist") or "",
            "track": i.get("IndexNumber"),
            "ticks": i.get("RunTimeTicks"),
            "cover": cover(i["Id"]),
        }
    return out


def judge(mount: dict, copy: dict, want: dict, covers: dict) -> dict:
    """The differences between the two sides, and between the mount and what the files say."""
    unequal = {
        k: {f: [mount[k][f], copy[k][f]] for f in mount[k] if mount[k][f] != copy[k][f]}
        for k in sorted(set(mount) & set(copy))
        if mount[k] != copy[k]
    }
    wrong = {}
    for k in sorted(set(want) & set(mount)):
        d = {
            f: [want[k][f], mount[k][f]]
            for f in ("title", "artist", "album")
            if want[k][f] and want[k][f] != pc.player_import.nfc(mount[k][f])
        }
        if covers.get(k) and not mount[k]["cover"]:
            d["cover"] = ["embedded", None]
        if d:
            wrong[k] = d
    # Two discs have two pictures: a cover shown for the wrong disc would be equal on both sides.
    by_picture = {}
    for k, pic in covers.items():
        if pic and k in mount:
            by_picture.setdefault(pic, set()).add(mount[k]["cover"])
    shown = [next(iter(s)) for s in by_picture.values() if len(s) == 1]
    mixed = sum(len(s) > 1 for s in by_picture.values()) + len(shown) - len(set(shown))
    missing = {"mount": sorted(set(want) - set(mount)), "copy": sorted(set(want) - set(copy))}
    good = bool(want) and any(covers.values()) and not (unequal or wrong or mixed or missing["mount"] or missing["copy"])
    return {
        "result": "equal" if good else "DIFFERENT",
        "files": len(want),
        "files_with_a_cover": sum(bool(v) for v in covers.values()),
        "different_covers": len(by_picture),
        "missing": missing,
        "unequal": unequal,
        "not_what_the_file_says": wrong,
        "covers_mixed_up": mixed,
    }


def embedded(mount: str, names) -> dict:
    """The hash of the picture in each file (the PNGs all have one length), None without one."""
    size, out = len(picture(0)), {}
    for k in names:
        data = Path(mount, k).read_bytes()
        at = data.find(b"\x89PNG\r\n\x1a\n")
        out[k] = hashlib.sha256(data[at : at + size]).hexdigest()[:16] if at >= 0 else None
    return out


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("binary")
    ap.add_argument("images")
    ap.add_argument("out")
    ap.add_argument("--spoil", choices=("title", "cover"))
    a = ap.parse_args()
    binary, out = os.path.realpath(a.binary), Path(a.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    images = sorted(Path(a.images).resolve().glob("*.iso"))
    work = Path(tempfile.mkdtemp(prefix="mount-copy-"))
    mnt, copy, tags = work / "mnt", work / "copy", work / "tags"
    names = []
    for d in (mnt, tags):
        d.mkdir()
    try:
        discs = make_tags(binary, images, tags)
        with open(out / "sacdfs.log", "w") as err:
            run_args = [binary, "--index-cache", "off", "--format", "dsf,wav", "--tags", str(tags), a.images, str(mnt)]
            subprocess.run(run_args, check=True, stderr=err)
        for _ in range(100):
            if any(mnt.iterdir()):
                break
            time.sleep(0.2)
        shutil.copytree(mnt, copy)
        run("diff", "-r", str(mnt), str(copy))
        run("chmod", "-R", "u+w", str(copy))
        want = {**pc.expect(str(mnt), ".dsf"), **pc.expect(str(mnt), ".wav")}
        covers = embedded(str(mnt), want)
        print(f"{len(want)} files of {len(images)} images; {discs} discs with a picture of their own", flush=True)
        if a.spoil:
            print(f"spoiled on purpose: the {a.spoil} of {spoil(a.spoil, copy)} in the copy", flush=True)
        urls = []
        for side, d, opt in (("mount", mnt, "ro,rslave"), ("copy", copy, "ro")):
            names.append(f"mount-copy-{side}-{os.getpid()}")
            args = ["podman", "run", "-d", "--name", names[-1], "-p", "127.0.0.1::8096", "--dns", "127.0.0.1"]
            run(*args, "--security-opt", "label=disable", "-v", f"{d}:/music:{opt}", image_name())
            port = run("podman", "port", names[-1], "8096").split("\n")[0].rsplit(":", 1)[1]
            urls.append(f"http://127.0.0.1:{port}")
        with concurrent.futures.ThreadPoolExecutor(2) as pool:
            seen = list(pool.map(look, urls))
        res = judge(seen[0], seen[1], want, covers)
        res.update(image=image_name(), spoiled=a.spoil)
        (out / "result.json").write_text(json.dumps(res, indent=1, ensure_ascii=False) + "\n")
        (out / "seen.json").write_text(json.dumps({"mount": seen[0], "copy": seen[1]}, indent=1, ensure_ascii=False))
        print(
            f"{res['result']}: {res['files']} files, {res['files_with_a_cover']} with a cover, "
            f"{res['different_covers']} different covers; {len(res['unequal'])} unequal, "
            f"{len(res['not_what_the_file_says'])} not what the file says, {res['covers_mixed_up']} covers mixed up, "
            f"missing {len(res['missing']['mount'])} and {len(res['missing']['copy'])}"
        )
        for k, v in list(res["unequal"].items())[:5]:
            print("  unequal:", k[:90], str(v)[:200])
        for k, v in list(res["not_what_the_file_says"].items())[:5]:
            print("  not what the file says:", k[:90], str(v)[:200])
        return 0 if res["result"] == "equal" else 1
    except Exception as e:  # noqa: BLE001 -- whatever it is, it is no verdict: 1 is kept for a real difference
        traceback.print_exc()
        print(f"NOT CHECKED: {e} {getattr(e, 'stderr', '') or ''}"[:1500], file=sys.stderr)
        return 2
    finally:
        for n in names:
            with open(out / f"{n.rsplit('-', 1)[0]}.container.log", "wb") as log:  # not always valid text
                subprocess.run(["podman", "logs", n], stdout=log, stderr=log, check=False)
            subprocess.run(["podman", "rm", "-f", n], capture_output=True, check=False)
        subprocess.run(["fusermount3", "-u", str(mnt)], capture_output=True, check=False)
        if not os.path.ismount(mnt):
            subprocess.run(["chmod", "-R", "u+w", str(work)], capture_output=True, check=False)
            shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
