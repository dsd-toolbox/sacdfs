#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Versions the docs and deploy files name, against the ones they must match.

- Cargo.toml's version (a final release, not -rc) against what users install from: the
  install guides' commands, download links and "You should see sacdfs X" lines
  (docs/install/*.md; table rows and history lines such as "Checked on 0.6.0" are skipped),
  deploy/nas-compose.yaml, the Unraid template and the TrueNAS app (image tag, app_version).
- The scarletbook pins quoted in docs/design.md and docs/pcm-quality.md against Cargo.toml.
- Once Cargo.toml's version is a published release (online only): the same three deploy files
  pin the image by the digest of that tag's image index in ghcr.io (`:X.Y.Z@sha256:...`), so a
  release whose pin commit is missing shows as a failing check. Before that (the release pull
  request, the tag) the files carry the tag only: a digest on an unpublished version is the
  previous release's, and fails.
- In the same window, README.md's part between the "tested-release" markers equals the block "Tested before
  release" of that release's page. --write-tested writes it there (docs/release.md, step 7).
- CHANGELOG.md's "## [X.Y.Z] - DATE" headings against the published GitHub releases (date
  in UTC), through the GitHub API; --offline skips it. A heading that ends in "[YANKED]" (a
  version that was tagged and has no release) must have none.

    scripts/check-version-drift.py [--offline | --write-tested]

Exit 1 with one line per problem, file:line: what.
"""

import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.request

REPO = "dsd-toolbox/sacdfs"
V = r"\d+\.\d+\.\d+(?:-rc\.\d+)?"
# How a guide tells users which release to take.
GUIDE_FORMS = [
    re.compile(rf"ghcr\.io/dsd-toolbox/sacdfs:({V})"),
    re.compile(rf"releases/download/v({V})/"),
    re.compile(rf"\bsacdfs[-_]({V})[-_.~]"),
    re.compile(rf"--version\s+({V})\b"),
    re.compile(rf"You should see\*?\s*`?sacdfs ({V})"),
]
# Lines (and tables after such a line, and "What was checked" sections) that record what was
# checked on an earlier release, not what to install.
HISTORY = re.compile(r"\b(checked|validated|tested|untested|earlier|last run)\b", re.IGNORECASE)


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def cargo():
    text = read("Cargo.toml")
    version = re.search(r'^version\s*=\s*"([^"]+)"', text, re.MULTILINE).group(1)
    pins = dict(re.findall(r'^(scarletbook(?:-pcm)?)\s*=\s*"=([^"]+)"', text, re.MULTILINE))
    # `dsd2pcm = { version = "=0.2.0", default-features = false }` (0.9.0 and later)
    m = re.search(r'^dsd2pcm\s*=\s*\{[^}]*version\s*=\s*"=([^"]+)"', text, re.MULTILINE)
    if m:
        pins["dsd2pcm"] = m.group(1)
    return version, pins


def line_of(text, pos):
    return text.count("\n", 0, pos) + 1


def check_guides(version, problems):
    folder = "docs/install"
    for name in sorted(os.listdir(folder)):
        if not name.endswith(".md"):
            continue
        path = f"{folder}/{name}"
        history_section = False
        context, blank = "", True  # the last paragraph, for a table after it
        for n, line in enumerate(read(path).splitlines(), 1):
            if line.startswith("#"):
                history_section = bool(HISTORY.search(line))
                continue
            if history_section:
                continue
            if line.lstrip().startswith("|"):
                if HISTORY.search(context):
                    continue
            elif not line.strip():
                blank = True
            else:
                context = line if blank else context + " " + line
                blank = False
                if HISTORY.search(line):
                    continue
            for form in GUIDE_FORMS:
                for found in form.findall(line):
                    if found != version:
                        problems.append(f"{path}:{n}: names sacdfs {found}, Cargo.toml is {version}")


def check_deploy(version, problems):
    checks = [
        ("deploy/nas-compose.yaml", rf"image:\s*ghcr\.io/dsd-toolbox/sacdfs:({V})"),
        (
            "deploy/unraid/sacdfs.xml",
            rf"<Repository>ghcr\.io/dsd-toolbox/sacdfs:({V})(?:@sha256:[0-9a-f]{{64}})?</Repository>",
        ),
        ("deploy/truenas/sacdfs/ix_values.yaml", rf"repository:\s*ghcr\.io/dsd-toolbox/sacdfs\s*\n\s*tag:\s*\"?({V})"),
        ("deploy/truenas/sacdfs/app.yaml", rf"^app_version:\s*({V})\s*$"),
    ]
    for path, pattern in checks:
        text = read(path)
        found = list(re.finditer(pattern, text, re.MULTILINE))
        if not found:
            problems.append(f"{path}: no sacdfs version found (pattern {pattern!r}); update this check")
        for m in found:
            if m.group(1) != version:
                problems.append(
                    f"{path}:{line_of(text, m.start(1))}: names sacdfs {m.group(1)}, Cargo.toml is {version}"
                )


# The files that name the image, and how: the reference up to and including its optional digest.
DIGEST_FILES = [
    ("deploy/nas-compose.yaml", rf"image:\s*ghcr\.io/dsd-toolbox/sacdfs:({V})(@sha256:[0-9a-f]{{64}})?"),
    (
        "deploy/unraid/sacdfs.xml",
        rf"<Repository>ghcr\.io/dsd-toolbox/sacdfs:({V})(@sha256:[0-9a-f]{{64}})?</Repository>",
    ),
    (
        "deploy/truenas/sacdfs/ix_values.yaml",
        rf"repository:\s*ghcr\.io/dsd-toolbox/sacdfs\s*\n\s*tag:\s*\"({V})(@sha256:[0-9a-f]{{64}})?\"",
    ),
]


def image_digest(version):
    """The digest of ghcr.io/dsd-toolbox/sacdfs:VERSION's manifest (the image index), anonymously."""
    repo = "dsd-toolbox/sacdfs"
    with urllib.request.urlopen(f"https://ghcr.io/token?scope=repository:{repo}:pull", timeout=30) as r:
        token = json.load(r)["token"]
    req = urllib.request.Request(
        f"https://ghcr.io/v2/{repo}/manifests/{version}",
        method="HEAD",
        headers={
            "Authorization": f"Bearer {token}",
            "Accept": "application/vnd.oci.image.index.v1+json, application/vnd.docker.distribution.manifest.list.v2+json",
        },
    )
    with urllib.request.urlopen(req, timeout=30) as r:
        return r.headers["Docker-Content-Digest"]


def check_digest_text(path, text, pattern, version, digest, problems):
    """Each image reference in `text` that names `version` pins `digest`."""
    found = list(re.finditer(pattern, text, re.MULTILINE))
    if not found:
        problems.append(f"{path}: no pinned sacdfs image reference found (pattern {pattern!r}); update this check")
    for m in found:
        if m.group(1) != version:
            continue  # the version check reports it
        if m.group(2) != "@" + digest:
            have = m.group(2) or "no digest"
            problems.append(
                f"{path}:{line_of(text, m.start(1))}: {version} is pinned by {have}, "
                f"the published image index is {digest}"
            )


def check_unpublished_text(path, text, pattern, version, problems):
    """No image reference in `text` that names the unpublished `version` carries a digest."""
    for m in re.finditer(pattern, text, re.MULTILINE):
        if m.group(1) == version and m.group(2):
            problems.append(
                f"{path}:{line_of(text, m.start(1))}: {version} is not published yet but is pinned by "
                f"{m.group(2)[1:]}; drop the digest until the pin commit after the release"
            )


def check_digests(version, published, problems):
    if version not in published:
        # The release pull request's own version isn't published yet, so no digest can be right:
        # the bump leaves it out (a digest left from the previous release is stale).
        for path, pattern in DIGEST_FILES:
            check_unpublished_text(path, read(path), pattern, version, problems)
        return
    try:
        digest = image_digest(version)
    except (OSError, ValueError, KeyError) as e:  # network or registry trouble is a failed check, not a pass
        problems.append(f"ghcr.io/dsd-toolbox/sacdfs:{version}: cannot read the image digest ({e})")
        return
    for path, pattern in DIGEST_FILES:
        check_digest_text(path, read(path), pattern, version, digest, problems)


def check_pins(pins, problems):
    sb, pcm = pins.get("scarletbook"), pins.get("scarletbook-pcm")
    path = "docs/design.md"
    text = read(path)
    m = re.search(rf"The pin is scarletbook ({V}), from crates\.io \(`=({V})`\)", text)
    if not m:
        problems.append(f'{path}: no "The pin is scarletbook X, from crates.io (`=X`)" line; update this check')
    else:
        for i in (1, 2):
            if m.group(i) != sb:
                problems.append(f"{path}:{line_of(text, m.start(i))}: scarletbook {m.group(i)}, Cargo.toml pins ={sb}")
    path = "docs/pcm-quality.md"
    text = read(path)
    if pcm is None:
        # 0.9.0 and later: the converter is the dsd2pcm crate and Cargo.toml no longer pins scarletbook-pcm,
        # so the page's mention of scarletbook-pcm is history and has nothing to be compared with. If the
        # page must quote the dsd2pcm version ("`dsd2pcm` (0.2.0)"), and it is compared with Cargo.toml's pin.
        # With neither pin in Cargo.toml the check has nothing to guard and fails, so it cannot pass by default.
        dsd = pins.get("dsd2pcm")
        if dsd is None:
            problems.append("Cargo.toml: neither a scarletbook-pcm nor a dsd2pcm pin found; update this check")
            return
        m = re.search(rf"`dsd2pcm` \(({V})\)", text)
        if not m:
            problems.append(
                f'{path}: no "`dsd2pcm` (X)" mention of the converter version; update this page or this check'
            )
        elif m.group(1) != dsd:
            problems.append(f"{path}:{line_of(text, m.start(1))}: dsd2pcm {m.group(1)}, Cargo.toml pins ={dsd}")
        return
    # "`scarletbook-pcm` (0.7.0)", or "(from 0.5.3; main pins 0.7.0, ...)", in its first mention.
    m = re.search(rf"`scarletbook-pcm` \((?:[^)]*?main pins )?({V})\b", text)
    if not m:
        problems.append(f'{path}: no "`scarletbook-pcm` (X)" or "main pins X" mention; update this check')
    elif m.group(1) != pcm:
        problems.append(f"{path}:{line_of(text, m.start(1))}: scarletbook-pcm {m.group(1)}, Cargo.toml pins ={pcm}")


def api(path):
    """The JSON answer of the GitHub API for this repository, None for 404 (token as in releases())."""
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    req = urllib.request.Request(
        f"https://api.github.com/repos/{REPO}/{path}",
        headers={"Accept": "application/vnd.github+json", "User-Agent": "sacdfs-docs-check"},
    )
    if token:
        req.add_header("Authorization", f"Bearer {token}")
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            return json.load(r)
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return None
        raise


TESTED_HEAD = "## Tested before release"
TESTED_REGION = re.compile(r"(<!-- tested-release -->\n)(.*?)(<!-- /tested-release -->)", re.DOTALL)


def tested_text(version, body):
    """What README.md says between its markers: the block of the release page `body`, copied, with the version named."""
    lines = body.replace("\r\n", "\n").split("\n")
    block = []
    if TESTED_HEAD in lines:
        for line in lines[lines.index(TESTED_HEAD) + 1 :]:
            if line.startswith("## "):
                break
            block.append(line.rstrip())
    text = "\n".join(block).strip()
    if "<!--" in text or "-->" in text:
        raise ValueError(f"the block on the page of {version} has an HTML comment")
    name = f"[{version}](https://github.com/{REPO}/releases/tag/v{version})"
    if not text:
        return f"The page of release {name} has no figures.\n"
    return f"Release {name}, as on its page:\n\n{text}\n"


def release_body(version, get=api):
    return (get(f"releases/tags/v{version}") or {}).get("body") or ""


def check_tested(version, published, problems, body=release_body):
    """README.md has the figures of the published `version`; before it is out, those of the release before stay."""
    path = "README.md"
    text = read(path)
    found = TESTED_REGION.findall(text)
    if len(found) != 1:
        problems.append(f"{path}: {len(found)} parts between tested-release markers, expected 1")
    elif version in published:
        try:
            want = tested_text(version, body(version))
        except (OSError, ValueError) as e:  # as for the digest: not read is not passed
            problems.append(f"{path}: cannot read the figures of {version} ({e})")
            return
        if found[0][1] != want:
            problems.append(
                f"{path}:{line_of(text, text.index('<!-- tested-release -->'))}: not the figures on the page of {version}; "
                "run scripts/check-version-drift.py --write-tested"
            )


def write_tested(version, body=release_body):
    want = tested_text(version, body(version))
    text, n = TESTED_REGION.subn(lambda m: m.group(1) + want + m.group(3), read("README.md"))
    if n != 1:
        raise ValueError(f"README.md: {n} parts between tested-release markers, expected 1")
    with open("README.md", "w", encoding="utf-8") as f:
        f.write(text)


def release_under_way(version, get=api):
    """Whether the tag of `version` exists and the newest release run of exactly that tag has not
    finished: then its release is still to come. *Why:* a newer version can be public while the
    run of the one before waits for a machine. A finished run without a release is an error."""
    tag = f"v{version}"
    if get(f"git/ref/tags/{tag}") is None:
        return False
    answer = get(f"actions/workflows/release.yml/runs?event=push&branch={tag}&per_page=20") or {}
    runs = [r for r in answer.get("workflow_runs", []) if r["head_branch"] == tag]
    return bool(runs) and max(runs, key=lambda r: r["id"])["status"] != "completed"


def releases():
    """{version: UTC publish date} of the published releases, from the GitHub API (GH_TOKEN or
    GITHUB_TOKEN if set, else anonymous)."""
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    published = {}
    for page in range(1, 20):
        req = urllib.request.Request(
            f"https://api.github.com/repos/{REPO}/releases?per_page=100&page={page}",
            headers={"Accept": "application/vnd.github+json", "User-Agent": "sacdfs-docs-check"},
        )
        if token:
            req.add_header("Authorization", f"Bearer {token}")
        with urllib.request.urlopen(req, timeout=30) as r:
            batch = json.load(r)
        for rel in batch:
            if not rel["draft"] and rel["published_at"]:
                published[rel["tag_name"].removeprefix("v")] = rel["published_at"][:10]
        if len(batch) < 100:
            return published
    return published


def check_changelog(version, published, problems, under_way=release_under_way):
    path = "CHANGELOG.md"
    text = read(path)
    for m in re.finditer(r"^## \[([^\]]+)\] - (\d{4}-\d\d-\d\d)([ \t]+\[YANKED\])?", text, re.MULTILINE):
        v, date, yanked = m.groups()
        n = line_of(text, m.start())
        if yanked:  # tagged and withdrawn or never published (0.10.1): it must have no release
            if v in published:
                problems.append(f"{path}:{n}: {v} is marked [YANKED] and has a published release")
        elif v not in published:
            # The release pull request's own version isn't tagged yet; an older one may still be on its way.
            if v != version and not under_way(v):
                problems.append(f"{path}:{n}: {v} has no published release")
        elif published[v] != date:
            problems.append(f"{path}:{n}: {v} dated {date}, released {published[v]} (UTC)")


def main(argv):
    top = subprocess.run(
        ["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True
    ).stdout.strip()
    os.chdir(top)
    version, pins = cargo()
    if "--write-tested" in argv:
        if version not in releases():
            print(f"check-version-drift: {version} is not published; README.md is unchanged", file=sys.stderr)
            return 1
        write_tested(version)
        return 0
    problems = []
    if "-" in version:
        print(f"Cargo.toml is {version}, a pre-release: install guides and deploy files not checked", file=sys.stderr)
    else:
        check_guides(version, problems)
        check_deploy(version, problems)
    check_pins(pins, problems)
    if "--offline" not in argv:
        published = releases()
        if "-" not in version:
            check_digests(version, published, problems)
            check_tested(version, published, problems)
        check_changelog(version, published, problems)
    for p in problems:
        print(p)
    print(f"check-version-drift: sacdfs {version}, {len(problems)} problems", file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
