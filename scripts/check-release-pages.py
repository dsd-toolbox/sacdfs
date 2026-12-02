#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""A release is not complete until the README says what it adds (owner rule, issue 729).

For a final version (Cargo.toml's, no hyphen) every top-level bullet of the `### Added` and
`### Changed` lists of its CHANGELOG.md section must be either

- covered: the bullet carries a link to a section of the documentation, written as
  `(docs/<file>.md#<anchor>)`, and README.md carries a link with exactly the same target; or
- skipped, with a reason: the bullet carries `<!-- release-note: skip -- <reason> -->`.

With `--base REF` (the release pull request), a Cargo.toml version that differs from REF's also
requires README.md to differ from REF's.

    scripts/check-release-pages.py [--base REF]

Exit 1 with one line per problem, file:line: what. It reads only files of the checkout (and
`git diff` for --base): no network. It fails closed: a missing CHANGELOG section, a missing
file or a git failure is a problem, not a pass. Pre-releases are skipped.
"""

import re
import subprocess
import sys
import tomllib
from pathlib import Path

LINK = re.compile(r"\]\((docs/[^)\s]+\.md#[^)\s]+)\)")
SKIP = re.compile(r"<!--\s*release-note:\s*skip\s*--\s*(\S.*?)\s*-->", re.DOTALL)
HEADING = re.compile(r"^## \[([^\]]+)\]")


def version(root):
    with open(root / "Cargo.toml", "rb") as f:
        return tomllib.load(f)["package"]["version"]


def bullets(changelog, ver):
    """[(line, text)] of the top-level bullets under Added and Changed of the section for ver,
    or None if the section is missing."""
    lines = changelog.split("\n")
    start = next((i for i, l in enumerate(lines) if (m := HEADING.match(l)) and m.group(1) == ver), None)
    if start is None:
        return None
    out, kind, cur = [], None, None
    for i in range(start + 1, len(lines)):
        l = lines[i]
        if HEADING.match(l):
            break
        if l.startswith("### "):
            kind = l[4:].strip()
            cur = None
        elif l.startswith("- ") and kind in ("Added", "Changed"):
            cur = [i + 1, l]
            out.append(cur)
        elif cur is not None and (l.startswith(" ") or not l.strip()):
            cur[1] += "\n" + l
        else:
            cur = None
    return [(n, t.rstrip()) for n, t in out]


def check_bullets(changelog, readme, ver, problems, skipped=None):
    items = bullets(changelog, ver)
    if items is None:
        problems.append(f"CHANGELOG.md: no section for {ver}")
        return
    for n, text in items:
        title = text.split("\n")[0][:70]
        if SKIP.search(text):
            if skipped is not None:
                skipped.append(n)
            continue
        if re.search(r"release-note:\s*skip", text):
            problems.append(f"CHANGELOG.md:{n}: release-note skip without a reason: {title}")
            continue
        targets = LINK.findall(text)
        if not targets:
            problems.append(f"CHANGELOG.md:{n}: no (docs/...md#anchor) link and no release-note skip: {title}")
        elif not any(f"]({t})" in readme for t in targets):
            problems.append(f"README.md: does not link {' or '.join(targets)} (CHANGELOG.md:{n}: {title})")


def git(*args):
    return subprocess.run(["git", *args], capture_output=True, text=True, check=True).stdout


def check_base(root, base, ver, problems):
    try:
        old = tomllib.loads(git("show", f"{base}:Cargo.toml"))["package"]["version"]
        changed = git("diff", "--name-only", base, "HEAD", "--", "README.md").split()
    except (subprocess.CalledProcessError, KeyError, OSError, ValueError) as e:
        problems.append(f"cannot compare with {base} ({e})")
        return
    if old != ver and "README.md" not in changed:
        problems.append(f"README.md: not changed since {base}, but the version moved {old} -> {ver}")


def main(argv):
    base = argv[argv.index("--base") + 1] if "--base" in argv else None
    root = Path(
        subprocess.run(
            ["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True
        ).stdout.strip()
    )
    ver = version(root)
    if "-" in ver:
        print(f"check-release-pages: {ver} is a pre-release: skipped", file=sys.stderr)
        return 0
    problems = []
    try:
        changelog = (root / "CHANGELOG.md").read_text()
        readme = (root / "README.md").read_text()
    except OSError as e:
        print(f"cannot read: {e}")
        return 1
    skipped = []
    check_bullets(changelog, readme, ver, problems, skipped)
    if base:
        check_base(root, base, ver, problems)
    for p in problems:
        print(p)
    print(f"check-release-pages: sacdfs {ver}, {len(problems)} problems, {len(skipped)} items skipped", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
