#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Name the samples of examples/stage_32bit.rs's profiler (STAGE_PROFILE) by function (#518).

    prof_32bit.py SYMBOLIZER STAGE BUILD=SAMPLES=BINARY=CPU [BUILD=SAMPLES=BINARY=CPU ...]

SYMBOLIZER is addr2line or llvm-addr2line; CPU is the stage's CPU seconds per audio second from the same run.
For each build, every sampled address is named with its inlined frames (innermost first). Three tables
follow, each with each build's share of the samples and that share of the stage's CPU: by innermost
function (the code that ran, inlined or not), by symbol (the function it was compiled into), and by crate.
Function names only: no source file or line is printed.
"""
import collections
import re
import subprocess
import sys

TOP = 25


def clean(name):
    name = re.sub(r"::h[0-9a-f]{16}$", "", name.strip())
    return name if len(name) <= 96 else name[:93] + "..."


def crate(name, loc):
    """The crate a frame belongs to, from its source path (used for this only, never printed)."""
    m = re.search(r"/([A-Za-z0-9_-]+?)-\d+\.\d+\.\d+[^/]*/", loc)
    if m:
        return m.group(1)
    if "/rustc/" in loc or "/library/" in loc:
        return "std"
    if "/examples/" in loc:
        return "stage_32bit"
    if "/src/" in loc:
        return "sacdfs"
    if re.match(r"(compiler_rt|c\.|heap\.)", name):
        return "zig libc (i686)"
    return "no line tables (C library)"


def frames(symbolizer, binary, addrs):
    """address -> [[function name, source location], innermost first]"""
    out = subprocess.run([symbolizer, "-a", "-f", "-i", "-C", "-e", binary], input="\n".join(addrs) + "\n",
                         capture_output=True, text=True, check=True).stdout
    res, cur, want_func = {}, None, True  # address -> [[name, location]]
    for line in out.splitlines():
        if not line.strip():
            continue
        if re.fullmatch(r"0x[0-9a-fA-F]+", line.strip()):
            cur = int(line, 16)
            res[cur], want_func = [], True
        elif cur is not None:
            if want_func:
                res[cur].append([clean(line), ""])
            else:
                res[cur][-1][1] = line
            want_func = not want_func
    return res


def load(spec, symbolizer):
    name, samples, binary, cpu = spec.split("=")
    counts = {}
    with open(samples, encoding="utf-8") as f:
        header = f.readline().strip()
        for line in f:
            a, c = line.split()
            counts[int(a, 16)] = int(c)
    names = frames(symbolizer, binary, [hex(a) for a in counts])
    total = sum(counts.values())
    inner, outer, crates = collections.Counter(), collections.Counter(), collections.Counter()
    for a, c in counts.items():
        fs = names.get(a) or [["??", ""]]
        owner = crate(*fs[-1])
        inner[f"{crate(*fs[0])}: {fs[0][0]}"] += c
        outer[f"{owner}: {fs[-1][0]}"] += c
        crates[owner] += c
    return name, float(cpu), total, header, {"innermost function": inner, "symbol": outer, "crate": crates}


def main():
    symbolizer, stage, specs = sys.argv[1], sys.argv[2], sys.argv[3:]
    builds = [load(s, symbolizer) for s in specs]
    print(f"### {stage}\n")
    for name, cpu, total, header, _ in builds:
        print(f"- {name}: {cpu:.4f} CPU s per audio s; {header.lstrip('# ')}")
    for kind in ("crate", "symbol", "innermost function"):
        print(f"\n{kind[0].upper() + kind[1:]} | " + " | ".join(f"{b[0]} % | {b[0]} CPU" for b in builds)
              + (" | ratio" if len(builds) == 2 else ""))
        print("|".join(["---"] * (1 + 2 * len(builds) + (len(builds) == 2))))
        keys = collections.Counter()
        for b in builds:
            for k, c in b[4][kind].items():
                keys[k] = max(keys[k], c / b[2])
        for k, _ in keys.most_common(TOP if kind != "crate" else None):
            cells, cpus = [], []
            for _, cpu, total, _, t in builds:
                share = t[kind].get(k, 0) / total
                cells.append(f"{100 * share:.1f} | {share * cpu:.4f}")
                cpus.append(share * cpu)
            ratio = [f"{cpus[1] / cpus[0]:.2f}" if cpus[0] else "-"] if len(builds) == 2 else []
            print(" | ".join([f"`{k}`"] + cells + ratio))
    print()


if __name__ == "__main__":
    main()
