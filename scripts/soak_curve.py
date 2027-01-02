#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""The memory curve of a long soak, from the TSV that scripts/soak.py wrote (#189).

  scripts/soak_curve.py soak.tsv [--warmup 600] [--bucket 1800]

Prints, after the warm-up, the median of resident plus swapped memory and of anonymous plus
swapped memory for each `--bucket` seconds, then the least-squares trend over the whole
measured part, over its second half and over its last third, and the trend with steps set
aside (`step_trend` of scripts/soak.py, on the whole measured part), and the median of the slopes
between samples at least 30 minutes apart, from hour 2 on (#1127), which no single step moves much. A leak keeps climbing
into the last third; an allocator that grows in steps and then holds shows a flat last third.
It judges nothing and always exits 0 when the TSV can be read.
"""

import argparse
import importlib.util
import statistics
from pathlib import Path


def load_soak():
    spec = importlib.util.spec_from_file_location("soak", Path(__file__).resolve().parent / "soak.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def read_rows(path):
    lines = Path(path).read_text().splitlines()
    head = lines[0].split("\t")
    rows = []
    for line in lines[1:]:
        r = dict(zip(head, (int(x) for x in line.split("\t"))))
        swap = r.get("swap_kb", 0)
        rows.append(dict(r, mem_kb=r["rss_kb"] + swap, heap_kb=r["anon_kb"] + swap))
    return rows


def pair_slope(rows, key, apart=1800):
    """The median of the slopes of `key`, per hour, between rows at least `apart` seconds apart; None without any."""
    slopes = [(b[key] - a[key]) / (b["t"] - a["t"]) * 3600
              for i, a in enumerate(rows) for b in rows[i + 1:] if b["t"] - a["t"] >= apart]
    return statistics.median(slopes) if slopes else None


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("tsv", type=Path)
    ap.add_argument("--warmup", type=float, default=600)
    ap.add_argument("--bucket", type=float, default=1800, help="seconds per line of the curve")
    args = ap.parse_args()
    soak = load_soak()
    rows = [r for r in read_rows(args.tsv) if r["t"] >= args.warmup]
    if len(rows) < 9:
        print(f"curve: {len(rows)} samples after the warm-up, too few")
        return
    print(
        f"curve: {len(rows)} samples from {rows[0]['t'] / 3600:.2f} h to {rows[-1]['t'] / 3600:.2f} h "
        "(MiB, resident plus swapped / anonymous plus swapped; medians per bucket)"
    )
    buckets = {}
    for r in rows:
        buckets.setdefault(int(r["t"] // args.bucket), []).append(r)
    for b, rs in sorted(buckets.items()):
        mem = statistics.median(r["mem_kb"] for r in rs) / 1024
        heap = statistics.median(r["heap_kb"] for r in rs) / 1024
        print(
            f"curve: {b * args.bucket / 3600:5.2f} h  {mem:7.1f}  {heap:7.1f}  "
            f"threads {statistics.median(r['threads'] for r in rs):g}  reads {rs[-1].get('reads', 0)}"
        )
    for key in ("mem_kb", "heap_kb"):
        whole = soak.slope_per_hour(rows, key) / 1024
        half = soak.slope_per_hour(rows[len(rows) // 2 :], key) / 1024
        third = soak.slope_per_hour(rows[2 * len(rows) // 3 :], key) / 1024
        st = soak.step_trend(rows, key)
        aside = f", steps set aside {st[3] / 1024:+.1f} MiB: {st[0] / 1024:+.2f} MiB/h" if st else ""
        print(f"trend {key[:-3]}: whole {whole:+.2f} MiB/h, second half {half:+.2f}, last third {third:+.2f}{aside}")
    pair = pair_slope([r for r in rows if r["t"] >= 7200], "heap_kb")
    if pair is not None:
        print(f"trend heap: median pair slope from hour 2 {pair / 1024:+.2f} MiB/h")


if __name__ == "__main__":
    main()
