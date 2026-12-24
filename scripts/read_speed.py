#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Read speed through the mount (#528): how fast a whole area is read as DSF (and WAV), in MB/s and times real time.
Per workload and format: PASSES fresh mounts (--index-cache off), each read once cold (a new mount: sacdfs's frame
cache is empty) and once more warm (the same mount, the frames cached); the median of the passes is printed.
  scripts/read_speed.py SACDFS_BINARY [PASSES] [NAME=AREA:IMAGE ...]      run in the source tree, on a quiet host
Without images the corpus is read, whose areas are far too short for a figure to publish. With them each NAME is a row of
the table ("DST stereo=Stereo:/tmp/a.iso"); the image's own name is never printed. Put the images on a local disk first.
Two binaries, separated by a comma, take turns, the first one swapped every pass; the last column is B's speed over A's.
Real time is taken from the files themselves (DSF header: sample count / rate; WAV header: bytes / byte rate)."""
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
        sys.exit("not NAME=Stereo:IMAGE or NAME=Multichannel:IMAGE, or no such image: " + repr(arg))
    return name, Path(image), [area]


def one(binary: str, image: Path, areas: list[str], fmt: str) -> list[tuple[float, int, float]]:
    with tempfile.TemporaryDirectory() as mp:
        log = Path(mp + ".stderr")
        with open(log, "wb") as err:
            r = subprocess.run([binary, "--index-cache", "off", "--format", fmt, str(image), mp], stderr=err, check=False)
        if r.returncode:
            sys.exit(f"mount failed, exit {r.returncode}: {log.read_text(errors='replace')[-2000:]!r}")
        try:
            files = [os.path.join(mp, image.stem, a, n) for a in areas for n in sorted(os.listdir(os.path.join(mp, image.stem, a)))]
            audio = sum(seconds_of_audio(p, fmt) for p in files)
            return [(*read_all(files), audio) for _ in range(2)]  # cold, then warm
        finally:
            subprocess.run(["fusermount3", "-u", mp], check=False)
            time.sleep(0.2)
            log.unlink(missing_ok=True)


def main() -> None:
    binaries = sys.argv[1].split(",")
    if len(binaries) > 2:
        sys.exit("one binary, or two separated by a comma")
    passes = int(sys.argv[2]) if len(sys.argv) > 2 else 5
    loads = [workload(a) for a in sys.argv[3:]] or [(n, IMAGES / f"{s}.iso", a) for n, s, a in WORKLOADS]
    print(f"host: {os.cpu_count()} threads; passes: {passes}")
    for label, b in zip("AB", binaries, strict=False):
        print(f"{label}: {b}")
    print("| Disc | Format | Cache | Build | MB/s | x real time | MB read | s | B/A |")
    print("|---|---|---|---|---|---|---|---|---|")
    for name, image, areas in loads:
        for fmt in ("dsf", "wav"):
            runs: dict[str, list[list[tuple[float, int, float]]]] = {b: [] for b in binaries}
            for n in range(passes):
                for b in binaries if n % 2 == 0 else binaries[::-1]:
                    runs[b].append(one(b, image, areas, fmt))
            for i, cache in enumerate(("cold", "warm")):
                first = statistics.median(r[i][0] for r in runs[binaries[0]])
                for label, b in zip("AB", binaries, strict=False):
                    t = statistics.median(r[i][0] for r in runs[b])
                    size, audio = runs[b][0][i][1:]
                    ratio = f"{first / t:.3f}" if label == "B" else ""
                    print(
                        f"| {name} | {fmt.upper()} | {cache} | {label} | {size / t / 1e6:.0f} | {audio / t:.0f} | {size / 1e6:.0f} | {t:.2f} | {ratio} |",
                        flush=True,
                    )


if __name__ == "__main__":
    main()
