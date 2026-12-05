#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""A loopback stand-in for AcoustID and MusicBrainz, for the `tags fetch --acoustid` soak (#296).

Only a sacdfs built with `--features mock-endpoints` asks it, and only when told to:

  scripts/mock-lookup.py [--port 0] [--fail-every N] [--miss-every N] &
  SACDFS_MOCK_ACOUSTID=http://127.0.0.1:PORT/v2/lookup \\
  SACDFS_MOCK_MUSICBRAINZ=http://127.0.0.1:PORT/ws/2 sacdfs tags fetch --acoustid ...

It prints `listening PORT` on its first line. It never reaches the network.

How it makes matches: `tags fetch --acoustid` works one disc at a time, and asks for the
releases AcoustID named only after the last track of the disc. So each lookup adds a recording
(with the duration asked) to the release being built, and names that release; reading that
release from `/ws/2/release/ID` gives back those recordings, in order, as an SACD medium, and
the next lookup starts a new release. A disc whose tracks were all answered then matches; a disc
with tracks left out (under 10 s), or a fingerprint seen before, doesn't: the refusal path.

Faults, for the error paths: `--fail-every N` answers every Nth request with 503 (the client
retries), `--miss-every N` answers every Nth lookup with no result. The other MusicBrainz
searches (barcode, catalogue, name, disc id) find nothing.

`GET /stats` gives the counts as JSON.
"""
import argparse
import hashlib
import json
import sys
import threading
import uuid
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import parse_qs, urlsplit

LOCK = threading.Lock()
STATS = {"requests": 0, "lookups": 0, "misses": 0, "failed": 0, "releases": 0, "searches": 0, "bad": 0}
NS = uuid.UUID("6f0d1c1e-6a8e-4c39-9d4c-2b8f0c6a1f00")


def mbid(*parts) -> str:
    return str(uuid.uuid5(NS, "/".join(str(p) for p in parts)))


class World:
    def __init__(self):
        self.n = 0
        self.building = None  # (release id, [(recording, seconds)])
        self.releases = {}
        self.seen = {}  # fingerprint -> (recording, release)

    def lookup(self, fp: str, seconds: int):
        if fp in self.seen:
            return self.seen[fp]
        if self.building is None:
            self.n += 1
            self.building = (mbid("release", self.n), [])
            self.releases[self.building[0]] = self.building[1]
        rel, tracks = self.building
        rec = mbid("recording", hashlib.sha256(fp.encode()).hexdigest())
        tracks.append((rec, seconds))
        self.seen[fp] = (rec, rel)
        return rec, rel

    def release(self, rid: str):
        if self.building and self.building[0] == rid:
            self.building = None
        tracks = self.releases.get(rid)
        if tracks is None:
            return None
        return {
            "id": rid,
            "title": f"Mock release {rid[:8]}",
            "artist-credit": [{"name": "Mock Artist", "joinphrase": "",
                               "artist": {"id": mbid("artist"), "name": "Mock Artist"}}],
            "date": "2000-01-01",
            "barcode": "",
            "release-group": {"id": mbid("group", rid)},
            "label-info": [],
            "media": [{
                "format": "Hybrid SACD (SACD layer, 2 channels)",
                "tracks": [{"title": f"Track {i}", "length": s * 1000,
                            "artist-credit": [{"name": "Mock Artist", "joinphrase": "",
                                               "artist": {"id": mbid("artist"), "name": "Mock Artist"}}],
                            "recording": {"id": rec, "length": s * 1000, "isrcs": []}}
                           for i, (rec, s) in enumerate(tracks, 1)],
            }],
        }


class Handler(BaseHTTPRequestHandler):
    world: World
    args: argparse.Namespace

    def log_message(self, fmt, *a):
        pass

    def answer(self, status: int, body: dict):
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        url = urlsplit(self.path)
        q = parse_qs(url.query)
        with LOCK:
            if url.path == "/stats":
                return self.answer(200, STATS)
            STATS["requests"] += 1
            if self.args.fail_every and STATS["requests"] % self.args.fail_every == 0:
                STATS["failed"] += 1
                return self.answer(503, {"error": "mock: unavailable"})
            if url.path == "/v2/lookup":
                return self.lookup(q)
            if url.path.startswith("/ws/2/release/"):
                rel = self.world.release(url.path.rsplit("/", 1)[1])
                if rel is None:
                    STATS["bad"] += 1
                    return self.answer(404, {"error": "Not Found"})
                STATS["releases"] += 1
                return self.answer(200, rel)
            if url.path == "/ws/2/release":
                STATS["searches"] += 1
                return self.answer(200, {"count": 0, "offset": 0, "releases": []})
            if url.path.startswith("/ws/2/discid/"):
                STATS["searches"] += 1
                return self.answer(200, {"releases": []})
            STATS["bad"] += 1
            return self.answer(404, {"error": "Not Found"})

    def lookup(self, q):
        fp = q.get("fingerprint", [""])[0]
        try:
            seconds = int(q.get("duration", ["0"])[0])
        except ValueError:
            seconds = 0
        if not q.get("client", [""])[0] or not fp or seconds <= 0:
            STATS["bad"] += 1
            return self.answer(400, {"status": "error", "error": {"code": 2, "message": "mock: bad request"}})
        STATS["lookups"] += 1
        if self.args.miss_every and STATS["lookups"] % self.args.miss_every == 0:
            STATS["misses"] += 1
            return self.answer(200, {"status": "ok", "results": []})
        rec, rel = self.world.lookup(fp, seconds)
        return self.answer(200, {"status": "ok", "results": [{
            "id": mbid("track", rec), "score": 0.95,
            "recordings": [{"id": rec, "releases": [{"id": rel}]}]}]})


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--port", type=int, default=0, help="port on 127.0.0.1 (default: any free one)")
    ap.add_argument("--fail-every", type=int, default=0, help="answer every Nth request with 503")
    ap.add_argument("--miss-every", type=int, default=0, help="answer every Nth lookup with no result")
    args = ap.parse_args()
    Handler.world = World()
    Handler.args = args
    server = HTTPServer(("127.0.0.1", args.port), Handler)
    print(f"listening {server.server_address[1]}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    sys.exit(0)


if __name__ == "__main__":
    main()
