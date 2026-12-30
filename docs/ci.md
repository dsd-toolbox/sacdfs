[sacdfs](../README.md) › [Documentation](README.md) › Continuous integration layout

# Continuous integration layout

sacdfs splits CI into two tiers so pull requests stay fast. A push of public `main` runs
only the short checks; the slow checks run on a nightly or weekly schedule:

1. **Pre-merge checks** run on every pull request push and aim to finish within 10 minutes.
   They gate merges with required status checks. Unreviewed pull-request code is never pushed
   to GitHub.
2. **Post-merge checks** on GitHub Actions are split again, by cost. A push of `main` runs
   only the short checks in [GitHub budget](#github-budget). The slow ones run nightly or
   weekly, and by hand. A release tag starts the release workflow, not that slow set.

## GitHub budget

The organisation's GitHub-hosted runners are one pool (about 20 jobs at once, 5 of them
macOS). Public `main` moves often. A push of `main` used to start the full set of workflows,
and that set filled the pool.

A push of `main` now starts only short checks, and one longer one when it is needed:

- `ci` (Linux: lint, tests, i686, readme options, private names)
- `cargo-deny`
- `docs-check`
- `zizmor`, when workflow files change
- `msrv` job `msrv (1.85)` only
- `installer`, when `deploy/` or `Containerfile` change: a fresh install with the image of that
  commit, so that a release candidate with such a change has one behind it (0.12.0-rc3 had none, and
  its installer made a container that could not start)

These do not run on a push of `main`. They run on a pull request where they already did,
and on a nightly or weekly schedule, and by hand:

- macOS and Windows: `core-portable`, `sacdfs-nfs`, `windows`, `windows-installer`, and `installer`
  when nothing it covers changed
- `arm` (native arm64 FUSE tests)
- `coverage`, `codeql`, `scorecard`
- `fuzz`, `nfs`, `container`, `benchmark`, `stall-gate`
- `miri` (six shards), `sanitizers`, `clusterfuzzlite`
- the twelve-job `features` matrix in `msrv.yml`

`codeql`, `scorecard` and `fuzz` stay weekly. The others that had no schedule run nightly.
`leaks` stays weekly: memcheck is allowed three hours, so it is not a check for every commit
on `main`. `docs` (shared docs lint, facts and command runs) is not started by a push of
`main`; `docs-check` is. `dependency-review` stays on pull requests only.

GitHub drops a job that gets no hosted runner within about 15 minutes, and the run is then red
with nothing tested. This happens to the Apple silicon jobs. A job can also fail because the
download of an artifact from GitHub times out. `rerun-unstarted` runs every three hours and
starts such jobs of the newest `sacdfs-nfs` and `core-portable` run on `main` again, until the
run has had eight attempts, those started by hand or by other tools included. If any job of that
run failed in another step, it does nothing: the run stays red.

A workflow that runs on a push of `main` uses one concurrency group, the workflow name and
the ref, and cancels the older run. Only the newest commit on `main` keeps its run. A
schedule or a hand run adds the run id to its group, so a push of `main` does not cancel it.
A pull request cancels only its own older run.

A release tag starts `release.yml` and nothing else from the slow set. Those jobs would take
the same runners the release needs, and they do not decide whether the release publishes.
`release.yml` is never cancelled. A cancelled check is not a success, so cancellation is
only for an older push of `main`: the commit that is current is the one whose checks are
still running. A release waits until that commit's checks have finished and are green.

These names are required on a pull request, so their workflows keep a `pull_request`
trigger: `fmt + clippy`, `tests`, `msrv (1.85)`, `cargo-deny`, `dependency review`,
`analyze (rust)`, `analyze (actions)`, `coverage`, `container (SMB, NFS, x86_64)`,
`nfs export`, `no private names`, `docs links (offline)`, `docs version drift`.

## Which check runs where

| Check | Tier | Trigger | Why it runs there |
|---|---|---|---|
| `fmt + clippy` (required) | Pre-merge | PR (code); `main` runs on GitHub, except job `clippy (mock-endpoints)` on the lab | Fast feedback via `make check`, ShellCheck, ruff, systemd verify, clippy, and rustdoc. Skipped on docs-only PRs. |
| `tests` with FUSE (required) | Pre-merge | PR (code), `main` (a lab job on a push of `main`: the nfs-feature run and the pipeline self-tests; GitHub runs a FUSE `tests` too) | Linux FUSE mount tests need `/dev/fuse` and `fusermount3`; pre-merge is the authoritative FUSE gate. Skipped on docs-only PRs. |
| `tests`, step "Differential tests" | Pre-merge | PR (code), `main` (lab `ci.yml`) | `tests/differential.rs`: every corpus image, cut images and planted differences, read by sacdfs and by an independent reader (pysacd 0.2.2, pinned by hash, run as a separate program). Fails without the reader. Not on GitHub. |
| `cargo-deny` (required) | Pre-merge | PR; `main` runs on GitHub | Fast offline checks for licenses, bans, and sources on the core and fuzz lock files. |
| `readme options and man pages` | Pre-merge | PR; `main` runs on GitHub | Keeps `docs/options.md`, `man/`, equal copies, hash lists, and container hardening in sync. |
| `docs` | Pre-merge | PR; `main` runs on GitHub, except job `docs (apt key)` on the lab | Fast offline link, version-drift, release-page, and APT-key checks. |
| `no private names` | Pre-merge | PR, `main` | Scans commit identities, tracked files and the lines each commit adds before merge. |
| `miri (short, engine)` | Pre-merge (non-required) | PR (Rust/Miri paths, lab `ci.yml`) | Short smoke check on `engine::` (hand-written `unsafe` slab pool). Time-boxed to 15 min. |
| `fuzz-smoke (headers + names)` | Pre-merge (non-required) | PR (Rust/fuzz paths, lab `ci.yml`) | Short 10 s smoke run per target on two core parsers. Time-boxed to 10 min. |
| `miri` (6 shards) | GitHub Actions (`miri.yml`) | nightly, hand | Full library unit test suite under Miri (`scripts/miri.sh --shard K/6`, round-robin). Too slow for a push of `main`; 6 shards keep each job around 10–15 min. |
| `sanitizers` (5 shards) | GitHub Actions (`sanitizers.yml`) | nightly, hand | ASan+LSan (`lib`, `integration 1/2`, `integration 2/2`) and TSan (`lib`, `integration`) across unit tests and non-FUSE integration tests. |
| `msrv (1.85)` | GitHub Actions (`msrv.yml`) | PR, `main`, nightly | `cargo check` on Rust 1.85. Stays on a push of `main`: it is short, and the name is a required check. |
| `features` matrix | GitHub Actions (`msrv.yml`) | PR, nightly, hand | Twelve `cargo check` jobs (`no-default`, default, `nfs`, `man`, `nfs+man`, `nfs+mock-endpoints`) on 1.85.0 and 1.99.1. Skipped on a push of `main`. |
| `windows` (`windows.yml`) | GitHub Actions | PR (paths), nightly, hand | Native Windows WinFsp build, clippy, tests, corpus mount, and `winfsp/` cargo-deny. |
| `sacdfs-nfs` (`sacdfs-nfs.yml`) | GitHub Actions | PR (paths), nightly, hand | Linux kernel NFS comparison and native macOS (Apple Silicon and Intel) tests and mounts. |
| `core-portable` (`core-portable.yml`) | GitHub Actions | PR (paths), nightly, hand | Core non-FUSE tests on Windows and macOS runners. |
| `arm` (`tests (arm64)`) | GitHub Actions (`arm.yml`) | PR, nightly, hand | Native arm64 FUSE tests. Not on a push of `main`. |
| `ci` (`test`, `test-i686`, `lint`, `readme-options`) | GitHub Actions | PR, `main` | Linux checks, including 32-bit i686. See the note below on FUSE. |
| `clusterfuzzlite` | GitHub Actions (`clusterfuzzlite.yml`) | nightly, hand | ClusterFuzzLite builds the fuzz targets; `scripts/fuzz-built-targets.sh` runs each for the same time (1200 s on all CPUs) with a cached corpus, and fails unless every one ran. |
| `fuzz` (`fuzz.yml`) | GitHub Actions | PR (paths), weekly, hand | `cargo-fuzz` on x86-64 and i686 (without ASan) with weekly 20 min runs and corpus cache. |
| `coverage` (`coverage.yml`) | GitHub Actions | PR, nightly, hand | Full test suite under `cargo-llvm-cov` with Codecov OIDC upload. |
| `players` (`players.yml`) | GitHub Actions | Release dry run (started on every release candidate), hand | Jellyfin, Navidrome, Lyrion and MPD each read the corpus through a mount of the run's own x86_64 binary; and the mount against a plain copy, covers included. On GitHub because it needs a container engine beside `/dev/fuse`, which the runners of the pre-merge environment do not have. In a dry run a failure is a warning for now ([release.md](release.md)); by hand it is red, also when a check could not run. |
| `nfs` (`nfs.yml`) | GitHub Actions | PR, nightly, hand | Root `open_by_handle_at` file-handle tests (x86-64 and ARM64), loopback kernel NFS export, and the unmount helper with an audit rule loaded. |
| `deny` (`deny.yml`) | GitHub Actions | PR, `main`, weekly | Dependency licenses, bans, sources, and fresh advisory checks. |
| `codeql` | GitHub Actions | PR, weekly, hand | Security queries for Rust and for the workflows. Not on a push of `main`. |
| `scorecard` | GitHub Actions | weekly, hand | Supply-chain score. Not on a push of `main`. |
| `zizmor` | GitHub Actions | PR, `main` (workflow paths) | Workflow security lint. Stays on a push of `main` when workflow files change. |
| `dependency-review` | GitHub Actions | PR only | Does nothing on a push. |
| `docs-check` | GitHub Actions | PR, `main`, weekly | Offline links, version drift and release pages. Stays on a push of `main`. |
| `docs` | GitHub Actions | PR, weekly, hand | Shared docs lint, facts and command runs. Not on a push of `main`. |
| `leaks` (`memcheck`, `soak`) | GitHub Actions | Weekly, manual | Long valgrind memcheck and 20 min corpus soak. |
| Release-candidate gate, perf timing, real discs | Pre-merge environment | Candidate tags, manual | Hardware-specific, FUSE-intensive, or long-running release checks stay in the release gate. |

> **Note on FUSE tests on GitHub:** Pre-merge CI is the authoritative gate for Linux FUSE
> tests. GitHub `ci.yml` still runs `test` and `test-i686` on a push of `main`. The arm64
> FUSE tests (`arm.yml`) run on a pull request, nightly and by hand, not on every push of `main`.

## Shared scripts

GitHub Actions workflows run from the published repository tree, which excludes private CI
directories. Shared scripts that both tiers need live in `scripts/`:

- `scripts/miri.sh` — runs Miri per test with optional `--shard K/N` (round-robin over the
  sorted test list) and `--filter REGEX` (used by the short pre-merge subset).
- `scripts/miri-known.tsv` — reviewed list of non-UB failures and compute-heavy timeouts.
- `scripts/miri-tree-borrows.tsv` — tests run under `-Zmiri-tree-borrows` for upstream
  `crossbeam-epoch` Stacked Borrows incompatibility.
- `scripts/lsan.supp` — LeakSanitizer suppressions paired with `scripts/leak-check.supp`.
- `scripts/tsan.supp` — the ThreadSanitizer suppression of `sanitizers.yml`: one report inside tokio, with its proof beside it.

`sanitizers.yml` excludes integration tests that replace the global allocator
(`acoustid_memory`, `upsample_memory`) or manipulate process capabilities and signal handlers
(`drop_caps`, `stop_signals`), because those conflict with sanitizer runtime interception.

## Concurrency and path filters

- A push of `main` cancels the older run of that same workflow. The group is the workflow name
  and the ref. See [GitHub budget](#github-budget).
- A pull request cancels only its own older run.
- A schedule or a hand run has its own group (the run id is part of it) and is not cancelled
  by a push of `main`.
- `release.yml` is never cancelled.
- Docs-only pull requests (files strictly under `docs/`, excluding `docs/quality/` and
  `docs/options.md`) skip `lint`, `tests`, `miri-short`, and `fuzz-smoke`.
- `miri-short` and `fuzz-smoke` run only on pull requests that touch `src/`, `Cargo.toml`,
  `Cargo.lock`, `fuzz/`, or the Miri helper scripts.
- `miri.yml`, `sanitizers.yml` and `clusterfuzzlite.yml` have no `pull_request` trigger.
  They run nightly and by hand.

## Security rules for GitHub Actions workflows

- Every `uses:` action is pinned to a full 40-character commit SHA with a version comment.
- Top-level permissions are `contents: read`. Only `codeql.yml` and `scorecard.yml` grant job-level
  `security-events: write`.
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
  `lint`, `tests`, `miri-short`, and `fuzz-smoke`.

### Post-merge GitHub Actions estimates (parallel shards)

- `miri.yml` (6 shards, 4 parallel workers each): ~10–15 min wall time per shard (the
  unsharded nightly baseline takes ~59 min total).
- `sanitizers.yml` (5 shards: ASan lib, 2 non-FUSE integration batches, TSan lib, TSan
  integration): ~10–25 min wall time per shard.
- `msrv.yml` (MSRV check plus 12-cell feature matrix across 1.85.0 and 1.99.1): ~5–15 min
  wall time per job.
- `clusterfuzzlite.yml`: ~30 min nightly (1200 s batch + build). A build that fails or takes
  more than 12 min is tried once more; at most 55 min. It does not run on a push of `main`.

## Rule for adding new CI jobs

1. Put a job in **pre-merge CI** only if it is required to merge a pull request, needs Linux
   `/dev/fuse` or lab-only hardware, or completes reliably in under 10 minutes (or as a
   strictly time-boxed, path-filtered, non-required smoke check).
2. Put everything else—cross-platform runners, sharded Miri, sanitizers, feature matrices,
   long fuzzing batches, weekly advisories, and coverage—on a schedule or a hand run, not on
   a push of `main`. A push of `main` keeps only the short checks in
   [GitHub budget](#github-budget). Do not add those slow jobs to a release tag: the release
   workflow is already using the runners, and those jobs do not decide whether it publishes.
3. Put any script shared between the two tiers in `scripts/` (never in a private CI
   directory).
4. Pin actions by full SHA, keep `permissions: contents: read` unless a specific step requires
   more (justify it inline), add caching and `timeout-minutes`, and keep `zizmor --offline`
   clean.
5. Update this page when moving, adding, or removing a CI job.

## See also

- [Development](development.md)
- [Release process](release.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
