#!/usr/bin/env python3
"""Tests of scripts/check-release-pages.py: `python3 -I scripts/test_check_release_pages.py`.

Each failing case is a real miss the check must catch (a positive control); the passing cases
show it does not fail what it should let through."""

import importlib.util
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True  # leaves no __pycache__ in the checkout

spec = importlib.util.spec_from_file_location("pages", Path(__file__).resolve().parent / "check-release-pages.py")
pages = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pages)

LINK = "docs/user-guide.md#listening-in-dsd128-and-dsd256---upsample"
OTHER = "docs/user-guide.md#something-else"


def changelog(*bullets, version="1.2.3", kind="Added"):
    body = "\n".join(bullets)
    return (
        f"# Changelog\n\n## [Unreleased]\n\n## [{version}] - 2026-01-01\n\n### {kind}\n\n{body}\n\n"
        "## [1.2.2] - 2025-12-01\n\n### Added\n\n- **Old.** Nothing to link here.\n"
    )


def problems(log, readme, version="1.2.3"):
    out = []
    pages.check_bullets(log, readme, version, out)
    return out


class Bullets(unittest.TestCase):
    def test_a_covered_bullet_passes(self):
        log = changelog(f"- **A feature.** It does a thing ([guide]({LINK})).")
        self.assertEqual(problems(log, f"See [the guide]({LINK})."), [])

    def test_a_link_split_over_lines_is_still_covered(self):
        log = changelog(f"- **A feature.** It does a thing ([user\n  guide]({LINK})).")
        self.assertEqual(problems(log, f"[x]({LINK})"), [])

    def test_a_bullet_the_readme_does_not_link_fails(self):
        log = changelog(f"- **A feature.** It does a thing ([guide]({LINK})).")
        out = problems(log, f"Only [another page]({OTHER}).")
        self.assertEqual(len(out), 1)
        self.assertIn("README.md: does not link", out[0])

    def test_a_bullet_without_any_link_or_skip_fails(self):
        out = problems(changelog("- **A feature.** No link at all."), f"[x]({LINK})")
        self.assertEqual(len(out), 1)
        self.assertIn("no (docs/...md#anchor) link", out[0])

    def test_a_skip_with_a_reason_passes(self):
        log = changelog("- **Internal.** A refactor. <!-- release-note: skip -- no user-visible change -->")
        self.assertEqual(problems(log, "nothing"), [])

    def test_the_skips_are_counted(self):
        log = changelog(
            "- **A.** x <!-- release-note: skip -- internal -->", "- **B.** y <!-- release-note: skip -- internal -->"
        )
        skipped = []
        out = []
        pages.check_bullets(log, "nothing", "1.2.3", out, skipped)
        self.assertEqual((out, len(skipped)), ([], 2))

    def test_a_skip_without_a_reason_fails(self):
        log = changelog("- **Internal.** A refactor. <!-- release-note: skip -->")
        out = problems(log, "nothing")
        self.assertEqual(len(out), 1)
        self.assertIn("without a reason", out[0])

    def test_changed_is_checked_like_added(self):
        out = problems(changelog("- **A change.** No link.", kind="Changed"), "x")
        self.assertEqual(len(out), 1)

    def test_fixed_is_not_checked(self):
        self.assertEqual(problems(changelog("- **A fix.** No link.", kind="Fixed"), "x"), [])

    def test_one_miss_among_covered_bullets_is_the_only_problem(self):
        log = changelog(f"- **One.** ([g]({LINK}))", "- **Two.** No link.")
        out = problems(log, f"[x]({LINK})")
        self.assertEqual(len(out), 1)
        self.assertIn("Two", out[0])

    def test_a_missing_section_fails_closed(self):
        out = problems(changelog("- **A.** x", version="9.9.9"), "x", version="1.2.3")
        self.assertEqual(out, ["CHANGELOG.md: no section for 1.2.3"])

    def test_the_older_sections_are_not_read(self):
        # the 1.2.2 section's bullet has no link; only 1.2.3 is checked
        log = changelog(f"- **New.** ([g]({LINK}))")
        self.assertEqual(problems(log, f"[x]({LINK})"), [])


def git(root, *args):
    subprocess.run(["git", "-C", str(root), *args], check=True, capture_output=True)


class Base(unittest.TestCase):
    """--base: a version move needs a README change."""

    def repo(self, old_version, new_version, readme_changes):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        root = Path(d.name)
        git(root, "init", "-q")
        git(root, "config", "user.email", "t@example.org")
        git(root, "config", "user.name", "t")
        (root / "Cargo.toml").write_text(f'[package]\nname = "x"\nversion = "{old_version}"\n')
        (root / "README.md").write_text("one\n")
        git(root, "add", "-A")
        git(root, "commit", "-q", "-m", "base")
        (root / "Cargo.toml").write_text(f'[package]\nname = "x"\nversion = "{new_version}"\n')
        if readme_changes:
            (root / "README.md").write_text("two\n")
        git(root, "add", "-A")
        git(root, "commit", "-q", "--allow-empty", "-m", "head")
        return root

    def run_in(self, root, ver):
        import os

        old = os.getcwd()
        os.chdir(root)
        try:
            out = []
            pages.check_base(root, "HEAD^1", ver, out)
            return out
        finally:
            os.chdir(old)

    def test_a_version_move_without_a_readme_change_fails(self):
        out = self.run_in(self.repo("1.0.0", "1.1.0", False), "1.1.0")
        self.assertEqual(len(out), 1)
        self.assertIn("not changed", out[0])

    def test_a_version_move_with_a_readme_change_passes(self):
        self.assertEqual(self.run_in(self.repo("1.0.0", "1.1.0", True), "1.1.0"), [])

    def test_no_version_move_needs_no_readme_change(self):
        self.assertEqual(self.run_in(self.repo("1.1.0", "1.1.0", False), "1.1.0"), [])

    def test_an_unknown_base_fails_closed(self):
        root = self.repo("1.0.0", "1.1.0", True)
        import os

        old = os.getcwd()
        os.chdir(root)
        try:
            out = []
            pages.check_base(root, "no-such-ref", "1.1.0", out)
        finally:
            os.chdir(old)
        self.assertEqual(len(out), 1)
        self.assertIn("cannot compare", out[0])


if __name__ == "__main__":
    unittest.main()
