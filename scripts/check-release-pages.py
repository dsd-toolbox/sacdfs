#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""A release is not complete until the README says what it adds (owner rule, issue 729).

For a final version (Cargo.toml's, no hyphen) every top-level bullet of the `### Added` and
`### Changed` lists of its CHANGELOG.md section must be either

- covered: the bullet carries a link to a section of the documentation, written as
  `(docs/<file>.md#<anchor>)`, and README.md carries a link with exactly the same target; or
- skipped, with a reason: the bullet carries `<!-- release-note: skip -- <reason> -->`.

From the first version after 0.10.4 the section must also carry the list `### Install guides`
(issue 219): one bullet for each of the four guides that are followed by hand, either
`- Windows: walked on X.Y.Z-rc.N, YYYY-MM-DD` (a candidate of this version) or
`- Windows: not walked, last on A.B.C`. The version must agree with the guide's own
`**Tested:** A.B.C` line, so that neither can go stale without the other.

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

# The install guides a release follows by hand (docs/release.md, step 2), as the list names them.
GUIDES = {
    "Windows": "docs/install/windows.md",
    "macOS": "docs/install/macos.md",
    "TrueNAS": "docs/install/truenas-scale.md",
    "Store apps": "docs/install/docker-podman.md",
}
GUIDES_AFTER = (0, 10, 4)  # 0.10.4 and earlier were published without the list
VER = r"\d+\.\d+\.\d+(?:-rc\.?\d+)?"
WALKED = re.compile(rf"^walked on ({VER}), \d{{4}}-\d{{2}}-\d{{2}}$")
NOT_WALKED = re.compile(rf"^not walked, last on ({VER})$")
TESTED = re.compile(rf"^\*\*Tested:\*\* ({VER})\b", re.MULTILINE)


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


def guide_lines(changelog, ver):
    """{name: (line, text after the colon)} of the bullets under `### Install guides` of the
    section for ver; None if the section has no such list."""
    lines = changelog.split("\n")
    start = next((i for i, l in enumerate(lines) if (m := HEADING.match(l)) and m.group(1) == ver), None)
    if start is None:
        return None
    out, inside, found = {}, False, False
    for i in range(start + 1, len(lines)):
        l = lines[i]
        if HEADING.match(l):
            break
        if l.startswith("### "):
            inside = l[4:].strip() == "Install guides"
            found = found or inside
        elif inside and l.startswith("- ") and ":" in l:
            name, _, rest = l[2:].partition(":")
            out[name.strip()] = (i + 1, rest.strip())
    return out if found else None


def check_guides(changelog, ver, read, problems):
    """read(path) gives a guide's text. Only for versions after GUIDES_AFTER."""
    if tuple(int(x) for x in ver.split(".")) <= GUIDES_AFTER:
        return
    listed = guide_lines(changelog, ver)
    if listed is None:
        problems.append(
            f"CHANGELOG.md: the section for {ver} has no `### Install guides` list "
            "(docs/release.md, step 2: one bullet for each of " + ", ".join(GUIDES) + ")"
        )
        return
    for name, path in GUIDES.items():
        if name not in listed:
            problems.append(f"CHANGELOG.md: `### Install guides` of {ver} has no bullet `- {name}: ...`")
            continue
        n, text = listed[name]
        try:
            tested = TESTED.search(read(path))
        except OSError as e:
            problems.append(f"{path}: cannot read ({e})")
            continue
        if tested is None:
            problems.append(f"{path}: no line starting with `**Tested:** X.Y.Z`")
            continue
        tested = tested.group(1)
        if m := WALKED.match(text):
            if m.group(1).split("-")[0] != ver:
                problems.append(f"CHANGELOG.md:{n}: {name}: walked on {m.group(1)}, which is not a candidate of {ver}")
            elif tested.split("-")[0] != ver:
                problems.append(
                    f"{path}: the Tested line says {tested}, but CHANGELOG.md:{n} says walked on {m.group(1)}"
                )
        elif m := NOT_WALKED.match(text):
            if m.group(1).split("-")[0] == ver:
                problems.append(f"CHANGELOG.md:{n}: {name}: not walked, yet last on {m.group(1)}, a candidate of {ver}")
            elif tested != m.group(1):
                problems.append(
                    f"{path}: the Tested line says {tested}, but CHANGELOG.md:{n} says last on {m.group(1)}"
                )
        else:
            problems.append(
                f"CHANGELOG.md:{n}: {name}: write `walked on X.Y.Z-rc.N, YYYY-MM-DD` or `not walked, last on A.B.C`"
            )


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
    check_guides(changelog, ver, lambda path: (root / path).read_text(), problems)
    if base:
        check_base(root, base, ver, problems)
    for p in problems:
        print(p)
    print(f"check-release-pages: sacdfs {ver}, {len(problems)} problems, {len(skipped)} items skipped", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
