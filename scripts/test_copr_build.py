#!/usr/bin/env python3
"""Tests of packaging/copr-build.py: `python3 -I scripts/test_copr_build.py`. A stand-in for COPR on loopback."""
import base64
import contextlib
import http.server
import importlib.util
import io
import json
import sys
import threading
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("copr_build", ROOT / "packaging" / "copr-build.py")
copr = importlib.util.module_from_spec(spec)
spec.loader.exec_module(copr)

LOGIN, TOKEN = "the-login", "the-token"
CHROOTS = ["fedora-44-x86_64", "fedora-45-aarch64"]


class Copr(http.server.BaseHTTPRequestHandler):
    """COPR's API as far as the script uses it; the server object holds the state."""

    def log_message(self, *args):
        pass

    def answer(self, code, body):
        data = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def allowed(self):
        want = "Basic " + base64.b64encode(f"{LOGIN}:{TOKEN}".encode()).decode()
        if self.headers.get("Authorization") == want:
            return True
        self.answer(401, {"error": "Login invalid/expired."})
        return False

    def do_GET(self):
        s, path = self.server, self.path.split("?")[0]
        if path == "/project":
            self.answer(200, {"chroot_repos": {c: "https://example.org/" for c in CHROOTS}})
        elif path == "/monitor":
            chroots = {c: {"state": "succeeded", "pkg_version": v} for c, v in s.versions.items()}
            self.answer(200, {"packages": [{"name": "sacdfs", "chroots": chroots}]})
        elif path == "/build/list":
            self.answer(200, {"items": s.builds})
        elif path == "/auth-check":
            if self.allowed():
                self.answer(200, {"name": "someone"})
        elif path == "/build/7":
            state = s.states.pop(0) if len(s.states) > 1 else s.states[0]
            if state == "away":
                self.answer(503, {"error": "away"})
                return
            if state == "succeeded":
                s.versions.update(s.result)
            self.answer(200, {"id": 7, "state": state})
        else:
            self.answer(404, {"error": path})

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if self.allowed():
            self.server.posts.append((self.path, body))
            self.answer(self.server.post_code, {"items": [{"id": 7}]})


class CoprBuild(unittest.TestCase):
    def setUp(self):
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Copr)
        self.server.versions = dict.fromkeys(CHROOTS, "0.11.1-1")
        self.server.result = dict.fromkeys(CHROOTS, "0.12.5-1")
        self.server.builds, self.server.posts, self.server.post_code = [], [], 200
        self.server.states = ["pending", "running", "succeeded"]
        threading.Thread(target=self.server.serve_forever, kwargs={"poll_interval": 0.01}, daemon=True).start()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)
        for name, value in (("API", f"http://127.0.0.1:{self.server.server_port}"), ("POLL_SECONDS", 0)):
            patch = mock.patch.object(copr, name, value)
            patch.start()
            self.addCleanup(patch.stop)

    def run_it(self, version="0.12.5", login=LOGIN, token=TOKEN):
        out = io.StringIO()
        with mock.patch.dict("os.environ", {"COPR_LOGIN": login, "COPR_TOKEN": token}), contextlib.redirect_stdout(out):
            code = copr.main([version])
        if token:
            self.assertNotIn(token, out.getvalue())
        return code, out.getvalue()

    def test_the_released_source_rpm_is_built_and_waited_for(self):
        code, out = self.run_it()
        self.assertEqual(code, 0, out)
        self.assertEqual(self.server.posts, [("/build/create/url", {
            "ownername": "aclater", "projectname": "sacdfs",
            "pkgs": ["https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.5/sacdfs-0.12.5-1.src.rpm"]})])
        self.assertIn("COPR has sacdfs 0.12.5 for every system", out)

    def test_a_version_that_is_there_is_left_alone_without_a_token(self):
        self.server.versions = dict(self.server.result)
        code, out = self.run_it(login="", token="")
        self.assertEqual((code, self.server.posts), (0, []), out)

    def test_a_build_under_way_is_waited_for_not_started_twice(self):
        self.server.builds = [{"id": 7, "state": "running", "source_package": {"version": "0.12.5-1"}}]
        code, out = self.run_it()
        self.assertEqual((code, self.server.posts), (0, []), out)

    def test_other_builds_do_not_count(self):
        self.server.builds = [{"id": 5, "state": "failed", "source_package": {"version": "0.12.5-1"}},
                              {"id": 6, "state": "running", "source_package": {"version": None}}]
        code, out = self.run_it()
        self.assertEqual((code, len(self.server.posts)), (0, 1), out)

    def test_a_failed_build_is_red(self):
        self.server.states = ["failed"]
        code, out = self.run_it()
        self.assertEqual(code, 1)
        self.assertIn("ended as failed", out)

    def test_a_system_without_the_version_is_red(self):
        del self.server.result["fedora-45-aarch64"]
        code, out = self.run_it()
        self.assertEqual(code, 1)
        self.assertIn("do not have 0.12.5: fedora-45-aarch64", out)

    def test_a_refused_or_missing_token_says_what_to_do(self):
        code, out = self.run_it(token="old")
        self.assertEqual((code, self.server.posts), (1, []))
        self.assertIn("180 days", out)
        code, out = self.run_it(login="", token="")
        self.assertEqual((code, self.server.posts), (1, []))
        self.assertIn("are not set", out)

    def test_a_refused_build_is_sent_once(self):
        self.server.post_code = 400
        code, out = self.run_it()
        self.assertEqual((code, len(self.server.posts)), (1, 1))
        self.assertIn("HTTP 400", out)

    def test_short_outages_while_waiting_are_borne_long_ones_are_not(self):
        self.server.states = ["away", "running", "away", "succeeded"]
        self.assertEqual(self.run_it()[0], 0)
        self.server.versions = dict.fromkeys(CHROOTS, "0.11.1-1")
        self.server.states = ["away"]
        code, out = self.run_it()
        self.assertEqual(code, 1)
        self.assertIn("does not answer", out)

    def test_the_wait_has_an_end(self):
        self.server.states = ["running"]
        with mock.patch.object(copr, "WAIT_SECONDS", 0):
            code, out = self.run_it()
        self.assertEqual(code, 1)
        self.assertIn("has not ended", out)

    def test_only_a_final_version(self):
        for version in ("0.12.5-rc1", "v0.12.5", "0.12"):
            code, out = self.run_it(version)
            self.assertEqual((code, self.server.posts), (1, []), out)


if __name__ == "__main__":
    unittest.main()
