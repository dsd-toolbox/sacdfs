#!/usr/bin/env python3
"""Re-run the nightly jobs that GitHub never gave a runner.

Usage: rerun-unstarted.py [--dry-run] WORKFLOW.yml...
Needs GITHUB_REPOSITORY and, except for a dry run, GITHUB_TOKEN with `actions: write`.

GitHub ends a job that finds no free hosted runner ("The job was not acquired by Runner of type
hosted") after about 15 minutes, and the whole run is then red although nothing was tested. For each
workflow this looks at its newest run on main and re-runs the failed jobs if every one of them is
such a job: no runner and no step. If any job failed on a runner, the run is left as it is: that is
a real failure, and a second try must not hide it. After MAX_ATTEMPTS the run stays red as well.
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


def decide(run, jobs):
    """Whether to re-run the failed jobs of `run`, and why (not)."""
    if run["status"] != "completed":
        return False, "still going"
    if run["conclusion"] != "failure":
        return False, f"ended {run['conclusion']}"
    bad = [j for j in jobs if j["conclusion"] not in PASSED]
    if not bad:
        return False, "red, but no job of it is"
    started = [j["name"] for j in bad if j.get("runner_id") or j.get("steps")]
    if started:
        return False, "a real failure, left red: " + ", ".join(started)
    names = ", ".join(j["name"] for j in bad)
    if run["run_attempt"] >= MAX_ATTEMPTS:
        return False, f"no runner in {run['run_attempt']} attempts, left red: {names}"
    return True, f"got no runner in attempt {run['run_attempt']}: {names}"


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
    parser = argparse.ArgumentParser(description="Re-run the nightly jobs that GitHub never gave a runner.")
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
