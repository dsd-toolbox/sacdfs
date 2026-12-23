#!/usr/bin/env python3
"""Tests of scripts/fuse_requests.py: `python3 -I scripts/test_fuse_requests.py`."""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
SCRIPT = Path(__file__).resolve().parent / "fuse_requests.py"

import fuse_requests

LOG = (
    b"2026 DEBUG fuser::request: FUSE(  1) ino 0x1 LOOKUP name\n"
    b"noise line\n"
    b"FUSE(  2) ino 0x2 READ offset 0\n"
    b"FUSE(  3) ino 0x2 READ offset 4096\n"
)


class FuseRequests(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)

    def log(self, content):
        p = Path(self.dir.name) / "log"
        p.write_bytes(content)
        return str(p)

    def cli(self, *args):
        return subprocess.run([sys.executable, "-I", str(SCRIPT), *args], check=False, capture_output=True, text=True)

    def test_count_normal(self):
        k = fuse_requests.count(self.log(LOG))
        self.assertEqual(dict(k), {"READ": 2, "LOOKUP": 1})
        r = self.cli("count", self.log(LOG))
        self.assertEqual(r.stdout.splitlines(), ["FUSE requests: 3", "  READ 2", "  LOOKUP 1"])

    def test_count_from_offset(self):
        p = self.log(LOG)
        r = self.cli("offset", p)
        self.assertEqual(int(r.stdout), len(LOG))
        start = LOG.index(b"noise")
        self.assertEqual(sum(fuse_requests.count(p, start).values()), 2)

    def test_empty_log(self):
        r = self.cli("count", self.log(b""))
        self.assertEqual(r.returncode, 0)
        self.assertEqual(r.stdout.strip(), "FUSE requests: 0")

    def test_malformed_lines_ignored(self):
        k = fuse_requests.count(self.log(b"FUSE(x) ino 0x1 READ\nFUSE(1) ino zz READ\n\xff\xfe\n"))
        self.assertEqual(sum(k.values()), 0)

    def test_missing_log_fails(self):
        self.assertNotEqual(self.cli("count", self.dir.name + "/none").returncode, 0)


if __name__ == "__main__":
    unittest.main()
