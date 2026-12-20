#!/usr/bin/env python3
"""Tests of scripts/vm-fuse-test.sh (dry run and usage only; no guest boots): `python3 -I scripts/test_vm_fuse_test.py`."""

import subprocess
import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
SCRIPT = str(Path(__file__).resolve().parent / "vm-fuse-test.sh")


def run(*args):
    return subprocess.run(["bash", SCRIPT, *args], capture_output=True, text=True, check=False)


class VmHarness(unittest.TestCase):
    def test_usage_without_command(self):
        self.assertEqual(run("--image", "x.qcow2").returncode, 2)

    def test_unknown_option_and_arch(self):
        self.assertEqual(run("--bogus", "--", "true").returncode, 2)
        self.assertEqual(run("--image", "x", "--arch", "riscv", "--dry-run", "--", "true").returncode, 2)

    def test_non_numeric_memory(self):
        self.assertEqual(run("--image", "x", "--mem", "2g", "--dry-run", "--", "true").returncode, 2)

    def test_aarch64_dry_run(self):
        r = run("--image", "x", "--arch", "arm64", "--mem", "2048", "--share", "/s", "--dry-run", "--", "true")
        self.assertEqual(r.returncode, 0)
        words = r.stdout.split("\n")
        self.assertEqual(words[0], "qemu-system-aarch64")
        self.assertIn("virt,gic-version=max", words)
        self.assertIn("local,path=/s,mount_tag=share,security_model=none,id=share", words)
        self.assertEqual(words[words.index("-m") + 1], "2048")

    def test_x86_64_with_kernel(self):
        r = run("--image", "x", "--arch", "x86_64", "--kernel", "/k", "--initrd", "/i", "--dry-run", "--", "true")
        words = r.stdout.split("\n")
        self.assertEqual(words[0], "qemu-system-x86_64")
        self.assertEqual(words[words.index("-kernel") + 1], "/k")
        self.assertEqual(words[words.index("-initrd") + 1], "/i")
        self.assertIn("-append", words)

    def test_missing_image_is_reported(self):
        r = run("--image", "/nonexistent.qcow2", "--", "true")
        self.assertIn(r.returncode, (2, 5))  # 5: no QEMU on this machine


if __name__ == "__main__":
    unittest.main()
