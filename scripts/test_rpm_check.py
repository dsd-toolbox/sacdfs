#!/usr/bin/env python3
"""The RPM %check runs the library tests offline, not only --version.

`python3 -I scripts/test_rpm_check.py`
"""

import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True  # leaves no __pycache__ in the checkout

ROOT = Path(__file__).resolve().parent.parent
SPEC = ROOT / "packaging" / "sacdfs.spec"


def check_commands(text: str) -> list[str]:
    """Non-comment lines of the %check section, until the next section."""
    commands = []
    in_check = False
    for line in text.splitlines():
        if line.startswith("%") and not line.startswith("%{"):
            if line.startswith("%check"):
                in_check = True
                continue
            if in_check:
                break
        if in_check and line.strip() and not line.lstrip().startswith("#"):
            commands.append(line.strip())
    return commands


class RpmCheck(unittest.TestCase):
    def test_library_tests_run_offline_and_locked(self) -> None:
        commands = check_commands(SPEC.read_text(encoding="utf-8"))
        self.assertTrue(
            any(line.startswith("target/release/sacdfs --version") for line in commands),
            commands,
        )
        self.assertIn("cargo test --offline --locked --lib", commands)


if __name__ == "__main__":
    unittest.main()
