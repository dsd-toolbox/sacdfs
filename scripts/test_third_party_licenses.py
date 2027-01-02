#!/usr/bin/env python3
"""Tests of scripts/third-party-licenses.py: `python3 -I scripts/test_third_party_licenses.py`."""

import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True  # leaves no __pycache__ in the checkout
sys.path.insert(0, str(Path(__file__).resolve().parent))

import importlib

tpl = importlib.import_module("third-party-licenses")

IDS = {"GPL-3.0-or-later", "MIT", "Apache-2.0", "ISC"}


class Covered(unittest.TestCase):
    def test_one_choice_is_enough(self):
        self.assertTrue(tpl.covered("MIT OR Apache-2.0", IDS))
        self.assertTrue(tpl.covered("Unlicense OR MIT", IDS))
        self.assertTrue(tpl.covered("(MIT OR Zlib) AND ISC", IDS))

    def test_every_part_of_an_and_is_needed(self):
        self.assertFalse(tpl.covered("MIT AND Zlib", IDS))

    def test_exception_and_slash(self):
        self.assertTrue(tpl.covered("Apache-2.0 WITH LLVM-exception", IDS))
        self.assertTrue(tpl.covered("MIT/Apache-2.0", IDS))

    def test_the_winfsp_crates_are_covered(self):
        self.assertTrue(tpl.covered("LGPL-3.0-only", IDS))
        self.assertFalse(tpl.covered("LGPL-2.1-only", IDS))

    def test_unknown_and_empty(self):
        self.assertFalse(tpl.covered("Zlib", IDS))
        self.assertFalse(tpl.covered(None, IDS))

    def test_spec_line_is_read(self):
        self.assertIn("GPL-3.0-or-later", tpl.spec_ids())


class Shipped(unittest.TestCase):
    def test_dev_dependencies_are_left_out(self):
        meta = {
            "resolve": {
                "root": "a",
                "nodes": [
                    {
                        "id": "a",
                        "deps": [
                            {"pkg": "b", "dep_kinds": [{"kind": None}]},
                            {"pkg": "c", "dep_kinds": [{"kind": "dev"}]},
                            {"pkg": "d", "dep_kinds": [{"kind": "build"}]},
                        ],
                    },
                    {"id": "b", "deps": []},
                    {"id": "c", "deps": []},
                    {"id": "d", "deps": []},
                ],
            }
        }
        self.assertEqual(tpl.shipped_ids(meta), {"a", "b", "d"})


if __name__ == "__main__":
    unittest.main()
