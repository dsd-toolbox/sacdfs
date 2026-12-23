#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Resident memory of a mount for discs that embed a cover picture (#935, step 1 of #798).

  cargo build --release --bin sacdfs
  python3 -I scripts/cover-memory.py --sacdfs target/release/sacdfs [--links 300] [--art-kib 900]

It builds a library of links to the corpus images (`--links` of them, two to a folder), and
mounts it three times with `--tags`, each time on a fresh tags directory with a file per disc:

  none   no tags file for any disc (the baseline: nothing is embedded);
  text   a tags file per disc that sets a genre, without a picture (the cost of the tags layer);
  art    the same files, and each names a picture of `--art-kib` KiB (a PNG of random pixels).

After each mount is up it lists every folder, `stat`s every file and reads the first bytes of
each, as a library scan does, then prints the main process's resident (`VmRSS`), anonymous
(`Anonymous` of `smaps_rollup`) and peak (`VmHWM`) memory, and the files it saw. The picture's
share is `art - text`; `copies` is what the per-file copies come to: two for a DSF file (its
tag, and the one in scarletbook's layout) and one for a WAV file. Run it again after the sharing
change (#798) with the same arguments and compare the `art - text` line. Each mode's `sha256`
(names, sizes and the first 64 KiB of each file) must be the same before and after; the modes
differ from each other, since a tag changes a file's size. The tag is at the end of a file, so
the hash does not cover the picture's own bytes: compare whole files for that.

The memory is not limited here (no cgroup): a limit would drop images and hide the copies.
Needs `/dev/fuse` and `fusermount3`. Exit status 0 when the three runs were measured.
"""

import argparse
import hashlib
import os
import random
import struct
import subprocess
import sys
import tempfile
import time
import zlib
from pathlib import Path

IMAGES = ["dsd-stereo-mch-2048", "dst-features-2ch-6ch", "album-set-disc-2-of-3"]
HEAD = 64 << 10  # bytes read from the start of each file


def png(size):
    """A grayscale PNG of about `size` bytes: random pixels, stored uncompressed."""
    rnd = random.Random(935)
    w = 1000
    h = max(1, (size - 200) // (w + 1))
    raw = b"".join(b"\0" + rnd.randbytes(w) for _ in range(h))

    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 0, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 0))
        + chunk(b"IEND", b"")
    )


def library(root, corpus, links):
    for i in range(links):
        folder = root / f"A{i // 2:03}"
        folder.mkdir(exist_ok=True)
        (folder / f"D{i:04}.iso").symlink_to(corpus / "images" / f"{IMAGES[i % len(IMAGES)]}.iso")


def keys(sacdfs, tags, corpus):
    out = {}
    for name in IMAGES:
        r = subprocess.run(
            [sacdfs, "tags", "key", "--tags", str(tags), str(corpus / "images" / f"{name}.iso")],
            check=True,
            capture_output=True,
            text=True,
        )
        out[name] = r.stdout.split()[0]
    return out


def status(pid):
    st = {}
    for line in Path(f"/proc/{pid}/status").read_text().splitlines():
        k, _, v = line.partition(":")
        st[k] = v.split()[0] if v.split() else ""
    anon = 0
    for line in Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines():
        if line.startswith("Anonymous:"):
            anon = int(line.split()[1])
    return int(st["VmRSS"]), anon, int(st["VmHWM"])


def scan(mp):
    """Lists and reads the tree as a scanner does; a hash of what it saw, the file count, and the
    copies of a tag held for them (two for a DSF file, one for a WAV file)."""
    h = hashlib.sha256()
    files = copies = 0
    for d, dirs, names in os.walk(mp):
        dirs.sort()
        for n in sorted(names):
            p = os.path.join(d, n)
            with open(p, "rb") as f:
                data = f.read(HEAD)
            h.update(f"{os.path.relpath(p, mp)} {os.stat(p).st_size}\n".encode())
            h.update(data)
            files += 1
            copies += {".dsf": 2, ".wav": 1}.get(os.path.splitext(n)[1], 0)
    return h.hexdigest(), files, copies


def run(mode, args, corpus, work, art):
    src = work / mode / "lib"
    tags = work / mode / "tags"
    mp = work / mode / "mp"
    for d in (src, tags, mp, work / mode / "cache"):
        d.mkdir(parents=True)
    library(src, corpus, args.links)
    env = dict(os.environ, XDG_CACHE_HOME=str(work / mode / "cache"))
    if mode != "none":
        (tags / "cover.png").write_bytes(art)
        for key in keys(args.sacdfs, tags, corpus).values():
            body = '[album]\ngenre = "Jazz"\n' + ('art = "cover.png"\n' if mode == "art" else "")
            (tags / f"{key}.toml").write_text(body)
    child = subprocess.Popen([args.sacdfs, "-f", "--tags", str(tags), str(src), str(mp)], env=env)
    try:
        t0 = time.time()
        while not (mp / "A000").exists():
            if time.time() - t0 > 60 or child.poll() is not None:
                raise SystemExit(f"{mode}: no mount")
            time.sleep(0.1)
        digest, files, copies = scan(mp)
        time.sleep(3)  # the memory watch and the heap trim run on a timer
        rss, anon, hwm = status(child.pid)
    finally:
        subprocess.run(["fusermount3", "-u", "-z", str(mp)], check=False)
        child.wait(timeout=30)
    return {
        "mode": mode,
        "rss": rss,
        "anon": anon,
        "hwm": hwm,
        "files": files,
        "copies": copies,
        "sha256": digest,
    }


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--sacdfs", required=True)
    ap.add_argument("--links", type=int, default=300, help="images in the library")
    ap.add_argument("--art-kib", type=int, default=900, help="picture size, at most 960")
    ap.add_argument("--corpus", type=Path, default=Path(__file__).resolve().parent.parent / "tests/corpus")
    args = ap.parse_args()
    art = png(args.art_kib << 10)
    with tempfile.TemporaryDirectory(prefix="cover-memory-") as w:
        rows = {m: run(m, args, args.corpus, Path(w), art) for m in ("none", "text", "art")}
    print(f"picture {len(art) >> 10} KiB, {args.links} images")
    print(f"{'mode':5} {'files':>6} {'rss KiB':>9} {'anon KiB':>9} {'peak KiB':>9}  sha256")
    for r in rows.values():
        print(f"{r['mode']:5} {r['files']:6} {r['rss']:9} {r['anon']:9} {r['hwm']:9}  {r['sha256'][:16]}")
    a, t = rows["art"], rows["text"]
    copies = (len(art) * a["copies"]) >> 10
    print(
        f"art - text: rss {a['rss'] - t['rss']} KiB, anon {a['anon'] - t['anon']} KiB, "
        f"peak {a['hwm'] - t['hwm']} KiB; {a['copies']} copies: {copies} KiB"
    )
    print(f"text - none: rss {t['rss'] - rows['none']['rss']} KiB, anon {t['anon'] - rows['none']['anon']} KiB")
    return 0


if __name__ == "__main__":
    sys.exit(main())
