[sacdfs](../README.md) › [Documentation](README.md) › ARM (aarch64 Linux) test plan

# ARM (aarch64 Linux) test plan

What is built for aarch64 Linux, what is tested on it, on what, and what is not tested at all. The
[release test plan](test-plan.md) covers the rest of the product; this page is only about arm64.

**Status, plainly.** The aarch64 binary, packages and image are built and tested on GitHub's native
arm64 runners, and the release check also runs on the project's own aarch64 board (a Jetson Orin Nano
class machine: 6 cores, 7 GiB of memory, NVMe, kernel 5.14, FUSE present), natively, never under
emulation (owner order of 18 Dec 2026, which lifts the suspension of 14 Dec). The legs start on a
release candidate tag, in a run of their own beside the [candidate gate](release.md); a leg is skipped, not failed,
while the repository variable `LAB_ARM64` is not `1`.

**First measured run** (`arm64.yml` on main, 18 Dec 2026, two jobs ran together for the first 13 minutes, so
the times are a little long): `tests (arm64)` green in 38.5 minutes (build of all test targets 17 min,
suite about 19.5 min; the longest single test over 8 min); `container image (arm64)` green in 13.5 minutes.
Leg limits follow: 90 minutes for the tests, 40 for the image, 75 for the soak (30 minutes of soak plus setup
and build; its own time is to be recorded here after the first candidate run that reaches it). Table cells below
that say "Not yet" are to be filled from the first green candidate run on the board.

**First candidate run** (`v0.11.2-rc1`, 21 Dec 2026): no result about sacdfs. `arm64-tests` failed in its first
step, which ran in a folder that the checkout had not made yet, and the soak and the image were skipped. The
workflow is repaired; the next candidate tag is the first to run all three legs with the repair.

## The one slot

The board runs one job at a time (6 cores, 7 GiB). So the legs of the release check run one after the other (`needs:`), on release candidates only in the candidate gate (`is_rc`, owner rule of 20 Dec 2026; arm64.yml by hand), none on a pull request and none nightly (the nightly ARM watch is off). ARM follows the other platforms (owner, 11 Dec 2026): no pull request, merge or release waits for these legs.
The ARM files of a release may come out later than the others, but every release gets them.

## What is published for aarch64

| Artifact | Built by | Tested on GitHub's arm64 runners | Tested on the board |
|---|---|---|---|
| `sacdfs-<version>-aarch64-linux.tar.gz` | release workflow, native arm64 runner | The `tests (arm64)` job runs the suite on the same architecture (not on the release binary itself) | The suite, built from source on main, passed on 18 Dec 2026 (leg `tests (arm64)`); not yet on a release candidate |
| `.rpm` (aarch64) and `.deb` (arm64) | packed with nfpm from the aarch64 archive | Built only | Not yet: leg `packages-arm64` (install, upgrade and remove in container userlands) |
| Container image, linux/arm64 | release workflow, native arm64 runner | Built, and the share test runs on that very image | Leg `image-arm64` builds it, starts the binary and runs the SMB share test in a chroot of the image (passed on 23 Dec 2026; the kernel SMB client and NFS stay with GitHub) |
| Installer on aarch64 | script, picks the aarch64 archive | The fake-`uname` tests (unsupported systems) | Passed on 23 Dec 2026 with the published 0.6.0 binary: leg `installer (arm64)`, in the four userland containers |
| macOS aarch64 | not Linux; out of scope here | | |

## Legs

| Leg (workflow `arm64.yml`) | Runs | Release-blocking | Needs | What it proves |
|---|---|---|---|---|
| `tests (arm64)`: full suite as a normal user, mount tests required, UBI 10, host kernel | ARM candidate run (`arm64-tests`), by hand | No: it blocks the ARM files only | The board, with `/dev/fuse` | The code builds and the FUSE mount works on the board's kernel |
| `file handles (arm64)`: export tests as root | Skipped in the lab until `LAB_ARM64_ROOT` is `1`; GitHub's `nfs.yml` runs them | Yes (the GitHub job) | The board, `/dev/fuse`, and a runner with real root: the lab's is rootless, where `CAP_DAC_READ_SEARCH` does not reach the kernel's initial user namespace | `open_by_handle_at` and handle layout on aarch64 (the NFS front end's file handles) |
| `userland (arm64)`: the suite on Debian 12, Ubuntu 24.04, Fedora 44, UBI 9, one at a time | By hand only | No | The board, `/dev/fuse` | Other glibc and FUSE packages than `tests (arm64)`; the kernel stays the host's 5.14 |
| `installer (arm64)`: `deploy/ci-install-test.sh userland` in Debian 12, Ubuntu 24.04, Fedora 44, UBI 9, one at a time | By hand only, after the tag | No | The board, `/dev/fuse`, and the published aarch64 release of the installer's default version | The installer picks and installs the aarch64 files, a second run changes nothing, the mounted files match the published binary's, uninstall restores the start |
| `container image (arm64)`: build the `Containerfile`, run `sacdfs --version`, SMB share test in a chroot of the image | By hand (the ARM candidate run's `arm64-image` copy builds and starts only, issue #839) | No (the GitHub share test blocks) | The board (label `lab-arm64-fuse`), rootless podman for the test account; the share is read with `smbclient`, since a rootless job cannot mount cifs (all steps green on 23 Dec 2026: 13.5 minutes, about 10 seconds of them for the share test, 455 tracks) | The image builds natively on the board and serves the corpus over SMB, every track's hashes checked |
| `packages (arm64)`: install the candidate's `.rpm` and `.deb` (`scripts/arm64-package-install.sh`), `sacdfs --version`, upgrade from the previous release's package, remove; in Fedora 44, UBI 9 and 10, Debian 12 and 13, Ubuntu 22.04 and 24.04 | ARM candidate run (`arm64-packages`), by hand | No | The board, `/dev/fuse`, with `SYS_ADMIN`; each image is unpacked and entered with `chroot`, since no container can be started inside the job | The arm64 packages install, upgrade and remove on each userland; one result line per image |

Queueing and budget of the two userland legs: `userland (arm64)` and `installer (arm64)` both run on the one
board slot, so a manual dispatch of `arm64.yml` runs them one after another, `userland (arm64)` first (up to about
8 hours). The installer leg's 15-minute timeout starts when its job starts, not at the dispatch, so the wait is not
part of it. Each installer row installs packages, downloads the release, mounts three images for the reference,
installs twice and uninstalls twice inside that time.

**First measured run of the installer leg** (`arm64.yml` run 6126, 23 Dec 2026, started with `only` set to
`installer-arm64`): all four rows green in 7 min 43 s together. Each time is the whole job, image pull and packages included.

| Row | Time |
|---|---|
| Debian 12 | 1 min 18 s |
| Ubuntu 24.04 | 1 min 17 s |
| UBI 9 | 3 min 38 s (nearly 3 minutes of it before the installer starts) |
| Fedora 44 | 1 min 19 s |

The timeout is 15 minutes for each row, about four times the longest, to leave room for a slow package mirror or download.

The ARM run of a candidate (`candidate-gate-arm64.yml`, separate from the gate) has `arm64-tests`, `arm64-soak` (30 minutes, induced stalls, the plan's short soak), `arm64-image` and `arm64-packages`, one after the other.
Budget of `arm64-packages`: at most 90 minutes (its timeout) more on the one board slot for each candidate. A run is not
cancelled by a newer one, so the next ARM run waits that much longer; the gate's verdict does not. No green run of it
is measured yet: record the first one here and set the timeout to it.

To run one leg of `arm64.yml` by hand, name its job in the input `only` (for example `packages-arm64`); empty runs them all.

## Planned, not yet written

These run in guests of the project's own virtual-machine harness, `scripts/vm-fuse-test.sh` (the guests boot
under KVM, one at a time, 2 GiB each). The harness is written and its option handling is tested; no guest
image is registered with it yet, so none of the legs below has run. Each leg is a call of the harness with
its own image and checks: `--min-kernel 6.12` for the newer-kernel leg, the distribution's own kernel for the
enterprise leg, and `--page-size 65536` with `--kernel`/`--initrd` for the 64K-page leg (the harness exits 4
when the guest is not what the leg asked for). Each is its own follow-up.

| Leg | Runs | Release-blocking | What it will prove |
|---|---|---|---|
| FUSE mount tests inside a KVM guest with kernel 6.12 or later (Fedora, Debian or Ubuntu) | Candidate | No; a failure is an issue | The mount on a newer kernel than the host's 5.14 |
| The same in a guest on the 5.14 to 6.x distributions' own kernels (RHEL 9.8 and 10.3, Alma, Rocky, CentOS Stream) | Candidate | No; a failure is an issue | Enterprise kernels, where the NAS and server users are |
| NFS export mounted by a guest client (the front end, end to end) | Candidate | No | The NFS front end on arm64; the loopback NFS test is x86-64 only today |
| Page size: the suite on a 64K-page kernel | When a guest offers one | No | 4K against 64K pages (the board and most guests are 4K; a 64K guest has not been seen) |

## Not covered

- **musl** (Alpine): the release builds no musl aarch64 binary for sacdfs; it is not tested.
- **32-bit ARM** (armv7): not supported; the installer refuses it, and there is no test.
- **A real arm64 NAS**, and real players or discs on arm64: no. Roon, Plex, Samba and NFS clients
  run against the x86-64 build only.
- **The 2-hour soak, valgrind, the sanitizers, Miri, fuzzing and the performance record on arm64:** x86-64 only (arm64 runs a 30-minute soak).
  Performance on aarch64 is unmeasured; the converter takes its portable path there.
- **The released binary itself** runs on the board only in the installer leg (the installer's default version, three
  images); the other legs test a build from the same source.
- **Raspberry Pi and other boards** with other cores or kernels: only the one board's CPU.
- **Bare-board operating systems other than RHEL 9.8:** the board has none.

Results go into the release notes and [clients](clients.md) as counts, like the rest of the plan.

## See also

- [Release test plan](test-plan.md)
- [Clients](clients.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
