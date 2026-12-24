# Contributing to sacdfs

Bug reports, reports from your NAS or player, and pull requests are welcome.

## Reporting a bug

Open an [issue](https://github.com/dsd-toolbox/sacdfs/issues) with:

- the command line or the container settings you used;
- what you expected and what happened;
- a log. Run sacdfs in the foreground with `sacdfs -f -vv SOURCE MOUNTPOINT`, do what fails,
  and attach what it prints. For the container, attach `docker logs sacdfs`.

Do not attach disc images: they are copyrighted. If sacdfs ran or failed on a NAS that the
install pages do not cover, use the
[NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml).

**Security problems** do not go into an issue or a pull request. Report them privately:
[SECURITY.md](SECURITY.md).

## Build and test

You need Rust 1.85 or newer. The mount tests need `/dev/fuse` and `fusermount3` (package
`fuse3`). `make check` also needs ShellCheck and `ruff`.

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
cargo build --release
target/release/sacdfs --help
make check
```

Run `make check` before every push. It runs the formatter, ShellCheck, ruff, the check of
copies that must be equal, clippy, the unit tests and the Python tests of `scripts/`. It
prints one line per step. CI runs the same target.

The mount tests and the dependency check take longer:

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
SACDFS_FUSE_TESTS=1 cargo test --locked
cargo deny check advisories bans licenses sources
```

With `SACDFS_FUSE_TESTS=1`, a mount test fails where FUSE is missing. Without it, the test is
skipped there and prints a `SKIPPED` line. In a container, pass
`--device /dev/fuse --cap-add SYS_ADMIN`.

CI runs more than you need to run yourself: the tests on ARM, 32-bit x86, Windows and macOS,
the sanitizers, Miri, fuzzing and Valgrind. The table in
[quality](docs/quality/README.md#what-is-tested) says what runs when.

**Tests on real discs.** The test images in the repository are synthetic. If you have SACD
images of your own, `scripts/real-discs.sh DIR` runs the read tests on them.

**Fuzzing.** A new parser of anything that comes from outside gets a fuzz target, or joins
one ([fuzz/README.md](fuzz/README.md)). A crash that a fuzzer finds becomes a test in
`tests/fuzz_regressions.rs`.

## Changing code

1. Start with an issue, so that the change can be discussed and nobody does the same work
   twice.
2. Work on a branch and open a pull request against `main`. `main` accepts only pull requests
   whose checks pass on a branch that is up to date with it. If `main` moves while yours
   waits, merge it into your branch. Do not force-push.
3. Change the documentation in the same pull request:
   - What a user sees goes into `README.md`, `docs/options.md` or `docs/user-guide.md`.
   - The options table in `docs/options.md` must match `sacdfs --help`. The manual pages are
     generated from the options: after a change run
     `cargo run --features man,nfs -- --generate-man-pages man`. CI checks both.
   - A change that a user would notice gets an entry in `CHANGELOG.md` under "Unreleased".
   - Every shell command block in the documentation carries a `docs-run` marker. CI runs
     the block in a container, or skips it for the reason the marker gives.
4. New behaviour comes with a test. A test that cannot run on a machine says so with
   `common::skip!`, never with a bare `return`. Each skip that a CI job may have is listed in
   `tests/expected-skips.json` with the reason; CI fails on any other skip.

## The documentation checks

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
python3 scripts/check-docs.py
python3 scripts/check-version-drift.py
python3 scripts/check-release-pages.py
```

- `check-docs.py`: every relative link and heading anchor, without the network.
- `check-version-drift.py`: versions in the install pages, the deploy files and the
  changelog, against `Cargo.toml` and the releases.
- `check-release-pages.py`: the README links what the changelog's current section adds.

CI also runs the shared
[DSD Toolbox docs tools](https://github.com/dsd-toolbox/dsd-toolbox/tree/main/tools/docs):
page shape, spelling (British), every link, that a code change also changes the
documentation, and that the documented commands run. Their settings are in `.docs.toml`.

## Where things are

| Path | What is there |
|---|---|
| `src/main.rs`, `src/linux_main.rs`, `src/fuse.rs` | the command line and the Linux mount |
| `src/vfs/`, `src/serve.rs` | the core that every front end shares |
| `src/tree.rs`, `src/names.rs`, `src/ident.rs` | the folder tree, the file names, the lasting file identities |
| `src/disc.rs`, `src/track.rs`, `src/dsf.rs`, `src/wav.rs` | one disc image, and a track as a DSF or WAV file |
| `src/engine.rs`, `src/decode_pool.rs`, `src/pcm.rs` | decoding, the cache, the conversion to PCM |
| `src/tags.rs`, `src/tags_cli.rs`, `src/lookup/`, `src/sidecar.rs`, `src/sidecar_tags.rs` | tags, `sacdfs tags`, the lookups, sidecar files |
| `src/verify/`, `src/upsample/` | `sacdfs verify`, and the upsampled view |
| `src/nfs/`, `src/bin/` | the NFS front end `sacdfs-nfs`, used on macOS |
| `winfsp/` | the Windows front end `sacdfs-win`, a crate of its own |
| `tests/` | integration tests; `tests/corpus/` holds the test images |
| `fuzz/`, `benches/`, `examples/` | fuzz targets, the converter benchmark, measuring tools |
| `deploy/`, `packaging/`, `Containerfile` | the installer, the container, the systemd unit, the packages |
| `scripts/` | the documentation checks and the measuring scripts |

Reading images and decoding DST are not in this repository. They come from the
[scarletbook](https://github.com/dsd-toolbox/scarletbook-rs) crate. The conversion to PCM
comes from [dsd2pcm](https://github.com/dsd-toolbox/dsd2pcm-rs).

## Code acceptance rules

A pull request is merged only when it keeps these rules. CI checks each one. The second
column names the check, so that you can run it or find it when it fails.

| Rule | Check |
|---|---|
| Every `unsafe` block and `unsafe impl` has a `// SAFETY:` comment. | `undocumented_unsafe_blocks = "deny"` in Cargo.toml and winfsp/Cargo.toml (clippy jobs) |
| Every long option of the mount command is an `-o` option or listed in `NOT_MOUNT_OPTIONS`. | unit test `the_lists_match_the_command_line` (ci, tests) |
| The manual pages in man/ are current, and `sacdfs(1)` lists the options of docs/options.md. | `.github/scripts/check-man.py` (ci, readme options) |
| Every shell script passes ShellCheck in the dialect it declares; a disable says why. | `shellcheck` over `git ls-files '*.sh' deploy/sacdfs-ctl` (ci, fmt + clippy) |
| Python passes `ruff check` at its default rules (ruff.toml). | ruff 0.17.3, pinned by hash in .github/requirements/ruff.txt (ci, fmt + clippy) |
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

`CHANGELOG.md` is for people who install and use sacdfs. An entry says what changed for
them, in words they would use: an option, a behaviour, a platform, a package, an install
step, a bug they could have hit, a known limit. Keep option names and link the documentation
section. Leave out file, test and script names. Changes to CI, tests, packaging scripts and
repository tooling get no entry: the pull request and the commit message record them. Use at
most one issue number, at the end.

## Ground rules

- **Licence.** sacdfs is GPL-3.0-or-later. Code may be adapted from projects whose licence
  allows it (GPL-2.0-or-later, GPL-3.0, LGPL-2.1-or-later, Apache-2.0, MIT, BSD; not
  GPL-2.0-only). Keep the copyright notices and name the source in the commit and in a
  comment. `deny.toml` checks the dependencies.
- **No SACD format or DST code from elsewhere.** Disc parsing and DST decoding come only
  from scarletbook's public API. Do not adapt them from another reader. A parsing or
  decoding problem is fixed in scarletbook.
- **The clean room.** scarletbook-rs is written only from the public specification. Nothing
  from sacdfs (code, issues, notes) may be offered to it. What sacdfs needs from it is filed
  there as a requirement.
- **Hostile input.** Every image is untrusted. Nothing in an image may make sacdfs panic,
  hang or use memory without bound.
- **Output versions move with the bytes.** A change that alters the pinned hashes of the WAV
  output in `tests/pcm.rs` must also raise `WAV_VERSION` in `src/ident.rs`, and the changelog
  records it as a change of output. The same holds for DSF files and `DSF_VERSION`. The
  version moves each file's time, so players and sync tools see the change.
- **Test images are synthetic.** Never add audio from a real disc.
- **Private details.** Public text, commits and files carry no host names, private network
  addresses, home folder paths or personal details. Set your git identity in every clone
  before you commit or merge: a commit made without one takes the machine's default name.
  `scripts/check-private-names.sh` fails a pull request that carries such details.
- **Workflows.** Actions are pinned by full commit SHA with a version comment.

<!-- docs-audit:begin -->
## After the release: run the docs audit

After the release: run the docs audit. Do it once the tag, the packages and the release notes are public, and before the release is announced.

1. Run the `docs-audit` workflow from the Actions tab of the repository (Run workflow). It runs the docs lint, the link check with external URLs and the docs facts check, and fails if any of them does.
2. Open the checklist it prints: every page that mentions a version, a command-line option or a platform, to compare with the release just published. Fix each mismatch in a docs-only change, or write down why it is right.
3. Record the result in the release notes or the release checklist: the workflow run, and how many checklist items were fixed.

Every project also runs this audit each month (the `docs-monthly` workflow in the DSD Toolbox repository), so a missed audit shows up within a month.
<!-- docs-audit:end -->
