#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Speed of the upsampled view through the mount (#527): how fast a stereo area is read as DSD128, DSD256 or DSD512,
in times real time. Each pass is a fresh mount with an empty upsample cache, and the area's files are read in
order, so the figure includes the conversion. The median of the passes is printed.
  scripts/upsample_speed.py SACDFS_BINARY RATE [PASSES [CPUS [IMAGE_STEM]]]
RATE is 128, 256 or 512. CPUS is a taskset list (for example 0 for one core, or 0-1), which holds the mount
(and so the conversion) to those CPUs; empty means all. Run on a quiet host. Real time is the DSF header's
sample count over its rate."""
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


def seconds_of_audio(path: str) -> float:
    with open(path, "rb") as f:
        h = f.read(80)
    rate, = struct.unpack_from("<I", h, 56)
    samples, = struct.unpack_from("<Q", h, 64)
    return samples / rate


def one(binary: str, rate: str, image: Path, cpus: str) -> tuple[float, float]:
    pin = ["taskset", "-c", cpus] if cpus else []
    with tempfile.TemporaryDirectory() as mp, tempfile.TemporaryDirectory() as cache:
        cmd = [*pin, binary, "--index-cache", "off", "--upsample", f"dsd{rate}", "--upsample-cache", cache, str(image), mp]
        log = Path(mp + ".stderr")
        with open(log, "wb") as err:
            r = subprocess.run(cmd, stderr=err, check=False)
        if r.returncode:
            sys.exit(f"mount failed, exit {r.returncode}: {log.read_text(errors='replace')[-2000:]!r}")
        try:
            folder = os.path.join(mp, image.stem, f"Stereo [DSD{rate}]")
            files = [os.path.join(folder, n) for n in sorted(os.listdir(folder)) if n.endswith(".dsf")]
            if not files:
                sys.exit(f"no DSF files in {folder}")
            audio = sum(seconds_of_audio(p) for p in files)
            start = time.perf_counter()
            for p in files:
                with open(p, "rb", buffering=0) as f:
                    while f.read(1 << 20):
                        pass
            return time.perf_counter() - start, audio
        finally:
            subprocess.run(["fusermount3", "-u", mp], check=False)
            time.sleep(0.2)
            log.unlink(missing_ok=True)


def main() -> None:
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    binary, rate = sys.argv[1], sys.argv[2]
    passes = int(sys.argv[3]) if len(sys.argv) > 3 else 3
    cpus = sys.argv[4] if len(sys.argv) > 4 else ""
    stem = sys.argv[5] if len(sys.argv) > 5 else "dsd-stereo-mch-2048"
    if rate not in ("128", "256", "512"):
        sys.exit("RATE is 128, 256 or 512")
    print(f"host: {os.cpu_count()} threads; binary: {binary}; DSD{rate}; cpus: {cpus or 'all'}; passes: {passes}")
    runs = [one(binary, rate, IMAGES / f"{stem}.iso", cpus) for _ in range(passes)]
    for i, (t, a) in enumerate(runs):
        print(f"pass {i + 1}: {a:.1f} s of audio in {t:.1f} s = {a / t:.2f} x real time", flush=True)
    t = statistics.median(r[0] for r in runs)
    print(f"| DSD{rate} | {cpus or 'all'} | {runs[0][1] / t:.2f} | {runs[0][1]:.0f} | {t:.1f} |")


if __name__ == "__main__":
    main()
