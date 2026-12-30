#!/usr/bin/env python3
"""Tests of scripts/rerun-unstarted.py: `python3 -I scripts/test_rerun_unstarted.py`. No network."""
import contextlib
import importlib.util
import io
import os
import sys
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("rerun_unstarted", ROOT / "scripts" / "rerun-unstarted.py")
rerun = importlib.util.module_from_spec(spec)
spec.loader.exec_module(rerun)

PASSED = {"name": "linux", "conclusion": "success", "runner_id": 7, "steps": [{"name": "x", "conclusion": "success"}]}
UNSTARTED = {"name": "mac", "conclusion": "cancelled", "runner_id": 0, "steps": []}
FAILED = {"name": "intel", "conclusion": "failure", "runner_id": 8, "steps": [{"name": "x", "conclusion": "failure"}]}
SKIPPED = {"name": "after", "conclusion": "skipped", "runner_id": 0, "steps": []}
DOWNLOAD = {"name": "Run actions/download-artifact@9000827c", "conclusion": "failure"}
NO_ARTIFACT = {"name": "arm", "conclusion": "failure", "runner_id": 9, "steps": [
    {"name": "The tests", "conclusion": "success"}, DOWNLOAD, {"name": "Compare", "conclusion": "skipped"}]}


def run(**changes):
    return {"id": 5, "status": "completed", "conclusion": "failure", "run_attempt": 1, **changes}


class Decide(unittest.TestCase):
    def test_a_job_without_a_runner_is_run_again(self):
        self.assertTrue(rerun.decide(run(), [PASSED, UNSTARTED, SKIPPED])[0])

    def test_a_failed_artifact_download_is_run_again(self):
        self.assertTrue(rerun.decide(run(), [PASSED, NO_ARTIFACT])[0])
        again, why = rerun.decide(run(), [UNSTARTED, NO_ARTIFACT])
        self.assertTrue(again)
        self.assertIn("mac got no runner, arm could not download an artifact", why)
        self.assertFalse(rerun.decide(run(), [NO_ARTIFACT, FAILED])[0])
        self.assertFalse(rerun.decide(run(run_attempt=rerun.MAX_ATTEMPTS), [NO_ARTIFACT])[0])

    def test_a_download_beside_another_failed_step_is_a_real_failure(self):
        for conclusion in ("failure", "cancelled", None):
            steps = [{"name": "The tests", "conclusion": conclusion}, DOWNLOAD]
            self.assertFalse(rerun.decide(run(), [{**NO_ARTIFACT, "steps": steps}])[0])
        # A job that ran into its time limit during the download.
        steps = [{**DOWNLOAD, "conclusion": "cancelled"}]
        self.assertFalse(rerun.decide(run(), [{**NO_ARTIFACT, "conclusion": "cancelled", "steps": steps}])[0])

    def test_a_real_failure_is_left_red(self):
        for jobs in ([FAILED], [UNSTARTED, FAILED], [{**FAILED, "runner_id": None}], [{**FAILED, "steps": []}]):
            again, why = rerun.decide(run(), jobs)
            self.assertFalse(again)
            self.assertIn("intel", why)

    def test_other_runs_are_left_alone(self):
        self.assertFalse(rerun.decide(run(conclusion="success"), [PASSED])[0])
        self.assertFalse(rerun.decide(run(conclusion="cancelled"), [UNSTARTED])[0])
        self.assertFalse(rerun.decide(run(status="queued", conclusion=None), [])[0])
        self.assertFalse(rerun.decide(run(), [PASSED])[0])

    def test_the_attempts_are_limited(self):
        self.assertTrue(rerun.decide(run(run_attempt=rerun.MAX_ATTEMPTS - 1), [UNSTARTED])[0])
        self.assertFalse(rerun.decide(run(run_attempt=rerun.MAX_ATTEMPTS), [UNSTARTED])[0])

    def test_quick_repeats_from_elsewhere_leave_tries_over(self):
        # The nightly run plus three repeats within two hours: the shortage can outlast them.
        self.assertTrue(rerun.decide(run(run_attempt=4), [PASSED, UNSTARTED])[0])


class Main(unittest.TestCase):
    def posts(self, jobs, *options):
        """The paths posted to for one workflow whose newest run is red with `jobs`, one job a page."""
        posted = []

        def call(path, method="GET"):
            if method == "POST":
                posted.append(path)
                return {}
            if "/workflows/" in path:
                return {"workflow_runs": [run()]}
            page = int(path.rsplit("=", 1)[1])
            return {"total_count": len(jobs), "jobs": jobs[page - 1:page]}

        with mock.patch.object(rerun, "call", call), \
                mock.patch.dict(os.environ, {"GITHUB_REPOSITORY": "o/r"}), \
                mock.patch.object(sys, "argv", ["x", *options, "w.yml"]), \
                contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(rerun.main(), 0)
        return posted

    def test_posts_once_for_an_unstarted_job(self):
        self.assertEqual(self.posts([PASSED, UNSTARTED]), ["/repos/o/r/actions/runs/5/rerun-failed-jobs"])

    def test_a_failure_on_a_later_page_counts(self):
        self.assertEqual(self.posts([UNSTARTED, FAILED]), [])

    def test_a_dry_run_posts_nothing(self):
        self.assertEqual(self.posts([UNSTARTED], "--dry-run"), [])


if __name__ == "__main__":
    unittest.main()
