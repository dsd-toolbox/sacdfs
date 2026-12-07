# Agent notes: sacdfs

Facts taken from this repository's own CONTRIBUTING.md, Makefile and docs/development.md; read them first.

## Build and test
Before every push run `make check` (format, shellcheck, ruff, copies check, clippy, fast unit tests; one line per step when green). CI's lint job runs the same target. CI also runs, and `make check` does not: the FUSE tests, arm64, cargo-deny, docs checks, sanitizers, Miri, fuzzing, valgrind, soak, benchmarks and the other platforms.

The steps by hand:
<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
SACDFS_FUSE_TESTS=1 cargo test --locked
cargo deny check advisories bans licenses sources
```
Python helpers: `ruff check`, `sh .github/scripts/check-copies.sh`, `python3 scripts/check-docs.py`, `python3 scripts/check-version-drift.py`. Docs change in the same pull request as the code (README.md, docs/options.md, man pages, CHANGELOG.md under "Unreleased"). The changelog is for people who install and use sacdfs: an entry says what changed for them in words they would use; changes to CI, tests, soak or packaging scripts, the release job and repository tooling get no entry (the pull request text and commit message record them).

## Quality gates and where they run
Per change: `.forgejo/workflows/ci.yml` on the lab runners (required checks on the pull request). Before a release: `.forgejo/workflows/candidate-gate.yml` on a `v*-rc*` tag (the tag job makes it); its verdict `candidate-gate / verdict` must be green for the exact commit that is tagged. Every `unsafe` block needs a `// SAFETY:` comment.

## Public text
No host names, private addresses, local paths or personal details (CONTRIBUTING.md, privacy rules). A public comment from an agent ends with `🤖 AI agent (Claude Code) · sacdfs maintenance`.

## Clean room
The DST decoder is a separate clean room (scarletbook-rs). Anything that touches that boundary is not reasoned about here: label the issue `needs: owner`.

## Where the truth lives (pipeline, 1 Dec 2026)
- Internal main of this repository is public main plus the merged, not yet released work. GitHub receives it by the mirror; nothing is merged on GitHub. Issues are worked on the internal twin here, never on GitHub.
- The old `-dev` and `-work` repositories of this product are reference only. Do not push to them.
- Never delete history (branch, tag, commit): decide, then move the branch under `archive/`.
- The first job of a Developer here is the issue "Reconcile the local repositories with the public one" (it carries `RECONCILE-SURVEY.md`).
