#!/usr/bin/env python3
"""Tests of scripts/tag-scan.py: `python3 -I scripts/test_tag_scan.py`."""

import importlib.util
import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
SCRIPT = Path(__file__).resolve().parent / "tag-scan.py"
spec = importlib.util.spec_from_file_location("tag_scan", SCRIPT)
tag_scan = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tag_scan)


def dsf(tag):
    head = bytearray(b"DSD " + b"\0" * 80)
    meta = len(head) + 16
    struct.pack_into("<Q", head, 20, meta if tag is not None else 0)
    return bytes(head) + b"\0" * 16 + (tag or b"")


def wav(chunk_id):
    body = b"WAVE" + b"fmt " + struct.pack("<I", 4) + b"\0" * 4
    if chunk_id:
        body += chunk_id + struct.pack("<I", 4) + b"abcd"
    body += b"data" + struct.pack("<I", 4) + b"\0" * 4
    return b"RIFF" + struct.pack("<I", len(body)) + body


class TagScan(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)

    def file(self, name, content):
        p = Path(self.dir.name) / name
        p.write_bytes(content)
        return str(p)

    def test_scan_tagged_and_untagged(self):
        self.assertTrue(tag_scan.scan(self.file("a.dsf", dsf(b"ID3\x04rest")))[1])
        self.assertFalse(tag_scan.scan(self.file("b.dsf", dsf(None)))[1])
        self.assertTrue(tag_scan.scan(self.file("c.wav", wav(b"LIST")))[1])
        self.assertFalse(tag_scan.scan(self.file("d.wav", wav(None)))[1])

    def test_cli_counts(self):
        a = self.file("a.dsf", dsf(b"ID3\x04"))
        b = self.file("b.wav", wav(None))
        lst = self.file("list", f"{a}\n\n{b}\n".encode())
        r = subprocess.run([sys.executable, "-I", str(SCRIPT), lst], check=False, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("scan files=2 untagged=1 ", r.stdout)

    def test_empty_list(self):
        r = subprocess.run([sys.executable, "-I", str(SCRIPT), self.file("list", b"")],
                           check=False, capture_output=True, text=True)
        self.assertEqual(r.returncode, 0)
        self.assertIn("scan files=0 untagged=0 asked=0", r.stdout)

    def test_malformed_files(self):
        self.assertEqual(tag_scan.scan(self.file("e", b""))[1], False)
        self.assertEqual(tag_scan.scan(self.file("f", b"garbage" * 10))[1], False)
        # a DSF whose metadata pointer lies beyond the file
        bad = bytearray(dsf(None))
        struct.pack_into("<Q", bad, 20, 10**9)
        self.assertFalse(tag_scan.scan(self.file("g.dsf", bytes(bad)))[1])

    def test_usage_and_missing_list(self):
        r = subprocess.run([sys.executable, "-I", str(SCRIPT)], check=False, capture_output=True, text=True)
        self.assertEqual(r.returncode, 2)
        r = subprocess.run([sys.executable, "-I", str(SCRIPT), self.dir.name + "/none"],
                           check=False, capture_output=True, text=True)
        self.assertNotEqual(r.returncode, 0)


if __name__ == "__main__":
    unittest.main()
