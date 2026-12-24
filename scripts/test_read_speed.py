#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Tests of scripts/read_speed.py and of the discs it is used with: `python3 -I scripts/test_read_speed.py`."""

import importlib.util
import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True  # leaves no __pycache__ in the checkout
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import read_speed as rs

spec = importlib.util.spec_from_file_location("play_disc", HERE / "play-disc.py")
play_disc = importlib.util.module_from_spec(spec)
spec.loader.exec_module(play_disc)


class Verdict(unittest.TestCase):
    def test_slower_and_faster(self):
        self.assertTrue(rs.verdict([0.97, 0.96, 0.98, 0.97, 0.97]).startswith("SLOWER by 3.0%"))
        self.assertTrue(rs.verdict([1.02, 1.05, 1.03]).startswith("FASTER by 3.0%"))

    def test_fewer_than_three_passes_are_not_judged(self):
        self.assertTrue(rs.verdict([0.75]).startswith("NOT JUDGED"))
        self.assertTrue(rs.verdict([0.75, 0.75]).startswith("NOT JUDGED"))

    def test_a_small_difference_is_the_same(self):
        self.assertTrue(rs.verdict([0.995, 0.994, 0.996]).startswith("THE SAME"))

    def test_passes_that_disagree_settle_nothing(self):
        v = rs.verdict([0.95, 0.96, 1.01, 0.97, 0.96])
        self.assertTrue(v.startswith("NOT SETTLED: -4.0%"), v)
        self.assertIn("4 of 5", v)


class MusicFrames(unittest.TestCase):
    def test_they_compress_like_real_discs(self):
        for channels in (2, 6):
            image = rs.IMAGES / "dst-features-2ch-6ch.iso"
            pool = play_disc.corpus_frames(image, channels)
            self.assertEqual(len(pool), 35)
            music = [pool[i] for i in play_disc.MUSIC_FRAMES]
            self.assertTrue(all(f[0] >> 7 for f in music), "a frame is not DST coded")
            mean = sum(map(len, music)) / len(music) / (channels * play_disc.FRAME_BYTES)
            self.assertTrue(0.35 <= mean <= 0.48, mean)


if __name__ == "__main__":
    unittest.main()
