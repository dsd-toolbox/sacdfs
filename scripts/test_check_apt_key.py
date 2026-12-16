#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Tests of scripts/check-apt-key.py: `python3 -I scripts/test_check_apt_key.py`."""

import contextlib
import importlib.util
import io
import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True  # leaves no __pycache__ in the checkout

SCRIPT = Path(__file__).resolve().parent / "check-apt-key.py"
spec = importlib.util.spec_from_file_location("check_apt_key", SCRIPT)
check_apt_key = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check_apt_key)

FPR = "0123456789ABCDEF0123456789ABCDEF01234567"
SPACED = " ".join(FPR[i : i + 4] for i in range(0, 40, 4))
NOT_PUBLISHED = "The apt repository: **Not published yet.**\n"


class CheckAptKey(unittest.TestCase):
    def run_in(self, fpr, guide, extra=None):
        """Run main() in a scratch tree; return (exit code, printed lines)."""
        old = os.getcwd()
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            (root / "packaging").mkdir()
            (root / "docs" / "install").mkdir(parents=True)
            (root / "packaging" / "apt-signing-key.fpr").write_text(fpr)
            (root / "docs" / "install" / "packages.md").write_text(guide)
            (root / "README.md").write_text("readme\n")
            for name, text in (extra or {}).items():
                (root / name).write_text(text)
            os.chdir(root)
            try:
                out = io.StringIO()
                with contextlib.redirect_stdout(out):
                    code = check_apt_key.main()
            finally:
                os.chdir(old)
        return code, out.getvalue().splitlines()

    def test_not_published_without_key_is_fine(self):
        self.assertEqual(self.run_in("UNSET\n", NOT_PUBLISHED), (0, [""]))

    def test_announced_without_full_fingerprint_fails(self):
        code, lines = self.run_in("0123 4567\n", "The apt repository exists.\n")
        self.assertEqual(code, 1)
        self.assertIn("not a full fingerprint", lines[0])

    def test_announced_with_fingerprint_stated_passes_ignoring_spaces(self):
        code, lines = self.run_in(SPACED + "\n", f"Key: {FPR.lower()}\n")
        self.assertEqual((code, lines), (0, [""]))

    def test_announced_with_fingerprint_missing_from_guide_fails(self):
        code, lines = self.run_in(FPR + "\n", "The apt repository exists.\n")
        self.assertEqual(code, 1)
        self.assertIn("does not state the fingerprint", lines[0])

    def test_placeholder_in_docs_fails_with_line_number(self):
        code, lines = self.run_in(
            "UNSET\n", NOT_PUBLISHED, {"README.md": "ok\nkey is UNSET here\n"}
        )
        self.assertEqual(code, 1)
        self.assertEqual(lines, ["README.md:2: placeholder UNSET"])

    def test_word_containing_unset_is_not_the_placeholder(self):
        code, _ = self.run_in("UNSET\n", NOT_PUBLISHED, {"README.md": "UNSETTLED\n"})
        self.assertEqual(code, 0)


if __name__ == "__main__":
    unittest.main()
