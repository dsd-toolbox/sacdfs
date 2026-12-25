#!/usr/bin/env python3
"""Tests of the pin checks of scripts/check-version-drift.py: `python3 -I scripts/test_check_version_drift.py`."""

import os
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True  # leaves no __pycache__ in the checkout
sys.path.insert(0, str(Path(__file__).resolve().parent))

import importlib.util

spec = importlib.util.spec_from_file_location("drift", Path(__file__).resolve().parent / "check-version-drift.py")
drift = importlib.util.module_from_spec(spec)
spec.loader.exec_module(drift)

DESIGN = "The pin is scarletbook 1.0.2, from crates.io (`=1.0.2`)\n"


class Tree:
    """A temporary checkout with just the files check_pins and cargo read."""

    def __init__(self, cargo, quality):
        self.dir = tempfile.TemporaryDirectory()
        root = Path(self.dir.name)
        (root / "docs").mkdir()
        (root / "Cargo.toml").write_text(cargo)
        (root / "docs/design.md").write_text(DESIGN)
        (root / "docs/pcm-quality.md").write_text(quality)

    def problems(self):
        old = os.getcwd()
        os.chdir(self.dir.name)
        try:
            _, pins = drift.cargo()
            out = []
            drift.check_pins(pins, out)
            return pins, out
        finally:
            os.chdir(old)
            self.dir.cleanup()


CARGO_OLD = 'version = "0.8.0"\nscarletbook = "=1.0.2"\nscarletbook-pcm = "=0.7.0"\n'
CARGO_NEW = 'version = "0.9.0"\nscarletbook = "=1.0.2"\ndsd2pcm = { version = "=0.2.0", default-features = false }\n'
HISTORY = "From #84 to 0.8.0 the converter was `scarletbook-pcm` (0.5.3 to 0.7.0); since 0.9.0 it is dsd2pcm.\n"


class Pins(unittest.TestCase):
    def test_a_scarletbook_pcm_pin_is_still_compared(self):
        _, ok = Tree(CARGO_OLD, "`scarletbook-pcm` (0.7.0)\n").problems()
        self.assertEqual(ok, [])
        _, bad = Tree(CARGO_OLD, "`scarletbook-pcm` (0.6.1)\n").problems()
        self.assertEqual(len(bad), 1)
        self.assertIn("scarletbook-pcm 0.6.1, Cargo.toml pins =0.7.0", bad[0])

    def test_without_the_scarletbook_pcm_pin_the_dsd2pcm_version_must_be_quoted(self):
        pins, out = Tree(CARGO_NEW, HISTORY).problems()
        self.assertEqual(pins, {"scarletbook": "1.0.2", "dsd2pcm": "0.2.0"})
        self.assertEqual(len(out), 1)  # the history sentence alone is not enough
        self.assertIn('no "`dsd2pcm` (X)" mention', out[0])
        _, ok = Tree(CARGO_NEW, HISTORY + "The converter is `dsd2pcm` (0.2.0).\n").problems()
        self.assertEqual(ok, [])

    def test_a_quoted_dsd2pcm_version_is_compared_with_the_pin(self):
        _, bad = Tree(CARGO_NEW, HISTORY + "The converter is `dsd2pcm` (0.1.2).\n").problems()
        self.assertEqual(len(bad), 1)
        self.assertIn("dsd2pcm 0.1.2, Cargo.toml pins =0.2.0", bad[0])

    def test_with_neither_pin_the_check_fails(self):
        _, out = Tree('version = "0.9.0"\nscarletbook = "=1.0.2"\n', HISTORY).problems()
        self.assertEqual(len(out), 1)
        self.assertIn("neither a scarletbook-pcm nor a dsd2pcm pin", out[0])

    def test_the_design_pin_is_still_compared(self):
        t = Tree(CARGO_NEW.replace("=1.0.2", "=1.0.3"), HISTORY + "The converter is `dsd2pcm` (0.2.0).\n")
        _, out = t.problems()
        self.assertEqual(len(out), 2)  # both numbers of the line


D = "a" * 64
OTHER = "b" * 64
FILES = dict(drift.DIGEST_FILES)
COMPOSE = "services:\n  sacdfs:\n    image: ghcr.io/dsd-toolbox/sacdfs:0.9.0"
UNRAID = "<Repository>ghcr.io/dsd-toolbox/sacdfs:0.9.0"
TRUENAS = 'images:\n  image:\n    repository: ghcr.io/dsd-toolbox/sacdfs\n    tag: "0.9.0'


class DigestPins(unittest.TestCase):
    def check(self, path, text):
        out = []
        drift.check_digest_text(path, text, FILES[path], "0.9.0", "sha256:" + D, out)
        return out

    def texts(self, tail):
        return {
            "deploy/nas-compose.yaml": COMPOSE + tail + "\n",
            "deploy/unraid/sacdfs.xml": UNRAID + tail + "</Repository>\n",
            "deploy/truenas/sacdfs/ix_values.yaml": TRUENAS + tail + '"\n',
        }

    def test_the_published_digest_passes_in_all_three_files(self):
        for path, text in self.texts("@sha256:" + D).items():
            self.assertEqual(self.check(path, text), [], path)

    def test_a_missing_pin_is_reported_in_all_three_files(self):
        for path, text in self.texts("").items():
            out = self.check(path, text)
            self.assertEqual(len(out), 1, path)
            self.assertIn("pinned by no digest", out[0])

    def test_another_digest_is_reported(self):
        for path, text in self.texts("@sha256:" + OTHER).items():
            out = self.check(path, text)
            self.assertEqual(len(out), 1, path)
            self.assertIn(OTHER, out[0])

    def test_no_image_reference_is_a_failure_of_the_check(self):
        out = self.check("deploy/nas-compose.yaml", "services: {}\n")
        self.assertEqual(len(out), 1)
        self.assertIn("update this check", out[0])

    def test_another_version_is_left_to_the_version_check(self):
        out = []
        drift.check_digest_text(
            "deploy/nas-compose.yaml",
            COMPOSE.replace("0.9.0", "0.8.0") + "\n",
            FILES["deploy/nas-compose.yaml"],
            "0.9.0",
            "sha256:" + D,
            out,
        )
        self.assertEqual(out, [])

    def test_a_digest_on_an_unpublished_version_is_reported_in_all_three_files(self):
        for path, text in self.texts("@sha256:" + OTHER).items():
            out = []
            drift.check_unpublished_text(path, text, FILES[path], "0.9.0", out)
            self.assertEqual(len(out), 1, path)
            self.assertIn("not published yet", out[0])

    def test_a_tag_without_digest_passes_while_unpublished(self):
        for path, text in self.texts("").items():
            out = []
            drift.check_unpublished_text(path, text, FILES[path], "0.9.0", out)
            self.assertEqual(out, [], path)

    def test_an_unpublished_version_is_not_checked(self):
        out = []
        drift.check_digests("0.9.1", {"0.9.0": "2026-11-25"}, out)
        self.assertEqual(out, [])


CHANGELOG = """# Changelog

## [Unreleased]

## [0.9.2] - 2026-12-06

## [0.9.1] - 2026-12-04 [YANKED]

## [0.9.0] - 2026-11-25
"""


class Changelog(unittest.TestCase):
    def problems(self, published, text=CHANGELOG, under_way=lambda v: False):
        old = os.getcwd()
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "CHANGELOG.md").write_text(text)
            os.chdir(d)
            try:
                out = []
                drift.check_changelog("0.9.2", published, out, under_way)
                return out
            finally:
                os.chdir(old)

    def test_a_yanked_version_needs_no_release(self):
        self.assertEqual(self.problems({"0.9.0": "2026-11-25"}), [])

    def test_a_yanked_version_with_a_release_is_reported(self):
        out = self.problems({"0.9.0": "2026-11-25", "0.9.1": "2026-12-04"})
        self.assertEqual(len(out), 1)
        self.assertIn("0.9.1 is marked [YANKED]", out[0])

    def test_an_unmarked_version_without_a_release_is_reported(self):
        out = self.problems({"0.9.0": "2026-11-25"}, CHANGELOG.replace(" [YANKED]", ""))
        self.assertEqual(len(out), 1)
        self.assertIn("0.9.1 has no published release", out[0])

    def test_an_older_version_whose_release_is_under_way_passes(self):
        asked = []
        out = self.problems(
            {"0.9.0": "2026-11-25"}, CHANGELOG.replace(" [YANKED]", ""), lambda v: asked.append(v) or True
        )
        self.assertEqual((out, asked), ([], ["0.9.1"]))

    def under_way(self, tag, runs):
        def get(path):
            if path == "git/ref/tags/v0.9.1":
                return {"ref": "refs/tags/v0.9.1"} if tag else None
            self.assertEqual(path, "actions/workflows/release.yml/runs?event=push&branch=v0.9.1&per_page=20")
            return {"workflow_runs": runs}

        return drift.release_under_way("0.9.1", get)

    def test_a_release_is_under_way_only_with_a_tag_and_an_unfinished_run_of_it(self):
        def run(i, status, branch="v0.9.1"):
            return {"id": i, "status": status, "head_branch": branch}

        self.assertTrue(self.under_way(True, [run(1, "queued")]))
        self.assertTrue(self.under_way(True, [run(1, "completed"), run(2, "waiting")]))
        self.assertFalse(self.under_way(True, [run(2, "completed"), run(1, "in_progress")]))
        self.assertFalse(self.under_way(True, []))
        self.assertFalse(self.under_way(True, [run(1, "queued", "v0.9.10")]))
        self.assertFalse(self.under_way(False, [run(1, "queued")]))

    def test_a_wrong_date_is_reported(self):
        out = self.problems({"0.9.0": "2026-11-24"})
        self.assertEqual(len(out), 1)
        self.assertIn("0.9.0 dated 2026-11-25, released 2026-11-24", out[0])


PAGE = """Notes.

## Downloads

- a file

## Tested before release

Counted by a script.

- **Fuzz inputs:** 5

[Test plan](https://example.org/plan)
"""
README = "# x\n\n<!-- tested-release -->\nold\n<!-- /tested-release -->\n\n## After\n"


class Tested(unittest.TestCase):
    """README.md carries the block of the published release's page."""

    def in_readme(self, act, text=README):
        old = os.getcwd()
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "README.md").write_text(text)
            os.chdir(d)
            try:
                return act(), (Path(d) / "README.md").read_text()
            finally:
                os.chdir(old)

    def problems(self, text, published=("0.9.0",), page=PAGE):
        out = []
        self.in_readme(lambda: drift.check_tested("0.9.0", published, out, lambda v: page), text)
        return out

    def written(self, page):
        return self.in_readme(lambda: drift.write_tested("0.9.0", lambda v: page))[1]

    def test_what_is_written_is_the_block_and_passes(self):
        for page in (PAGE, PAGE.replace("\n", "\r\n"), PAGE + "\n## Later\n\nmore\n"):
            text = self.written(page)
            self.assertIn("[0.9.0](https://github.com/dsd-toolbox/sacdfs/releases/tag/v0.9.0)", text)
            self.assertIn(
                "\nCounted by a script.\n\n- **Fuzz inputs:** 5\n\n[Test plan](https://example.org/plan)\n<!-- /", text
            )
            self.assertTrue(text.startswith("# x\n\n<!--") and text.endswith("-->\n\n## After\n"))
            for other in ("old", "a file", "more"):
                self.assertNotIn(other, text)
            self.assertEqual(self.problems(text, page=page), [])

    def test_other_figures_than_the_page_are_reported(self):
        out = self.problems(self.written(PAGE), page=PAGE.replace("5", "6"))
        self.assertEqual(len(out), 1)
        self.assertIn("README.md:3: not the figures on the page of 0.9.0", out[0])

    def test_before_the_release_the_older_figures_stay(self):
        self.assertEqual(self.problems(README, published=("0.8.0",)), [])

    def test_a_page_without_the_block_leaves_no_older_figures(self):
        text = self.written("Notes.\n")
        self.assertIn("has no figures", text)
        self.assertNotIn("old", text)
        self.assertEqual(self.problems(text, page="Notes.\n"), [])

    def test_missing_markers_and_a_page_that_cannot_be_read_are_reported(self):
        self.assertIn("0 parts between", self.problems("# x\n", published=())[0])

        def down(v):
            raise OSError("down")

        out = []
        self.in_readme(lambda: drift.check_tested("0.9.0", ("0.9.0",), out, down))
        self.assertIn("cannot read the figures of 0.9.0 (down)", out[0])

    def test_a_block_with_a_comment_is_refused(self):
        with self.assertRaises(ValueError):
            drift.tested_text("0.9.0", PAGE.replace("5", "<!-- /tested-release -->"))


if __name__ == "__main__":
    unittest.main()
