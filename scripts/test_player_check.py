#!/usr/bin/env python3
"""Tests of scripts/player_check.py: `python3 -I scripts/test_player_check.py`."""

import socket
import sys
import tempfile
import threading
import unittest
from pathlib import Path

sys.dont_write_bytecode = True  # leaves no __pycache__ in the checkout
sys.path.insert(0, str(Path(__file__).resolve().parent))

import player_check as pc

# the gate calls this file only, so the tests of the comparison run from here too
from test_player_mount_copy import Judge as MountCopyJudge  # noqa: F401
from test_player_mount_copy import Spoil as MountCopySpoil  # noqa: F401


def tr(title="T", artist="A", album="Al", art=False):
    return {"title": title, "artist": artist, "album": album, "art": art}


def shown(title="T", artist="A", album="Al", album_id="1", art=True):
    return {"title": title, "artist": artist, "album": album, "album_id": album_id, "art": art}


class Ready(unittest.TestCase):
    """A server whose first connections are accepted and closed, as podman's port forwarder does."""

    def serve(self, answers):
        s = socket.create_server(("127.0.0.1", 0))
        self.addCleanup(s.close)

        def run():
            for a in answers:
                c, _ = s.accept()
                with c:
                    if a.startswith(b"HTTP"):
                        c.recv(4096)
                    c.sendall(a)

        threading.Thread(target=run, daemon=True).start()
        return s.getsockname()[1]

    def test_waits_through_closed_connections(self):
        slept = []
        port = self.serve([b"", b"", b"OK MPD 0.24.4\n"])
        pc.wait_ready(f"mpd://127.0.0.1:{port}", sleep=slept.append)
        self.assertEqual(len(slept), 2)

    def test_waits_through_503(self):
        slept = []
        ok = b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        port = self.serve([b"", ok.replace(b"200 OK", b"503 Busy"), ok])
        pc.wait_ready(f"http://127.0.0.1:{port}", sleep=slept.append)
        self.assertEqual(len(slept), 2)

    def test_gives_up(self):
        port = self.serve([b""] * 50)
        with self.assertRaises(TimeoutError):
            pc.wait_ready(f"mpd://127.0.0.1:{port}", limit=0.1, interval=0.01)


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

    def test_a_tag_the_file_leaves_empty_is_not_compared(self):
        r = pc.judge({"a.dsf": tr(artist="")}, {"a.dsf": shown(artist="[Unknown Artist]")}, "X")
        self.assertEqual(r["result"], "pass")
        self.assertIn("1 files have no artist, which is not compared", r["notes"])

    def test_text_cut_by_the_player(self):
        long = "x" * 1500
        want = {"d/s/a.dsf": tr(album=long), "d/m/a.dsf": tr(album=long + " (Multichannel)")}
        got = {k: shown(album=long[:1024]) for k in want}
        self.assertEqual(pc.judge(want, got, "Navidrome")["result"], "pass")
        self.assertEqual(pc.judge(want, got, "X")["differing"]["album"], 2)
        bad = {k: shown(album="y" * 1024) for k in want}
        self.assertEqual(pc.judge(want, bad, "Navidrome")["differing"]["album"], 2)

    def test_same_tags_on_two_discs_may_be_one_album(self):
        want = {"d1/Stereo/a.dsf": tr(), "d2/Stereo/a.dsf": tr()}
        got = {k: shown() for k in want}
        self.assertEqual(pc.judge(want, got, "X")["result"], "pass")
        want["d2/Stereo/a.dsf"]["album"] = "Other"
        self.assertEqual(pc.judge(want, got, "X")["merged_albums"], ["1"])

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
