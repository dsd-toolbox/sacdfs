#!/usr/bin/env python3
"""Tests of scripts/soak_curve.py: `python3 -I scripts/test_soak_curve.py` (#189).

Two built 6-hour series, sampled each minute: steps that end in a plateau, and a steady climb.
The curve's last-third trend must be flat for the first and show the climb for the second.
"""

import io
import random
import re
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import soak_curve

HEAD = "t\trss_kb\thwm_kb\tanon_kb\tswap_kb\tthreads\tfds\tcache_kb\treads\n"


def series(level):
    rnd = random.Random(189)
    out = [HEAD]
    for t in range(0, 6 * 3600, 60):
        v = int(level(t)) + rnd.randint(-200, 200)
        out.append(f"{t}\t{v}\t{v}\t{v - 20000}\t0\t20\t30\t60000\t{t * 20}\n")
    return "".join(out)


def curve(text):
    with tempfile.TemporaryDirectory() as d:
        p = Path(d) / "soak.tsv"
        p.write_text(text)
        buf = io.StringIO()
        argv = sys.argv
        sys.argv = ["soak_curve.py", str(p)]
        try:
            with redirect_stdout(buf):
                soak_curve.main()
        finally:
            sys.argv = argv
    return buf.getvalue()


def last_third(out, key="mem"):
    m = re.search(rf"^trend {key}: .*last third ([+-][0-9.]+)", out, re.MULTILINE)
    return float(m.group(1))


class Curve(unittest.TestCase):
    def test_steps_then_plateau_is_flat_at_the_end(self):
        out = curve(series(lambda t: 104 * 1024 + (1024 if t > 7200 else 0) + (3 * 1024 if t > 7800 else 0)))
        self.assertLess(abs(last_third(out)), 0.5, out)
        self.assertEqual(len(re.findall(r"^curve: +[0-9.]+ h", out, re.MULTILINE)), 12, out)

    def test_steady_climb_shows_at_the_end(self):
        out = curve(series(lambda t: 104 * 1024 + 3 * 1024 * t / 3600))
        self.assertGreater(last_third(out), 2.5, out)
        self.assertGreater(last_third(out, "heap"), 2.5, out)

    def test_pair_slope_tells_the_climb_and_not_a_step(self):
        """The issue's sizes (#1127): +0.46 MiB/h is told, a step of 1 MiB late in the run is not."""
        def pair(out):
            return float(re.search(r"^trend heap: median pair slope from hour 2 ([+-][0-9.]+)", out, re.MULTILINE).group(1))
        self.assertAlmostEqual(pair(curve(series(lambda t: 104 * 1024 + 0.46 * 1024 * t / 3600))), 0.46, delta=0.05)
        self.assertLess(abs(pair(curve(series(lambda t: 104 * 1024 + (1024 if t > 5 * 3600 else 0))))), 0.3)

    def test_too_few_samples(self):
        self.assertIn("too few", curve(HEAD + "700\t1\t1\t1\t0\t1\t1\t1\t1\n"))


if __name__ == "__main__":
    unittest.main()
