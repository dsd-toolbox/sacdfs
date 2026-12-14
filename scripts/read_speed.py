#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Read speed through the mount (#528): how fast a whole area is read as DSF (and WAV), in MB/s and times real time.
Per workload and format: PASSES fresh mounts (--index-cache off), each read once cold (a new mount: sacdfs's frame
cache is empty) and once more warm (the same mount, the frames cached); the median of the passes is printed.
  scripts/read_speed.py SACDFS_BINARY [PASSES]      run in the source tree, on a quiet host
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
    binary = sys.argv[1]
    passes = int(sys.argv[2]) if len(sys.argv) > 2 else 5
    print(f"host: {os.cpu_count()} threads; binary: {binary}; passes: {passes}")
    print("| Disc | Format | Cache | MB/s | x real time | MB read | s |\n|---|---|---|---|---|---|---|")
    for name, stem, areas in WORKLOADS:
        for fmt in ("dsf", "wav"):
            runs = [one(binary, IMAGES / f"{stem}.iso", areas, fmt) for _ in range(passes)]
            for i, cache in enumerate(("cold", "warm")):
                t = statistics.median(r[i][0] for r in runs)
                n = runs[0][i][1]
                audio = runs[0][i][2]
                print(f"| {name} | {fmt.upper()} | {cache} | {n / t / 1e6:.0f} | {audio / t:.0f} | {n / 1e6:.0f} | {t:.2f} |", flush=True)


if __name__ == "__main__":
    main()
