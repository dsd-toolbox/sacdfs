#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""A DSD64-in, DSD-out converter as a dsd-measure class B device (suites/sacdfs-upsample.toml).

    quality-dsd-input.py CONVERTER IN.wav OUT.dsf [ARGUMENT ...]

dsd-measure feeds a class B device PCM and reads DSD back; it has no device class that is fed
DSD and returns DSD. This wrapper makes the PCM test signal into DSD64 with dsd-measure's own
reference modulator (the one that feeds its class A devices) and then runs

    CONVERTER [ARGUMENT ...] DSD64.dsf OUT.dsf

so the figures include the reference modulator's DSD64 stage: they compare builds on equal
input and are not absolute figures of the DSD64-to-DSD128 or DSD256 step.

It needs the Python that dsd-measure is installed in. Started by another one (a pipx
installation keeps its own), it finds `dsd-measure` on PATH and runs itself again with the
interpreter beside it.
"""
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

DSD64 = 2822400
AGAIN = "SACDFS_QUALITY_DSD_INPUT_AGAIN"


def own_python():
    """Run this script again with the interpreter of the dsd-measure on PATH; exits when there is none."""
    exe = shutil.which("dsd-measure")
    python = Path(exe).resolve().parent / "python" if exe else None
    if os.environ.get(AGAIN) or python is None or not python.exists():
        sys.exit("quality-dsd-input.py: the Python package dsd_measure is not found; install dsd-measure "
                 "(see suites/sacdfs-upsample.toml) and have `dsd-measure` on PATH")
    os.execve(python, [str(python), *sys.argv], dict(os.environ, **{AGAIN: "1"}))


def main():
    if len(sys.argv) < 4:
        sys.exit("usage: quality-dsd-input.py CONVERTER IN.wav OUT.dsf [ARGUMENT ...]")
    try:
        import numpy as np
        from dsd_measure.dsf import write_dsf
        from dsd_measure.encode import encode
        from dsd_measure.wavio import read_wav
    except ImportError:
        own_python()
    converter, src, out, extra = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4:]
    x, fs = read_wav(src)
    bits = np.array([encode(c, fs, DSD64)[0] for c in x])
    with tempfile.TemporaryDirectory(prefix="quality-dsd-input-") as d:
        mid = Path(d) / "dsd64.dsf"
        write_dsf(mid, bits, DSD64)
        r = subprocess.run([converter, *extra, str(mid), out], stdin=subprocess.DEVNULL, check=False)
    sys.exit(r.returncode)


if __name__ == "__main__":
    main()
