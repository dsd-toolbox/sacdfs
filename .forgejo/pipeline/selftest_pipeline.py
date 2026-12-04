"""Checks of pipeline.py that need no server: python3 -I -B .forgejo/pipeline/selftest_pipeline.py"""

import importlib.util
import pathlib
import unittest
from typing import ClassVar

spec = importlib.util.spec_from_file_location("pipeline", pathlib.Path(__file__).with_name("pipeline.py"))
pl = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pl)

HEAD, OLD = "a" * 40, "b" * 40


def review(user, state, commit):
    return {"user": {"login": user}, "state": state, "commit_id": commit}


def want(reviews, reviewers=("a", "b"), author="c", asked=()):
    done = pl.approvers(pl.latest_reviews(reviews), HEAD, author, list(reviewers))
    return [u for u in reviewers if u != author and u not in asked and u not in done]


class Selftest(unittest.TestCase):
    def test_approved_reviewer_is_not_asked_again(self):
        self.assertEqual(want([review("a", "APPROVED", HEAD)]), ["b"])

    def test_stale_approval_is_asked_again(self):
        self.assertEqual(want([review("a", "APPROVED", OLD)]), ["a", "b"])

    def test_change_request_is_asked_again(self):
        self.assertEqual(want([review("a", "REQUEST_CHANGES", HEAD)]), ["a", "b"])

    def test_dismissed_approval_is_asked_again(self):
        self.assertEqual(want([dict(review("a", "APPROVED", HEAD), dismissed=True)]), ["a", "b"])

    def test_evaluate_counts_the_same_approvals(self):
        state, _ = pl.evaluate(["x"], [], [review("a", "APPROVED", HEAD)], HEAD, "c", ["a", "b"], 2)
        self.assertEqual(state, "pending")
        both = [review("a", "APPROVED", HEAD), review("b", "APPROVED", HEAD)]
        state, _ = pl.evaluate(["x"], [], both, HEAD, "c", ["a", "b"], 2)
        self.assertEqual(state, "success")

    def test_verdict_counts_only_from_the_verdict_account(self):
        def st(i, who, state, ctx="candidate-gate / verdict"):
            return {"id": i, "context": ctx, "status": state, "creator": {"login": who}}

        gate, acct = "candidate-gate / verdict", "gate-verdict"
        self.assertIsNone(pl.gate_verdict([st(1, "gitea-actions", "success")], gate, acct))
        self.assertIsNone(pl.gate_verdict([{"id": 1, "context": gate, "status": "success"}], gate, acct))
        mixed = [st(1, acct, "failure"), st(2, "gitea-actions", "success")]
        self.assertEqual(pl.gate_verdict(mixed, gate, acct), "failure")
        self.assertEqual(pl.gate_verdict([st(2, acct, "success"), st(1, acct, "failure")], gate, acct), "success")
        self.assertIsNone(pl.gate_verdict([st(1, acct, "success", "other")], gate, acct))

    def test_github_checks_count_only_from_the_mirror_account(self):
        def st(i, who, state):
            return {
                "id": i,
                "context": "github-checks",
                "status": state,
                "creator": {"login": who},
                "description": "red: a",
            }

        m = "github-mirror"
        self.assertEqual(pl.github_from_status([st(1, "gitea-actions", "success")], m), ("absent", []))
        self.assertEqual(
            pl.github_from_status([st(1, m, "failure"), st(2, "gitea-actions", "success")], m), ("red", ["a"])
        )
        self.assertEqual(pl.github_from_status([st(1, m, "success")], m), ("ok", []))
        self.assertEqual(
            pl.github_from_status([{"id": 1, "context": "github-checks", "status": "success"}], m)[0], "absent"
        )


class StubApi:
    """Records POSTs; `boom` names a call that raises, `get_exc` the exception type of GETs."""

    posts: ClassVar[list] = []
    get_exc = None
    boom_reviewers = False

    def __init__(self, *a):
        pass

    def get(self, path, raw=False):
        if path.endswith("/pulls/1"):
            return {"head": {"sha": HEAD}, "base": {"sha": OLD, "ref": "main"}, "user": {"login": "c"}}
        if StubApi.get_exc:
            raise StubApi.get_exc("boom")
        return ""

    def file(self, repo, path, ref):
        if path.endswith("pipeline.json"):
            return '{"reviewers": ["a", "b"]}'
        return "x\n" if path.endswith("security-paths") else ""

    def pages(self, path):
        if StubApi.get_exc:
            raise StubApi.get_exc("boom")
        if path.endswith("/files"):
            return [{"filename": "x"}]
        return []

    def call(self, method, path, body=None):
        if path.endswith("/requested_reviewers") and StubApi.boom_reviewers:
            raise OSError("timeout")
        StubApi.posts.append((path, body))
        return 201, {}


class SecurityFailClosed(unittest.TestCase):
    def run_cmd(self):
        StubApi.posts = []
        old, pl.Api = pl.Api, StubApi
        try:
            try:
                pl.cmd_security({"API": "", "TOKEN": "", "REPO": "r", "PR": "1"})
                code = 0
            except SystemExit as e:
                code = e.code
        finally:
            pl.Api = old
        return code, [b for p, b in StubApi.posts if "/statuses/" in p]

    def tearDown(self):
        StubApi.get_exc = None
        StubApi.boom_reviewers = False

    def test_failing_reviewer_request_still_leaves_the_status(self):
        StubApi.boom_reviewers = True
        code, statuses = self.run_cmd()
        self.assertEqual(code, 0)
        self.assertEqual([s["state"] for s in statuses], ["pending"])
        self.assertEqual(statuses[0]["context"], "security-approvals")

    def test_unlisted_exception_posts_failure(self):
        import http.client

        StubApi.get_exc = http.client.IncompleteRead
        code, statuses = self.run_cmd()
        self.assertEqual(code, 1)
        self.assertEqual([s["state"] for s in statuses], ["failure"])


if __name__ == "__main__":
    unittest.main()
