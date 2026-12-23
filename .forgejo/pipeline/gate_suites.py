#!/usr/bin/env python3
"""Portable gate suites on GitHub-hosted runners (devsys#2522).

The publish mirror posts one commit status `github-suite / <suite>` per portable suite on the internal commit (`portable_suites` of the product entry:
suite -> GitHub check names; account = the mirror's). A candidate-gate job calls this before it runs the same suite on a lab runner:

    gate_suites.py plan --suites a,b --statuses FILE.json [--account merge-bot] [--age-minutes N] [--grace 90] [--cap 240]
    gate_suites.py wait --suites a,b --forgejo URL --repo OWNER/REPO --sha SHA [--token-file F] [...]   (reads the statuses and the commit's date once; never sleeps)

It prints one line per suite: `<suite> github-ok | github-red | wait | lab` and exits 0 (all github-ok), 1 (a suite is red on GitHub), 3 (some suite
must still run on the lab or is not finished), 2 (`wait` cannot tell the commit's age: run the lab suites). Rules (pure, `decide`):
- github-ok: the mirror's status is success: the lab job of that suite is skipped (the saving).
- github-red: failure: the gate is red for it (a suite red on either side is red); the lab job need not run.
- wait: pending, or absent while the commit is younger than the grace (default 90 min: the mirror's 30 min pass, the GitHub run, a spare). The caller
  decides what to do; the helper never sleeps (RULES 12). `wait` takes the age from the commit's
  committer date unless --age-minutes is given; `plan` has no server to ask, there an unknown age counts as young.
- lab: pending for longer than the cap (default 240 min), or absent after the grace (mirror off, or the candidate never published): the suite runs on the lab as before. Nothing is lost.
Only statuses of `account` count, so a job's own token cannot make a suite green.
Hardware-bound suites (perf, soak with fixed resources, GPU, real-device audio) are never listed in `portable_suites`: they always run on the lab."""
import argparse
import datetime
import json
import sys
import urllib.request

CONTEXT = "github-suite / "
GRACE_DEFAULT = 90
CAP_DEFAULT = 240


def decide(statuses, suites, account="merge-bot", age_minutes=None, grace=GRACE_DEFAULT, cap=CAP_DEFAULT):
    """-> {suite: github-ok | github-red | wait | lab}. Pure."""
    out = {}
    for suite in suites:
        cur = None
        for s in sorted(statuses or [], key=lambda x: x.get("id", 0)):
            if s.get("context") == CONTEXT + suite and (s.get("creator") or {}).get("login") == account:
                cur = s
        if cur is None:
            out[suite] = "lab" if age_minutes is not None and age_minutes >= grace else "wait"
        elif cur.get("status") == "success":
            out[suite] = "github-ok"
        elif cur.get("status") == "pending":
            # a named check that never finishes must not hold the gate for ever: after the cap the lab runs the suite
            out[suite] = "lab" if age_minutes is not None and age_minutes >= cap else "wait"
        else:
            out[suite] = "github-red"
    return out


def age_of(commit, now=None):
    """Minutes since the committer date of a Forgejo commit object; None when it has no readable date. Pure with `now`."""
    try:
        t = datetime.datetime.fromisoformat(commit["commit"]["committer"]["date"].replace("Z", "+00:00"))
        return ((now or datetime.datetime.now(datetime.timezone.utc)) - t).total_seconds() / 60
    except (KeyError, TypeError, ValueError, AttributeError):
        return None


def get(a, path):
    req = urllib.request.Request("%s/api/v1/repos/%s/%s" % (a.forgejo.rstrip("/"), a.repo, path))
    if a.token_file:
        with open(a.token_file) as f:
            req.add_header("Authorization", "token " + f.read().strip())
    with urllib.request.urlopen(req, timeout=30) as r:
        return json.load(r)


def code(res):
    if "github-red" in res.values():
        return 1
    return 0 if all(v == "github-ok" for v in res.values()) else 3


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("mode", choices=("plan", "wait"))
    ap.add_argument("--suites", required=True)
    ap.add_argument("--statuses")
    ap.add_argument("--account", default="merge-bot")
    ap.add_argument("--age-minutes", type=float)
    ap.add_argument("--grace", type=float, default=GRACE_DEFAULT)
    ap.add_argument("--cap", type=float, default=CAP_DEFAULT)
    ap.add_argument("--forgejo")
    ap.add_argument("--repo")
    ap.add_argument("--sha")
    ap.add_argument("--token-file")
    a = ap.parse_args(argv)
    if a.mode == "plan":
        statuses = json.load(open(a.statuses))
    else:
        if a.age_minutes is None:
            a.age_minutes = age_of(get(a, "git/commits/%s" % a.sha))
        if a.age_minutes is None:   # without an age neither the grace nor the cap applies and the caller would wait for ever
            print("gate_suites: no readable committer date for %s: run the lab suites" % a.sha, file=sys.stderr)
            return 2
        statuses = get(a, "commits/%s/statuses?limit=100" % a.sha)
    res = decide(statuses, [x for x in a.suites.split(",") if x], a.account, a.age_minutes, a.grace, a.cap)
    for k, v in res.items():
        print(k, v)
    return code(res)


if __name__ == "__main__":
    sys.exit(main())
