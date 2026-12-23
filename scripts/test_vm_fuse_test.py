#!/usr/bin/env python3
"""Tests of scripts/vm-fuse-test.sh (dry run and usage only; no guest boots): `python3 -I scripts/test_vm_fuse_test.py`."""

import base64
import platform
import re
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

    def dry(self, *args):
        r = run("--image", "x", "--share", "/s", *args, "--dry-run", "--", "echo", "a b")
        self.assertEqual(r.returncode, 0, r.stderr)
        words, _, data = r.stdout.partition("#cloud-config\n")
        return words.splitlines(), data

    def script(self, data):
        return base64.b64decode(re.search(r"vm-run\.sh.*content: (\S+)}", data)[1]).decode()

    def test_aarch64_dry_run(self):
        words, data = self.dry("--arch", "arm64", "--mem", "2048")
        self.assertIn("virt,gic-version=max", words)
        self.assertIn("-bios", words)
        self.assertIn("-no-reboot", words)
        self.assertEqual(words[words.index("-m") + 1], "2048")
        self.assertIn("[ /usr/local/bin/vm-run.sh ]", data)

    def test_files_travel_on_disks(self):
        words, data = self.dry("--arch", "x86_64")
        self.assertIn("virtio-blk-pci,drive=share,serial=vmshare", words)
        self.assertIn("file=WORK/share.tar,if=none,id=share,format=raw,readonly=on", words)
        self.assertIn("file=WORK/result.tar,if=none,id=result,format=raw", words)
        self.assertNotIn("-virtfs", words)
        script = self.script(data)
        self.assertIn(" echo a\\ b >", script)
        self.assertEqual(subprocess.run(["bash", "-n"], input=script, text=True, check=False).returncode, 0)

    def test_only_the_system_disk_is_the_boot_disk(self):
        for arch in ("aarch64", "x86_64"):
            words, _ = self.dry("--arch", arch)
            self.assertIn("file=WORK/overlay.qcow2,if=none,id=root,format=qcow2", words)
            self.assertEqual([w for w in words if "bootindex" in w], ["virtio-blk-pci,drive=root,bootindex=1"])

    def test_kernel_package_reboots_into_it(self):
        words, data = self.dry("--arch", "aarch64", "--kernel-package", "kernel-64k")
        self.assertNotIn("-no-reboot", words)
        self.assertIn("dnf -y install kernel-64k ", data)
        self.assertIn("systemctl enable vm-run.service", data)
        self.assertEqual(run("--image", "x", "--kernel-package", "a;b", "--dry-run", "--", "true").returncode, 2)

    def test_require_kvm_never_emulates(self):
        other = "x86_64" if platform.machine() == "aarch64" else "aarch64"
        r = run("--image", "x", "--arch", other, "--require-kvm", "--", "true")
        self.assertEqual(r.returncode, 5)
        self.assertIn("forbids emulation", r.stderr)

    def test_missing_image_is_reported(self):
        r = run("--image", "/nonexistent.qcow2", "--", "true")
        self.assertIn(r.returncode, (2, 5))  # 5: no QEMU on this machine


if __name__ == "__main__":
    unittest.main()
