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
[SECURITY.md](SECURITY.md). A fix's title, commits and tests carry no vulnerability detail
before the advisory is out.

## Build and test

You need:

- Rust 1.85 or newer and a C compiler (`gcc` or `clang`). `cargo build` sets the two
  variables that the TLS library's C code needs (`.cargo/config.toml`); you set nothing.
- For the mount tests: `/dev/fuse` and `fusermount3` (package `fuse3`).
- For `make check`: Python 3, ShellCheck and `ruff`.
- For the dependency check: `cargo-deny` (`cargo install cargo-deny`).

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
cargo build --release
target/release/sacdfs --help
make check
```

Run `make check` before every push. It runs the formatter, ShellCheck, ruff, clippy, the
unit tests, the Python tests of `scripts/`, a check of the licence list,
`.github/scripts/check-copies.sh`, which checks that a few lines kept in two files are the
same in both, and `.github/scripts/check-binaries.sh`, which refuses a committed program,
package or disc image outside `tests/corpus/images/`. It prints one line per step, and `make check: all steps passed` at the end.

The mount tests and the dependency check take longer:

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
SACDFS_FUSE_TESTS=1 cargo test --locked
cargo deny check advisories bans licenses sources
```

To run one test file, name it: `cargo test --locked --test corpus`. To run one test, add a
part of its name: `cargo test --locked --test corpus track`. The files are in `tests/`:
`corpus.rs` reads the test images, `pcm.rs` checks the conversion, and `mount.rs` is the
main test of a FUSE mount.

With `SACDFS_FUSE_TESTS=1`, a mount test fails where FUSE is missing. Without it, the test is
skipped there and prints a `SKIPPED` line. In a container, pass
`--device /dev/fuse --cap-add SYS_ADMIN`.

CI runs more than you need to run yourself: the tests on ARM, 32-bit x86, Windows and macOS,
the sanitizers, Miri, fuzzing and Valgrind. The table in
[quality](docs/quality/README.md#what-is-tested) says what runs when.

### What must pass

**Before a merge.** The workflow `ci` runs on every pull request. It has two copies:
`.github/workflows/ci.yml` runs on GitHub, with the jobs `no private names`, `fmt + clippy`,
`tests`, `tests (i686)` and `readme options`. `.forgejo/workflows/ci.yml` runs on the
project's own test machines and adds `miri (short, engine)`,
`fuzz-smoke (headers + names)`, `cargo-deny` and `docs`. A job is left out when the pull
request touches nothing it tests. Other workflows start when
their part of the code changes, for example `windows`, `sacdfs-nfs` (macOS), `container`
and `installer`. All jobs that ran must pass.

**Before a release.** The release gate runs on the release candidate, on the project's own
test machines. Its jobs, and which of them only report, are listed in
[quality](docs/quality/README.md#what-is-tested).

**Tests on real discs.** The test images in the repository are synthetic. If you have SACD
images of your own, `scripts/real-discs.sh DIR` runs the read tests on them.

**Fuzzing.** A new parser of anything that comes from outside gets a fuzz target, or joins
one ([fuzz/README.md](fuzz/README.md)). A crash that a fuzzer finds becomes a test in
`tests/fuzz_regressions.rs`.

## Changing code

1. Start with an issue, so that the change can be discussed and nobody does the same work
   twice.
2. Work on a branch and open a pull request against `main`. A pull request is merged only
   when its checks pass on a branch that includes the latest `main`. If `main` has moved,
   merge it into your branch. Do not force-push.
3. Change the documentation in the same pull request:
   - What a user sees goes into `README.md`, `docs/options.md` or `docs/user-guide.md`.
   - The options table in `docs/options.md` must match `sacdfs --help`. The manual pages are
     generated from the options: after a change run
     `cargo run --features man,nfs -- --generate-man-pages man`. CI checks both.
   - A change that a user would notice gets an entry in `CHANGELOG.md` under "Unreleased".
   - Every shell command block in the documentation carries a `docs-run` marker. CI runs
     the block in a container, or skips it for the reason the marker gives.
4. New behaviour comes with a test. If a test cannot run on some machines, call
   `common::skip!`, never a bare `return`. List every skip that a CI job may have, with the
   reason, in `tests/expected-skips.json`. CI fails on any other skip.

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

A pull request is merged only if it follows these rules. CI checks each rule. The second
column names the check and, in brackets, the workflow and job that runs it, so that you can
run it yourself or find it when it fails.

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
| No program, library, package or disc image is committed outside tests/corpus/images/. | .github/scripts/check-binaries.sh (ci, fmt + clippy) |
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
- **The clean room.** scarletbook-rs is written only from the public specification. Do not
  copy sacdfs code, issues or notes into it. To ask for a change, file a requirement there:
  what the library should do, without code.
- **Hostile input.** Every image is untrusted. Nothing in an image may make sacdfs panic,
  hang or use memory without bound.
- **Output versions move with the bytes.** A change that alters the pinned hashes of the WAV
  output in `tests/pcm.rs` must also raise `WAV_VERSION` in `src/ident.rs`, and the changelog
  records it as a change of output. The same holds for DSF files and `DSF_VERSION`. The
  version moves each file's time, so players and sync tools see the change.
- **Test images are synthetic.** Never add audio from a real disc.
- **Private details.** Do not put host names, private network addresses, home folder paths
  or personal details into text, commits or files. Set your git name and email in each
  clone first; otherwise git uses the machine's default name.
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
