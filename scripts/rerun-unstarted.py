#!/usr/bin/env python3
"""Re-run the nightly jobs that GitHub itself stopped: no runner, or no artifact download.

Usage: rerun-unstarted.py [--dry-run] WORKFLOW.yml...
Needs GITHUB_REPOSITORY and, except for a dry run, GITHUB_TOKEN with `actions: write`.

GitHub ends a job that finds no free hosted runner ("The job was not acquired by Runner of type
hosted") after about 15 minutes, and the whole run is then red although nothing was tested. A job can
also fail because the download of an artifact from GitHub times out. For each workflow this looks at
its newest run on main and re-runs the failed jobs if every one of them is such a job: no runner and
no step, or no failed step but the download. If any job failed in another step, the run is left as it
is: that is a real failure, and a second try must not hide it. After MAX_ATTEMPTS the run stays red
as well, so an artifact that is really missing is still reported.
"""
import argparse
import json
import os
import sys
import urllib.request

API = "https://api.github.com"
# Counted by GitHub for the run, whoever asked for the attempt. Up to three quick repeats, half an hour
# apart, can come from outside this script; the rest leaves it four tries of its own, hours apart.
MAX_ATTEMPTS = 8
PASSED = ("success", "skipped", "neutral")
DOWNLOAD = "Run actions/download-artifact@"  # GitHub's name for such a step without a name of its own


def fault(job):
    """What GitHub did to the red `job`, or None if the job failed by itself."""
    steps = job.get("steps") or []
    if not job.get("runner_id") and not steps:
        return "got no runner"
    bad = [s for s in steps if s["conclusion"] not in PASSED]
    if job["conclusion"] == "failure" and bad and all(
            s["conclusion"] == "failure" and s["name"].startswith(DOWNLOAD) for s in bad):
        return "could not download an artifact"
    return None


def decide(run, jobs):
    """Whether to re-run the failed jobs of `run`, and why (not)."""
    if run["status"] != "completed":
        return False, "still going"
    if run["conclusion"] != "failure":
        return False, f"ended {run['conclusion']}"
    bad = [j for j in jobs if j["conclusion"] not in PASSED]
    if not bad:
        return False, "red, but no job of it is"
    real = [j["name"] for j in bad if not fault(j)]
    if real:
        return False, "a real failure, left red: " + ", ".join(real)
    faults = ", ".join(f"{j['name']} {fault(j)}" for j in bad)
    if run["run_attempt"] >= MAX_ATTEMPTS:
        return False, f"attempt {run['run_attempt']} was the last, left red: {faults}"
    return True, f"attempt {run['run_attempt']}: {faults}"


def call(path, method="GET"):
    headers = {"Accept": "application/vnd.github+json", "User-Agent": "rerun-unstarted"}
    token = os.environ.get("GITHUB_TOKEN")
    if token:
        headers["Authorization"] = f"Bearer {token}"
    request = urllib.request.Request(API + path, method=method, headers=headers)
    with urllib.request.urlopen(request, timeout=60) as answer:
        return json.loads(answer.read() or b"{}")


def all_jobs(runs, run_id):
    jobs, page = [], 1
    while True:
        # Without a filter the server lists each job's latest attempt only.
        answer = call(f"{runs}/{run_id}/jobs?per_page=100&page={page}")
        jobs += answer["jobs"]
        if not answer["jobs"] or len(jobs) >= answer["total_count"]:
            return jobs
        page += 1


def main():
    parser = argparse.ArgumentParser(description="Re-run the nightly jobs that GitHub itself stopped.")
    parser.add_argument("--dry-run", action="store_true", help="say what would be done, change nothing")
    parser.add_argument("workflows", nargs="+", metavar="WORKFLOW.yml")
    args = parser.parse_args()
    actions = f"/repos/{os.environ['GITHUB_REPOSITORY']}/actions"
    for workflow in args.workflows:
        newest = call(f"{actions}/workflows/{workflow}/runs?branch=main&per_page=1")["workflow_runs"]
        if not newest:
            print(f"{workflow}: no run on main")
            continue
        run = newest[0]
        jobs = all_jobs(f"{actions}/runs", run["id"]) if run["conclusion"] == "failure" else []
        again, why = decide(run, jobs)
        print(f"{workflow}: run {run['id']}: {why}")
        if again and not args.dry_run:
            call(f"{actions}/runs/{run['id']}/rerun-failed-jobs", "POST")
            print(f"{workflow}: run {run['id']}: started again")
    return 0


if __name__ == "__main__":
    sys.exit(main())
