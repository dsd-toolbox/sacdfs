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


GUIDE_TEXT = {
    "docs/install/windows.md": "# Windows\n\n**Tested:** 0.10.2, on Windows 11.\n",
    "docs/install/macos.md": "# macOS\n\n**Tested:** 0.10.2, on macOS 27.\n",
    "docs/install/truenas-scale.md": "# TrueNAS\n\n**Tested:** 0.7.0, the catalog app.\n",
    "docs/install/docker-podman.md": "# Stores\n\n**Tested:** 0.7.0, the catalog app.\n",
}
GUIDE_LIST = [
    "- Windows: not walked, last on 0.10.2",
    "- macOS: not walked, last on 0.10.2",
    "- TrueNAS: not walked, last on 0.7.0",
    "- Store apps: not walked, last on 0.7.0",
]


def guide_problems(bullets, version="0.11.0", guides=None, heading="### Install guides"):
    log = f"# Changelog\n\n## [Unreleased]\n\n## [{version}] - 2026-12-20\n\n### Fixed\n\n- A fault.\n\n"
    if bullets is not None:
        log += heading + "\n\n" + "\n".join(bullets) + "\n\n"
    log += "## [0.10.4] - 2026-12-09\n\n### Install guides\n\n- Windows: walked on 0.10.4-rc2, 2026-12-09\n"
    texts = dict(GUIDE_TEXT, **(guides or {}))
    out = []

    def read(path):
        if texts[path] is None:
            raise OSError("missing")
        return texts[path]

    pages.check_guides(log, version, read, out)
    return out


class Guides(unittest.TestCase):
    def test_four_guides_not_walked_and_agreeing_pass(self):
        self.assertEqual(guide_problems(GUIDE_LIST), [])

    def test_versions_up_to_0_10_4_are_not_checked(self):
        self.assertEqual(guide_problems(None, version="0.10.4"), [])
        self.assertEqual(guide_problems(None, version="0.9.12"), [])

    def test_a_section_without_the_list_fails(self):
        out = guide_problems(None)
        self.assertEqual(len(out), 1)
        self.assertIn("no `### Install guides` list", out[0])

    def test_the_list_of_an_older_section_does_not_count(self):
        # the 0.10.4 section of the fixture has a list; 0.11.0 has none
        self.assertEqual(len(guide_problems(None, version="0.11.0")), 1)

    def test_a_missing_guide_fails(self):
        out = guide_problems(GUIDE_LIST[:3])
        self.assertEqual(len(out), 1)
        self.assertIn("Store apps", out[0])

    def test_a_walk_on_a_candidate_of_this_version_passes(self):
        bullets = ["- Windows: walked on 0.11.0-rc.2, 2026-12-19"] + GUIDE_LIST[1:]
        guides = {"docs/install/windows.md": "**Tested:** 0.11.0-rc.2, on Windows 11.\n"}
        self.assertEqual(guide_problems(bullets, guides=guides), [])
        guides = {"docs/install/windows.md": "**Tested:** 0.11.0, on Windows 11.\n"}
        self.assertEqual(
            guide_problems(["- Windows: walked on 0.11.0-rc2, 2026-12-19"] + GUIDE_LIST[1:], guides=guides), []
        )

    def test_walked_but_the_guide_still_names_the_old_version_fails(self):
        out = guide_problems(["- Windows: walked on 0.11.0-rc.2, 2026-12-19"] + GUIDE_LIST[1:])
        self.assertEqual(len(out), 1)
        self.assertIn("docs/install/windows.md: the Tested line says 0.10.2", out[0])

    def test_walked_on_another_version_fails(self):
        out = guide_problems(["- Windows: walked on 0.10.2, 2026-12-07"] + GUIDE_LIST[1:])
        self.assertEqual(len(out), 1)
        self.assertIn("not a candidate of 0.11.0", out[0])

    def test_a_guide_moved_to_the_new_version_while_the_list_says_not_walked_fails(self):
        guides = {"docs/install/macos.md": "**Tested:** 0.11.0, on macOS 27.\n"}
        out = guide_problems(GUIDE_LIST, guides=guides)
        self.assertEqual(len(out), 1)
        self.assertIn("docs/install/macos.md: the Tested line says 0.11.0", out[0])

    def test_a_stale_last_on_version_fails(self):
        out = guide_problems(GUIDE_LIST[:2] + ["- TrueNAS: not walked, last on 0.7.2"] + GUIDE_LIST[3:])
        self.assertEqual(len(out), 1)
        self.assertIn("last on 0.7.2", out[0])

    def test_free_text_and_a_walk_without_a_date_fail(self):
        for text in ("walked", "walked on 0.11.0-rc.1", "fine", "not walked"):
            out = guide_problems([f"- Windows: {text}"] + GUIDE_LIST[1:])
            self.assertEqual(len(out), 1, text)
            self.assertIn("write `walked on", out[0])

    def test_a_guide_without_a_tested_line_or_unreadable_fails(self):
        out = guide_problems(GUIDE_LIST, guides={"docs/install/macos.md": "# macOS\n"})
        self.assertIn("no line starting with `**Tested:**", out[0])
        out = guide_problems(GUIDE_LIST, guides={"docs/install/macos.md": None})
        self.assertIn("cannot read", out[0])

    def test_the_guides_of_this_checkout_have_a_tested_line(self):
        root = Path(__file__).resolve().parent.parent
        for path in pages.GUIDES.values():
            self.assertIsNotNone(pages.TESTED.search((root / path).read_text()), path)


if __name__ == "__main__":
    unittest.main()
