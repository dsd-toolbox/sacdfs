#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Speed of the upsampled view's conversion without a mount (#527): a stereo DSD64 DSF is made by looping the
audio of a corpus image's first track until it lasts SECONDS, then the engine's file conversion (the
`dsf_upsample` example, the view's own options) runs on it and the time is taken. Real time is the input's length.
The mount's own cost is not in the figure; `upsample_speed.py` has it where a mount is allowed.
  scripts/upsample_engine_speed.py DSF_UPSAMPLE_BINARY RATE SECONDS [PASSES [CPUS [DSF]]]
DSF is a stereo DSD64 DSF file (a track read through a mount of a corpus image).
CPUS is a taskset list (0 for one core); empty means all."""
import statistics
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

BLOCK = 4096


def looped(src: Path, seconds: float, dst: Path) -> float:
    d = src.read_bytes()
    assert d[:4] == b"DSD ", "not a DSF file"
    fmt = 28
    chans, = struct.unpack_from("<I", d, fmt + 24)
    rate, = struct.unpack_from("<I", d, fmt + 28)
    assert chans == 2 and rate == 2_822_400, "need stereo DSD64"
    data = d.index(b"data", fmt) + 12
    payload = d[data:]
    unit = BLOCK * chans
    payload = payload[: len(payload) // unit * unit]
    one = len(payload) // chans * 8 / rate
    reps = max(1, round(seconds / one))
    body = payload * reps
    samples = len(body) // chans * 8
    h = bytearray(d[:data])
    struct.pack_into("<Q", h, fmt + 36, samples)
    struct.pack_into("<Q", h, 12, len(h) + len(body))
    data_off = data - 12
    struct.pack_into("<Q", h, data_off + 4, 12 + len(body))
    struct.pack_into("<Q", h, 20, 0)
    dst.write_bytes(bytes(h) + body)
    return samples / rate


def main() -> None:
    if len(sys.argv) < 5:
        sys.exit(__doc__)
    binary, rate, seconds = sys.argv[1], sys.argv[2], float(sys.argv[3])
    passes = int(sys.argv[4]) if len(sys.argv) > 4 else 2
    cpus = sys.argv[5] if len(sys.argv) > 5 else ""
    src = Path(sys.argv[6])
    pin = ["taskset", "-c", cpus] if cpus else []
    with tempfile.TemporaryDirectory() as tmp:
        inp, out = Path(tmp, "in.dsf"), Path(tmp, "out.dsf")
        audio = looped(src, seconds, inp)
        times = []
        for i in range(passes):
            t0 = time.perf_counter()
            subprocess.run([*pin, binary, "--rate", rate, str(inp), str(out)], check=True)
            times.append(time.perf_counter() - t0)
            print(f"pass {i + 1}: {audio:.1f} s of audio in {times[-1]:.1f} s = {audio / times[-1]:.2f} x real time", flush=True)
            out.unlink()
        print(f"| DSD{rate} | {cpus or 'all'} | {audio / statistics.median(times):.2f} | {audio:.0f} |")


if __name__ == "__main__":
    main()
