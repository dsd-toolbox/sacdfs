#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Tests of scripts/player_mount_copy.py: `python3 -I scripts/test_player_mount_copy.py`."""

import copy
import struct
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True  # leaves no __pycache__ in the checkout
sys.path.insert(0, str(Path(__file__).resolve().parent))

import player_mount_copy as mc


def shown(cover, title="T"):
    return {"title": title, "artist": "A", "album": "Al", "album_artist": "", "track": 1, "ticks": 5, "cover": cover}


WANT = {k: {"title": "T", "artist": "A", "album": "Al", "art": True} for k in ("d1/a.dsf", "d1/b.dsf", "d2/a.dsf")}
COVERS = {"d1/a.dsf": "p1", "d1/b.dsf": "p1", "d2/a.dsf": "p2"}
SIDE = {"d1/a.dsf": shown("x"), "d1/b.dsf": shown("x"), "d2/a.dsf": shown("y")}


class Judge(unittest.TestCase):
    def judge(self, mount=None, other=None, covers=None):
        return mc.judge(mount or SIDE, other or SIDE, WANT, covers or COVERS)

    def changed(self, key, **kw):
        side = copy.deepcopy(SIDE)
        side[key].update(kw)
        return side

    def test_equal(self):
        self.assertEqual(self.judge()["result"], "equal")

    def test_one_field_differs(self):
        for f, v in (("title", "U"), ("cover", "z"), ("cover", None), ("ticks", 6), ("track", 2), ("album_artist", "B")):
            with self.subTest(field=f, value=v):
                r = self.judge(other=self.changed("d1/b.dsf", **{f: v}))
                self.assertEqual((r["result"], list(r["unequal"])), ("DIFFERENT", ["d1/b.dsf"]))

    def test_wrong_on_both_sides(self):
        side = self.changed("d1/a.dsf", title="U")
        r = self.judge(side, side)
        self.assertEqual((r["result"], r["unequal"]), ("DIFFERENT", {}))
        self.assertEqual(r["not_what_the_file_says"], {"d1/a.dsf": {"title": ["T", "U"]}})

    def test_no_cover_shown_on_either_side(self):
        side = {k: shown(None) for k in SIDE}
        self.assertEqual(self.judge(side, side)["result"], "DIFFERENT")

    def test_the_cover_of_another_disc_on_both_sides(self):
        side = self.changed("d2/a.dsf", cover="x")
        r = self.judge(side, side)
        self.assertEqual((r["result"], r["covers_mixed_up"]), ("DIFFERENT", 1))

    def test_a_file_missing_on_one_side(self):
        side = {k: v for k, v in SIDE.items() if k != "d2/a.dsf"}
        for r in (self.judge(side, SIDE), self.judge(SIDE, side)):
            self.assertEqual(r["result"], "DIFFERENT")

    def test_nothing_with_a_cover_is_no_pass(self):
        self.assertEqual(self.judge(covers={k: None for k in WANT})["result"], "DIFFERENT")


class Spoil(unittest.TestCase):
    def file(self, picture):
        """A DSF file with the title "Song" and one picture."""

        def frame(kind, body):
            n = len(body)
            return kind + bytes([n >> 21 & 127, n >> 14 & 127, n >> 7 & 127, n & 127]) + b"\0\0" + body

        body = frame(b"TIT2", b"\3Song") + frame(b"APIC", b"\0image/png\0\3\0" + picture)
        n = len(body)
        tag = b"ID3\4\0\0" + bytes([n >> 21 & 127, n >> 14 & 127, n >> 7 & 127, n & 127]) + body
        return b"DSD " + struct.pack("<QQQ", 28, 28 + len(tag), 28) + tag

    def test_pictures_differ_and_have_one_length(self):
        pics = [mc.picture(n) for n in range(150)] + [mc.picture(200), mc.picture(201)]
        self.assertEqual(len(set(pics)), 152)
        self.assertEqual(len({len(p) for p in pics}), 1)

    def test_one_file_changes_and_keeps_its_length(self):
        for what in ("title", "cover"):
            with self.subTest(what=what), tempfile.TemporaryDirectory() as d:
                for n in "abc":
                    Path(d, f"{n}.dsf").write_bytes(self.file(mc.picture(7)))
                before = {p.name: p.read_bytes() for p in Path(d).iterdir()}
                name = mc.spoil(what, Path(d))
                after = {p.name: p.read_bytes() for p in Path(d).iterdir()}
                self.assertEqual([n for n in before if before[n] != after[n]], [name])
                self.assertEqual(len(before[name]), len(after[name]))
                title = mc.pc.player_import.read_tags(str(Path(d, name)))["title"]
                self.assertEqual(title, "Xong" if what == "title" else "Song")
                self.assertEqual(mc.embedded(d, [name])[name] == mc.embedded(d, ["a.dsf"])["a.dsf"], what == "title")


if __name__ == "__main__":
    unittest.main()
