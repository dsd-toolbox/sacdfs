#!/usr/bin/env python3
"""Tests of scripts/player_check.py: `python3 -I scripts/test_player_check.py`."""

import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True  # leaves no __pycache__ in the checkout
sys.path.insert(0, str(Path(__file__).resolve().parent))

import player_check as pc


def tr(title="T", artist="A", album="Al", art=False):
    return {"title": title, "artist": artist, "album": album, "art": art}


def shown(title="T", artist="A", album="Al", album_id="1", art=True):
    return {"title": title, "artist": artist, "album": album, "album_id": album_id, "art": art}


class Judge(unittest.TestCase):
    def test_pass(self):
        want = {"d1/a.dsf": tr(art=True), "d1/b.dsf": tr(art=True)}
        got = {"d1/a.dsf": shown(), "d1/b.dsf": shown()}
        r = pc.judge(want, got, "X")
        self.assertEqual(r["result"], "pass")
        self.assertEqual(r["merged_albums"], [])
        self.assertEqual(r["albums_in_player"], 1)

    def test_missing_extra_and_tags(self):
        want = {"a.dsf": tr(), "b.dsf": tr()}
        got = {"a.dsf": shown(title="Other"), "c.dsf": shown()}
        r = pc.judge(want, got, "X")
        self.assertEqual(r["result"], "fail")
        self.assertEqual((r["missing"], r["extra"]), (["b.dsf"], ["c.dsf"]))
        self.assertEqual(r["differing"]["title"], 1)

    def test_unicode_is_normalised(self):
        want = {"a.dsf": tr(title="é")}
        self.assertEqual(pc.judge(want, {"a.dsf": shown(title="é", art=False)}, "X")["result"], "pass")

    def test_merged_stereo_and_multichannel_fail(self):
        want = {"s/a.dsf": tr(), "m/a.dsf": tr()}
        got = {"s/a.dsf": shown(art=False), "m/a.dsf": shown(art=False)}
        r = pc.judge(want, got, "X")
        self.assertEqual(r["result"], "fail")
        self.assertEqual(r["merged_albums"], ["1"])

    def test_art_not_reported_is_not_checked(self):
        want = {"a.dsf": tr(art=True)}
        got = {"a.dsf": dict(shown(), art=None, album_id=None)}
        r = pc.judge(want, got, "MPD")
        self.assertEqual(r["result"], "pass")
        self.assertEqual(len(r["notes"]), 2)
        self.assertIsNone(r["merged_albums"])

    def test_art_missing_fails(self):
        r = pc.judge({"a.dsf": tr(art=True)}, {"a.dsf": shown(art=False)}, "X")
        self.assertEqual(r["differing"]["art"], 1)

    def test_empty_share_fails(self):
        self.assertEqual(pc.judge({}, {}, "X")["result"], "fail")


class Parsers(unittest.TestCase):
    def test_rel(self):
        self.assertEqual(pc.rel("/music/A%20B/x.dsf"), "A B/x.dsf")
        self.assertEqual(pc.rel("file:///music/d/x.dsf"), "d/x.dsf")

    def test_mpd(self):
        t = "file: d/a.dsf\nTitle: One\nArtist: Me\nAlbum: Al\nTime: 3\nfile: d/b.dsf\nTitle: Two\n"
        r = pc.mpd_parse(t)
        self.assertEqual(set(r), {"d/a.dsf", "d/b.dsf"})
        self.assertEqual(r["d/a.dsf"]["artist"], "Me")
        self.assertIsNone(r["d/a.dsf"]["art"])

    def test_settle(self):
        seq = iter([0, 2, 5, 5, 5, 5])
        self.assertEqual(pc.settle(lambda: next(seq), sleep=lambda s: None), 5)

    def test_settle_gives_up(self):
        t = [0.0]

        def clock():
            t[0] += 100
            return t[0]

        with self.assertRaises(TimeoutError):
            pc.settle(lambda: 0, limit=300, sleep=lambda s: None, clock=clock)


class Page(unittest.TestCase):
    def rec(self, player, result="pass"):
        return {
            "player": player,
            "version": "1.0",
            "release": "v1-rc1",
            "result": result,
            "tracks_expected": 3,
            "tracks_shown": 3,
            "differing": {"title": 0},
            "notes": [],
        }

    def test_page_rows_and_not_run(self):
        out = pc.page([self.rec("Jellyfin"), self.rec("MPD", "fail")], "v1-rc1")
        self.assertIn("| Jellyfin | 1.0 | v1-rc1 | pass (3 of 3 tracks) | none |", out)
        self.assertIn("| Plex | - | v1-rc1 | not run |", out)
        self.assertEqual(
            sum(1 for line in out.splitlines() if line.startswith("| ") and "---" not in line), len(pc.PLAYERS) + 1
        )

    def test_previous_row_kept_once_and_not_stacked(self):
        with tempfile.TemporaryDirectory() as d:
            f = Path(d) / "c.md"
            f.write_text(pc.page([self.rec("Jellyfin")], "v1-rc1"))
            f2 = Path(d) / "c2.md"
            f2.write_text(pc.page([], "v1-rc2", str(f)))
            out = pc.page([], "v1-rc3", str(f2))
        self.assertIn("| Jellyfin | 1.0 | v1-rc1 | pass (3 of 3 tracks) | not run in v1-rc3; none |", out)


if __name__ == "__main__":
    unittest.main()
