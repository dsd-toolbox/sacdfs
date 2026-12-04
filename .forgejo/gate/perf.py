#!/usr/bin/env python3
# ruff: noqa: SIM115, PLW1510
"""Performance gate of the candidate against the previous release on one quiet host (the single-slot
lab-perf-fuse runner): scripts/bench_compare.py (reads of DST stereo, DST multichannel and plain DSD from
the corpus, 11 alternating rounds, medians, builds swapped each round), then the verdict:
  exit 0  valid and no workload more than 10 % slower
  exit 1  valid and a workload more than 10 % slower (explain it or fix it: docs/test-plan.md exit criteria)
  exit 2  INVALID: the host was busy (CPU used by other processes, read from /proc/stat minus the job
          container's own (its control group, so the mounted daemons count as ours), over 1.0 CPU on
          average in a 10 s sample before or after the run, or over 1.0 + HOST_MOUNT_CPUS during it:
          the host's own handling of our mounts, see below) in every attempt
The host has other runners. A measurement takes about two minutes, so the gate does not give up at the
first busy sample (4 Dec 2026: three runs INVALID, each with the candidate within 1.5 % of the release):
it waits for a quiet sample before it measures (up to QUIET_WAIT seconds per attempt) and measures again
when the host turned busy during the run, up to ATTEMPTS times. The rule for a valid result is unchanged:
only a measurement the host was quiet for, before, during and after, counts; every attempt is in OUT.json.
    perf.py PREVIOUS CANDIDATE OUT.json     (run in the source tree; ROUNDS=11 FOREIGN_MAX_CPUS=1.0
                                             ATTEMPTS=5 QUIET_WAIT=1200 HOST_MOUNT_CPUS=1.25)
    perf.py --selftest                      (the attempt rule against built samples; no measurement)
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


def container_cpu_file():
    """The cpu.stat of this job container's own control group, or None when that cannot be told for sure: only
    inside a container (podman or docker marker file) whose control-group namespace is its own (/proc/self/cgroup
    says `0::/`), so the file counts this container and nothing else. Anywhere else the root file would be the
    whole host, and all load would look like ours."""
    try:
        inside = os.path.exists("/run/.containerenv") or os.path.exists("/.dockerenv")
        if inside and open("/proc/self/cgroup").read().strip() == "0::/" and "usage_usec" in open("/sys/fs/cgroup/cpu.stat").read():
            return "/sys/fs/cgroup/cpu.stat"
    except OSError:
        pass
    return None


def own():
    """CPU time of the measurement itself, in clock ticks. The mounts under test are daemons: they leave the
    process tree of this script, so getrusage(RUSAGE_CHILDREN) never sees their CPU time and it was counted as
    load by others (4 Dec 2026: 3.1 to 4.1 "foreign" CPUs in every run, on an idle host too, so the gate was
    INVALID every time). The job container's control group counts every process of the job, daemons included."""
    f = container_cpu_file()
    if f:
        usec = int(next(l.split()[1] for l in open(f) if l.startswith("usage_usec")))
        return usec / 1e6 * os.sysconf("SC_CLK_TCK")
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


# What the HOST itself spends on our mounts while we measure, outside the job container: every mount and unmount
# is a kernel event that the host's systemd-udevd (and systemd's mount tracking) handles, and a round makes 580.
# Measured on the performance runner's host, otherwise idle (4 Dec 2026, rc15 gate, job 14376: quiet before and
# after at 0.09 to 0.11 CPUs; during 1.17, 1.19, 1.22, 1.22 in four attempts; `top` on the host in the same
# minute: systemd-udevd at 88 % of a CPU, nothing else above 5 %). It is caused by the measurement, is the same
# for both builds (they alternate), and cannot be seen from inside the container, so it is allowed for during the
# run only, on top of FOREIGN_MAX_CPUS. Before and after the run the limit stays FOREIGN_MAX_CPUS.
HOST_MOUNT_CPUS = "1.25"


def attempts_rule(measure, sample, fmax, attempts, wait, now=time.time, log=print, during_extra=0.0):
    """Up to `attempts` measurements. Before each: sample() (foreign CPUs over a short time) is repeated until it
    is at most fmax or `wait` seconds have passed. measure(start_sample) -> dict with idle_cpus_start,
    foreign_cpus_during, idle_cpus_end, bench_rc (and whatever else). The first attempt that is valid (before and
    after at most fmax, during at most fmax + during_extra) or whose bench failed ends the loop.
    -> (the last attempt, all attempts)."""
    done = []
    for n in range(1, attempts + 1):
        t0, s0 = now(), sample()
        while s0 > fmax and now() - t0 < wait:
            log(f"attempt {n}: the host is busy ({s0:.2f} foreign CPUs), waiting for a quiet sample")
            s0 = sample()
        res = measure(s0)
        limits = (("start", res["idle_cpus_start"], fmax), ("during", res["foreign_cpus_during"], fmax + during_extra), ("end", res["idle_cpus_end"], fmax))
        bad = [k for k, v, lim in limits if v > lim]
        res.update(attempt=n, busy_at=bad, valid=not bad, limit_during=fmax + during_extra)
        done.append(res)
        if not bad or res.get("bench_rc"):
            break
        log(f"attempt {n} of {attempts} INVALID: the host was busy at: {', '.join(bad)}")
    return done[-1], done


def perf_cores():
    """CPUs to pin the measurement to: PERF_CPUS if set, else the performance cores of a hybrid CPU (the kernel
    lists them in /sys/devices/cpu_core/cpus), else None (no pinning)."""
    v = os.environ.get("PERF_CPUS")
    if v is None:
        try:
            v = open("/sys/devices/cpu_core/cpus").read().strip()
        except OSError:
            v = ""
    return v or None


def measure_once(prev, cand, rounds, start):
    res = {"loadavg_start": open("/proc/loadavg").read().split()[:3], "thermal_start": thermal(), "idle_cpus_start": start,
           "own_cpu_from": container_cpu_file() or "getrusage(RUSAGE_CHILDREN): daemons not counted"}
    j0, o0, t0 = jiffies(), own(), time.time()
    cpus = perf_cores()
    res["pinned_cpus"] = cpus
    p = subprocess.run([sys.executable, "-I", "scripts/bench_compare.py", "--base", prev, "--head", cand, "--rounds", rounds,
                        *(["--cpus", cpus] if cpus else []), "--measure", "python3 -I scripts/bench_workload.py", "dst-stereo", "dst-multichannel", "plain-dsd"],
                       capture_output=True, text=True)
    wall = time.time() - t0
    hz = os.sysconf("SC_CLK_TCK")
    foreign = ((jiffies() - j0) - (own() - o0)) / hz / wall
    print(p.stdout, p.stderr, sep="\n")
    res.update(foreign_cpus_during=foreign, idle_cpus_end=idle(), loadavg_end=open("/proc/loadavg").read().split()[:3],
               thermal_end=thermal(), wall_seconds=wall, bench_rc=p.returncode, report=p.stdout)
    return res


def slower_rows(report):
    """The table rows of bench_compare's report that are marked slower. Only rows: the report's own legend
    ("**SLOWER** means head is more than 10% slower than base") also carries the word, and counting it made
    every valid result a regression with nothing to show (4 Dec 2026, rc16 gate, job 14411: three rows ok,
    exit 1)."""
    return [l for l in (report or "").splitlines() if l.lstrip().startswith("|") and l.rstrip().endswith("**SLOWER** |")]


def selftest():
    def run(samples, runs, attempts=3, wait=100, extra=0.0):
        clock, it, rs, said = [0], iter(samples), iter(runs), []

        def sample():
            clock[0] += 10
            return next(it)

        def measure(s0):
            d, e, rc = next(rs)
            return {"idle_cpus_start": s0, "foreign_cpus_during": d, "idle_cpus_end": e, "bench_rc": rc}
        last, done = attempts_rule(measure, sample, 1.0, attempts, wait, now=lambda: clock[0], log=said.append, during_extra=extra)
        return last["valid"], len(done), last["busy_at"], last["bench_rc"]
    cases = [
        ("quiet at once: one valid measurement", run([0.2], [(0.3, 0.1, 0)]), (True, 1, [], 0)),
        ("busy before: it waits, then one valid measurement", run([3.0, 2.5, 0.4], [(0.3, 0.1, 0)]), (True, 1, [], 0)),
        ("busy during the first: the second counts", run([0.2, 0.2], [(3.1, 0.2, 0), (0.4, 0.3, 0)]), (True, 2, [], 0)),
        ("busy after the first: the second counts", run([0.2, 0.2], [(0.4, 2.0, 0), (0.4, 0.3, 0)]), (True, 2, [], 0)),
        ("busy in every attempt: INVALID, never a pass", run([0.2] * 3, [(3.0, 0.2, 0)] * 3), (False, 3, ["during"], 0)),
        ("never quiet before: measured anyway after the wait, and INVALID at start", run([5.0] * 40, [(0.2, 0.2, 0)] * 3), (False, 3, ["start"], 0)),
        ("exactly the limit is quiet", run([1.0], [(1.0, 1.0, 0)]), (True, 1, [], 0)),
        ("host mount handling: 1.2 during is valid with the allowance", run([0.1], [(1.2, 0.1, 0)], extra=1.25), (True, 1, [], 0)),
        ("host mount handling: the allowance is for during only, not before", run([1.2] * 40, [(1.2, 0.1, 0)] * 3, extra=1.25), (False, 3, ["start"], 0)),
        ("host mount handling: nor after", run([0.1] * 3, [(1.2, 1.2, 0)] * 3, extra=1.25), (False, 3, ["end"], 0)),
        ("host mount handling: real load on top is still INVALID", run([0.1] * 3, [(2.3, 0.1, 0)] * 3, extra=1.25), (False, 3, ["during"], 0)),
        ("a failed bench is not repeated", run([0.2] * 3, [(3.0, 0.2, 1)] * 3), (False, 1, ["during"], 1)),
    ]
    legend = "Medians of 11, builds alternated, measured in 77 s. **SLOWER** means head is more than 10% slower than base."
    head = "| Workload | Base median (range) | Head median (range) | Head / base | |\n|---|---|---|---|---|"
    ok_row = "| dst-stereo | 0.767 s (0.535 to 0.957) | 0.716 s (0.517 to 0.944) | 0.934 | ok |"
    slow_row = "| dst-stereo | 0.717 s (0.552 to 1.016) | 0.810 s (0.725 to 1.107) | 1.130 | **SLOWER** |"
    cases += [
        ("report: all rows ok, the legend is not a regression", slower_rows(f"{head}\n{ok_row}\n\n{legend}"), []),
        ("report: a slower row is found, and only the row", slower_rows(f"{head}\n{ok_row}\n{slow_row}\n\n{legend}"), [slow_row]),
        ("report: empty or missing", (slower_rows(""), slower_rows(None)), ([], [])),
    ]
    bad = [(n, got, want) for n, got, want in cases if got != want]
    for n, got, want in bad:
        print("FAIL", n, "got", got, "want", want)
    print(f"perf.py selftest: {len(cases) - len(bad)} passed, {len(bad)} failed")
    return 1 if bad else 0


def main():
    if sys.argv[1:] == ["--selftest"]:
        return selftest()
    prev, cand, out = sys.argv[1:4]
    rounds = os.environ.get("ROUNDS", "11")
    fmax = float(os.environ.get("FOREIGN_MAX_CPUS", "1.0"))
    sys.stdout.reconfigure(line_buffering=True)  # the log shows each attempt when it happens, not at the end
    res, done = attempts_rule(lambda s0: measure_once(prev, cand, rounds, s0), idle, fmax,
                              int(os.environ.get("ATTEMPTS", "5")), float(os.environ.get("QUIET_WAIT", "1200")),
                              during_extra=float(os.environ.get("HOST_MOUNT_CPUS", HOST_MOUNT_CPUS)))
    res = dict(res, nproc=os.cpu_count(),
               attempts=[{k: v for k, v in d.items() if k != "report"} for d in done])
    bad = res["busy_at"]
    slower = slower_rows(res["report"])
    res["slower"] = slower
    json.dump(res, open(out, "w"), indent=1)
    print(json.dumps({k: v for k, v in res.items() if k != "report"}, indent=1))
    if res["bench_rc"]:
        print("bench_compare failed", file=sys.stderr)
        return 1
    if bad:
        print("PERF RESULT INVALID: the host was busy at: " + ", ".join(bad) + f" (in each of {len(done)} attempts)", file=sys.stderr)
        return 2
    if slower:
        print("PERF REGRESSION over 10 %:\n" + "\n".join(slower), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
