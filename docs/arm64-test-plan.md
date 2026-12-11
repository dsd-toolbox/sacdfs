[sacdfs](../README.md) › [Documentation](README.md) › ARM (aarch64 Linux) test plan

# ARM (aarch64 Linux) test plan

What is built for aarch64 Linux, what is tested on it, on what, and what is not tested at all. The
[release test plan](test-plan.md) covers the rest of the product; this page is only about arm64.

**Status, plainly.** Until now the aarch64 binary, packages and image were built and tested on
GitHub's native arm64 runners only. The project has an aarch64 board of its own (a Jetson Orin Nano
class machine: 6 cores, 7 GiB of memory, NVMe, kernel 5.14, KVM and FUSE present) that already runs
twenty container userlands and fifteen virtual machines for operating-system tests. Its CI job runner
is **not set up yet**, so no leg below has run on it. The legs are written, and are skipped
with a notice (not failed, not queued) until it is. Every
"Last result" cell is empty for that reason; a row with no result is untested.

## The one slot

The board runs one job at a time (6 cores, 7 GiB). So all legs run
nightly, on release candidates and by hand, none on a pull request. ARM follows the other platforms (owner, 11 Dec 2026): no pull request, merge or release waits for these legs.
The ARM files of a release may come out later than the others, but every release gets them.

## What is published for aarch64

| Artifact | Built by | Tested on GitHub's arm64 runners | Tested on the board |
|---|---|---|---|
| `sacdfs-<version>-aarch64-linux.tar.gz` | release workflow, native arm64 runner | The `tests (arm64)` job runs the suite on the same architecture (not on the release binary itself) | Not yet: leg `tests-arm64` |
| `.rpm` (aarch64) and `.deb` (arm64) | packed with nfpm from the aarch64 archive | Built only | Not yet: install and remove in a container userland (see below) |
| Container image, linux/arm64 | release workflow, native arm64 runner | Built, and the share test runs on that very image | Not yet: leg `image-arm64` builds it and starts the binary; no share test |
| Installer on aarch64 | script, picks the aarch64 archive | The fake-`uname` tests (unsupported systems) | Not yet |
| macOS aarch64 | not Linux; out of scope here | | |

## Legs

| Leg (workflow `arm64.yml`) | Runs | Release-blocking | Needs | What it proves |
|---|---|---|---|---|
| `tests (arm64)`: full suite as a normal user, mount tests required, UBI 10, host kernel | Nightly, `-rc` tags, by hand | No: it blocks the ARM files only | The board, with `/dev/fuse` | The code builds and the FUSE mount works on the board's kernel |
| `file handles (arm64)`: export tests as root | Skipped in the lab until `LAB_ARM64_ROOT` is `1`; GitHub's `nfs.yml` runs them | Yes (the GitHub job) | The board, `/dev/fuse`, and a runner with real root: the lab's is rootless, where `CAP_DAC_READ_SEARCH` does not reach the kernel's initial user namespace | `open_by_handle_at` and handle layout on aarch64 (the NFS front end's file handles) |
| `userland (arm64)`: the suite on Debian 12, Ubuntu 24.04, Fedora 44, UBI 9, one at a time | Nightly, `-rc` tags, by hand | No: it blocks the ARM files only | The board, `/dev/fuse` | Other glibc and FUSE packages than `tests (arm64)`; the kernel stays the host's 5.14 |
| `container image (arm64)`: build the `Containerfile`, run `sacdfs --version` | Nightly and `-rc` tags | No (the GitHub share test blocks) | The board, rootless podman for the test account (not working yet: the image build fails in the Containerfile dnf step, "Rpm transaction failed"; this job has not run green and is recorded as not run until a nightly or manual run is green) | The image builds natively on the board |

The `-rc` tag run is read by hand into the candidate's results until the candidate gate reads it.

## Planned, not yet written

These need the project's own virtual-machine harness (the guests boot under KVM, one at a time, 2 GiB
each), which this repository does not have; each is its own follow-up.

| Leg | Runs | Release-blocking | What it will prove |
|---|---|---|---|
| FUSE mount tests inside a KVM guest with kernel 6.12 or later (Fedora, Debian or Ubuntu) | Nightly, candidate | Candidate: yes | The mount on a newer kernel than the host's 5.14 |
| The same in a guest on the 5.14 to 6.x distributions' own kernels (RHEL 9.8 and 10.3, Alma, Rocky, CentOS Stream) | Candidate | No; a failure is an issue | Enterprise kernels, where the NAS and server users are |
| NFS export mounted by a guest client (the front end, end to end) | Candidate | No | The NFS front end on arm64; the loopback NFS test is x86-64 only today |
| Page size: the suite on a 64K-page kernel | When a guest offers one | No | 4K against 64K pages (the board and most guests are 4K; a 64K guest has not been seen) |
| Install `.rpm` and `.deb`, upgrade and remove, in userland containers (Fedora, UBI 9 and 10, Debian 12 and 13, Ubuntu 22.04 and 24.04) | Candidate and after the tag | After the tag: nothing | The arm64 packages install |
| Installer script on aarch64, run in a userland container | After the tag | Nothing | The installer picks the aarch64 files |

## Not covered

- **musl** (Alpine): the release builds no musl aarch64 binary for sacdfs; it is not tested.
- **32-bit ARM** (armv7): not supported; the installer refuses it, and there is no test.
- **A real arm64 NAS**, and real players or discs on arm64: no. Roon, Plex, Samba and NFS clients
  run against the x86-64 build only.
- **The soak, the sanitizers, Miri, fuzzing and the performance record on arm64:** x86-64 only.
  Performance on aarch64 is unmeasured; the converter takes its portable path there.
- **The released binary itself** is not run on the board: the legs test a build from the same source.
- **Raspberry Pi and other boards** with other cores or kernels: only the one board's CPU.
- **Bare-board operating systems other than RHEL 9.8:** the board has none.

Results go into the release notes and [clients](clients.md) as counts, like the rest of the plan.

## See also

- [Release test plan](test-plan.md)
- [Clients](clients.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
