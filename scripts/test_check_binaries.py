#!/usr/bin/env python3
"""Tests of .github/scripts/check-binaries.sh: `python3 -I scripts/test_check_binaries.py`."""

import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / ".github/scripts/check-binaries.sh"


class CheckBinaries(unittest.TestCase):
    def run_with(self, *names, repository=True):
        with tempfile.TemporaryDirectory() as d:
            if repository:
                subprocess.run(["git", "init", "-q", d], check=True)
            for name in names:
                path = Path(d, name)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.touch()
            if names:
                subprocess.run(["git", "-C", d, "add", "-f", "."], check=True)
            return subprocess.run(["sh", str(SCRIPT)], check=False, cwd=d, capture_output=True, text=True)

    def test_sources_and_test_images_pass(self):
        r = self.run_with("src/main.rs", "docs/iso.md", "tests/corpus/images/a.iso", "tests/corpus/images/é.iso")
        self.assertEqual((r.returncode, r.stderr), (0, ""))

    def test_each_kind_is_refused_elsewhere(self):
        for end in ["iso", "exe", "dll", "so", "a", "o", "msi", "jar", "whl", "deb", "rpm", "EXE"]:
            with self.subTest(end):
                r = self.run_with("src/main.rs", f"tools/x.{end}")
                self.assertEqual(r.returncode, 1)
                self.assertIn(f"tools/x.{end}", r.stderr)

    def test_odd_names_and_similar_folders_are_refused(self):
        for name in ("tools/é x.exe", "x/tests/corpus/images/a.iso", "tests/corpus/images2/a.iso"):
            with self.subTest(name):
                self.assertEqual(self.run_with(name).returncode, 1)

    def test_no_repository_fails(self):
        self.assertEqual(self.run_with(repository=False).returncode, 1)


if __name__ == "__main__":
    unittest.main()
