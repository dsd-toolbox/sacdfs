#!/usr/bin/env python3
"""Tests of .forgejo/pipeline/pipeline.py (Api.pages, the security gate input check): `python3 -I scripts/test_pipeline.py`."""

import importlib.util
import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("pipeline", Path(__file__).resolve().parent.parent / ".forgejo" / "pipeline" / "pipeline.py")
pipeline = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pipeline)

DIFF = "diff --git a/src/x.rs b/src/x.rs\n--- a/src/x.rs\n+++ b/src/x.rs\n@@ -1 +1 @@\n-a\n+b\n"


class QuietTime(unittest.TestCase):
    def rc(self, **kw):
        commits = [("fix: a", "fix: a")]
        return pipeline.decide(commits, ["v1.0.0"], [], "1.0.1", "## 1.0.1\n", None, **kw)

    def test_young_tip_waits(self):
        self.assertEqual(self.rc(quiet=30, age=5)[0], "wait")

    def test_old_tip_tags(self):
        self.assertEqual(self.rc(quiet=30, age=31), ("rc", "1.0.1"))

    def test_off_or_unknown_age_tags(self):
        self.assertEqual(self.rc(quiet=0, age=1)[0], "rc")
        self.assertEqual(self.rc(quiet=30, age=None)[0], "rc")


class Classify(unittest.TestCase):
    def test_plain_and_wrapped_subjects(self):
        self.assertEqual(pipeline.classify([("fix: a", "")]), "patch")
        self.assertEqual(pipeline.classify([("sacdfs-work: PR#56 fix: a", "")]), "patch")
        self.assertEqual(pipeline.classify([("sacdfs-work: PR#56 feat(x): a", "")]), "minor")
        self.assertEqual(pipeline.classify([("sacdfs-work: PR#56 feat!: a", "")]), "breaking")

    def test_other_types_do_not_count(self):
        self.assertIsNone(pipeline.classify([("sacdfs-work: PR#56 engine: keep FrameBuf raw", ""), ("tests: x", "")]))


class ReleaseCommits(unittest.TestCase):
    @staticmethod
    def c(msg, n):
        return {"commit": {"message": msg}, "parents": [{}] * n}

    def test_wrapped_merge_proposes_patch(self):
        got = pipeline.release_commits([self.c("tests: x", 1), self.c("sacdfs-work: PR#9 fix: y\n\nbody", 2)])
        self.assertEqual(pipeline.classify(got), "patch")

    def test_plain_merge_ignored(self):
        got = pipeline.release_commits([self.c("Merge branch 'fix: z' into main", 2)])
        self.assertEqual(got, [])
        self.assertIsNone(pipeline.classify(got))


class Stub(pipeline.Api):
    def __init__(self, bodies):
        self.bodies = list(bodies)

    def get(self, path, raw=False):
        return self.bodies.pop(0)


def old_pages_line(chunk):
    """The line before the fix: `(chunk or {})` only guarded the dict case, not a null list page."""
    return chunk if isinstance(chunk, list) else chunk.get("commits") or []


class PagesTest(unittest.TestCase):
    def test_old_line_raised_on_null(self):
        with self.assertRaises(AttributeError):
            old_pages_line(None)

    def test_null_page_is_empty(self):
        self.assertEqual(Stub([None]).pages("/x"), [])

    def test_pages_continue(self):
        full = [{"i": i} for i in range(50)]
        self.assertEqual(len(Stub([full, None]).pages("/x")), 50)


class GateTest(unittest.TestCase):
    def gate(self, files, diff):
        """The gate's steps on already-fetched inputs -> state."""
        try:
            pipeline.check_files(files, diff)
        except ValueError:
            return "failure"
        names = [f["filename"] for f in files]
        touched = pipeline.path_hits(names, pipeline.read_patterns("src/**\n"))
        return pipeline.evaluate(touched, pipeline.lock_additions(diff), [], "h", "a", ["r1", "r2"], 2)[0]

    def test_null_files_nonempty_diff_not_success(self):
        files = Stub([None]).pages("/files")
        self.assertNotEqual(self.gate(files, DIFF), "success")

    def test_null_files_empty_diff_success(self):
        files = Stub([None]).pages("/files")
        self.assertEqual(self.gate(files, ""), "success")

    def test_security_path_without_approvals_not_success(self):
        self.assertNotEqual(self.gate([{"filename": "src/x.rs"}], DIFF), "success")


class VerdictTest(unittest.TestCase):
    GATE, ACCT = "candidate-gate / verdict", "gate-verdict"

    def st(self, i, who, state, ctx=GATE):
        return {"id": i, "context": ctx, "status": state, "creator": {"login": who}}

    def test_verdict_counts_only_from_the_verdict_account(self):
        g, a = self.GATE, self.ACCT
        self.assertIsNone(pipeline.gate_verdict([self.st(1, "gitea-actions", "success")], g, a))
        self.assertIsNone(pipeline.gate_verdict([{"id": 1, "context": g, "status": "success"}], g, a))
        mixed = [self.st(1, a, "failure"), self.st(2, "gitea-actions", "success")]
        self.assertEqual(pipeline.gate_verdict(mixed, g, a), "failure")
        self.assertEqual(pipeline.gate_verdict([self.st(2, a, "success"), self.st(1, a, "failure")], g, a), "success")
        self.assertIsNone(pipeline.gate_verdict([self.st(1, a, "success", "other")], g, a))

    def run_tag(self, statuses):
        """cmd_tag on a stub server where only the verdict statuses vary -> list of POSTed tag names."""
        posted = []
        tip = "c" * 40

        class Srv(pipeline.Api):
            def __init__(self, base, token):
                pass

            def get(self, path, raw=False):
                if path.endswith("/statuses?limit=100"):
                    return statuses
                if "/compare/" in path:
                    return {"commits": [{"parents": [1], "commit": {"message": "fix: x"}}]}
                if "/branches/" in path:
                    return {"commit": {"id": tip}}
                return {"default_branch": "main"}

            def pages(self, path):
                return [{"name": "v1.0.0", "commit": {"sha": "d" * 40}}, {"name": "v1.0.1-rc1", "commit": {"sha": tip}}]

            def file(self, repo, path, ref):
                if path == "Cargo.toml":
                    return '[package]\nversion = "1.0.1"\n'
                if path == "CHANGELOG.md":
                    return "## 1.0.1\n"
                return "{}"

            def call(self, method, path, body=None, raw=False):
                posted.append((body or {}).get("tag_name"))
                return 201, {}

        old, pipeline.Api = pipeline.Api, Srv
        try:
            pipeline.cmd_tag({"API": "x", "TOKEN": "t", "REPO": "o/r"})
        finally:
            pipeline.Api = old
        return posted

    def test_success_from_another_account_makes_no_tag(self):
        self.assertEqual(self.run_tag([self.st(1, "gitea-actions", "success")]), [])

    def test_success_from_the_verdict_account_makes_the_tag(self):
        self.assertEqual(self.run_tag([self.st(1, self.ACCT, "success")]), ["v1.0.1"])


class SecurityPendingIsNotAFailure(unittest.TestCase):
    """Missing approvals are `pending`; the reviewer request answering 422 must not fail the job."""

    class Fake:
        def __init__(self, request_code):
            self.request_code, self.posts = request_code, []

        def get(self, path, raw=False):
            if path.endswith(".diff"):
                return DIFF
            return {"head": {"sha": "h"}, "base": {"sha": "b", "ref": "main"}, "user": {"login": "dev"}, "requested_reviewers": []}

        def pages(self, path):
            return [{"filename": "src/x.rs", "status": "modified"}] if path.endswith("/files") else []

        def file(self, repo, path, ref):
            if path.endswith("pipeline.json"):
                return '{"reviewers": ["r1"], "need": 1}'
            return "src/**\n" if path.endswith("security-paths") else ""

        def call(self, method, path, body=None, raw=False):
            if path.endswith("/statuses/h"):
                self.posts.append(body)
                return 201, {}
            if path.endswith("/requested_reviewers"):
                return self.request_code, {}
            return 200, {}

    def run_sec(self, code):
        fake, old = self.Fake(code), pipeline.Api
        pipeline.Api = lambda *a: fake
        try:
            pipeline.cmd_security({"API": "x", "TOKEN": "t", "REPO": "o/r", "PR": "1"})
        finally:
            pipeline.Api = old
        return fake.posts

    def test_request_refused_keeps_the_job_green(self):
        for code in (201, 422, 500):
            posts = self.run_sec(code)  # must not raise SystemExit
            self.assertEqual(posts[0]["state"], "pending")


if __name__ == "__main__":
    unittest.main()
