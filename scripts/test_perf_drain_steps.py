#!/usr/bin/env python3
"""Tests the steps of candidate-gate.yml (job perf) and try.yml that ask the performance host for quiet and give it back.

Each step's shell is cut out of the workflow and run against a fake perf-drain.sh; the real one lives on the host."""
import os
import re
import subprocess
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ASK, BACK = "Ask the host to stop its other runners", "Give the host its other runners back"
FAKE = 'echo "$1 dir=${PERF_REQUEST_DIR-none} id=$PERF_REQUEST_ID state=$PERF_DRAIN_STATE max=${PERF_WAIT_MAX-none}"; exit %d\n'
# workflow, job, limit of the wait in seconds, name of the step that must run between the two
CASES = (("candidate-gate.yml", "perf", 5400, "Reads, 11 alternating rounds"),
         ("try.yml", "try", 1800, "Run the command (FUSE tests enabled)"))


def job_text(workflow, job):
    with open(os.path.join(ROOT, ".forgejo/workflows", workflow), encoding="utf-8") as f:
        return re.search(rf"^  {re.escape(job)}:\n(?:(?:    .*)?\n)+", f.read(), re.MULTILINE).group(0)


def step(text, name):
    """The step whose name starts with `name`: (offset in the job, header, shell)."""
    m = re.search(rf"^      - name: {re.escape(name)}.*\n((?:        .*\n)*?)        run: \|\n((?:          .*\n)+)", text, re.MULTILINE)
    return m.start(), m.group(1), re.sub(r"^ {10}", "", m.group(2), flags=re.MULTILINE)


class PerfDrainSteps(unittest.TestCase):
    def run_step(self, shell, script_exit=None, request=False):
        with tempfile.TemporaryDirectory() as d:
            if script_exit is not None:
                os.mkdir(d + "/perf-drain")
                with open(d + "/perf-drain/perf-drain.sh", "w", encoding="utf-8") as f:
                    f.write(FAKE % script_exit)
            if request:
                os.mkdir(d + "/perf-drain-request")
            env = {k: v for k, v in os.environ.items() if not k.startswith("PERF_")}
            env["PERF_REQUEST_ID"] = "7-x"
            r = subprocess.run(["bash", "-eo", "pipefail", "-c", re.sub(r"(?<![\w.])/perf-drain", d + "/perf-drain", shell)],
                               env=env, capture_output=True, text=True, timeout=20, check=False)
            return r.returncode, r.stdout.replace(d, "")

    def test_ask(self):
        for workflow, job, limit, _ in CASES:
            with self.subTest(workflow):
                shell = step(job_text(workflow, job), ASK)[2]
                line = "wait dir=%s id=7-x state=/perf-drain/state max=" + str(limit) + "\n"
                self.assertEqual(self.run_step(shell, 0, True), (0, line % "/perf-drain-request"))
                code, out = self.run_step(shell, 1, True)
                self.assertEqual(code, 0)
                self.assertIn("::warning::host not fully drained", out)
                if workflow == "try.yml":   # without a request the host never drains for a try, so it must not wait
                    refusal = "::warning::this host takes no request to drain, the command runs beside other jobs\n"
                    self.assertEqual(self.run_step(shell, 0), (0, refusal))
                    self.assertEqual(self.run_step(shell), (0, refusal))
                else:
                    self.assertEqual(self.run_step(shell, 0), (0, line % "none"))
                    self.assertEqual(self.run_step(shell), (0, "no drain on this host\n"))

    def test_give_back(self):
        for workflow, job, _, _ in CASES:
            with self.subTest(workflow):
                _, header, shell = step(job_text(workflow, job), BACK)
                self.assertIn("always()", header)
                line = "done dir=%s id=7-x state=/perf-drain/state max=none\n"
                self.assertEqual(self.run_step(shell, 0, True), (0, line % "/perf-drain-request"))
                self.assertEqual(self.run_step(shell, 2), (0, line % "none"))
                self.assertEqual(self.run_step(shell), (0, ""))

    def test_order_and_one_id(self):
        for workflow, job, _, between in CASES:
            with self.subTest(workflow):
                text = job_text(workflow, job)
                middle = text.index("- name: " + between)
                self.assertLess(step(text, ASK)[0], middle)
                self.assertLess(middle, step(text, BACK)[0])
                self.assertEqual(text.count("PERF_REQUEST_ID:"), 1)
                self.assertLess(text.index("PERF_REQUEST_ID:"), text.index("    steps:"))


if __name__ == "__main__":
    unittest.main()
