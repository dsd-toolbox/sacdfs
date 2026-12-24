#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Read speed through the mount (#528): how fast a whole area is read as DSF (and WAV), in MB/s and times real time.
Per workload and format: PASSES fresh mounts (--index-cache off), each read once cold (a new mount: sacdfs's frame
cache is empty) and once more warm (the same mount, the frames cached); the median of the passes is printed, with the
slowest and the fastest.
  scripts/read_speed.py SACDFS_BINARY[,SACDFS_BINARY] [PASSES] [NAME=AREA:IMAGE ...] [--cold-only]
Run it in the source tree, on a quiet host. Without images the corpus is read, whose areas are far too short for a figure
to publish. With them each NAME is a row of the table ("DST stereo=Stereo:/tmp/a.iso"); the image's own name is never
printed. Put the images on a local disk first. --cold-only leaves the second read out: a disc is far larger than the cache.
--where TEXT says where the images lie (in memory, on a disk), in the table and in the last lines.
Two binaries A,B take turns, the first one swapped every pass, and each case ends with one line about B against A, from
the median of the passes' ratios: the same (within 1 %), faster or slower (all passes agree on the side), or not settled (more
than 1 %, but the passes disagree: more passes or another method are needed). Fewer than three passes are not judged.
Real time is taken from the files themselves (DSF header: sample count / rate; WAV header: bytes / byte rate)."""
import argparse
import os
import statistics
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
IMAGES = ROOT / "tests" / "corpus" / "images"
WORKLOADS = [  # name, image, areas
    ("plain DSD stereo", "dsd-stereo-mch-2048", ["Stereo"]),
    ("DST stereo", "dst-features-2ch-6ch", ["Stereo"]),
    ("DST 6-channel", "dst-features-2ch-6ch", ["Multichannel"]),
]


def seconds_of_audio(path: str, fmt: str) -> float:
    with open(path, "rb") as f:
        h = f.read(80)
    if fmt == "dsf":
        rate, = struct.unpack_from("<I", h, 56)
        samples, = struct.unpack_from("<Q", h, 64)
        return samples / rate
    byte_rate, = struct.unpack_from("<I", h, 28)
    return (os.path.getsize(path) - 44) / byte_rate


def read_all(files: list[str]) -> tuple[float, int]:
    start = time.perf_counter()
    total = 0
    for p in files:
        with open(p, "rb", buffering=0) as f:
            while b := f.read(1 << 20):
                total += len(b)
    return time.perf_counter() - start, total


def workload(arg: str) -> tuple[str, Path, list[str]]:
    name, sep, rest = arg.partition("=")
    area, sep2, image = rest.partition(":")
    if not (sep and sep2 and area in ("Stereo", "Multichannel") and Path(image).is_file()):
        raise argparse.ArgumentTypeError("not NAME=Stereo:IMAGE or NAME=Multichannel:IMAGE, or no such image: " + repr(arg))
    return name, Path(image), [area]


def one(binary: str, image: Path, areas: list[str], fmt: str, reads: int = 2) -> list[tuple[float, int, float]]:
    with tempfile.TemporaryDirectory() as mp:
        log = Path(mp + ".stderr")
        with open(log, "wb") as err:
            r = subprocess.run([binary, "--index-cache", "off", "--format", fmt, str(image), mp], stderr=err, check=False)
        if r.returncode:
            sys.exit(f"mount failed, exit {r.returncode}: {log.read_text(errors='replace')[-2000:]!r}")
        try:
            files = [os.path.join(mp, image.stem, a, n) for a in areas for n in sorted(os.listdir(os.path.join(mp, image.stem, a)))]
            audio = sum(seconds_of_audio(p, fmt) for p in files)
            return [(*read_all(files), audio) for _ in range(reads)]  # cold, then warm
        finally:
            subprocess.run(["fusermount3", "-u", mp], check=False)
            time.sleep(0.2)
            log.unlink(missing_ok=True)


def verdict(ratios: list[float]) -> str:
    """B against A, from the speed ratios of the passes."""
    m = statistics.median(ratios)
    side = sum((r > 1) == (m > 1) for r in ratios)
    span = f"passes {min(ratios) - 1:+.1%} to {max(ratios) - 1:+.1%}, {side} of {len(ratios)} on the median's side"
    if len(ratios) < 3:
        return f"NOT JUDGED: fewer than 3 passes ({span})"
    if abs(m - 1) < 0.01:
        return f"THE SAME within 1 % ({m - 1:+.1%}, {span})"
    if side < len(ratios):
        return f"NOT SETTLED: {m - 1:+.1%}, but the passes disagree ({span})"
    return f"{'FASTER' if m > 1 else 'SLOWER'} by {abs(m - 1):.1%} ({span})"


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("binaries")
    ap.add_argument("passes", nargs="?", type=int, default=5)
    ap.add_argument("loads", nargs="*", type=workload)
    ap.add_argument("--cold-only", action="store_true")
    ap.add_argument("--where", default="", help="where the images lie; said beside every speed")
    a = ap.parse_args()
    binaries, passes = a.binaries.split(","), a.passes
    if len(binaries) > 2:
        sys.exit("one binary, or two separated by a comma")
    loads = a.loads or [(n, IMAGES / f"{s}.iso", areas) for n, s, areas in WORKLOADS]
    caches = ("cold",) if a.cold_only else ("cold", "warm")
    print(f"host: {len(os.sched_getaffinity(0))} of {os.cpu_count()} threads used; passes: {passes}")
    for label, b in zip("AB", binaries, strict=False):
        print(f"{label}: {b}")
    where = f", {a.where}" if a.where else ""
    print(f"| Disc | Format | Cache | Build | MB/s{where} | slowest to fastest | x real time | MB read | s |")
    print("|---|---|---|---|---|---|---|---|---|")
    lines = []
    for name, image, areas in loads:
        for fmt in ("dsf", "wav"):
            runs: dict[str, list[list[tuple[float, int, float]]]] = {b: [] for b in binaries}
            for n in range(passes):
                for b in binaries if n % 2 == 0 else binaries[::-1]:
                    runs[b].append(one(b, image, areas, fmt, len(caches)))
            for i, cache in enumerate(caches):
                for label, b in zip("AB", binaries, strict=False):
                    times = [r[i][0] for r in runs[b]]
                    t = statistics.median(times)
                    size, audio = runs[b][0][i][1:]
                    speeds = f"{size / max(times) / 1e6:.0f} to {size / min(times) / 1e6:.0f}"
                    print(
                        f"| {name} | {fmt.upper()} | {cache} | {label} | {size / t / 1e6:.0f} | {speeds} | {audio / t:.0f} "
                        f"| {size / 1e6:.0f} | {t:.2f} |",
                        flush=True,
                    )
                if len(binaries) == 2:
                    x, y = (runs[b] for b in binaries)
                    ratios = [p[i][0] / q[i][0] for p, q in zip(x, y, strict=True)]
                    lines.append(f"{name}, {fmt.upper()}, {cache}{where}: B is {verdict(ratios)}")
    print("\n".join(["", *lines]) if lines else "")


if __name__ == "__main__":
    main()
