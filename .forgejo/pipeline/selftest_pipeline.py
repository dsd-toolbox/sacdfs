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
        self.assertEqual(pl.github_from_status([st(1, "gitea-actions", "success")], m), ("absent", ["gitea-actions"]))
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


ng_spec = importlib.util.spec_from_file_location("nightly_gate", pathlib.Path(__file__).with_name("nightly_gate.py"))
ng = importlib.util.module_from_spec(ng_spec)
ng_spec.loader.exec_module(ng)


class ArmWatch(unittest.TestCase):
    NOW = 1_800_000_000

    def run_of(self, rid, event="schedule", branch="main", status="success"):
        return {"id": rid, "path": "arm64.yml@refs/heads/main", "event": event, "prettyref": branch, "status": status, "created": self.NOW - 3600}

    def test_newer_dispatch_on_another_branch_is_ignored(self):
        runs = [self.run_of(9, "workflow_dispatch", "proof"), self.run_of(8, "push", "proof"), self.run_of(5, status="failure")]
        verdict, run = ng.arm_verdict(runs, self.NOW, workflow="arm64.yml", branch="main")
        self.assertEqual((verdict, run["id"]), ("red", 5))

    def test_only_unscheduled_runs_is_missing(self):
        verdict, _ = ng.arm_verdict([self.run_of(9, "workflow_dispatch")], self.NOW, workflow="arm64.yml", branch="main")
        self.assertEqual(verdict, "missing")

    def test_scheduled_run_on_another_branch_is_ignored(self):
        verdict, _ = ng.arm_verdict([self.run_of(9, branch="proof")], self.NOW, workflow="arm64.yml", branch="main")
        self.assertEqual(verdict, "missing")

    def test_notice_only_run_did_not_run_the_legs(self):
        self.assertFalse(ng.arm_legs_ran({"jobs": [{"name": "arm64 legs skipped (no lab arm64 runner yet)", "conclusion": "success"}]}))
        self.assertFalse(ng.arm_legs_ran(None))
        self.assertTrue(ng.arm_legs_ran([{"name": "tests (arm64)", "conclusion": "success"}]))
        self.assertFalse(ng.arm_legs_ran([{"name": "tests (arm64)", "conclusion": "failure"}]))

    def test_notice_only_green_run_leaves_the_open_issue_open(self):
        calls = []

        def fake_soft(api, token, method, path):
            if path.endswith("/jobs"):
                return {"jobs": [{"name": "arm64 legs skipped (no lab arm64 runner yet)", "conclusion": "success"}]}
            if path.startswith("/repos/r/actions/runs"):
                return {"workflow_runs": [self.run_of(7)]}
            return {"default_branch": "main"}

        def fake_call(api, token, method, path, body=None):
            calls.append((method, path))
            return [{"number": 3, "title": ng.ARM_TITLE}]

        saved = (ng.soft, ng.call, ng.open_issues, ng.ARM_WORKFLOW)
        ng.soft, ng.call, ng.open_issues, ng.ARM_WORKFLOW = fake_soft, fake_call, (lambda *a: [{"number": 3, "title": ng.ARM_TITLE}]), "arm64.yml"
        try:
            code = ng.run_arm("http://x", "r", "t", wait=0, now=lambda: self.NOW)
        finally:
            ng.soft, ng.call, ng.open_issues, ng.ARM_WORKFLOW = saved
        self.assertEqual(code, 0)
        self.assertEqual([c for c in calls if c[0] in ("PATCH", "POST")], [])


if __name__ == "__main__":
    unittest.main()
