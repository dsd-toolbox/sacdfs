#!/usr/bin/env python3
"""Tests of scripts/player_import.py and fuse_requests.py: `python3 -I scripts/test_player_import.py`."""

import contextlib
import io
import os
import struct
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True  # leaves no __pycache__ in the checkout
sys.path.insert(0, str(Path(__file__).resolve().parent))

import fuse_requests
import player_import


def syncsafe(n: int) -> bytes:
    return bytes((n >> s) & 0x7F for s in (21, 14, 7, 0))


def id3(major: int, frames: dict, art: bool = False) -> bytes:
    body = b""
    for fid, text in frames.items():
        data = b"\x03" + text.encode()
        size = syncsafe(len(data)) if major == 4 else struct.pack(">I", len(data))
        body += fid.encode() + size + b"\0\0" + data
    if art:
        data = b"\0image/jpeg\0\x03\0" + b"\xff\xd8\xff"
        size = syncsafe(len(data)) if major == 4 else struct.pack(">I", len(data))
        body += b"APIC" + size + b"\0\0" + data
    body += b"\0" * 16  # padding
    return b"ID3" + bytes([major, 0, 0]) + syncsafe(len(body)) + body


def chunk(cid: bytes, body: bytes) -> bytes:
    return cid + struct.pack("<I", len(body)) + body + (b"\0" if len(body) & 1 else b"")


def wav(tags: bytes, info: bytes = b"", rf64: bool = False) -> bytes:
    audio = b"\0" * 101  # odd: the pad byte must be skipped
    fmt = chunk(b"fmt ", b"\0" * 16)
    if rf64:
        ds64 = chunk(b"ds64", struct.pack("<QQQI", 0, len(audio), 0, 0))
        data = b"data" + struct.pack("<I", 0xFFFFFFFF) + audio + b"\0"
        body = b"WAVE" + ds64 + fmt + data
        head = b"RF64" + struct.pack("<I", 0xFFFFFFFF)
    else:
        data = chunk(b"data", audio)
        body = b"WAVE" + fmt + data
        head = b"RIFF" + struct.pack("<I", 0)
    if info:
        body += chunk(b"LIST", b"INFO" + info)
    if tags:
        body += chunk(b"id3 ", tags)
    return head + body


def dsf(tags: bytes) -> bytes:
    audio = b"\0" * 64
    meta = 28 + 52 + 12 + len(audio)
    head = b"DSD " + struct.pack("<QQQ", 28, meta + len(tags), meta)
    return head + b"fmt " + b"\0" * 48 + b"data" + struct.pack("<Q", 12 + len(audio)) + audio + tags


class Tags(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)

    def write(self, name: str, data: bytes) -> str:
        p = os.path.join(self.dir.name, name)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "wb") as f:
            f.write(data)
        return p

    def test_dsf_id3v23(self):
        p = self.write("a.dsf", dsf(id3(3, {"TIT2": "Titre", "TPE1": "Artiste", "TALB": "Disque"}, art=True)))
        self.assertEqual(
            player_import.read_tags(p), {"title": "Titre", "artist": "Artiste", "album": "Disque", "art": True}
        )

    def test_wav_id3v24_over_info(self):
        info = chunk(b"INAM", b"Old\0") + chunk(b"IART", b"Caf\xe9\0")
        p = self.write("a.wav", wav(id3(4, {"TIT2": "Ünïcode", "TALB": "Album"}), info))
        t = player_import.read_tags(p)
        self.assertEqual(t["title"], "Ünïcode")
        self.assertEqual(t["artist"], "Café")  # from INFO, Windows-1252
        self.assertEqual(t["album"], "Album")
        self.assertNotIn("art", t)

    def test_rf64(self):
        p = self.write("a.wav", wav(id3(3, {"TIT2": "Big"}), rf64=True))
        self.assertEqual(player_import.read_tags(p)["title"], "Big")

    def test_not_audio(self):
        self.assertEqual(player_import.read_tags(self.write("x.wav", b"junk" * 10)), {})

    def test_expect_and_compare(self):
        self.write("Disc/01.wav", wav(id3(3, {"TIT2": "One", "TPE1": "A", "TALB": "D"})))
        self.write("Disc/01.dsf", dsf(id3(3, {"TIT2": "One"})))
        self.write("Disc/._01.wav", b"AppleDouble")
        want = player_import.expect(self.dir.name, ".wav")
        self.assertEqual(list(want), ["Disc/01.wav"])
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(player_import.compare(want, dict(want)), 0)
            got = {"Disc/01.wav": dict(want["Disc/01.wav"], title="01")}
            self.assertEqual(player_import.compare(want, got), 1)
            self.assertEqual(player_import.compare(want, {}), 1)
        self.assertIn("titles differing: 1", out.getvalue())
        self.assertIn("missing: Disc/01.wav", out.getvalue())

    def test_desktop_session(self):
        with tempfile.NamedTemporaryFile() as f:
            self.assertEqual(player_import.desktop_session(f.name), "")
        self.assertIn("no console", player_import.desktop_session("/nonexistent/console"))
        if os.getuid() != 0:
            self.assertIn("nobody is logged in", player_import.desktop_session("/"))


class Requests(unittest.TestCase):
    def test_count_from_offset(self):
        with tempfile.NamedTemporaryFile("wb", delete=False) as f:
            f.write(b'[x DEBUG fuser::request] FUSE(  2) ino 0x0000000000000001 LOOKUP name "a"\n')
            start = f.tell()
            f.write(b"[x DEBUG fuser::request] FUSE(  3) ino 0x0000000000000001 GETATTR\n")
            f.write(b"[x INFO sacdfs] mounted\n")
            f.write(b"[x DEBUG fuser::request] FUSE( 14) ino 0x0000000000000005 READ fh FileHandle(1)\n")
            f.write(b"[x DEBUG fuser::request] FUSE( 15) ino 0x0000000000000005 READ fh FileHandle(1)\n")
        self.addCleanup(os.unlink, f.name)
        self.assertEqual(fuse_requests.count(f.name), {"LOOKUP": 1, "GETATTR": 1, "READ": 2})
        self.assertEqual(fuse_requests.count(f.name, start), {"GETATTR": 1, "READ": 2})


if __name__ == "__main__":
    unittest.main()
