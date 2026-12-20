#!/usr/bin/env python3
"""Tests of scripts/check_rf64.py: `python3 -I scripts/test_check_rf64.py`."""

import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
SCRIPT = Path(__file__).resolve().parent / "check_rf64.py"


def rf64(channels=2, rate=44100, samples=4, riff_field=0xFFFFFFFF):
    align = channels * 2
    data = b"\0" * (samples * align)
    fmt = struct.pack("<HHIIHH", 1, channels, rate, rate * align, align, 16)
    def build(riff):
        chunks = (
            b"ds64" + struct.pack("<I", 28) + struct.pack("<QQQI", riff, len(data), samples, 0)
            + b"fmt " + struct.pack("<I", len(fmt)) + fmt
            + b"data" + struct.pack("<I", 0xFFFFFFFF) + data
        )
        return b"WAVE" + chunks

    total = len(build(0))  # file size - 8: "RF64" + size field
    body = build(total)
    return b"RF64" + struct.pack("<I", riff_field) + body


class CheckRf64(unittest.TestCase):
    def run_check(self, content, channels=2, rate=44100, samples=4):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "x.wav"
            p.write_bytes(content)
            return subprocess.run(
                [sys.executable, "-I", str(SCRIPT), str(p), str(channels), str(rate), str(samples)],
                check=False, capture_output=True, text=True)

    def test_valid_file_passes(self):
        r = self.run_check(rf64())
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("check_rf64: ok", r.stdout)

    def test_wrong_expectation_fails(self):
        r = self.run_check(rf64(), rate=48000)
        self.assertEqual(r.returncode, 1)
        self.assertIn("expected 2 at 48000", r.stderr)
        r = self.run_check(rf64(), samples=5)
        self.assertEqual(r.returncode, 1)

    def test_empty_file_fails(self):
        r = self.run_check(b"")
        self.assertEqual(r.returncode, 1)
        self.assertIn("not RF64/WAVE", r.stderr)

    def test_malformed_files_fail(self):
        self.assertEqual(self.run_check(b"RIFF" + b"\0" * 40).returncode, 1)
        self.assertIn("0xFFFFFFFF", self.run_check(rf64(riff_field=100)).stderr)
        r = self.run_check(rf64()[:-3])  # truncated data
        self.assertEqual(r.returncode, 1)


if __name__ == "__main__":
    unittest.main()
