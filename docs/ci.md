[sacdfs](../README.md) › [Documentation](README.md) › CI layout

# Continuous integration layout

sacdfs splits CI into two tiers so pull requests stay fast while full verification runs on
public `main` and nightly schedules:

1. **Pre-merge checks** run on every pull request push and aim to finish within 10 minutes.
   They gate merges with required status checks. Unreviewed pull-request code is never pushed
   to GitHub.
2. **Post-merge and nightly checks** run on GitHub Actions after commits land on `main`
   (and on scheduled runs). Their results gate release tags.

## Which check runs where

| Check | Tier | Trigger | Why it runs there |
|---|---|---|---|
| `fmt + clippy` (required) | Pre-merge | PR (code), `main` | Fast feedback via `make check`, ShellCheck, ruff, systemd verify, clippy, and rustdoc. Skipped on docs-only PRs. |
| `tests` with FUSE (required) | Pre-merge | PR (code), `main` | Linux FUSE mount tests need `/dev/fuse` and `fusermount3`; pre-merge is the authoritative FUSE gate. Skipped on docs-only PRs. |
| `cargo-deny` (required) | Pre-merge | PR, `main` | Fast offline checks for licenses, bans, and sources on the core and fuzz lock files. |
| `readme options and man pages` | Pre-merge | PR, `main` | Keeps `docs/options.md`, `man/`, equal copies, hash lists, and container hardening in sync. |
| `docs` | Pre-merge | PR, `main` | Fast offline link, version-drift, release-page, and APT-key checks. |
| `no private names` | Pre-merge | PR, `main` | Scans commit identities and tracked files before merge. |
| `miri (short, engine)` | Pre-merge (non-required) | PR (Rust/Miri paths) | Short smoke check on `engine::` (hand-written `unsafe` slab pool). Time-boxed to 10 min. |
| `fuzz (short, headers + names)` | Pre-merge (non-required) | PR (Rust/fuzz paths) | Short 10 s smoke run per target on two core parsers. Time-boxed to 10 min. |
| `miri` (6 shards) | GitHub Actions (`miri.yml`) | `main`, nightly | Full library unit test suite under Miri (`scripts/miri.sh --shard K/6`, round-robin). Too slow for PRs; 6 shards keep each job around 10–15 min. |
| `sanitizers` (5 shards) | GitHub Actions (`sanitizers.yml`) | `main`, nightly | ASan+LSan (`lib`, `integration 1/2`, `integration 2/2`) and TSan (`lib`, `integration`) across unit tests and non-FUSE integration tests. |
| `msrv` and `features` matrix | GitHub Actions (`msrv.yml`) | PR, `main`, nightly | MSRV 1.85.0 checks and full feature matrix (`no-default`, default, `nfs`, `man`, `nfs+man`, `nfs+mock-endpoints`) across MSRV and stable. |
| `windows` (`windows.yml`) | GitHub Actions | PR, `main`, nightly | Native Windows WinFsp build, clippy, tests, corpus mount, and `winfsp/` cargo-deny. |
| `sacdfs-nfs` (`sacdfs-nfs.yml`) | GitHub Actions | PR, `main`, nightly | Linux kernel NFS comparison and native macOS (Apple Silicon and Intel) tests and mounts. |
| `core-portable` (`core-portable.yml`) | GitHub Actions | PR, `main`, nightly | Core non-FUSE tests on Windows and macOS runners. |
| `ci` (`test-arm64`, `test-i686`, `lint`, `readme-options`) | GitHub Actions | PR, `main` | Portable Linux checks plus native ARM64 (`ubuntu-24.04-arm`) and 32-bit i686 coverage. See note below on FUSE. |
| `clusterfuzzlite` | GitHub Actions (`clusterfuzzlite.yml`) | `main`, nightly | ClusterFuzzLite over all 16 fuzz targets in `batch` mode (300 s on `main`, 1200 s nightly) with cached corpus and SARIF upload. |
| `fuzz` (`fuzz.yml`) | GitHub Actions | PR (paths), `main`, weekly | `cargo-fuzz` on x86-64 and i686 (without ASan) with weekly 20 min runs and corpus cache. |
| `coverage` (`coverage.yml`) | GitHub Actions | PR, `main` | Full test suite under `cargo-llvm-cov` with Codecov OIDC upload. |
| `nfs` (`nfs.yml`) | GitHub Actions | PR, `main`, nightly | Root `open_by_handle_at` file-handle tests (x86-64 and ARM64) and loopback kernel NFS export. |
| `deny` (`deny.yml`) | GitHub Actions | PR, `main`, weekly | Dependency licenses, bans, sources, and fresh advisory checks. |
| `codeql`, `scorecard`, `zizmor`, `dependency-review` | GitHub Actions | PR / `main` / weekly | Security scanning for Rust, workflows, and dependencies. |
| `docs`, `docs-check` | GitHub Actions | PR, `main`, weekly | Shared documentation lint, link checks, command execution, and drift checks. |
| `leaks` (`memcheck`, `soak`) | GitHub Actions | Weekly, manual | Long valgrind memcheck and 20 min corpus soak. |
| Release-candidate gate, perf timing, real discs | Pre-merge environment | Candidate tags, manual | Hardware-specific, FUSE-intensive, or long-running release checks stay in the release gate. |

> **Note on FUSE tests on GitHub:** Pre-merge CI is the authoritative gate for Linux FUSE
> tests. Existing GitHub `ci.yml` jobs (`test`, `test-arm64`, `test-i686`) still run FUSE
> tests post-merge because they also provide the only automated ARM64 and 32-bit i686 FUSE
> regression coverage on every push to `main`.

## Shared scripts

GitHub Actions workflows run from the published repository tree, which excludes private CI
directories. Shared scripts that both tiers need live in `scripts/`:

- `scripts/miri.sh` — runs Miri per test with optional `--shard K/N` (round-robin over the
  sorted test list) and `--filter REGEX` (used by the short pre-merge subset).
- `scripts/miri-known.tsv` — reviewed list of non-UB failures and compute-heavy timeouts.
- `scripts/miri-tree-borrows.tsv` — tests run under `-Zmiri-tree-borrows` for upstream
  `crossbeam-epoch` Stacked Borrows incompatibility.
- `scripts/lsan.supp` — LeakSanitizer suppressions paired with `scripts/leak-check.supp`.

`sanitizers.yml` excludes integration tests that replace the global allocator
(`acoustid_memory`, `upsample_memory`) or manipulate process capabilities and signal handlers
(`drop_caps`, `stop_signals`), because those conflict with sanitizer runtime interception.

## Concurrency and path filters

- Pre-merge `ci.yml` uses `cancel-in-progress: true` for pull requests only; pushes to `main`
  finish.
- Docs-only pull requests (files strictly under `docs/`, excluding `docs/quality/` and
  `docs/options.md`) skip `lint`, `tests`, `miri-short`, and `fuzz-short`.
- `miri-short` and `fuzz-short` run only on pull requests that touch `src/`, `Cargo.toml`,
  `Cargo.lock`, `fuzz/`, or the Miri helper scripts.
- New post-merge GitHub workflows (`miri.yml`, `sanitizers.yml`, `clusterfuzzlite.yml`) run on
  `push` to `main`, `schedule`, and `workflow_dispatch` with no `pull_request` trigger.

## Security rules for GitHub Actions workflows

- Every `uses:` action is pinned to a full 40-character commit SHA with a version comment.
- Top-level permissions are `contents: read`. Only `clusterfuzzlite.yml` grants job-level
  `security-events: write`, solely so `output-sarif: true` can upload findings to GitHub Code
  Scanning (matching `codeql.yml`).
- No repository secrets are required by the new workflows.
- Every workflow uses caching (`Swatinem/rust-cache` or `actions/cache`).
- Every job sets an explicit `timeout-minutes` well under 6 hours (45 minutes or less for the
  new workflows).
- Workflows must pass `zizmor --offline` with zero findings.

## Expected wall times

### Pre-merge baseline vs split

Measured across the last 50 pre-merge workflow runs:

- Before: each pull request ran 15 jobs total (11 in `ci.yml` plus 4 policy/gate workflows).
  Completed `ci.yml` pull request runs (n = 4) had a median wall time of **38.6 min**
  (range 27.4–40.0 min, p90 40.0 min).
- After: `check-i686`, `cross-windows`, `cross-macos`, and `msrv` are removed from pre-merge
  `ci.yml`, cutting the baseline `ci.yml` run from 11 to **7 jobs** (or **9 jobs** when Rust
  or fuzz paths trigger the two short non-required smoke checks). Documentation-only PRs skip
  `lint`, `tests`, `miri-short`, and `fuzz-short`.

### Post-merge GitHub Actions estimates (parallel shards)

- `miri.yml` (6 shards, 4 parallel workers each): ~10–15 min wall time per shard (the
  unsharded nightly baseline takes ~59 min total).
- `sanitizers.yml` (5 shards: ASan lib, 2 non-FUSE integration batches, TSan lib, TSan
  integration): ~10–25 min wall time per shard.
- `msrv.yml` (MSRV check plus 12-cell feature matrix across 1.85.0 and 1.99.1): ~5–15 min
  wall time per job.
- `clusterfuzzlite.yml`: ~10–15 min on `push` to `main` (300 s batch + build) and ~25–30 min
  nightly (1200 s batch + build).

## Rule for adding new CI jobs

1. Put a job in **pre-merge CI** only if it is required to merge a pull request, needs Linux
   `/dev/fuse` or lab-only hardware, or completes reliably in under 10 minutes (or as a
   strictly time-boxed, path-filtered, non-required smoke check).
2. Put everything else—cross-platform runners, sharded Miri, sanitizers, feature matrices,
   long fuzzing batches, weekly advisories, and coverage—in **GitHub Actions** on `main` and
   scheduled runs.
3. Put any script shared between the two tiers in `scripts/` (never in a private CI
   directory).
4. Pin actions by full SHA, keep `permissions: contents: read` unless a specific step requires
   more (justify it inline), add caching and `timeout-minutes`, and keep `zizmor --offline`
   clean.
5. Update this page when moving, adding, or removing a CI job.
