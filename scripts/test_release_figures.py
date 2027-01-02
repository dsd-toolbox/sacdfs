#!/usr/bin/env python3
"""Tests of the line `release-figure:` in the job log: `python3 -I scripts/test_release_figures.py`.

fuzz/run.sh, scripts/fuzz-built-targets.sh and scripts/leak-check.sh run whole, with stand-ins for
cargo, valgrind and the targets that print what the real ones print.
"""

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# A target's own output: `one` runs 1200 inputs, `two` 34, `bad` crashes.
TARGET = """case "$t" in
    one) echo "stat::number_of_executed_units: 1200" ;;
    two) echo "stat::number_of_executed_units: 34" ;;
    bad) echo "stat::number_of_executed_units: 5"; echo "SUMMARY: crash"; exit 77 ;;
esac
"""
CARGO = f"""#!/bin/bash
if [ "$1 $2" = "fuzz list" ]; then printf 'one\\ntwo\\n'; fi
if [ "$1 $2" = "fuzz run" ]; then t=$3; {TARGET} fi
if [ "$1" = test ]; then
    echo '{{"reason":"compiler-artifact","profile":{{"test":true}},"executable":"'"$PWD"'/target/debug/deps/unit-abc"}}'
fi
exit 0
"""
VALGRIND = """#!/bin/bash
while [[ $1 == -* ]]; do shift; done
exec "$@"
"""
TEST_BINARY = """#!/bin/bash
if [ "$1" = --list ]; then printf 'a: test\\nb: test\\nc: test\\n'; exit 0; fi
[ "$2" != "$FAILING" ] || { echo "test result: FAILED. 0 passed; 1 failed; 0 ignored"; exit 101; }
if [ "$2" = c ]; then echo "test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured"
else echo "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured"; fi
"""


class ReleaseFigures(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name)
        for script in ("fuzz/run.sh", "scripts/fuzz-built-targets.sh", "scripts/leak-check.sh"):
            (self.dir / script).parent.mkdir(exist_ok=True)
            shutil.copy(ROOT / script, self.dir / script)
        self.program("bin/cargo", CARGO)
        self.program("bin/valgrind", VALGRIND)

    def program(self, path, text):
        file = self.dir / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)
        file.chmod(0o755)

    def run_script(self, *command, **env):
        env = {**os.environ, "PATH": f"{self.dir}/bin:{os.environ['PATH']}", **env}
        done = subprocess.run(command, cwd=self.dir, env=env, text=True, capture_output=True, check=False)
        figures = [line for line in done.stdout.splitlines() if line.startswith("release-figure:")]
        return done.returncode, figures, done.stdout + done.stderr

    def test_fuzz_run_adds_the_inputs_of_every_target(self):
        code, figures, log = self.run_script("fuzz/run.sh", "1", "2")
        self.assertEqual((code, figures), (0, ["release-figure: fuzz_inputs=1234"]), log)

    def test_fuzz_run_counts_only_the_targets_of_this_run(self):
        self.run_script("fuzz/run.sh", "1", "2")
        code, figures, log = self.run_script("fuzz/run.sh", "1", "2", "two")
        self.assertEqual((code, figures), (0, ["release-figure: fuzz_inputs=34"]), log)

    def test_fuzz_run_with_a_crash_prints_no_figure(self):
        code, figures, log = self.run_script("fuzz/run.sh", "1", "2", "one", "bad")
        self.assertNotEqual(code, 0, log)
        self.assertEqual(figures, [], log)

    def built(self, *targets):
        for t in targets:
            (self.dir / "sources").mkdir(exist_ok=True)
            (self.dir / "sources" / f"{t}.rs").touch()
            self.program(f"build/{t}", f"#!/bin/bash\nt={t}\n{TARGET}")
        return self.run_script(
            "scripts/fuzz-built-targets.sh", "build", "corpus", "20", "crashes", FUZZ_TARGETS="sources"
        )

    def test_built_targets(self):
        code, figures, log = self.built("one", "two")
        self.assertEqual((code, figures), (0, ["release-figure: fuzz_inputs=1234"]), log)

    def test_built_targets_with_a_crash_print_no_figure(self):
        code, figures, log = self.built("one", "bad")
        self.assertEqual((code, figures), (1, []), log)

    def memcheck(self, failing=""):
        self.program("target/debug/deps/unit-abc", TEST_BINARY)
        (self.dir / "Cargo.toml").touch()
        return self.run_script("scripts/leak-check.sh", "memcheck", FAILING=failing)

    def test_memcheck_counts_the_tests_that_passed(self):
        code, figures, log = self.memcheck()
        self.assertEqual((code, figures), (0, ["release-figure: tests=2"]), log)

    def test_memcheck_with_a_failure_prints_no_figure(self):
        code, figures, log = self.memcheck(failing="b")
        self.assertEqual((code, figures), (1, []), log)


if __name__ == "__main__":
    unittest.main()
