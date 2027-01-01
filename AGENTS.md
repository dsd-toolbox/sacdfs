# Agent notes: sacdfs

Project facts for coding agents. Build and test commands are in CONTRIBUTING.md and the Makefile; read them first.

## Build and test
Before every push run `make check`: format, ShellCheck, ruff, the copies check, the check for committed binaries, clippy, the fast Rust unit tests and the Python tests in `scripts/`. It prints one line per step when green. CI's lint job runs the same target. CI also runs, and `make check` does not: the FUSE tests, arm64, cargo-deny, the docs checks, Miri (nightly on main), the AddressSanitizer in the fuzz targets, fuzzing, valgrind, the soak, benchmarks and the other platforms. GitHub also runs the address and thread sanitizers over the library and integration tests, nightly (`sanitizers.yml`).

The mount tests (they need `/dev/fuse` and `fusermount3`) and the dependency check, by hand:
<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
SACDFS_FUSE_TESTS=1 cargo test --locked
cargo deny check advisories bans licenses sources
```
The docs checks, by hand: `python3 scripts/check-docs.py`, `python3 scripts/check-version-drift.py`, `python3 scripts/check-release-pages.py`. Docs change in the same pull request as the code (README.md, docs/options.md, docs/user-guide.md, the man pages, CHANGELOG.md under "Unreleased"). The changelog rule is in CONTRIBUTING.md ("The changelog"): entries are for people who install and use sacdfs; CI, test and tooling work gets none.

## Code rule
Every `unsafe` block needs a `// SAFETY:` comment.

## Public text
No host names, private addresses, local paths or personal details (CONTRIBUTING.md, privacy rules).

## Clean room
The DST decoder is a separate clean room (scarletbook-rs). Do not reason about anything that touches that boundary here.
