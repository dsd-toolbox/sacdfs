# Contributing to sacdfs

Thanks for helping. Bug reports, test images and pull requests are welcome.

## Reporting a bug

Open an [issue](https://github.com/dsd-toolbox/sacdfs/issues) with the command line, what you
expected, what happened, and a log: run in the foreground with `sacdfs -f -vv ...`. Don't
attach copyrighted disc images. If you tried sacdfs on a NAS or with a player, say which and what
you saw: [beta testing](docs/beta-testing.md) lists what is useful to report, and a client report
follows the checklist in [clients](docs/clients.md).

**Security problems** go through a private report instead, not an issue or a pull request: see
[SECURITY.md](SECURITY.md).

## Changing code

1. Start with an issue, so the change can be discussed first. Say in it that you are working on
   it, so that nobody starts the same change.
2. Work on a branch and open a pull request against `main`. The default branch only accepts
   pull requests whose checks pass on a branch that is up to date with `main`. If `main` moves
   while yours waits, merge it into your branch (no force-push) and let the checks run again.
3. Run `make check` before you push: format, ShellCheck, ruff, the copies check, clippy and the
   fast unit tests, the same target CI's lint job runs. The heavier checks run in CI; to run
   the longer ones yourself:

   <!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
   ```sh
   cargo fmt --all --check
   cargo clippy --all-targets --locked -- -D warnings
   SACDFS_FUSE_TESTS=1 cargo test --locked
   cargo deny check advisories bans licenses sources
   ```

   The other [code acceptance rules](#code-acceptance-rules) have their own checks; for
   changes outside Rust, `git ls-files -z '*.sh' deploy/sacdfs-ctl | xargs -0 shellcheck`,
   `ruff check` and `sh .github/scripts/check-copies.sh`.

   The mount tests need `/dev/fuse` and `fusermount3` (package `fuse3`); without
   `SACDFS_FUSE_TESTS=1` they are skipped where FUSE is missing, each with a `SKIPPED` line in
   the output. In a container, pass
   `--device /dev/fuse --cap-add SYS_ADMIN`. `tests/no_growth.rs` checks that mount cycles
   leave no heap behind. For the long checks (the soak, heap profiles, memcheck), see
   [docs/development.md](docs/development.md).
4. Update the documentation with the code:

   - **What a user sees** goes in README.md, docs/options.md and docs/user-guide.md. The
     options table in docs/options.md must match `sacdfs --help`, and the manual pages are
     generated from the options, so a changed option means running
     `cargo run --features man,nfs -- --generate-man-pages man`. CI checks both
     (`.github/scripts/check-readme-options.py`, `.github/scripts/check-man.py`).
   - **A design change** goes in docs/design.md, with the reason for each decision; new
     measurements go in docs/notes/performance-measurements.md, and docs/performance.md says
     what speed to expect.
   - **Every change a user would notice** gets an entry in CHANGELOG.md under "Unreleased"
     (see [The changelog](#the-changelog)).
   - **Every command block** in the docs carries a `docs-run` marker: CI runs the block, or
     skips it for the reason the marker gives.

   Before you push, run `python3 scripts/check-docs.py` (relative links and anchors, offline)
   and `python3 scripts/check-version-drift.py` (versions and dates in the install guides,
   deploy files and CHANGELOG against Cargo.toml and the releases). CI runs both, and also the
   shared docs tools of the
   [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox/blob/main/docs/docs-tooling.md):
   page shape, spelling, every link, that a code change also changes the docs, and that the
   documented commands run (settings in `.docs.toml`).

## Code acceptance rules

A pull request is merged only when it keeps these rules. CI checks each one; the second column
names the check, so that you can run it or find it when it fails.

| Rule | Check |
|---|---|
| Every `unsafe` block and `unsafe impl` has a `// SAFETY:` comment. | `undocumented_unsafe_blocks = "deny"` in Cargo.toml and winfsp/Cargo.toml (clippy jobs) |
| Every long option of the mount command is an `-o` option or listed in `NOT_MOUNT_OPTIONS`. | unit test `the_lists_match_the_command_line` (ci, tests) |
| The manual pages in man/ are current, and `sacdfs(1)` lists the options of docs/options.md. | `.github/scripts/check-man.py` (ci, readme options) |
| Every shell script passes ShellCheck in the dialect it declares; a disable says why. | `shellcheck` over `git ls-files '*.sh' deploy/sacdfs-ctl` (ci, fmt + clippy) |
| Python passes `ruff check` at its default rules (ruff.toml). | ruff, pinned by version and hash in .github/requirements/ruff.txt (ci, fmt + clippy) |
| Every Cargo.lock is built `--locked` and checked by cargo-deny. | deny.yml (core, fuzz), windows.yml (winfsp); fuzz/run.sh stops when fuzz/Cargo.lock is stale |
| winfsp/ is formatted. | `cargo fmt --manifest-path winfsp/Cargo.toml --check` (ci, fmt + clippy) |
| The minimum Rust version builds the `nfs` feature too. | `cargo check --all-targets --locked --features nfs` (msrv) |
| The docs build without warnings, with and without `nfs`. | `RUSTDOCFLAGS=-D warnings cargo doc --no-deps --locked [--features nfs]` (ci, sacdfs-nfs) |
| Copies that must be equal are equal: one `RUST_STABLE`; `entry_unsafe` and `path_unsafe` identical in install.sh and sacdfs-ctl. | .github/scripts/check-copies.sh (ci, no private names) |
| Shipped container definitions drop all capabilities, set no-new-privileges, and are never privileged. | .github/scripts/check-copies.sh (ci, no private names) |
| No function over 200 code lines. | `too_many_lines`, threshold in clippy.toml (clippy jobs) |
| The core's test code is linted on Windows. | `cargo clippy --lib --profile test --locked -- -D warnings` (windows) |
| No lossy `as` cast in verify's untrusted-file readers. | `#![warn(clippy::cast_possible_truncation)]` in src/verify/container.rs, src/verify/id3.rs and src/tags_cli.rs |
| No needless collect, large enum variant, large stack array, large future or large value passed by value. | `needless_collect`, `large_enum_variant`, `large_stack_arrays`, `large_futures`, `large_types_passed_by_value` (clippy jobs) |

Clippy warnings fail CI (`-D warnings`). Silence a lint at one place with
`#[expect(lint, reason = "...")]`.

## The changelog

CHANGELOG.md is for people who install and use sacdfs. An entry says what changed for them, in
words they would use: an option, a behaviour, a platform, a package, an install step, a bug they
could have hit, a known limit. Keep option names and link the documentation section; leave out
file, test and script names. Changes to CI, tests, the soak, packaging scripts, the release job
and repository tooling get no entry: the pull request text and the commit message record them.
Use at most one issue number, at the end, where it helps a reader find the discussion.

## Releasing

The release steps, the repair runs for an earlier release and crates.io publishing are in
[docs/release.md](docs/release.md).

## Ground rules

- **Licences.** sacdfs is GPL-3.0-or-later. Code may be adapted from projects whose licence
  allows it into GPL-3.0-or-later (GPL-2.0-or-later, GPL-3.0, LGPL-2.1-or-later, Apache-2.0,
  MIT, BSD, ...; not GPL-2.0-only), keeping its copyright notices and naming the source in the
  commit and in a comment. Dependencies are checked by `deny.toml`.
- **The clean-room wall.** sacdfs is outside the clean room of scarletbook-rs. Nothing from
  sacdfs (code, issues, design notes) may be offered to scarletbook-rs, and sacdfs code must
  never be pointed to from there. Integration needs go to scarletbook-rs as requirements.
- **No SACD format or DST code from elsewhere.** Disc parsing and DST decoding come only from
  scarletbook's public API; don't adapt them from pysacd, sacd-ripper or any other reader
  (and never from the DST reference implementation). Code for other parts (DSD to PCM
  conversion, file formats, FUSE techniques) may be adapted as above.
- **SACD knowledge lives in scarletbook.** sacdfs uses its public API only. A parsing or
  decoding problem is fixed there.
- **Output versions move with the bytes.** The WAV files' audio is dsd2pcm's, and a release of
  it may change its bytes without changing its API. So a dsd2pcm or scarletbook bump, or any
  change, that alters the pinned PCM hashes in `tests/pcm.rs` must also
  bump `WAV_VERSION` in `src/ident.rs` (and the test's `GOLDEN_WAV_VERSION`), and the CHANGELOG
  records it as an output change. Likewise for the DSF files and `DSF_VERSION`, pinned by
  `golden_dsf_corpus` in `tests/corpus.rs`. The PCM pins cover 1, 2 and 6 channels at gains of
  -3, 0 and +6 dB (`golden_output_channels_and_gains`). The version
  moves each file's mtime and NFS generation, so players, taggers and rsync see the change.
- **Hostile input.** Every image is untrusted. Nothing an image contains may panic, hang or
  grow memory without bound; `clippy::unwrap_used`, `expect_used` and `panic` are warnings,
  and CI treats warnings as errors.
- **Tests.** New behaviour comes with a test. A test that can't run here says so with
  `common::skip!`, never a bare `return`, and a skip that a CI job may have is listed in
  `tests/expected-skips.json` with why it's legitimate; CI fails on any other change
  ([docs/development.md](docs/development.md#skipped-tests)). Tests on real discs run by hand with `scripts/real-discs.sh DIR` ([docs/development.md](docs/development.md#real-disc-tests)); they are a release step. Test images in the repository are synthetic: the corpus in
  `tests/corpus/` (CC0), never audio from a real disc. A new parser of anything from outside
  gets a fuzz target or joins one ([fuzz/README.md](fuzz/README.md)), and a crash a fuzzer finds
  becomes a test in `tests/fuzz_regressions.rs`.
- **Commits.** Small commits with a message that says why. Set your git identity in every clone
  before committing *or merging*: a merge made without one takes the machine's default, which can
  leak a private host name. A check fails a pull request whose commits or files carry private
  details such as host names or home folders (`scripts/check-private-names.sh`). Actions in
  workflows are pinned by full commit SHA with a version comment.
