#!/usr/bin/env python3
# ruff: noqa: SIM115, PLW1510
"""Performance gate of the candidate against the previous release on one quiet host (the single-slot
lab-perf-fuse runner): scripts/bench_compare.py (reads of DST stereo, DST multichannel and plain DSD from
the corpus, 11 alternating rounds, medians, builds swapped each round), then the verdict:
  exit 0  valid and no workload more than 10 % slower
  exit 1  valid and a workload more than 10 % slower (explain it or fix it: docs/test-plan.md exit criteria)
  exit 2  INVALID: the host was busy (CPU used by other processes, read from /proc/stat minus our own
          children's, over 1.0 CPU on average during the run or in a 10 s sample before or after)
    perf.py PREVIOUS CANDIDATE OUT.json     (run in the source tree; ROUNDS=11 FOREIGN_MAX_CPUS=1.0)
"""
import json
import os
import resource
import subprocess
import sys
import time


def jiffies():
    v = list(map(int, open("/proc/stat").readline().split()[1:]))
    return sum(v[:3]) + sum(v[5:8])  # user nice system irq softirq steal


def own():
    r = resource.getrusage(resource.RUSAGE_CHILDREN)
    return (r.ru_utime + r.ru_stime) * os.sysconf("SC_CLK_TCK")


def idle(sec=10):
    a, t = jiffies(), time.time()
    time.sleep(sec)
    return (jiffies() - a) / os.sysconf("SC_CLK_TCK") / (time.time() - t)


def thermal():
    import glob
    n = 0
    for f in glob.glob("/sys/devices/system/cpu/cpu*/thermal_throttle/*_throttle_count"):
        try:
            n += int(open(f).read())
        except OSError:
            pass
    return n


def main():
    prev, cand, out = sys.argv[1:4]
    rounds = os.environ.get("ROUNDS", "11")
    fmax = float(os.environ.get("FOREIGN_MAX_CPUS", "1.0"))
    res = {"nproc": os.cpu_count(), "loadavg_start": open("/proc/loadavg").read().split()[:3], "thermal_start": thermal(),
           "idle_cpus_start": idle()}
    j0, o0, t0 = jiffies(), own(), time.time()
    p = subprocess.run([sys.executable, "-I", "scripts/bench_compare.py", "--base", prev, "--head", cand, "--rounds", rounds,
                        "--measure", "python3 -I scripts/bench_workload.py", "dst-stereo", "dst-multichannel", "plain-dsd"],
                       capture_output=True, text=True)
    wall = time.time() - t0
    hz = os.sysconf("SC_CLK_TCK")
    foreign = ((jiffies() - j0) - (own() - o0)) / hz / wall
    print(p.stdout, p.stderr, sep="\n")
    res.update(foreign_cpus_during=foreign, idle_cpus_end=idle(), loadavg_end=open("/proc/loadavg").read().split()[:3],
               thermal_end=thermal(), wall_seconds=wall, bench_rc=p.returncode, report=p.stdout)
    bad = [k for k, v in (("start", res["idle_cpus_start"]), ("during", foreign), ("end", res["idle_cpus_end"])) if v > fmax]
    res["valid"] = not bad
    slower = [l for l in p.stdout.splitlines() if "**SLOWER**" in l]
    res["slower"] = slower
    json.dump(res, open(out, "w"), indent=1)
    print(json.dumps({k: v for k, v in res.items() if k != "report"}, indent=1))
    if p.returncode:
        print("bench_compare failed", file=sys.stderr)
        return 1
    if bad:
        print("PERF RESULT INVALID: the host was busy at: " + ", ".join(bad), file=sys.stderr)
        return 2
    if slower:
        print("PERF REGRESSION over 10 %:\n" + "\n".join(slower), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
