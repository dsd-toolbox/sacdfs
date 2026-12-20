#!/usr/bin/env python3
"""Tests of scripts/massif-summary.py: `python3 -I scripts/test_massif_summary.py`."""

import importlib.util
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
SCRIPT = Path(__file__).resolve().parent / "massif-summary.py"
spec = importlib.util.spec_from_file_location("massif_summary", SCRIPT)
massif = importlib.util.module_from_spec(spec)
spec.loader.exec_module(massif)


def snap(n, time, heap, a, b):
    return (
        f"snapshot={n}\n#-----------\ntime={time}\nmem_heap_B={heap}\nmem_heap_extra_B=0\n"
        f"mem_stacks_B=0\nheap_tree=detailed\n"
        f"n2: {a + b} (heap allocation functions) malloc/new/new[]\n"
        f" n0: {a} 0x1: sacdfs::tree::Tree::read_dir (tree.rs:1)\n"
        f" n0: {b} 0x2: libc_thing (x.c:2)\n"
    )


MASSIF = snap(0, 0, 1000, 100, 900) + snap(1, 60000, 2000, 500, 1500)


class MassifSummary(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)

    def run_script(self, content):
        p = Path(self.dir.name) / "massif.out"
        p.write_text(content)
        return subprocess.run([sys.executable, "-I", str(SCRIPT), str(p), "--warmup-fraction", "0"],
                              check=False, capture_output=True, text=True)

    def test_normal_profile(self):
        r = self.run_script(MASSIF)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("2 snapshots over 1.0 min", r.stdout)
        self.assertIn("sacdfs::tree::Tree::read_dir", r.stdout)
        self.assertIn("(outside sacdfs and scarletbook)", r.stdout)
        self.assertIn("total +1000 bytes", r.stdout)

    def test_parse_and_sites(self):
        snaps = massif.parse(self.write(MASSIF))
        self.assertEqual(len(snaps), 2)
        s = massif.sites(snaps[1]["tree"])
        self.assertEqual(s["sacdfs::tree::Tree::read_dir"], 500)
        self.assertEqual(s["(outside sacdfs and scarletbook)"], 1500)

    def write(self, content):
        p = Path(self.dir.name) / "m.out"
        p.write_text(content)
        return str(p)

    def test_empty_file(self):
        r = self.run_script("")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("no snapshots", r.stderr)

    def test_malformed_input(self):
        r = self.run_script("this is not massif\nat all\n")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("no snapshots", r.stderr)
        r = self.run_script(snap(0, 0, 1, 1, 0))  # one detailed snapshot only
        self.assertIn("fewer than two detailed snapshots", r.stderr)


if __name__ == "__main__":
    unittest.main()
