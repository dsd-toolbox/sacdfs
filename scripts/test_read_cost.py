#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Tests of scripts/read_cost.py: `python3 -I scripts/test_read_cost.py`."""

import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True  # leaves no __pycache__ in the checkout
sys.path.insert(0, str(Path(__file__).resolve().parent))

import read_cost as rc


class Rule(unittest.TestCase):
    def test_interval_of_the_median(self):
        self.assertEqual(rc.interval(list(range(1, 10))), (2, 8))  # 9 values: 2nd to 8th hold it with 96 %
        self.assertEqual(rc.interval([3, 1, 2]), (1, 3))  # too few: the whole range

    def test_a_clear_step_is_named(self):
        before = [1.0, 1.01, 0.99, 1.0, 1.01, 0.99, 1.0, 1.0, 1.0]
        self.assertTrue(rc.step(before, [b * 1.03 for b in before], 0.01)[3])

    def test_a_step_within_the_error_is_not_named(self):
        self.assertFalse(rc.step([1.0] * 9, [1.008] * 9, 0.01)[3])

    def test_a_step_whose_rounds_disagree_is_not_named(self):
        self.assertFalse(rc.step([1.0] * 9, [1.05, 1.05, 1.05, 1.05, 1.05, 0.9, 0.9, 0.9, 0.9], 0.01)[3])

    def test_a_faster_build_is_not_named(self):
        self.assertFalse(rc.step([1.0] * 9, [0.95] * 9, 0.01)[3])


if __name__ == "__main__":
    unittest.main()
