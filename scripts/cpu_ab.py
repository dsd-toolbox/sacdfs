#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""CPU cost of two builds for the same reads (#493): how much CPU time the mount spends, not only how long
the reads take. Idle decoder threads that spin show up as CPU time with no change in wall time.

    cpu_ab.py BASE_BINARY HEAD_BINARY [ROUNDS]      (run in the source tree; ROUNDS default 7)

For each format (dsf, wav) and each CPU set (all CPUs; on a hybrid Intel CPU also the P-cores and the E-cores
alone, from /sys/devices/cpu_core and cpu_atom), the builds take turns, the first one swapped every round.
One measurement mounts tests/corpus/images/dst-features-2ch-6ch.iso in the foreground (a child of this
script, so its rusage is exact), reads the 6-channel DST area PASSES times through fresh mounts, and adds up
wall seconds, user + system CPU seconds and context switches. When `perf stat` works here, instructions
retired in user space are counted too. Printed: the CPU model, then per case the medians and head / base.
"""

import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
IMAGE = ROOT / "tests" / "corpus" / "images" / "dst-features-2ch-6ch.iso"
AREA = "Multichannel"
PASSES = 20


def cpu_sets() -> list[tuple[str, str]]:
    sets = [("all", "")]
    for name, node in (("P-cores", "cpu_core"), ("E-cores", "cpu_atom")):
        p = Path("/sys/devices") / node / "cpus"
        if p.exists() and p.read_text().strip():
            sets.append((name, p.read_text().strip()))
    return sets


def perf_works() -> bool:
    if not shutil.which("perf"):
        return False
    r = subprocess.run(
        ["perf", "stat", "-x,", "-e", "instructions:u", "true"], capture_output=True, text=True, check=False
    )
    return r.returncode == 0 and "not supported" not in r.stderr and "<not counted>" not in r.stderr


def one_mount(binary: str, fmt: str, cpus: str, perf: bool, tmp: str) -> tuple[float, float, int, int, float]:
    mnt = os.path.join(tmp, "m")
    os.makedirs(mnt, exist_ok=True)
    pfile = os.path.join(tmp, "perf.csv")
    cmd = [binary, "--foreground", "--index-cache", "off", "--format", fmt, str(IMAGE), mnt]
    if perf:
        cmd = ["perf", "stat", "-x,", "-e", "instructions:u", "-o", pfile, "--", *cmd]
    if cpus:
        cmd = ["taskset", "-c", cpus, *cmd]
    with open(os.path.join(tmp, "stderr"), "wb") as err:
        p = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=err)
    deadline = time.monotonic() + 20
    while not os.path.ismount(mnt):
        if p.poll() is not None or time.monotonic() > deadline:
            sys.exit(f"mount failed: {Path(tmp, 'stderr').read_text(errors='replace')[-2000:]}")
        time.sleep(0.005)
    start = time.perf_counter()
    directory = os.path.join(mnt, IMAGE.stem, AREA)
    for name in sorted(os.listdir(directory)):
        with open(os.path.join(directory, name), "rb", buffering=0) as f:
            while f.read(1 << 20):
                pass
    wall = time.perf_counter() - start
    deadline = time.monotonic() + 20
    while subprocess.run(["fusermount3", "-u", mnt], capture_output=True, check=False).returncode:
        if time.monotonic() > deadline:
            sys.exit(f"{mnt} stays busy")
        time.sleep(0.01)
    _, status, ru = os.wait4(p.pid, 0)
    if status:
        sys.exit(f"{binary} ended with status {status}")
    insn = 0.0
    if perf:
        for line in Path(pfile).read_text().splitlines():
            if "instructions" in line and line.split(",")[0].isdigit():
                insn = float(line.split(",")[0])
    return wall, ru.ru_utime + ru.ru_stime, ru.ru_nvcsw, ru.ru_nivcsw, insn


def measure(binary: str, fmt: str, cpus: str, perf: bool) -> list[float]:
    total = [0.0] * 5
    with tempfile.TemporaryDirectory() as tmp:
        for _ in range(PASSES):
            for i, v in enumerate(one_mount(binary, fmt, cpus, perf, tmp)):
                total[i] += v
    return total


def main() -> None:
    base, head = sys.argv[1:3]
    rounds = int(sys.argv[3]) if len(sys.argv) > 3 else 7
    model = next(
        (
            line.split(":", 1)[1].strip()
            for line in Path("/proc/cpuinfo").read_text().splitlines()
            if line.startswith("model name")
        ),
        "?",
    )
    perf = perf_works()
    print(f"CPU: {model}, {os.cpu_count()} CPUs; {rounds} rounds x {PASSES} mounts; perf instructions: {perf}")
    names = ["wall s", "cpu s", "vol cs", "invol cs", "insn:u"]
    for set_name, cpus in cpu_sets():
        for fmt in ("dsf", "wav"):
            res: dict[str, list[list[float]]] = {"base": [], "head": []}
            for r in range(rounds):
                for which in ("base", "head") if r % 2 == 0 else ("head", "base"):
                    res[which].append(measure(base if which == "base" else head, fmt, cpus, perf))
            cols = []
            for i, n in enumerate(names):
                if n == "insn:u" and not perf:
                    continue
                b = statistics.median(x[i] for x in res["base"])
                h = statistics.median(x[i] for x in res["head"])
                cols.append(f"{n} {b:.4g} -> {h:.4g} ({h / b if b else float('nan'):.3f})")
            print(f"{set_name:8} {fmt}: " + "; ".join(cols), flush=True)


if __name__ == "__main__":
    main()
