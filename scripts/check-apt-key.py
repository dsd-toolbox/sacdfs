#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""The apt repository (#74) must not be announced without its signing key.

- packaging/apt-signing-key.fpr holds a full 40-hex fingerprint, or the guide's apt section
  (docs/install/packages.md) says "Not published yet".
- When the fingerprint is set, the guide states it (spaces ignored).
- The placeholder UNSET shows nowhere in README.md or docs/.

Exit 1 with one line per problem.
"""

import pathlib
import re
import sys

FPR = pathlib.Path("packaging/apt-signing-key.fpr")
GUIDE = pathlib.Path("docs/install/packages.md")


def main():
    problems = []
    fpr = re.sub(r"\s", "", FPR.read_text())
    guide = GUIDE.read_text()
    full = re.fullmatch(r"[0-9A-Fa-f]{40}", fpr) is not None
    announced = "**Not published yet.**" not in guide
    if not full and announced:
        problems.append(f"{FPR}: not a full fingerprint, but {GUIDE} says the apt repository exists")
    if full and re.sub(r"\s", "", guide).upper().find(fpr.upper()) < 0 and announced:
        problems.append(f"{GUIDE}: does not state the fingerprint in {FPR}")
    files = [pathlib.Path("README.md"), *pathlib.Path("docs").rglob("*.md")]
    for f in files:
        for n, line in enumerate(f.read_text().splitlines(), 1):
            if re.search(r"\bUNSET\b", line):
                problems.append(f"{f}:{n}: placeholder UNSET")
    print("\n".join(problems))
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
