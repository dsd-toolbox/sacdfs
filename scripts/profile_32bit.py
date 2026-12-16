#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""32-bit profile of 6-channel DST reads (#518). Built and started by scripts/profile_32bit.sh.

    profile_32bit.py [--rounds N] [--passes N] NAME=BINARY...

Stand-in for a 2-core Atom NAS with Hyper-Threading: every mount runs under `taskset` on two physical
cores and their SMT siblings (four CPUs), or on two CPUs when the host has no SMT. The input is the 6-channel
DST area of tests/corpus/images/dst-features-2ch-6ch.iso.

Per build, format (dsf; wav with --pcm-filter fast; wav with --pcm-filter precise) and --threads (1, 2, 4;
non-reference builds 2 only):
  - steady state: PASSES fresh mounts (--index-cache off) each read the whole area; summed wall seconds,
    user and system CPU seconds of the mount (wait4 of its foreground process), and times real time
    (audio seconds / wall seconds) and audio seconds per CPU second;
  - first play: time from the first open of a fresh mount to the first 64 KiB of the first track
    (median over the passes);
  - startup: the same mount that only lists the area and reads nothing (CPU seconds; subtracted from the
    steady-state CPU to give the reads' own CPU).
The builds take turns, the first one swapped every round; medians over ROUNDS. Every file's SHA-256 is kept:
the output must be byte-identical between builds for each format and filter (printed as a check).
When `perf record` works, each reference build's case (threads 2) is profiled and its samples grouped by
stage: DST decoding (scarletbook), conversion (dsd2pcm), sacdfs's own code, the FUSE library, the kernel
(FUSE and copies), libc memory functions, threads and locks.
"""

import argparse
import hashlib
import os
import re
import shutil
import statistics
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
IMAGE = ROOT / "tests" / "corpus" / "images" / "dst-features-2ch-6ch.iso"
AREA = "Multichannel"
FORMATS = (("dsf", "dsf", None), ("wav-fast", "wav", "fast"), ("wav-precise", "wav", "precise"))
REFERENCE = ("x64", "i686")


def pinned_cpus() -> tuple[str, str]:
    """Two physical cores and their SMT siblings, among the CPUs this process may use."""
    allowed = os.sched_getaffinity(0)
    cores: dict[tuple[str, str], list[int]] = {}
    out = subprocess.run(["lscpu", "-p=CPU,CORE,SOCKET"], capture_output=True, text=True, check=True).stdout
    for line in out.splitlines():
        if line.startswith("#"):
            continue
        cpu, core, sock = line.split(",")[:3]
        if int(cpu) in allowed:
            cores.setdefault((sock, core), []).append(int(cpu))
    full = [c for c in cores.values() if len(c) >= 2]
    if len(full) >= 2:
        # Skip core 0 (interrupts and the runner itself), take the next two cores with SMT.
        pick = full[1:3] if len(full) >= 3 else full[:2]
        cpus = sorted(c for core in pick for c in core[:2])
        return ",".join(map(str, cpus)), "2 cores + SMT siblings"
    cpus = sorted(allowed)[1:3] if len(allowed) >= 3 else sorted(allowed)[:2]
    return ",".join(map(str, cpus)), "2 CPUs, no SMT found"


def wait_mount(p: subprocess.Popen, mnt: str, err: str) -> None:
    deadline = time.monotonic() + 120
    while not os.path.ismount(mnt):
        if p.poll() is not None or time.monotonic() > deadline:
            sys.exit(f"mount failed: {Path(err).read_text(errors='replace')[-2000:]}")
        time.sleep(0.002)


def unmount(p: subprocess.Popen, mnt: str):
    deadline = time.monotonic() + 30
    while subprocess.run(["fusermount3", "-u", mnt], capture_output=True, check=False).returncode:
        if time.monotonic() > deadline:
            sys.exit(f"{mnt} stays busy")
        time.sleep(0.01)
    _, status, ru = os.wait4(p.pid, 0)
    if status:
        sys.exit(f"mount ended with status {status}")
    return ru


def mount_cmd(binary: str, fmt: str, filt: str | None, threads: int, mnt: str) -> list[str]:
    cmd = [binary, "--foreground", "--index-cache", "off", "--format", fmt, "--threads", str(threads)]
    if filt:
        cmd += ["--pcm-filter", filt]
    return [*cmd, str(IMAGE), mnt]


def one_mount(cmd: list[str], cpus: str, mnt: str, tmp: str, read: bool):
    err = os.path.join(tmp, "stderr")
    full = ["taskset", "-c", cpus, *cmd]
    with open(err, "wb") as e:
        p = subprocess.Popen(full, stdout=subprocess.DEVNULL, stderr=e)
    wait_mount(p, mnt, err)
    hashes: dict[str, str] = {}
    first = 0.0
    start = time.perf_counter()
    directory = os.path.join(mnt, IMAGE.stem, AREA)
    names = sorted(os.listdir(directory))
    if read:
        for i, name in enumerate(names):
            h = hashlib.sha256()
            with open(os.path.join(directory, name), "rb", buffering=0) as f:
                t0 = time.perf_counter()
                got = 0
                while chunk := f.read(1 << 16):
                    if i == 0 and got < 1 << 16 <= got + len(chunk):
                        first = time.perf_counter() - t0
                    got += len(chunk)
                    h.update(chunk)
            hashes[name] = h.hexdigest()
    wall = time.perf_counter() - start
    ru = unmount(p, mnt)
    return wall, ru.ru_utime, ru.ru_stime, first, hashes


def audio_seconds(binary: str, cpus: str, tmp: str) -> float:
    """Length of the 6-channel area, from the DSF headers (sample count / rate of each track)."""
    mnt = os.path.join(tmp, "m")
    os.makedirs(mnt, exist_ok=True)
    cmd = mount_cmd(binary, "dsf", None, 1, mnt)
    with open(os.path.join(tmp, "stderr"), "wb") as e:
        p = subprocess.Popen(["taskset", "-c", cpus, *cmd], stdout=subprocess.DEVNULL, stderr=e)
    wait_mount(p, mnt, os.path.join(tmp, "stderr"))
    total = 0.0
    directory = os.path.join(mnt, IMAGE.stem, AREA)
    tracks = 0
    for name in sorted(os.listdir(directory)):
        if not name.endswith(".dsf"):
            continue
        with open(os.path.join(directory, name), "rb") as f:
            head = f.read(80)
        channels, rate = struct.unpack_from("<II", head, 52)
        (samples,) = struct.unpack_from("<Q", head, 64)
        total += samples / rate
        tracks += 1
    unmount(p, mnt)
    print(f"input: {IMAGE.name}, area {AREA}: {tracks} tracks, {channels} channels, {rate} Hz, {total:.3f} s of audio")
    return total


# Atom Saltwell/Bonnell caches per core (D2700, N2800, D525 class): L1i 32 KiB 8-way, L1d 24 KiB 6-way,
# L2 512 KiB 8-way; 64-byte lines. callgrind simulates them, so the miss counts are an Atom's, not the lab CPU's.
CALLGRIND = [
    "valgrind",
    "--tool=callgrind",
    "--cache-sim=yes",
    "--I1=32768,8,64",
    "--D1=24576,6,64",
    "--LL=524288,8,64",
]


def callgrind_works(binary: str) -> str:
    if not shutil.which("valgrind") or not shutil.which("callgrind_annotate"):
        return "valgrind or callgrind_annotate missing"
    r = subprocess.run(
        [*CALLGRIND, "--callgrind-out-file=/dev/null", binary, "--version"], capture_output=True, text=True, check=False
    )
    return "" if r.returncode == 0 else (r.stderr.strip().splitlines() or ["?"])[-1]


STAGES = (
    ("DST decoding (scarletbook)", re.compile(r"scarletbook")),
    ("conversion (dsd2pcm)", re.compile(r"dsd2pcm")),
    ("FUSE library (fuser)", re.compile(r"fuser::")),
    ("cache (lru, sacdfs cache)", re.compile(r"lru::|sacdfs::\S*cache", re.IGNORECASE)),
    ("sacdfs: DSF/WAV writing and serving", re.compile(r"sacdfs::")),
    (
        "threads and locks (rayon, std sync, futex)",
        re.compile(r"rayon|crossbeam|std::sync|futex|parking|__lock|pthread"),
    ),
    (
        "libc memory (memcpy, malloc, free)",
        re.compile(r"mem(cpy|move|set|cmp)|malloc|free|realloc|calloc|alloc::|enframe|unmap_chunk|get_meta|__libc_"),
    ),
    ("hashing (sha2: seek index names)", re.compile(r"sha2")),
)


def stage_of(sym: str, kernel: bool) -> str:
    if kernel:
        return "kernel (FUSE, copies, scheduling)"
    for name, rx in STAGES:
        if rx.search(sym):
            return name
    return "other"


def callgrind_profile(cmd: list[str], cpus: str, mnt: str, tmp: str):
    """One mount under callgrind reads the area once; its instructions (Ir) and simulated Atom cache misses
    (D1mr: L1 data read misses, DLmr: L2 data read misses), per stage and per function."""
    out = os.path.join(tmp, "callgrind.out")
    one_mount([*CALLGRIND, f"--callgrind-out-file={out}", *cmd], cpus, mnt, tmp, True)
    rep = subprocess.run(
        ["callgrind_annotate", "--inclusive=no", "--threshold=100", "--show=Ir,D1mr,DLmr", out],
        capture_output=True,
        text=True,
        check=False,
    ).stdout
    stages: dict[str, list[int]] = {}
    funcs: list[tuple[list[int], str]] = []
    for line in rep.splitlines():
        line = re.sub(r"\(\s*-?[\d.]+%\)", " ", line)
        m = re.match(r"\s*([\d,.]+)\s+([\d,.]+)\s+([\d,.]+)\s+(\S.*)$", line)
        if not m or not any(ch.isdigit() for ch in m[1]):
            continue
        vals = [int(x.replace(",", "")) if x not in (".", "") else 0 for x in m.group(1, 2, 3)]
        name = re.sub(r"^(\?\?\?|[^:\s]+\.(rs|c|S|h|s)):", "", m[4].strip())
        name = re.sub(r"\s+\[[^]]*\]$", "", name)
        if name.startswith("PROGRAM TOTALS") or "Totals" in name:
            continue
        st = stages.setdefault(stage_of(name, False), [0, 0, 0])
        for i in range(3):
            st[i] += vals[i]
        funcs.append((vals, name))
    return stages, sorted(funcs, key=lambda f: -f[0][0])


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--rounds", type=int, default=3)
    ap.add_argument("--passes", type=int, default=8)
    ap.add_argument("--no-timing", action="store_true")
    ap.add_argument("--no-profile", action="store_true")
    ap.add_argument("builds", nargs="+")
    a = ap.parse_args()
    builds = dict(b.split("=", 1) for b in a.builds)
    cpus, how = pinned_cpus()
    model = next(
        (
            ln.split(":", 1)[1].strip()
            for ln in Path("/proc/cpuinfo").read_text().splitlines()
            if ln.startswith("model name")
        ),
        "?",
    )
    print(f"CPU: {model}; pinned to CPUs {cpus} ({how}); {a.rounds} rounds x {a.passes} mounts per case")
    cg = callgrind_works(next(iter(builds.values()))) if not a.no_profile else "not asked for"
    print(f"callgrind: {cg or 'works'}", flush=True)
    with tempfile.TemporaryDirectory() as tmp:
        mnt = os.path.join(tmp, "m")
        os.makedirs(mnt, exist_ok=True)
        secs = audio_seconds(next(iter(builds.values())), cpus, tmp)
        if not a.no_timing:
            cases = []
            for label, fmt, filt in FORMATS:
                for threads in (1, 2, 4):
                    names = [n for n in builds if threads == 2 or n in REFERENCE]
                    cases.append((label, fmt, filt, threads, names))
            hashes: dict[tuple[str, str], dict[str, str]] = {}
            # Startup: mount, list, unmount, per build (format dsf,wav so both trees are built).
            startup: dict[str, float] = {}
            for name, binary in builds.items():
                v = []
                for _ in range(a.passes):
                    _, u, s, _, _ = one_mount(mount_cmd(binary, "dsf,wav", None, 2, mnt), cpus, mnt, tmp, False)
                    v.append(u + s)
                startup[name] = statistics.median(v)
            print(
                "startup (mount, list the area, unmount; CPU s, median): "
                + ", ".join(f"{n} {v * 1000:.1f} ms" for n, v in startup.items())
            )
            print()
            print(
                "case | build | x real time | audio s per CPU s | user+sys CPU s per pass | sys share | first 64 KiB ms | vs x64 CPU"
            )
            for label, fmt, filt, threads, names in cases:
                res: dict[str, list[tuple[float, float, float, float]]] = {n: [] for n in names}
                for r in range(a.rounds):
                    order = names if r % 2 == 0 else list(reversed(names))
                    for n in order:
                        wall = cpu = sys_t = 0.0
                        firsts = []
                        for _ in range(a.passes):
                            w, u, s, first, h = one_mount(
                                mount_cmd(builds[n], fmt, filt, threads, mnt), cpus, mnt, tmp, True
                            )
                            wall += w
                            cpu += u + s - startup[n]
                            sys_t += s
                            firsts.append(first)
                            key = (label, n)
                            if key in hashes and hashes[key] != h:
                                print(f"WARNING: {n} {label} gave different bytes between passes")
                            hashes[key] = h
                        res[n].append((wall / a.passes, cpu / a.passes, sys_t / a.passes, statistics.median(firsts)))
                ref_cpu = None
                for n in names:
                    wall, cpu, sys_t, first = (statistics.median(x[i] for x in res[n]) for i in range(4))
                    if n == "x64":
                        ref_cpu = cpu
                    rel = f"{cpu / ref_cpu:.2f}" if ref_cpu else "-"
                    print(
                        f"{label} t{threads} | {n} | {secs / wall:.1f} | {secs / cpu if cpu > 0 else float('nan'):.1f} | "
                        f"{cpu:.4f} | {sys_t / cpu * 100 if cpu > 0 else 0:.0f} % | {first * 1000:.1f} | {rel}",
                        flush=True,
                    )
            print()
            same = True
            for label, _, _ in FORMATS:
                ref = None
                for n in builds:
                    h = hashes.get((label, n))
                    if h is None:
                        continue
                    if ref is None:
                        ref = (n, h)
                    elif h != ref[1]:
                        same = False
                        print(f"BYTES DIFFER: {label}: {n} against {ref[0]}")
            print(f"byte-identical across builds, per format and filter: {same}")
        if cg:
            return
        for n, binary in builds.items():
            for label, fmt, filt in FORMATS:
                why = callgrind_works(binary)
                if why:
                    print(f"\nprofile {n}: callgrind does not run this build: {why}")
                    break
                stages, funcs = callgrind_profile(mount_cmd(binary, fmt, filt, 2, mnt), cpus, mnt, tmp)
                total = [sum(v[i] for v in stages.values()) or 1 for i in range(3)]
                print(
                    f"\nprofile {n} {label} (callgrind, one read of the area; Ir {total[0]:,}, "
                    f"Atom L1d read misses {total[1]:,}, L2 read misses {total[2]:,}; per audio second: "
                    f"{total[0] / secs / 1e6:.0f} M instructions)"
                )
                for st, v in sorted(stages.items(), key=lambda x: -x[1][0]):
                    print(
                        f"  {v[0] / total[0] * 100:5.1f} % Ir  {v[1] / total[1] * 100:5.1f} % D1mr  "
                        f"{v[2] / total[2] * 100:5.1f} % DLmr  {v[0] / secs / 1e6:8.1f} M Ir/audio s  {st}"
                    )
                print("  top functions (Ir share, D1mr share):")
                for v, name in funcs[:18]:
                    print(f"    {v[0] / total[0] * 100:5.1f} %  {v[1] / total[1] * 100:5.1f} %  {name[:120]}")
                sys.stdout.flush()


if __name__ == "__main__":
    main()
