#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Where does a small loss of read speed come from (#1034)? Reads plain DSD, which needs no decoding, through mounts of several
builds in turns, in three cases that tell a fixed cost from a cost per byte:
  mount   many fresh mounts of a tiny disc, listed and read whole (as the gate's performance job does)
  open    one mount, many tracks of one second: opened, read, closed
  byte    one mount, one long track
  scripts/read_cost.py ROUNDS TINY.iso MANY.iso LONG.iso NAME=BINARY [NAME=BINARY ...]
The first build is the base. The order is turned round by round. Per case and build it prints the median time and, from the
rounds' own ratios against the base, the median and the range that holds its true value with about 95 % (order statistics).
The last build has to be the base once more ("control"): what it shows is the method's own error, and the rule for naming a
step (RULE) is measured against it. Run it on a quiet host."""

import itertools
import math
import os
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

TINY_MOUNTS = 20
RULE = """Rule, fixed before the measurement: the method's error in a case is the end of the control's 95 % range that is further
from zero. A build is NAMED as slower than the one before it when the median of the rounds' own ratios between the two is larger
than that error and their whole 95 % range is above zero. Otherwise the step shows nothing at this precision."""


def read(directory: Path) -> int:
    total = 0
    for name in sorted(os.listdir(directory)):
        with open(directory / name, "rb", buffering=0) as f:
            while b := f.read(1 << 20):
                total += len(b)
    return total


def timed(binary: str, image: Path, mounts: int, base: str) -> tuple[float, int]:
    """Seconds from the first listing to the last byte, over `mounts` fresh mounts; mounting itself is not in it."""
    spent, size = 0.0, 0
    for _ in range(mounts):
        with tempfile.TemporaryDirectory(dir=base) as mp:
            subprocess.run(
                [binary, "--index-cache", "off", "--format", "dsf", str(image), mp], stderr=subprocess.DEVNULL, check=True
            )
            try:
                start = time.perf_counter()
                for area in sorted(Path(mp, image.stem).iterdir()):
                    size += read(area)
                spent += time.perf_counter() - start
            finally:
                for _ in range(200):
                    left = subprocess.run(["fusermount3", "-u", mp], capture_output=True, text=True, check=False)
                    if left.returncode == 0:
                        break
                    time.sleep(0.01)
                else:
                    raise SystemExit(f"cannot unmount {mp} within 2 s: {left.stderr.strip()}")
    return spent, size


def interval(values: list[float]) -> tuple[float, float]:
    """The order statistics around the median that hold it with at least 95 %; the whole range when there are too few."""
    v, n = sorted(values), len(values)
    k = 0
    while k + 1 < n / 2 and 2 * sum(math.comb(n, i) for i in range(k + 2)) / 2**n <= 0.05:
        k += 1
    if 2 * sum(math.comb(n, i) for i in range(k + 1)) / 2**n > 0.05:
        return v[0], v[-1]
    return v[k], v[n - 1 - k]


def step(before: list[float], after: list[float], error: float) -> tuple[float, float, float, bool]:
    """One build against the one before it: median, 95 % range, and whether RULE names it as slower."""
    q = [b / a - 1 for a, b in zip(before, after, strict=True)]
    m, (lo, hi) = statistics.median(q), interval(q)
    return m, lo, hi, m > error and lo > 0


def main() -> None:
    rounds = int(sys.argv[1])
    tiny, many, long = (Path(p).resolve() for p in sys.argv[2:5])
    builds = [(n, os.path.realpath(p)) for n, _, p in (a.partition("=") for a in sys.argv[5:])]
    cases = [("mount", tiny, TINY_MOUNTS), ("open", many, 1), ("byte", long, 1)]
    if len(builds) < 3 or builds[-1][0] != "control":
        sys.exit("give at least two builds, and the base again as the last one, named control")
    print(f"{rounds} rounds; {len(os.sched_getaffinity(0))} CPUs; image in memory; base: {builds[0][0]}\n{RULE}", flush=True)
    got: dict[tuple[str, str], list[float]] = {(c, n): [] for c, _, _ in cases for n, _ in builds}
    sizes = {}
    base = tempfile.gettempdir()
    for r in range(rounds + 1):
        turn = builds[r % len(builds) :] + builds[: r % len(builds)]
        for case, image, mounts in cases:
            for name, binary in turn if r % 2 else turn[::-1]:
                t, sizes[case] = timed(binary, image, mounts, base)
                if r:  # the first round warms everything up
                    got[case, name].append(t)
    first = builds[0][0]
    for case, _, mounts in cases:
        print(f"\n{case}: {sizes[case] / 1e6:.0f} MB in {mounts} mount(s)")
        print("| Build | ms | against the base | 95 % range |\n|---|---|---|---|")
        for name, _ in builds:
            ms = statistics.median(got[case, name]) * 1000
            q = [a / b - 1 for a, b in zip(got[case, name], got[case, first], strict=True)]
            lo, hi = interval(q)
            print(f"| {name} | {ms:.2f} | {statistics.median(q):+.2%} | {lo:+.2%} to {hi:+.2%} |", flush=True)
        error = max(map(abs, interval([a / b - 1 for a, b in zip(got[case, "control"], got[case, first], strict=True)])))
        print(f"{case}: error of the method {error:.2%}")
        last = builds[-2][0]
        m, lo, hi, seen = step(got[case, first], got[case, last], error)
        word = "the loss is REPRODUCED" if seen else "the loss is not reproduced, so no step can be blamed for it"
        print(f"{case}: in all, {last} against {first}: {m:+.2%} ({lo:+.2%} to {hi:+.2%}), {word}", flush=True)
        for (a, _), (b, _) in itertools.pairwise(builds[:-1]):
            m, lo, hi, named = step(got[case, a], got[case, b], error)
            word = "NAMED: slower than the one before it" if named else "shows nothing at this precision"
            print(f"{case}: {b} against {a}: {m:+.2%} ({lo:+.2%} to {hi:+.2%}), {word}", flush=True)


if __name__ == "__main__":
    main()
