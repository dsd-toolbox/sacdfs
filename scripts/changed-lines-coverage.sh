#!/usr/bin/env bash
# Which of the changed lines does no test run? cargo-llvm-cov measures, diff-cover compares with the change.
#
#   scripts/changed-lines-coverage.sh BASE               the change from BASE (a commit) to HEAD
#   scripts/changed-lines-coverage.sh --diff-file FILE   the change in FILE (`git diff` output), already applied here
#
# Advisory: a low figure and a failed test (the `tests` job judges those) end with status 0. A build that fails or a
# tool that fails ends red. The report goes to stdout and to GITHUB_STEP_SUMMARY when that names a file.
#
# It runs the unit tests and the integration tests that need no mount, not the whole suite: coverage counters need a
# build of their own, and the whole suite under them takes longer and needs a runner with FUSE. The nightly job
# measures the whole. DIFF_COVER names the diff-cover program when it is not on PATH.
set -euo pipefail
cd "$(dirname "$0")/.."

case ${1:-} in
  --diff-file) change=(--diff-file "${2:?--diff-file needs a file}") ;;
  '' | -*) echo "usage: $0 BASE | --diff-file FILE" >&2; exit 2 ;;
  *) git rev-parse --quiet --verify "$1^{commit}" >/dev/null || { echo "no such commit: $1" >&2; exit 2; }
     change=(--compare-branch "$1") ;;
esac
diff_cover=${DIFF_COVER:-diff-cover}
"$diff_cover" --version

# Not run here: every test mounts, or needs privileges, another program or many minutes.
left_out=(arenas deny_list differential drop_caps export listing_budget log_escape mount mount_index mount_reaper
  no_growth no_growth_in_mount probes replaced_mount rewritten_mount stall stop_signals unmount_helper
  unmount_helper_fuse upsample_memory upsample_mount)
targets=(--lib --bins)
for f in tests/*.rs; do
  name=$(basename "$f" .rs)
  case " ${left_out[*]} " in *" $name "*) ;; *) targets+=(--test "$name") ;; esac
done

out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
# The crates from the registry get no counters (scripts/coverage-rustc.sh); no debug information: smaller, faster links.
# --failure-mode all: a process killed while it wrote its profile leaves a broken file, which must not stop the merge (#127).
export RUSTC_WRAPPER=$PWD/scripts/coverage-rustc.sh CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0
SECONDS=0
cargo llvm-cov --locked --features nfs --ignore-run-fail --failure-mode all --lcov --output-path "$out/lcov.info" \
  "${targets[@]}" 2>&1 | tee "$out/tests.txt"
echo "build and tests: $SECONDS s"
[ -s "$out/lcov.info" ] || { echo "cargo llvm-cov wrote no report" >&2; exit 1; }
grep -q '^test result: ' "$out/tests.txt" || { echo "no test ran" >&2; exit 1; }

"$diff_cover" "$out/lcov.info" "${change[@]}" --show-uncovered --format "markdown:$out/report.md" >/dev/null
[ -s "$out/report.md" ] || { echo "diff-cover wrote no report" >&2; exit 1; }
{
  cat "$out/report.md"
  echo
  if grep -q '^test result: FAILED' "$out/tests.txt"; then
    echo "Some tests failed in this run, so the figure may be too low; the \`tests\` job says whether they pass."
    echo
  fi
  echo "Advisory. Only the unit tests and the integration tests without a mount ran: a line that only a mount runs (such as in \`src/fuse.rs\`) is listed although the \`tests\` job runs it."
} | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"
# The figure once more, as the last lines of a long log.
grep -E '^- \*\*(Total|Missing|Coverage)\*\*|^No lines with coverage' "$out/report.md" || true
