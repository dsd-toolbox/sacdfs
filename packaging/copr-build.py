#!/usr/bin/env python3
"""Builds a published release in COPR, for dnf (#1184): python3 -I packaging/copr-build.py 0.12.5

Gives COPR the address of the release's source RPM, waits for the build, and checks that every
system of the COPR project has that version. A version that is there already is left alone, and a
build of it that is under way is waited for, so the command can be run again at any time.

COPR_LOGIN and COPR_TOKEN: the API login and token of https://copr.fedorainfracloud.org/api, of an
account that may build in the project. COPR ends a token after 180 days. Neither is ever printed.
"""
import base64
import json
import os
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request

API = "https://copr.fedorainfracloud.org/api_3"
OWNER, PROJECT, PACKAGE = "aclater", "sacdfs", "sacdfs"
SRPM = "https://github.com/dsd-toolbox/sacdfs/releases/download/v{v}/sacdfs-{v}-1.src.rpm"
BUILD_PAGE = "https://copr.fedorainfracloud.org/coprs/build/{}"
AGENT = "sacdfs release workflow (https://github.com/dsd-toolbox/sacdfs)"
ENDED = {"succeeded", "failed", "canceled", "skipped", "forked"}
POLL_SECONDS = 30
WAIT_SECONDS = 90 * 60
# Answers in a row that may fail while waiting: about ten minutes of COPR being away.
MAX_ERRORS = 20


class Stop(Exception):
    """The reason why the version is not in COPR, for the log."""


class Refused(OSError):
    """An HTTP error answer of COPR."""

    def __init__(self, error):
        with error:
            super().__init__(f"HTTP {error.code}: {error.read(500).decode(errors='replace').strip()}")
        self.code = error.code


def call(path, auth=None, body=None):
    """One request to COPR's API; its JSON answer."""
    headers = {"User-Agent": AGENT, "Accept": "application/json"}
    if auth:
        headers["Authorization"] = "Basic " + base64.b64encode(":".join(auth).encode()).decode()
    data = None
    if body is not None:
        headers["Content-Type"] = "application/json"
        data = json.dumps(body).encode()
    try:
        with urllib.request.urlopen(urllib.request.Request(API + path, data, headers), timeout=60) as answer:
            return json.load(answer)
    except urllib.error.HTTPError as e:
        raise Refused(e) from None


def project_query():
    return urllib.parse.urlencode({"ownername": OWNER, "projectname": PROJECT})


def missing(version):
    """The project's systems (chroots) whose newest build is not a good one of this version."""
    chroots = call(f"/project?{project_query()}")["chroot_repos"]
    if not chroots:
        raise Stop("the COPR project has no system to build for")
    packages = {p["name"]: p["chroots"] for p in call(f"/monitor?{project_query()}")["packages"]}
    built = packages.get(PACKAGE, {})
    return sorted(c for c in chroots if (built.get(c, {}).get("state"), built.get(c, {}).get("pkg_version"))
                  != ("succeeded", f"{version}-1"))


def running(version):
    """The number of a build of this version that has not ended, or None."""
    query = f"{project_query()}&packagename={PACKAGE}&limit=20"
    for build in call(f"/build/list?{query}")["items"]:
        if build["state"] not in ENDED and build["source_package"].get("version") == f"{version}-1":
            return build["id"]
    return None


def submit(version, auth):
    """Starts the build; its number. Not repeated on an error: it might have started all the same."""
    try:
        call("/auth-check", auth)
    except Refused as e:
        if e.code in (401, 403):
            raise Stop("COPR refuses the API token. It ends after 180 days: renew it at "
                       "https://copr.fedorainfracloud.org/api and set COPR_LOGIN and COPR_TOKEN again") from e
        raise
    body = {"ownername": OWNER, "projectname": PROJECT, "pkgs": [SRPM.format(v=version)]}
    try:
        return call("/build/create/url", auth, body)["items"][0]["id"]
    except Refused as e:
        raise Stop(f"COPR did not take the build: {e}") from e


def wait(build):
    """Waits for the build's end; its last state."""
    end, errors, last = time.monotonic() + WAIT_SECONDS, 0, None
    while True:
        try:
            state, errors = call(f"/build/{build}")["state"], 0
        except (OSError, ValueError) as e:
            errors += 1
            if errors >= MAX_ERRORS:
                raise Stop(f"COPR does not answer: {e}") from e
        else:
            if state != last:
                print(f"build {build}: {state}", flush=True)
                last = state
            if state in ENDED:
                return state
        if time.monotonic() >= end:
            raise Stop(f"build {build} has not ended after {WAIT_SECONDS // 60} minutes (last state: {last}); "
                       "run this again to go on waiting")
        time.sleep(POLL_SECONDS)


def publish(version, auth):
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise Stop(f"{version!r} is not a final version")
    if not missing(version):
        print(f"COPR has sacdfs {version} for every system already; nothing to do")
        return
    build = running(version)
    if build is None:
        if not all(auth):
            raise Stop("COPR_LOGIN and COPR_TOKEN are not set")
        build = submit(version, auth)
    print(f"build {build}: {BUILD_PAGE.format(build)}", flush=True)
    state = wait(build)
    if state != "succeeded":
        raise Stop(f"build {build} ended as {state}: {BUILD_PAGE.format(build)}")
    left = missing(version)
    if left:
        raise Stop(f"build {build} succeeded, but these systems do not have {version}: {', '.join(left)}")
    print(f"COPR has sacdfs {version} for every system")


def main(args):
    if len(args) != 1:
        print("usage: copr-build.py VERSION", file=sys.stderr)
        return 2
    try:
        publish(args[0], (os.environ.get("COPR_LOGIN", ""), os.environ.get("COPR_TOKEN", "")))
    except (Stop, OSError, ValueError, KeyError) as e:
        print(f"::error title=COPR::{type(e).__name__ + ': ' if not isinstance(e, Stop) else ''}{e}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
