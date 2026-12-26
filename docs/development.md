[sacdfs](../README.md) › [Documentation](README.md) › Development: building, testing and leak hunting

# Development: building, testing and leak hunting

How to build sacdfs and run its tests, where the code is, and the longer checks: leak hunting, the soak, skipped tests and the tests on real discs. The rules for a change and a pull request are in [CONTRIBUTING.md](../CONTRIBUTING.md); the reasons for the design are in [design](design.md).

## Build and test

You need Rust 1.85 or newer (the `rust-version` in `Cargo.toml`) and, for the mount tests, `/dev/fuse` and `fusermount3` (package `fuse3`). `make check` also needs ShellCheck and `ruff`.

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
cargo build --release          # the binary is target/release/sacdfs
target/release/sacdfs --help
make check
```

Run `make check` before every push. CI's lint job (`fmt + clippy`) runs the same target. It prints one line per step and the full output of a step that fails. The steps are:

- `cargo fmt --all --check`, and the same for `winfsp/`;
- ShellCheck over the shell scripts;
- `ruff check`;
- `.github/scripts/check-copies.sh`;
- `cargo clippy --all-targets --locked -- -D warnings`;
- the unit tests (`cargo test --locked --lib --bins`);
- the Python tests (`scripts/test_*.py`).

The heavier checks run in CI only: the FUSE tests, Miri (nightly on main), fuzzing with AddressSanitizer, valgrind, the soak, the benchmarks, cargo-deny and the other platforms. The library and integration tests also run under the address and thread sanitizers, nightly on GitHub (`sanitizers.yml`). To run the mount tests and the dependency check yourself:

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
SACDFS_FUSE_TESTS=1 cargo test --locked
cargo deny check advisories bans licenses sources
```

With `SACDFS_FUSE_TESTS=1` a mount test fails where FUSE is missing. Without it, the test is skipped there, with a `SKIPPED` line in the output (see [Skipped tests](#skipped-tests)). In a container, pass `--device /dev/fuse --cap-add SYS_ADMIN`.

The documentation has its own checks:

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
python3 scripts/check-docs.py            # relative links, anchors, the old repository name
python3 scripts/check-version-drift.py   # versions, pins and dates against Cargo.toml and the releases
python3 scripts/check-release-pages.py   # the README links what the CHANGELOG's current section adds
```

CI runs these three as `docs-check.yml`. The shared DSD Toolbox docs tools (docs lint, link check, and a run of the documented commands) run in CI as `docs.yml`; their settings are in `.docs.toml`. Every command block in the docs carries a `docs-run` marker, which says whether CI runs it or why it is skipped.

## Where things are

| Path | What is there |
|---|---|
| `src/main.rs`, `src/linux_main.rs` | the command line and the Linux mount: options, the checks before mounting, start and stop |
| `src/fuse.rs` | the Linux FUSE front end: the kernel's requests, answered by the core |
| `src/vfs/`, `src/serve.rs` | the core that every front end shares: the volume, its workers and its image reads |
| `src/tree.rs`, `src/names.rs`, `src/ident.rs` | the directory tree, the file names, and the persistent inode and generation numbers |
| `src/disc.rs`, `src/track.rs`, `src/dsf.rs`, `src/wav.rs` | one disc image, and a track shown as a DSF or WAV file |
| `src/engine.rs`, `src/decode_pool.rs`, `src/pcm.rs` | decoding: the frame cache, the decoder threads, and the conversion to PCM |
| `src/index_cache.rs`, `src/handles.rs`, `src/memory.rs`, `src/watchdog.rs` | the seek index kept between mounts, the open image files, the memory limit, and request deadlines |
| `src/tags.rs`, `src/tags_cli.rs`, `src/lookup/`, `src/sidecar.rs` | tags, `sacdfs tags`, the MusicBrainz and AcoustID lookups, and sidecar files |
| `src/verify/`, `src/upsample/` | `sacdfs verify` and the upsampled view (`--upsample`) |
| `src/privs.rs`, `src/unmount_helper.rs`, `src/deny_list.rs` | giving up privileges after the mount |
| `src/nfs/`, `src/bin/sacdfs_nfs.rs` | the NFS front end, `sacdfs-nfs` (macOS; feature `nfs`) |
| `winfsp/` | the Windows front end, `sacdfs-win`, a crate of its own |
| `tests/` | integration tests; `tests/corpus/` holds the synthetic test images, `tests/common/` the helpers |
| `examples/`, `benches/`, `fuzz/` | measuring tools, the converter benchmark, and the fuzz targets |
| `deploy/`, `packaging/`, `Containerfile` | the container image, its entry point and tests, the Compose files, the systemd unit, the installer, and the `.rpm` and `.deb` packages |
| `scripts/` | the docs checks, the soak, the leak checks and the measuring scripts |
| `.github/workflows/` | CI: `ci.yml` for every pull request, one workflow per platform or kind of check, `release.yml` for releases |

SACD parsing and DST decoding are not in this repository: they come from the `scarletbook` crate, and the WAV conversion from `dsd2pcm` ([CONTRIBUTING.md](../CONTRIBUTING.md#ground-rules)). [Design](design.md) explains each part, and why it is built as it is.

## CI containers

CI builds and tests sacdfs in Red Hat-derived containers. GitHub's hosted Linux runners are Ubuntu
only, so each job that builds or tests the code runs in a `container:` of UBI 10 (Fedora 44 for the
lint job, which needs ShellCheck), pinned by digest.

- **Setup.** `.github/scripts/ci-container-setup.sh` installs Rust (rustup, pinned by version and
  SHA-256) and a user `ci` with the runner's uid. The steps run as `ci`, so the FUSE tests mount
  through `fusermount3` as a normal user, as they would on a desktop. The FUSE jobs give the
  container `/dev/fuse` and `CAP_SYS_ADMIN`.
- **Tools.** cargo-deny is installed as its release binary and zizmor from PyPI, each pinned by
  version and hash.
- **Jobs that run on the runner itself.** Those that drive Docker on the host: the container share
  test, the release's image and UBI 7 checks, and the NFS export job, which loads `nfsd` and runs its
  server in a Fedora container. Also the informational benchmark and the weekly soak: in a container
  on GitHub's runner their `fusermount3` mounts were refused ("Permission denied") while the test
  jobs' mounts worked, and the cause is not known.

To run a job's tests the same way locally:

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
podman run --rm -it --device /dev/fuse --cap-add SYS_ADMIN -v .:/src:Z -w /src \
    registry.access.redhat.com/ubi10/ubi:10.3 bash
# then: dnf -y install git-core gcc fuse3 python3, install Rust, and run cargo test as a normal user
```

## Container tests in CI

The workflow `.github/workflows/container.yml` builds the image, starts it on the test corpus, and
mounts the shares with the kernel's SMB and NFS clients from a client container. It runs these
tests, in this order (`deploy/ci-share-test.sh` runs the last four):

1. **The Compose file of the NAS guides** (`deploy/ci-compose-test.sh`): `deploy/nas-compose.yaml`
   with the image under test must be valid, healthy and open on ports 10445 and 12049, and eight
   stops 2 s after a start must each exit normally in under 8 s.
2. **Every file, over SMB and over NFS** (`deploy/check-share.py`): every track the corpus manifest
   expects is read, and each DSF file's per-channel SHA-256 and each WAV file's header are checked.
3. **Restarts, under Docker and then Podman** (`deploy/ci-restart-test.sh`): a client opens a file
   over SMB and over NFS 4.2, reads half of it, and reads the rest through the same open file after
   the container restarts; it also stats and lists the same paths. A second round per runtime takes
   the mount's device number away first, so the test doesn't depend on the number staying the same.
4. **A player on the same host** (`deploy/ci-same-host-test.sh`, Docker): the container shares its
   mount through an empty host directory bound over `/srv` with `rshared`. A reader container, as
   uid 1000, binds that directory with `rslave` and checks every DSF track of the corpus at start,
   after a restart, and after sacdfs in the container is killed and the restart policy starts it
   again. The reader is never restarted.
5. **Settings**: a second run of the file check, over SMB, with a user (guests refused), `SACDFS_FORMATS=dsf`
   and `SACDFS_FLATTEN=1`.

## Image scan

`.github/workflows/image-scan.yml` scans the published image `ghcr.io/dsd-toolbox/sacdfs:latest` with
grype every Wednesday, for linux/amd64 and linux/arm64, and on demand from the Actions tab with
any image reference. grype is the release binary, pinned by version and SHA-256. The job fails
when a High or Critical finding has a fixed package version; the full table of fixable findings
is in the log and the job summary. To run it by hand:
`grype registry:ghcr.io/dsd-toolbox/sacdfs:latest --platform linux/amd64 --only-fixed --fail-on high`.

## Skipped tests

A Rust test can't skip itself at run time. A guard that returns early reports as `ok`, and no
count shows it, so a job can stop testing something without anyone noticing. A guard here therefore
goes through `common::skip!` (`tests/common/mod.rs`), never a bare `return`:

```rust
common::skip_without_fuse!(); // fails instead under SACDFS_FUSE_TESTS=1
if !handles_available(&m.at, &files[0]) {
    common::skip!(NO_HANDLES);
}
```

It prints `SKIPPED binary::test: reason` directly to stderr, past libtest's capture, so every
`cargo test` shows it without `--nocapture`. `#[ignore]` tests print their reason themselves.

The same macro orders the FUSE tests of a binary: it holds a shared lock until the test
ends, and `common::skip_without_fuse!(exclusive)` holds it exclusive, with no other FUSE test in
progress. A test that stops a daemon (`SIGSTOP`) needs the second form: a child forked by any other
test thread inherits that thread's open files on a FUSE mount until it execs, and its exec then
blocks on closing a file whose daemon is stopped.
A test that needs no FUSE but spawns processes holds the lock shared too, with
`common::spawns_children!()`: its children are just as able to inherit such a file. A
test that stops a daemon keeps it in a `Daemon` guard (tests/mount.rs), which resumes, stops and
reaps it if the test fails, and prints its log, so that a failure cannot leave it stopped.

`skip_without_fuse!` also sees to it that a mount test leaves nothing behind when it is killed or
hangs. It moves the temporary folders of the test program into one folder and starts
`tests/common/mount-reaper.sh` beside the program. When the program ends, in whatever way, the script
kills the sacdfs processes that still use that folder, aborts and detaches the FUSE mounts below it,
and removes it. So call the macro first, make the mount point with `tempfile` after it, and give sacdfs
its path on the command line. A test that runs for more than 20 min
(times `SACDFS_TEST_TIME_SCALE`) ends its whole test program, with a `TIME LIMIT` line that names it.
`tests/mount_reaper.rs` kills mounting tests on purpose and checks that no mount and no process is left.

When `a_sigterm_right_after_start_leaves_no_mount` finds a sacdfs that does not stop, it prints
sacdfs's debug log and each thread's state, kernel wait channel and system call from `/proc`;
with `SACDFS_TEST_EU_STACK=1` also their stacks from `eu-stack`, unless a thread waits on
a FUSE request, which ptrace would wait for too. `tests/stop_signals.rs` has no libtest harness
(`harness = false`): its trials must not have a libtest thread that could take their signal.

The `tests`, `tests (arm64)`, `tests (i686)`, `coverage`, `nfs export` and `file handles (arm64)` jobs save cargo's output and then run
`scripts/check_skips.py`, as a step of the same job. It writes the job summary: how many tests ran
(libtest's `passed` less the guards' tests), how many were skipped by a guard, how many were
ignored, and each one with its reason. The step fails on a skip that isn't listed for that job in
`tests/expected-skips.json`, on a listed skip that has stopped, on a changed reason, and on output
with no test results. To add a skip, add it to the list and say in `why` what it's legitimate for,
and where the test does run.

To run the same check locally:

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
SACDFS_FUSE_TESTS=1 cargo test --locked 2>&1 | tee target/test-output.txt
python3 -I scripts/check_skips.py --job tests target/test-output.txt
```

As a normal user with FUSE, this gives the `tests` job's result. On a machine without FUSE, leave
out `SACDFS_FUSE_TESTS=1` to see which tests skip; the check then reports each as unexpected.
`python3 -I scripts/test_check_skips.py` tests the script itself. `python3 -I scripts/test_soak.py`
tests the soak's verdict on built series (a step, a leak, a thread spike).
`python3 -I scripts/test_stall_gate.py` and `python3 -I scripts/test_bench_compare.py` test the stall
check's verdict and the benchmark's report on given numbers. `make check` runs all of these.

*Why it reads cargo's output and not a report file:* the reasons of `#[ignore]`
tests are only there, and the output needs nothing passed through `sudo` (the `nfs export` job) or
into a container. The release workflow's binary tests don't run this check yet.

## Real-disc tests

Four tests run on real discs, which no CI job has: images can't go into a public repository
(copyright), and the corpus is synthetic. They are `#[ignore]`d, so a plain `cargo test` lists them
as ignored. They check that

- `dsf_header::real_discs_head_reads`: a tagger's and a player's reads of every DSF file start
  read-ahead only where they should;
- `library_index::real_discs`: 300 random ranges per area, located by sacdfs, equal reads through
  a complete library index and a straight read;
- `wav::real_discs`: every WAV file's audio equals its track's positions of the area stream, and
  random ranges equal the straight read;
- `sequential_reads::real_discs_sequential_reads`: every DSF file of the first images (by path, at
  least 2 GiB with files of two channel counts among them, or all) read in path order, as
  `find | sort | xargs sha256sum` does, in 128 KiB and then in 4 KiB reads, reads at most 1.15
  times the images' size from them (keeping files' heads in the cache once made it about
  1.8). The corpus discs are too small to show it.

A fifth ignored test, `nfs::real_discs_pipelined_reads` (feature `nfs`), only prints read rates
over NFS for comparing changes; it checks nothing and the script below does not run it.

Run them with:

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
scripts/real-discs.sh DIR
```

`DIR` holds `.iso` images of SACDs only, at least one, searched recursively (links to files are
followed). `SACDFS_PCM_RATE=88200` or `352800` picks the WAV rate (default 176400); `CARGO_FLAGS`
adds cargo options. The script runs `cargo test --release` with `SACDFS_REAL_TESTS=1`, and exits
0 only when all four tests ran and passed. Without a directory it prints `SKIPPED` and exits 77,
which is a skip and not a pass. The same holds under plain cargo: with `SACDFS_REAL_IMAGES` unset,
the tests print `SKIPPED` (counted by `check_skips.py`), and with `SACDFS_REAL_TESTS=1` they fail.

A run that looked at nothing fails: a directory that doesn't exist or holds no image, and an image
that doesn't open, has no area, or serves no file, each fail the run, because the tree and
`check_image` drop such images silently. So don't put non-SACD images in `DIR`.

The tests check that sacdfs agrees with itself and with the library on the image as it is, so they
would pass a truncated image: the sector count comes from the file's size, and the audio area is cut
short everywhere alike. Before any test runs, every image is therefore checked against its own TOC: each area's TOC copies and its audio, up to the last audio sector, must lie within the file.
An image cut short fails the run ("truncated: area ... needs N sectors, the file holds M"), and
so does one cut through its master TOC (it no longer opens). The check catches a copy that stops in
or before the audio area. It cannot see a corrupt image of the right size: for that, compare a
checksum against the source. `tests/image_complete.rs` runs the check on a corpus image and on
truncated copies of it, in CI.

The WAV test takes most of the time. As a guide, 18 images (36 GB) took 18 minutes on a lightly
loaded 32-core machine, 16 of them in the WAV test.

This is run before every release candidate ([test plan](test-plan.md#real-disc-tests)).

## Fuzzing

`fuzz/` holds cargo-fuzz targets for sacdfs's own
parsers and paths, for about 60 s each on every pull request and 20 minutes each every
week, as 64-bit and as 32-bit x86 programs. See [fuzz/README.md](../fuzz/README.md).

## Leak hunting

sacdfs runs for days on a NAS, so memory it keeps alive by mistake adds up: a map that only
grows, nodes kept after a re-read, the buffers of abandoned requests. In Rust, leaks are
usually of this kind, not a missing `free`. Four tools find them. Only the first runs on
every pull request, to keep CI fast.

| Tool | What it finds | Where it runs | Time |
|---|---|---|---|
| `tests/no_growth.rs` (dhat-rs) | Heap still live after an unmount that grows from one mount cycle to the next | Every PR, in the `tests` job | about 15 s |
| `scripts/soak.py` | A resident or anonymous memory trend, climbing threads or open files, and a growing cache directory, over hours of churn | By hand, for 2 h or more; weekly in CI as a 20-minute run on the corpus | hours |
| `scripts/leak-check.sh massif` | The allocation sites still live at the end of a soak segment, and how each grew | By hand, in a container | 30 to 60 min |
| `scripts/leak-check.sh memcheck` | Definite and indirect leaks, and memory errors, in every test, including the `sacdfs` processes the FUSE tests start | By hand, in a container; weekly in CI | about 1 h |

The weekly runs are in `.github/workflows/leaks.yml` (Mondays, and on demand from the
Actions tab).

## The no-growth test

`tests/no_growth.rs` mounts the filesystem in its own process, on a `fuser` background
session, so that dhat-rs (its global allocator) counts every allocation. It then runs eight
cycles of:

1. mount;
2. list and read everything, twice;
3. add an image and a sidecar, then remove them (the re-read);
4. edit the tags file (the reload);
5. unmount.

The heap still live after the second cycle and after the last may differ by at most 16 KiB.
Leaking one tree per cycle adds about 40 KiB a cycle, so the test fails on that by a wide
margin. The first cycle is a warm-up: process-wide state is set up once (the rayon pool, the
tags store, the handle cache).

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
SACDFS_FUSE_TESTS=1 cargo test --test no_growth -- --nocapture
```

It prints the heap after each cycle. dhat allows one profiler per process, so the file holds
one test.

## What a listing holds

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
cargo run --release --example listing_mem -- SOURCE
RUSTFLAGS='--cfg heap_dhat' cargo run --release --example listing_mem -- SOURCE
```

`examples/listing_mem.rs` walks SOURCE, lists every directory and makes every file's node, with no
mount and no bound. The first form prints the process's anonymous memory and glibc's accounting
at each step. The second writes `dhat-heap.json` while the tree is still alive, so the "end" figures
of each allocation site are what the listing holds. The breakdown in
[design](design.md#memory-a-budget-for-listings) came from these.

## The syscall census

`scripts/syscall-census.sh` records which system calls the tests and the soak make, and checks them against the seccomp deny-list in `src/deny_list.rs`. It is the first step towards an allow-list (see [design](design.md)); it does not change the filter. Run it in the test container, where the mount tests work, with `strace` installed and allowed to trace (`--cap-add SYS_PTRACE`).

<!-- docs-run: skip="needs strace, a source checkout and a container with /dev/fuse" -->
```sh
scripts/syscall-census.sh run env SACDFS_FUSE_TESTS=1 cargo test --locked
scripts/syscall-census.sh run python3 scripts/soak.py --sacdfs target/release/sacdfs --images DIR --hours 1 --out soak.tsv
scripts/syscall-census.sh report
```

Each `run` keeps the `strace -f -c` summary of one command as `target/syscall-census/run-N.txt` (`-o DIR` chooses another directory). `report` adds up all the runs and writes `census.tsv` (calls, then name, the most frequent first) and `deny-list.txt` (the names taken from the source). It prints every call that is in both and exits 1 if there is any: a call that the read path makes and the filter refuses. Without `run` or `report`, the script does both for the one command given. The report of a short test (one mount) should list some calls and no overlap.

## The soak

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
cargo build --release --bins --example stallfs
python3 scripts/soak.py --sacdfs target/release/sacdfs --images DIR --hours 2 --out soak.tsv
```

`DIR` holds `.iso` images, at least two; real discs give realistic reads. The script builds
a library of links to them in a work directory and mounts it with `--tags`. The work
directory is under `/var/tmp` by default; `--work DIR` chooses another, which the weekly CI
run needs, because GitHub's runner refuses a mount under `/var/tmp`. If the mount fails, the
soak prints sacdfs's stderr and log. Four kinds of load then run at once:

- **Readers** (`--readers 4`) read the mounted files, in three patterns: long stretches from
  random offsets, bursts of small reads at random seeks, and a library scan's
  start/middle/end reads.
- **The churner** acts every 5 s. It adds and removes album folders with an image in them,
  adds and removes cover images, adds and removes an `Artwork/` folder, and edits tags files.
- **The staller** acts every 3 min. It adds a new album under `stall/` (and removes the last)
  whose image is served by `examples/stallfs.rs`, a small FUSE filesystem of the soak's own,
  and lists it. Then stallfs leaves the image's opens and reads unanswered, as a hung share
  does, and the staller reads the album's files until the watchdog fails a request with EIO;
  stallfs then answers what it held. The album is new each time, so that none of its
  frames are in sacdfs's cache and the reads reach the image. *Why not a FIFO:* sacdfs
  refuses an image that isn't a regular file before any read, so a FIFO stall never
  reaches the watchdog. The soak looks for stallfs beside
  `--sacdfs` (`target/release/examples/stallfs`), or takes `--stallfs`.
  Each stall is counted: `stalls` (a read reached the stalled image and the watchdog failed
  it after the request timeout), `stall_fails` (a read reached it and was not failed that
  way) or `stall_missed` (nothing reached the image, or none of the soak's own reads did: all
  came back at once from the cache while a request of another reader was held).
- **The remounter** acts every 5 min. It mounts the library a second time with the same
  caches, reads, and unmounts.

Each minute the soak writes one TSV row with:

- the main sacdfs's resident memory (`rss_kb`, `hwm_kb`);
- its anonymous memory (`anon_kb`: the malloc heap plus thread stacks);
- its threads and open files;
- the size of the cache directory (seek index and tags state);
- running counts of the work done.

The verdict looks only at what follows the 10-minute warm-up. **PASS** needs all of these:

- resident and anonymous memory stay within the cache cap (`--cache-mb`, default 64) plus
  32 MiB of noise above their level at the end of the warm-up. Both are counted with the pages
  the kernel has swapped out (`VmSwap`, the `swap_kb` column), so that a host under memory
  pressure doesn't move them (see [Steps in the memory curve](#steps-in-the-memory-curve));
- their trend over the second half is at most 4 MiB/h, or adds less than 3 MiB over the part of
  it that is judged (`--trend-floor-mb`), so that a short run's noise does not fail it. The
  trend is taken with the largest single step set aside: the second half is cut into six equal
  runs of samples, each reduced to its median, and the largest change between neighbouring
  medians (up or down) is dropped with the time it spans. What is left, as a rate, is the
  trend. *Why:* the memory of a healthy run moves in steps of 3 to 6.5 MiB, both ways, and a line through the
  second half of a 2-hour run counted such a step as a climb of 8 to 9 MiB/h. A step shows in
  one change between medians, a leak in all of them; a step down is dropped too, or it would
  hide a leak beside it. *Limit:* in a 2-hour run (about 0.6 h is left after the step) this
  fails a steady climb of about 5 MiB/h or more; a slower one needs a longer run (an 8-hour run
  fails at 4 MiB/h). Besides the largest step, a run of steps in one direction that ends in a
  plateau (at least 30 minutes to the end of the run in which the level stays within 1 MiB per
  window) is set aside too; steps that are still climbing at the end count in full;
- threads do not climb: the median and the end level (the median of the last sixth of the
  second half, at least five samples) are at most 4 above the first half's median. The staller
  makes sacdfs spawn spare threads on purpose, and a spare thread ends 10 s after
  its work, so a sample taken during a stall may be well above the median: a sample over
  `--thread-spike` (default 16) above the first half's median is allowed, up to twice that, as
  long as the samples above the first line don't span `--spike-hold` (default 120 s, so three
  in a row at the default interval). One sample past twice `--thread-spike` fails, and threads
  that accumulate fail. *Why two lines:* the peak of healthy 2-hour runs reached first-half median + 16 exactly, so
  with that line alone one more thread would have failed a run that did nothing different;
- open files do not climb: the second half's maximum is at most 8 above the first half's;
- the cache directory plateaus;
- the watchdog fails every stalled read that reaches the image (`stall_fails` is 0), and at
  least one stall reached it if any stall was made;
- no read error is unexpected. Reads fail on purpose in some places, and the soak sorts every
  failure by path and errno: `churn` (a path in a churn album the churner has removed: ENOENT
  or ENOTDIR, or EIO within 30 s of the removal), `stall` (EIO, ETIMEDOUT, ENOENT or EINTR
  under the `stall` folder while a stall is on, and for three request timeouts after; and, as
  for churn, a path in a stall album the staller has removed), `tags`
  (ENOENT on a `.dsf` after a tags edit since the file list was taken, or within 60 s of it;
  and EIO on a track file of an album whose image's tags file was edited less than 60 s ago,
  since the kernel fails a descriptor still open on the old version of an edited file),
  `sidecar` (ENOENT on a `cover-*.jpg` the churner has removed, or under `Artwork/` within
  60 s of the churner toggling it; sacdfs lists a removed file until it has re-read the
  folder, which takes seconds on real discs. Also, in the art-churn album only: ESTALE on a
  `cover-*.jpg` the churner has removed (one replaced is served as it is now), and ENOENT or ESTALE on an area's `cover.jpg`
  once a cover has been removed, since the file it stood for is gone: [design](design.md),
  "Changes while mounted"). Any other errno on these paths, and these errnos on
  any other path, stay unexpected.
  Any other error, such as EIO on a stable disc, fails the run, with no tolerance. The counts
  per class are columns of the TSV, and `<out>.errors.tsv` has class, errno and area. The summary lists up to ten unexpected paths only with `--sample-paths`: leave it off
  on a real library, whose names must not be published. A failed read returns at once and is
  retried after `--read-pause`, so the counts are attempts; the summary also gives how many
  different files failed. Each unexpected sample has its time, to find it in the work
  directory's `mount.log` and in the kernel log (`journalctl -k`, where the account may read
  it). sacdfs logs every request it fails with `EIO` (rate-limited), so an unexpected EIO
  with no line in `mount.log` came from the kernel. `--log-level` sets sacdfs's log level
  (`warn` by default; `info` or `debug` say more and make a larger log).

The exit status is 0 on PASS and 1 on FAIL. `--help` lists the knobs.

**Fingerprinting while serving (`--acoustid-every`).** With `--acoustid-every S` the soak
also runs `sacdfs tags fetch --acoustid` over all its images, out of process, every S seconds
after the last run ended, each time into a new tags directory so every disc is fingerprinted
again. It is meant never to reach AcoustID or MusicBrainz: the binary must be built with
`cargo build --release --features mock-endpoints`, a feature no release has, which lets
`SACDFS_MOCK_ACOUSTID` and `SACDFS_MOCK_MUSICBRAINZ` point the lookups at a loopback address,
and the soak starts `scripts/mock-lookup.py` there. A build without the feature that finds
either variable set refuses the lookup before any connection (the address it uses is not
HTTPS), so the wrong binary makes every run fail at once and sends nothing to the real
services. The soak also fails if no run finished or its fingerprinting thread died. The mock makes each disc whose tracks are
all fingerprinted a matching release, answers every 50th request with 503
(`--mock-fail-every`), and can leave lookups unanswered (`--mock-miss-every`). `fpcalc` is a
stand-in that hashes the PCM it is given, unless `--fpcalc` names Chromaprint's. The run fails
if a fingerprinting run fails, if its peak resident size passes `--acoustid-max-rss-mb`
(default 64, the whole process; the decode's own heap bound, 32 MiB, is
`tests/acoustid_memory.rs`), or if the mean seek read of the mount while fingerprinting is
over `--acoustid-slowdown` (default 2) times the idle one plus 1 ms. What this does **not**
cover: the real service, a real application key, and real discs; the corpus's synthetic
images stand in for them.
The candidate gate runs this soak as its `acoustid-soak` job: one hour over the whole
corpus, fingerprinting every 5 s, with the mock (not yet part of the gate's verdict).

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
cargo build --release --features mock-endpoints --bins --example stallfs
python3 scripts/soak.py --sacdfs target/release/sacdfs --images tests/corpus/images \
  --hours 1 --acoustid-every 5 --out soak.tsv
```

### Steps in the memory curve

The resident size of a healthy run moves in steps of 3 to 6.5 MiB, both
ways. They are the host's reclaim, not sacdfs's allocations: the kernel pages out the pages of a quiet
process (a zram device counts as swap) and pages them in again as they are used, which is why the soak
records `VmSwap` and judges resident plus swapped memory. A leak that gets swapped out still counts. The
evidence is in [the record](notes/soak-memory-steps.md).

To look at a step yourself, add `--smaps` (writes `<out>.smaps.tsv`: every mapping with 64 KiB or
more resident at each sample, as `t start perms size_kb rss_kb anon_kb name`) and
`--malloc-info-every SECONDS` (glibc's `malloc_info` XML into `<out>.malloc-info/`, taken through
`gdb`, which stops the mount for a moment: leave it off in a run whose verdict counts).

**A long soak.** A 2-hour run cannot tell a slow leak from steps that end in a plateau.
`scripts/soak_long.sh HOURS` runs the gate's soak for that many hours and then prints the memory
curve with `scripts/soak_curve.py`: the median per half hour, and the trend over the whole run,
its second half and its last third. A leak keeps climbing in the last third; a plateau is flat
there.

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
bash scripts/soak_long.sh 6
```

**The live heap by block size.** Resident memory moves in whole MiB, so a small thing kept for each
album takes a run of many hours to show. A sacdfs built with `--features count-heap`, which no release
has, counts its live heap blocks by size (`src/heap_count.rs`). With `--heap-counts` the soak reads
the counts at each sample, writes them to `<out>.heap.tsv` and names the sizes whose number of blocks
rises. This changes nothing in the verdict. To see within minutes what one kind of event keeps, make
that kind frequent and switch the others off:

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
cargo build --release --features count-heap --bins --example stallfs
python3 scripts/soak.py --sacdfs target/release/sacdfs --images DIR --hours 0.12 --interval 4 --warmup 70 \
  --heap-counts --churn-every 9999 --remount-every 9999 --stall-every 1 --out stalls.tsv
```

The frame cache holds one block of 40 bytes and one of 64 for each frame. Those two sizes rise until
the cache is full, and move with the mix of discs after that. For a long run with the counts:
`HEAP_COUNTS=1 bash scripts/soak_long.sh 6`.

On a hybrid CPU, pin the soak to the efficiency cores so that it leaves the host's
benchmarks alone, for example `taskset -c 12-19 python3 scripts/soak.py ...` on a
13th-generation Core i9.

## Heap profile of a soak segment (massif)

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
podman build -t sacdfs-leak -f scripts/leak-check.Containerfile scripts
podman run --rm --device /dev/fuse --cap-add SYS_ADMIN -v .:/src:z -v DIR:/images:ro,z \
    -w /src sacdfs-leak scripts/leak-check.sh massif /images 40
```

This runs the soak for 40 minutes, with the mounted sacdfs under valgrind massif. It then
prints:

- the heap over the run;
- the allocation sites still live at the last detailed snapshot;
- each site's growth from the first detailed snapshot after the warm-up to the last.

`scripts/massif-summary.py` makes that report. A site is the first sacdfs or scarletbook
function on the stack. Where `ms_print` exists (it is not in UBI), its full output goes to
`target/leak-check/massif.txt`.

The container is UBI 10 with RHEL 10's Rust and valgrind. heaptrack would be faster, but it
is not in UBI, and massif gives the same two answers.

## The test suite under memcheck

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
podman run --rm --device /dev/fuse --cap-add SYS_ADMIN -v .:/src:z -w /src \
    sacdfs-leak scripts/leak-check.sh memcheck
```

This runs every test binary under valgrind memcheck, one test at a time. It follows the
`sacdfs` processes that the mount tests start; `fusermount3` is setuid and is skipped, and so
are the system tools the tests run (`/usr/bin/*`: `mkfifo`, `ls`, `df`, `awk`). On the
GitHub runner those are uutils coreutils, which leaks at exit (`mkfifo` alone shows 43 KiB
definitely plus indirectly lost), and they are not sacdfs. Any definite or indirect leak, or
any memory error, in sacdfs or a test fails the run. The logs go to
`target/leak-check/`, one per process, and suppressions to `scripts/leak-check.supp`, each
with its reason. `ONLY=REGEX` runs only the test binaries whose path matches, for example
`ONLY='/(mount|stall)-' scripts/leak-check.sh memcheck`; `EXCEPT=REGEX` leaves binaries out, and
`BIN_TIMEOUT=SECONDS` (default 5400) ends a binary that runs longer, as a named FAIL line with the
tail of its `.out` file (the last test started). `SHARD=K/N` runs in each binary only the tests at
position K modulo N of its `--list`. Each test runs as a process of its own with
`TEST_TIMEOUT=SECONDS` (default 2400; the memcheck gate, `.forgejo/gate/memcheck.sh`, sets 4800): a test that runs longer is a FAIL line that names it, and the run
goes on with the next test (`readers_of_one_disc_on_several_threads` of `concurrent` needs about 25 minutes).
A test that fails under valgrind is a FAIL too, with the end of its output, and so is a valgrind that ends
on an error of its own: either stops before the end of the test, and the memory after that point was never
looked at. `scripts/leak-check.skip` lists the tests that are not run under valgrind (binary, test and
reason, tab-separated); the run prints a `skip` line with the reason for each. There are two, both
of `upsample`, too slow under valgrind. They still run in the plain suite. `tests/deny_list.rs` is left
out whole (valgrind has no seccomp filters).

Four things make the tests run under valgrind as they do without it:

- `--sim-hints=fuse-compatible`. A test that serves a FUSE mount of its own from the test process (the
  stand-ins for a stalled or failing disk in `stall`, `open_files` and `listing_budget`) and reads it from
  another thread never finishes without it: valgrind runs one thread at a time and keeps its lock during
  the `statx` of that mount, so the serving thread never runs. The option does not cover `lseek`: sacdfs
  looks for holes in an image when it lists its tracks, so a test that lists tracks from such a mount first
  has a child process make that call (`settle_lseek` in `tests/lost_area.rs`).
- `--fair-sched=try` and `SACDFS_TEST_TIME_SCALE` (default 10 in the script; `common::time_scale()` in the
  tests). sacdfs runs some 30 times slower, so with the 2 s request timeout of `stall` the watchdog would fail
  healthy requests. The tests that set short limits multiply them by the scale.
- `--max-threads=4000`: `concurrent` starts four threads per disc of the corpus, more than valgrind's 500.
- A tool that is not installed starts "successfully" under valgrind (the failed exec is not reported to
  the caller). Tests ask with `common::have_tool`, which looks the tool up and does not start it.

`fpcalc` and `smbd` are not followed: the first is a shell script standing in for Chromaprint's tool (valgrind
reported the shell's own blocks), the second a copy of `sleep` that must keep its process name.

The whole suite takes many hours in one process: `stall`, `open_files` and `listing_budget` each run for
hours. Split it with `ONLY=` and `SHARD=` into jobs that run side by side. Thirteen are run
before a release: `upsample` in four shards, `stall` and `open_files` in three each, and the other binaries
in three.

The suppressions match demangled names (`fun:*fuser*mnt*Mount*new`), not `_ZN...` symbols, so
they hold under both symbol manglings: the container's Rust used the legacy scheme up to 1.92;
RHEL 10.3's 1.97 and the 1.99 toolchain of the weekly CI run use v0. A suppression written against the mangled name
stops matching after a toolchain change and fails the run on a block that was never a leak.
There are three: a leak report inside the system's `bash`, the mount that `serve` keeps on purpose (55 bytes in three blocks, once per
process), and a read of uninitialised memory inside the `nix` crate's `recvmsg` when fuser
reads fusermount's reply (once per mount, the value is discarded).

LeakSanitizer reports the mount that `serve` keeps as well:
15 + 16 + 24 bytes allocated in `fuser` 0.18.0 `Mount::new`, in every test that mounts. It is
the same block, kept on purpose, so nothing is reported upstream and no newer fuser is waited
for. A run with LeakSanitizer sets `LSAN_OPTIONS=suppressions=scripts/lsan.supp`; the
file names the one entry and its reason. A leak that is not this block still fails the run.

A test that fails only under valgrind is not a leak, but it still fails the run, because the memory
after the point where it stopped was never looked at. Find out why it failed (a missing tool, a time
limit, valgrind's thread limit) and fix that. A definite or indirect loss with a `sacdfs` frame in any
log is a bug in sacdfs: file it.

*Why memcheck rather than LeakSanitizer:* sacdfs and scarletbook are pure Rust; the only C
code in the dependency graph is aws-lc's cryptography (`aws-lc-sys`), under rustls for `sacdfs tags fetch`. Rust's LeakSanitizer needs a nightly compiler
(`-Zsanitizer=leak`). clang's runtime trick for C (`-shared-libasan` with `LD_PRELOAD`) does
not instrument Rust code. memcheck needs neither and also follows the child `sacdfs`
processes.

## What the leak tools found

What these tools found, and what was fixed, is in [design](design.md#leaks).

## See also

- [Contributing](../CONTRIBUTING.md)
- [Design](design.md)
- [Performance](performance.md)
- [Release test plan](test-plan.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
