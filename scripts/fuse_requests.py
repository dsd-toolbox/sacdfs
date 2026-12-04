#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Counts the FUSE requests per kind in a sacdfs log, from a byte offset on (#625).

  scripts/fuse_requests.py offset LOG          prints LOG's size, to start a count from
  scripts/fuse_requests.py count LOG [--from N] prints the requests logged after byte N

LOG may be `-`, standard input (for example the new lines of `podman logs`).

The log is sacdfs's standard error with `RUST_LOG=fuser::request=debug` (add it to the
server's own setting, such as `RUST_LOG=info,fuser::request=debug`): one line per request,
`FUSE(unique) ino 0x... KIND ...`. `count` prints the total, then each kind with its count,
the most frequent first.
"""

import argparse
import collections
import os
import re
import sys

LINE = re.compile(rb"FUSE\(\s*\d+\) ino 0x[0-9a-fA-F]+ ([A-Z_0-9]+)")


def count(path: str, start: int = 0) -> collections.Counter:
    kinds = collections.Counter()
    with open(path, "rb") if path != "-" else open(sys.stdin.fileno(), "rb", closefd=False) as f:
        if start:
            f.seek(start)
        for line in f:
            m = LINE.search(line)
            if m:
                kinds[m.group(1).decode()] += 1
    return kinds


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("offset").add_argument("log")
    p = sub.add_parser("count")
    p.add_argument("log")
    p.add_argument("--from", dest="start", type=int, default=0)
    a = ap.parse_args()
    if a.cmd == "offset":
        print(os.path.getsize(a.log))
        return 0
    kinds = count(a.log, a.start)
    print(f"FUSE requests: {sum(kinds.values())}")
    for kind, n in kinds.most_common():
        print(f"  {kind} {n}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
