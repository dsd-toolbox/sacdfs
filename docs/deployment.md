[sacdfs](../README.md) › [Documentation](README.md) › Deploying sacdfs on a NAS

# Deploying sacdfs on a NAS

The reference for running sacdfs as a container or a service on a NAS: what each part does, privileges, every setting, memory limits, the shares, logging and upgrades.

> **Installing?** Start with the short [install guides](install/README.md): one per NAS system
> and music server, with numbered steps and a check that it works. This page is the
> reference behind them. If something fails, see [Troubleshooting](troubleshooting.md).

sacdfs can run in two places ([#17](https://github.com/dsd-toolbox/sacdfs/issues/17)):

- **On the NAS (server-side, the main deployment).** sacdfs runs next to the images, in a
  container, and shares its mount over SMB and NFS. Every client (Linux, macOS, Windows,
  phones, network players) sees ordinary DSF and WAV files. A seek costs sacdfs's few
  milliseconds on the NAS plus about one network round trip, because sacdfs's own reads of
  the image stay on the NAS: 5 to 6 ms for a cold seek over SMB on a gigabit LAN
  ([performance](notes/performance-measurements.md#nas-container-server-side)). On a NAS with hard disks it is
  15 to 22 ms when the NAS has that part of the image cached, and 31 to 61 ms when it must
  read it from its disks ([on a NAS](notes/performance-measurements.md#on-a-nas-server-side-21-part-2)).
- **On a Linux client (client-side).** sacdfs runs on the client and reads the images from a
  network share, as in the [user guide](user-guide.md). Every read of an image is then a
  network round trip; [over NFS from hard disks](#client-side-images-on-hard-disks-over-nfs),
  what is slow is starting playback, not playing. A cold seek over NFS from a NAS's hard
  disks takes about 22 ms for plain DSD and 37 ms for DST on average, and about 2 ms once the
  seek index knows that part of the disc. The mount can also be re-exported by the kernel NFS
  server ([user guide](user-guide.md#sharing-the-mount-over-nfs)).

sacdfs also runs **locally**, on the Linux machine that holds the images, as in the
[user guide's quick start](user-guide.md#quick-start). On a Windows PC it runs as `sacdfs-win`
([windows.md](install/windows.md)), and on a Mac as `sacdfs-nfs`
([macos.md](install/macos.md)); see [Platforms](../README.md#platforms). How fast each way is,
against the project's targets: [performance.md](performance.md).

This page covers the first: the container image in this repository (`Containerfile`), how to run it
with Docker, Podman or Compose, on TrueNAS SCALE, or without a container under systemd, and how
clients mount its shares. The clients tested so far, with the settings that worked for each, are in
[clients](clients.md).

**Tested.** Where a section depends on a test, it says which version and on what. The container was
tested on current kernels only; the release binary on kernels back to 4.18. What was not tested is
named where it matters: macOS and Windows clients on physical hardware, rootless Podman for NFS,
and the same-host recipe on most NAS systems.

## What the container does

```mermaid
flowchart LR
    images["host: /path/to/images"] -- read-only --> c_images["/images in the container"]
    c_images --> sacdfs["sacdfs (FUSE)"]
    sacdfs --> mount["/srv/sacd"]
    mount --> smb["smbd, port 445: SMB share sacd"]
    mount --> nfs["NFS-Ganesha, port 2049: NFSv4 export /sacd"]
    volume["host: volume"] --> cache["/cache: sacdfs's persistent seek index"]
```

- The images come in **read-only** from the host. sacdfs mounts them at `/srv/sacd` inside
  the container, and Samba and NFS-Ganesha share that mount, read-only.
- **Why the servers are inside the container:** an appliance NAS's own SMB and NFS services
  share only its own datasets, and a FUSE mount inside an app container is not visible to
  them by default. Serving from inside the container depends on nothing in the host but
  Docker or Podman. The mount can be made visible on the host and to other containers with
  shared mount propagation (it works on TrueNAS SCALE 25.10), which is how players on the
  same host read it without SMB: see [Players on the same host](#players-on-the-same-host-no-smb-hop).
  TrueNAS SCALE 25.10's own SMB service shares it that way, on port 445, for clients that
  can't name a port ([truenas-scale.md](install/truenas-scale.md#share-through-truenass-own-smb-port-445));
  its NFS service can't (#522).
- Everything logs to standard output (`docker logs sacdfs`).
- A health check (`/usr/local/bin/healthcheck.sh`) passes while the mount answers and every
  server is running and listening. If sacdfs, smbd or NFS-Ganesha stops, the container stops
  the others and exits, so the runtime's restart policy brings it back.
- **Order of start and stop:**
  - On start, sacdfs mounts first, and only then do Samba and NFS-Ganesha start.
  - On `SIGTERM` (`docker stop`), the servers stop first. The entry point waits until no
    process but sacdfs uses the mount (NFS-Ganesha keeps the export's root open until it
    has exited), then stops sacdfs, which unmounts and writes the seek index cache.
  - *Why:* a server is never left serving an empty directory or a mount that is going
    away, and the unmount isn't refused as busy.
  - A restart never mounts over the old mount (#51): sacdfs is started only once per
    container, each container start has a new mount namespace, and the entry point clears a
    stale mount before starting sacdfs. sacdfs itself also waits for a FUSE mount still on
    its mount point to go before mounting, and detaches a dead sacdfs mount there at once
    (#57).
  - The NFS export has the same fixed filesystem id (`Filesystem_Id = 101.1`) on every
    start, and its file handles carry no device number (`fsid_type = Major64`), because FUSE
    has no stable device number: see [NFS and restarts](#nfs-and-restarts).

## The published image

Each release publishes the image to GitHub's container registry, as one multi-arch tag for **x86_64 and arm64** (Synology ARM models, Raspberry Pi 5, Ampere
hosts; the runtime picks the right one), each built for a generic CPU by the release workflow
after the share test (SMB and NFS) passed on that very image, on a native runner of that
architecture:

<!-- docs-run: skip="needs a container engine and the GitHub CLI signed in" -->
```sh
# facts:release repo=dsd-toolbox/sacdfs fmt='docker pull ghcr.io/dsd-toolbox/sacdfs:{version}       # a release; :latest is the newest\ngh attestation verify oci://ghcr.io/dsd-toolbox/sacdfs:{version} -R dsd-toolbox/sacdfs'
docker pull ghcr.io/dsd-toolbox/sacdfs:0.10.0       # a release; :latest is the newest
gh attestation verify oci://ghcr.io/dsd-toolbox/sacdfs:0.10.0 -R dsd-toolbox/sacdfs
# /facts
```

The attestation shows which commit and workflow built it. Releases up to 0.7.2 were published to
`ghcr.io/aclater/sacdfs`, which stays as it is for existing users (no new tags; verify those with
`--owner aclater`). To move a running container, change its image to the one above. In the commands below, use
`ghcr.io/dsd-toolbox/sacdfs:<version>` where they say `sacdfs`, or build the image yourself.

## Building the image

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
git clone https://github.com/dsd-toolbox/sacdfs && cd sacdfs
podman build --format docker -t sacdfs .      # or: docker build -t sacdfs .
```

`--format docker` keeps the health check, which the OCI image format has no field for. The
published image is OCI, so for Podman give the check on `podman run` (see the
[Docker and Podman guide](install/docker-podman.md)); Docker reads it from the image. On arm64
the build uses the toolchain's default target and the WAV converter (dsd2pcm) picks the
code its CPU supports. On x86_64 the build compiles sacdfs for generic x86-64, whose converter
already uses AVX2 where the CPU has it. On a NAS with an AVX2 CPU (most Intel and AMD CPUs since about 2015, including the
Intel N100 family), `--build-arg RUSTFLAGS="-C target-cpu=x86-64-v3"` builds all of sacdfs
for it ([performance.md](notes/performance-measurements.md#converter-throughput)). Don't use that build on an
older CPU: it stops with an illegal-instruction error.

To install the image on a NAS that cannot build, push it to a registry the NAS can pull from,
or move it as a file: `podman save sacdfs | gzip > sacdfs.tar.gz`, then
`docker load < sacdfs.tar.gz` on the NAS.

### Bases, and why

- **Build stage: UBI 10** (`registry.access.redhat.com/ubi10/ubi`), with RHEL 10's Rust
  toolchain from UBI's AppStream repository (Rust 1.92; sacdfs needs 1.85). Red Hat first.
- **Runtime stage: Fedora 44** (`registry.fedoraproject.org/fedora:44`), for Samba, NFS-Ganesha and
  `fusermount3`. UBI 10 has `fuse3` but no Samba or NFS server, RHEL 10's full repositories need a
  subscription (a public image built from them couldn't be redistributed), and NFS-Ganesha is not in
  RHEL at all; Fedora carries all three ([design](design.md#deployment-on-a-nas-the-container)).
- sacdfs links only glibc and libgcc_s, so the binary built on UBI 10 (glibc 2.39) runs on
  Fedora's newer glibc.
- The image brings its own `fusermount3` (Fedora 44's); only the FUSE side of the kernel
  is the host's. The release binary was tested on kernels back to 4.18 (RHEL 8's and Fedora
  29's) with their own old `fusermount3` ([design.md](design.md#oldest-distributions-58));
  the container itself was tested on current kernels only.
- Both bases are pinned by digest in `Containerfile`, so a rebuild gets the same base until
  the pin is updated (Dependabot proposes updates).

- **The runtime stage upgrades the base's packages at build time** (`dnf upgrade`), as it
  installs Samba and the rest: the pin fixes the starting point, not the package versions, so an
  image gets Fedora 44's updates when it is built. A scan of the 0.6.3 image, built without the
  upgrade, found 39 known vulnerabilities with fixes in Fedora 44's updates (16 High, 23 Medium),
  none in Samba, NFS-Ganesha or fuse3. An image built with the upgrade had none (grype, database of
  2026-11-14). It is about 35 MB larger uncompressed, because the upgraded files are stored again on
  top of the pinned base layer.

- A weekly workflow (`image-scan.yml`) scans the latest published image and fails on High or
  Critical findings that have a fix ([development.md](development.md)).

### AcoustID and the container

The image doesn't carry Chromaprint's `fpcalc`, which `sacdfs tags fetch --acoustid` needs (a
lookup by audio fingerprint, run by hand or from cron, never by the mount; see the
[user guide](user-guide.md#by-audio-fingerprint---acoustid)). *Why:* Fedora's `chromaprint-tools`
needs FFmpeg's libraries, which bring LLVM and Mesa with them: installed in the runtime stage, it
took an image of this branch from about 409 MB to 800 MB (checked with `podman build`; the
`fpcalc` in it fingerprinted PCM from standard input). That doubles every pull for a last-resort
step few run. Instead:

- run `sacdfs tags fetch --acoustid` on a host that has `fpcalc` (Fedora: `dnf install
  chromaprint-tools`), with the same images and the tags directory the container reads; or
- build an image of your own on top of this one, with `RUN dnf -y install chromaprint-tools` in a
  Containerfile that starts `FROM` it (untested as such: the same install in the runtime stage was
  what was checked).

### The NFS server: NFS-Ganesha, and why not the kernel's

Samba is the only choice for SMB. For NFS there are two servers:

| | Kernel NFS server (`nfsd`) | NFS-Ganesha (user space) |
|---|---|---|
| Needs from the host | the `nfsd` kernel module already loaded (a container cannot load modules) | nothing |
| Privileges | rootful container, `CAP_SYS_ADMIN` to mount `/proc/fs/nfsd`, in practice `--privileged` | `CAP_DAC_READ_SEARCH` only |
| Coexists with the host's own NFS service | kernel state per network namespace; fragile on appliances that manage `nfsd` themselves | fully independent |
| Stops with the container | kernel threads must be shut down explicitly, or they outlive it | an ordinary process |
| Speed | faster in general | ample here: sacdfs's decoding, not the server, sets the pace (about 490 MB/s for the DSF files of a DST stereo disc) |

**NFS-Ganesha is used**, because it asks nothing of the host, needs one capability instead
of a privileged container, and stops with the container. Both servers reopen files by NFS
file handle through `open_by_handle_at(2)` on the FUSE mount, so both rely on sacdfs's
persistent file identity ([#18](https://github.com/dsd-toolbox/sacdfs/issues/18), see
[below](#nfs-and-restarts)).

## Privileges

The container drops the runtime's whole default set of capabilities and adds back only the
seven its programs need (#386). The Compose files, the TrueNAS app and the Unraid template set
all of this already; with `docker run` or `podman run`, pass:

<!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
```sh
--device /dev/fuse --cap-drop ALL \
--cap-add SYS_ADMIN --cap-add DAC_OVERRIDE --cap-add DAC_READ_SEARCH \
--cap-add SETUID --cap-add SETGID --cap-add NET_BIND_SERVICE --cap-add SETPCAP \
--security-opt no-new-privileges:true --security-opt apparmor=unconfined
```

| What | Who uses it, and why | When |
|---|---|---|
| `--device /dev/fuse` | sacdfs is a FUSE filesystem | always |
| `SYS_ADMIN` | sacdfs, to mount the FUSE filesystem (`mount(2)`); the entry point, to clear a stale mount | always |
| `DAC_OVERRIDE` | sacdfs, to read the images (and write a tags folder) whatever their owner and mode on the host; `useradd` in the entry point, which writes `/etc/shadow` (mode 0000) for `SMB_USER` | always |
| `DAC_READ_SEARCH` | NFS-Ganesha opens files by NFS file handle (`open_by_handle_at(2)`), which needs it; Docker's default seccomp profile also allows that call only with this capability | with NFS (the default); can be left out with `NFS=0` |
| `SETUID`, `SETGID` | smbd, to act as the connecting user or the guest account | always (with SMB) |
| `NET_BIND_SERVICE` | smbd, to listen on port 445 (with host networking the host's limit on ports under 1024 applies) | always (with SMB) |
| `SETPCAP` | the entry point, to drop from each program the capabilities it doesn't need (below); sacdfs, to cut its own bounding set when it drops `SYS_ADMIN` | always |
| `no-new-privileges` | no program in the container can gain privileges through a setuid or file-capability program. FUSE doesn't need the setuid `fusermount3`: sacdfs mounts as root in the container, and the image clears every setuid and setgid bit | always |
| `apparmor=unconfined` | Docker's default AppArmor profile forbids `mount(2)` even with `CAP_SYS_ADMIN`, so sacdfs can't mount under it. Only on hosts that use AppArmor (Ubuntu, Debian, TrueNAS SCALE); SELinux hosts (Fedora, RHEL) ignore it | AppArmor hosts |

Nothing else: no `--privileged`, no host network, no host paths but the images and the
cache.

### Capabilities

Each program gets only its own share of the container's set. The entry point starts each one
with `setpriv` and a reduced bounding set, so neither it nor anything it starts can get the
others back:

| Program | Capabilities |
|---|---|
| sacdfs | `SYS_ADMIN` and `SETPCAP` until the mount exists (it then drops both and every other capability but `DAC_OVERRIDE`, see below), `DAC_OVERRIDE` |
| smbd | `SETUID`, `SETGID`, `NET_BIND_SERVICE` |
| NFS-Ganesha | `DAC_READ_SEARCH` only: the export is read-only, and Ganesha takes on a client's identity only to create files |
| the entry point | `SYS_ADMIN`, `DAC_OVERRIDE`, `SETPCAP`, and what it hands on |

The sacdfs process, which parses the disc images, runs as root. `SYS_ADMIN` is needed only to mount,
and since 0.9.1 sacdfs **drops it once the mount exists and the unmount helper is armed** (below), in every
thread, with every other capability but `DAC_OVERRIDE` (or `DAC_READ_SEARCH`, only where `DAC_OVERRIDE` is not held: with both it would only add `open_by_handle_at`, which sacdfs never uses):
its permitted, effective and inheritable sets, its bounding set (an `execve` gets nothing back), and the
securebits `NOROOT` and `NOROOT_LOCKED` (a program run as uid 0 gains nothing), and `no_new_privs` (a setuid program gains nothing either; sacdfs runs none after the mount on this path). That includes
`CAP_SYS_PTRACE`, which a bare `sudo sacdfs` starts with: the daemon cannot `ptrace` its helper or write its
`/proc/PID/mem` (the helper is not dumpable). The log says `dropped CAP_SYS_ADMIN ... in N threads`; every
thread's sets can be read in `/proc/PID/task/*/status`. `DAC_OVERRIDE` is there to read images whatever
their owner and to write the index cache and the tags folder; the plan is to stop needing it by running the
process as a user of its own that owns those two folders, with the images readable by its group.
Running under Landlock is being investigated ([SECURITY.md](../SECURITY.md#privileges-of-the-mount-process)).

sacdfs **keeps** `SYS_ADMIN` (and says why in the log, `keeping CAP_SYS_ADMIN: ...`) where there is no armed
unmount helper to unmount for it (a kernel before 4.11, a helper that could not start or arm), on ARM (built and tested on GitHub's arm64 runners, but
not yet run on ARM hardware of our own, as in the 0.9.0 notes),
and when `SACDFS_KEEP_SYS_ADMIN=1` is set (an escape hatch for this release only: if the drop breaks
something on your system, set it and tell us). With the capability gone, sacdfs cannot unmount by itself: a
stop goes through the helper. If the helper is gone (the daemon's own user can kill or stop it) the log says
so, in a line `the unmount helper ended without being asked to`, and then `cannot unmount ... from here`
at the stop: the mount is left for the container's trap, the service's `ExecStopPost` or `umount -l`.
A service manager's final kill takes sacdfs and its helper down together, which leaves a dead mount, as
it does for a crash without a helper. The entry point and the shipped unit add `SETPCAP` to sacdfs's
bounding set for this (the helper's bounding set is cut with it); without `SETPCAP` the sets are cut and
the log says the bounding set and securebits were not.

When sacdfs runs with `SYS_ADMIN`, it starts a small unmount helper before any thread exists: a
second process that keeps `SYS_ADMIN`, can unmount only the one mount point it was started for, and
runs under its own seccomp filter that allows eight system calls (`umount2` and `openat` among them,
with fixed flags). It checks by itself, once the mount exists, that the mount is FUSE (from the
mount table), and records the mount's identity (its unique mount ID on Linux 6.8 and later; on older
kernels the mount ID and device number, which the kernel reuses, so a replacement mount of the same
type can then not always be told apart: the log says which proof is in use). On a stop it detaches the mount
(`MNT_DETACH`) on the daemon's word, and refuses, with both identities logged, if the path is no longer
that mount. Nothing it does on a stop asks the daemon, so a daemon that is stuck or dead does not stop
it from unmounting. If the daemon dies, it detaches the mount, so a crash does not leave a
"Transport endpoint is not connected" mount. This is what lets sacdfs drop `SYS_ADMIN` itself (above). The helper's own bounding set
is cut to `SYS_ADMIN` only where `SETPCAP` is available (the log says when it is not). Before Linux 4.11
(no `statx`) the helper does not start, and sacdfs unmounts by itself as before.

Once the mount exists, sacdfs also installs a **seccomp deny-list** on all its threads (`src/deny_list.rs`):
the system calls that a compromised sacdfs would use to get out of a container or to widen its rights,
and that sacdfs itself never makes after it has mounted, fail with `EPERM`. They are `open_by_handle_at`
and `name_to_handle_at` (the "shocker" escape, which needs `DAC_READ_SEARCH`, a capability the NFS server
keeps), `mount` and the new mount API (`fsopen`, `fsconfig`, `fsmount`, `fspick`, `move_mount`,
`open_tree`, `mount_setattr`), `ptrace`, `bpf`, `keyctl`, `kexec_load`, `kexec_file_load`, `init_module`,
`finit_module`, `pivot_root`, `setns`, `unshare`, `process_vm_readv` and `process_vm_writev`, `perf_event_open`,
`userfaultfd`, `add_key` and `request_key`, `io_uring_setup`, `io_uring_enter` and `io_uring_register`, `chroot`, `swapon` and
`swapoff`, `reboot`, `delete_module` and (x86) `iopl` and `ioperm`; `clone` with a namespace flag (`CLONE_NEWUSER` and the
other `CLONE_NEW*`, also `EPERM`; a thread or a fork is not touched) and `clone3` (`ENOSYS`, so that the C library falls back to
`clone`, whose flags a filter can read), since both can make a user namespace without `unshare`; and `umount2`, but only after the capability drop above
(the helper then does every unmount, nothing else here can, and the log says so: `umount2 included`; it is
defence in depth there, since a process without `CAP_SYS_ADMIN` cannot unmount anyway). A process that
calls another system call ABI than its own (32-bit `int 0x80` on x86_64, the x32 ABI), which would walk
around the list, is killed. Everything else is allowed: it is a deny-list, so that the container
runtime's own profile underneath stays what limits the rest. The filter is inherited by the
processes sacdfs starts, which after the mount are none. (A program of another system call ABI than sacdfs's own would be killed
by it: the 32-bit build on a 64-bit kernel cannot start a 64-bit program. It starts none.) It needs `CAP_SYS_ADMIN` or `no_new_privs` (the capability drop sets it); where the install fails,
sacdfs logs a warning and goes on without it. A filter that
cannot be taken off stays for the life of the process, and the container runtime's seccomp profile
and this one both apply. Tested on
x86_64 and 32-bit x86 (musl). **On ARM no filter is installed** until it has run on ARM hardware of our own (a filter that does not match kills the process)
(`tests/deny_list.rs`; the cases are listed in its header).

At its start, the entry point also drops from itself every capability that none of these
need, so a container started with the runtime's default set (an older Compose file, for
example) holds no more than these either. With `NFS=0` nothing keeps `DAC_READ_SEARCH`, and with
`SMB=0` nothing keeps `SETUID`, `SETGID` or `NET_BIND_SERVICE`. Without `SETPCAP` the
container still runs, each program with the container's whole set, and the log says so in a
warning.

How the set was found: the share tests ran with each of the seven left out in turn, and every
one is needed by the case named above (without `SETUID` or `SETGID` smbd refuses every
connection or doesn't start; without `DAC_OVERRIDE`, `SMB_USER` fails; without
`NET_BIND_SERVICE`, smbd can't bind port 445 on the host network). NFS-Ganesha and smbd were
also checked to refuse writes (creating a file and a folder over NFS, a file over SMB) with
their reduced sets.

**SELinux** (Fedora, RHEL, in enforcing mode): the container runs under its normal label
(`container_t`) and mounts FUSE there. Only the images folder's label matters: `container_t`
may read files labelled `container_file_t` or `container_ro_file_t`, and, with the boolean
`container_read_public_content` on, `public_content_t`. Any other label (a home folder, a
Samba share's `samba_share_t`) gives `/images: Permission denied`. Either relabel the folder
(`:z` on the volume, or `chcon -R -t container_ro_file_t`), which changes what other services
on the host may read; or label it `public_content_t` and `setsebool -P
container_read_public_content on`; or turn labelling off for this container
(`--security-opt label=disable`), which leaves the folder's labels alone but runs the container
without SELinux confinement.

**Rootful or rootless.** Docker on a NAS is rootful, and everything works there. Under
rootless Podman, SMB works, but NFS does not: `open_by_handle_at(2)` needs
`CAP_DAC_READ_SEARCH` in the host's user namespace, which a rootless container doesn't have.
Run it rootful (`sudo podman ...`) for NFS, or set `NFS=0` (and leave out `DAC_READ_SEARCH`).

**Where this was checked** (0.6.4): the CI share test on GitHub's Ubuntu runners (Docker and
rootful Podman, AppArmor; x86_64 and arm64), and Fedora 44 in a VM with SELinux enforcing (Docker 29
and rootful Podman 6, `docker compose` and `podman-compose`, rootless Podman for SMB): SMB as guest
and as a user, NFS, every DSF and WAV file of the corpus against its manifest, writes refused, a
restart and a stop with files held open, the health check, and the Compose file brought up and
stopped eight times.

## Settings

All settings are environment variables.

| Variable | Default | Meaning |
|---|---|---|
| `SACDFS_SOURCE` | `/images` | where the images are inside the container (mount the host directory here, read-only) |
| `SACDFS_FORMATS` | `dsf,wav` | `--format`: `dsf`, `wav` or both |
| `SACDFS_PAUSES` | (dropped) | `--pauses`: `dropped`, or `kept` to serve each track with its pause (#112) |
| `SACDFS_PCM_RATE` | (176400) | `--pcm-rate`: `88200`, `176400` or `352800` |
| `SACDFS_PCM_CUTOFF` | (40) | `--pcm-cutoff`: `40`, `30` or `wide` |
| `SACDFS_PCM_FILTER` | (precise; fast on 32-bit x86) | `--pcm-filter`: `precise` or `fast` |
| `SACDFS_PCM_GAIN` | (0) | `--pcm-gain` in dB, -60 to +24 |
| `SACDFS_FLATTEN` | `0` | `1` for `--flatten` |
| `SACDFS_MC_ALBUM_SUFFIX` | `1` | `0` for `--no-multichannel-album-suffix`: leave the album tag of the multichannel files as the disc has it, without ` (Multichannel)` (see [the client notes](#multichannel-copies-and-music-servers)) |
| `SACDFS_TAGS` | (none) | `--tags`: the tags directory inside the container, for example `/tags` (mount a host directory there; read-only is enough unless `SACDFS_MUSICBRAINZ` is on); see the [user guide](user-guide.md#your-own-tags---tags) |
| `SACDFS_MUSICBRAINZ` | `0` | `1` for `--musicbrainz`: look up discs without track titles, album or artist on MusicBrainz in the background, and write what matches to `SACDFS_TAGS`, which must then be mounted read-write. The container needs outbound HTTPS to musicbrainz.org. Off by default; see the [user guide](user-guide.md#in-the-background---musicbrainz) for what is sent |
| `SACDFS_LOOKUP_NAME` | `0` | with `SACDFS_MUSICBRAINZ=1`: `1` for `--musicbrainz=name` (also search by album and artist) |
| `SACDFS_LOOKUP_DURATIONS` | `0` | with `SACDFS_MUSICBRAINZ=1`: `1` for `--musicbrainz=durations` (also ask by the tracks' start times) |
| `SACDFS_SIDECARS` | (`default`) | `--sidecars`: which folder art, scans and playlists are passed through next to the images, for example `default,cue` or `none` ([user guide](user-guide.md#sidecar-files-art-scans-playlists)) |
| `SACDFS_CACHE_MB` | (32, or 16 under a limit below 256 MiB) | `--cache-mb`: decoded-frame cache in MiB. The default suits a NAS; see [Memory](#memory) |
| `SACDFS_LISTING_MB` | (no bound, or 3/8 of the limit) | `--listing-mb`: memory kept for what listed images hold, in MiB; `0` for no bound. See [Under a memory limit](#under-a-memory-limit) |
| `SACDFS_START_BURST` | (3.5) | `--start-burst`: how fast players read a track they start, in times real time; `0` turns off what sacdfs does when it measures that it decodes slower than that ([Starting playback on a slow CPU](#starting-playback-on-a-slow-cpu)) |
| `SACDFS_START_BURST_SECS` | (8) | `--start-burst-secs`: seconds of audio decoded ahead when a track starts playing |
| `SACDFS_THREADS` | (one per CPU, at most one per 64 MiB of a limit) | `--threads`: DST decoder threads. On a NAS that also serves other things, fewer threads keep decoding from crowding them out |
| `SACDFS_MAX_OPEN_IMAGES` | (64) | `--max-open-images`: image files kept open between reads |
| `SACDFS_REQUEST_TIMEOUT` | (30) | `--request-timeout` in seconds: a read, lookup or listing that waits longer for the images (a stalled disk or share) fails with an I/O error, and is logged, instead of hanging the SMB or NFS client; `0` waits for good. See [Troubleshooting](troubleshooting.md) |
| `SACDFS_STOP_GRACE` | (10) | `--stop-grace` in seconds: after the stop signal sacdfs serves files still held open on the mount (by a player on the same host, say; the SMB and NFS servers are stopped first) for this long, then exits anyway. `0` waits for the last file. Keep the container's stop timeout (30 s in the compose files and the Unraid template) above this plus 10 s for the servers |
| `SACDFS_MOUNT_TIMEOUT` | `300` | seconds the container waits for sacdfs to mount (it lists every image first, so a large library on a slow disk takes longer) before it exits with an error; a whole number from 1 to 86400. Keep the health check's start period (300 s in the image, the compose file and the commands in this guide) at least as long if you raise it. See [Troubleshooting](troubleshooting.md) |
| `SACDFS_INDEX_CACHE` | `/cache` | `--index-cache` directory (keep it on a volume so it survives updates); `off` keeps none (`--index-cache off`) |
| `SACDFS_VERBOSE` | `1` | `0` warnings only, `1` (`-v`), `2` (`-vv`) |
| `SMB` | `1` | `0` to turn the SMB server off |
| `NFS` | `1` | `0` to turn the NFS server off (then `CAP_DAC_READ_SEARCH` isn't needed, and no process keeps it) |
| `SHARE_NAME` | `sacd` | the SMB share name, and the NFS export path (`/sacd`) |
| `SMB_USER` | (none: guest access) | a user name: the share then needs it and `SMB_PASSWORD`, and refuses guests. With neither this nor `SMB_GUEST=1` the entry point warns at every start |
| `SMB_GUEST` | | `1` to keep guest access on purpose: it is the same as the default and silences the warning. Ignored (with a warning) when `SMB_USER` is set |
| `SMB_PASSWORD` / `SMB_PASSWORD_FILE` | | the password, or a file holding it (for Docker or Podman secrets) |
| `SMB_NAME_MAPPING` | `sfm` | how names with characters Windows forbids are shown; see [below](#file-names-over-smb) |
| `SMB_LOG_LEVEL` | `1` | Samba's `log level`: a number from 0 to 99; anything else is ignored with a warning, and `1` is used |
| `SMB_EXTRA_GLOBAL` | | extra lines for smb.conf's `[global]` section (for example `server min protocol = SMB3`); several lines are taken, one setting per line, ending in LF, CRLF or CR. From a line that opens a section (starts with `[`) on, the value is ignored, with a warning |
| `NFS_CLIENTS` | `*` | who may mount over NFS: a comma-separated list of hosts, networks (`192.0.2.0/24`) or `*`. Unset, or with a `*` in it, the entry point warns at every start |
| `NFS_LOG_LEVEL` | `EVENT` | NFS-Ganesha's log level: `NULL`, `FATAL`, `MAJ`, `CRIT`, `WARN`, `EVENT`, `INFO`, `DEBUG`, `MID_DEBUG` (or `M_DBG`) or `FULL_DEBUG` (or `F_DBG`), in any case; anything else is ignored with a warning, and `EVENT` is used |

The shares are always read-only. **Guest access** (the default) lets anyone on the network
read the files; NFS has no passwords (`sec=sys`), so limit it with `NFS_CLIENTS` or a
firewall, or turn it off.

### Who can reach the shares

Out of the box both shares are open to every host that can reach the ports: SMB lets guests in, and NFS
exports to every client. That is unchanged in this version, but the entry point now says so in the
log at every start (one line each, on the first run of the entry point only):

- `SMB: neither SMB_USER nor SMB_GUEST=1 is set ...`: set `SMB_USER` and `SMB_PASSWORD` (or
  `SMB_PASSWORD_FILE`) to require a login, or `SMB_GUEST=1` to say that guest access is meant. `SMB_GUEST=1`
  changes nothing else; it only ends the warning.
- `NFS: NFS_CLIENTS is not set ...`, `NFS: NFS_CLIENTS contains * ...` and the same for `0.0.0.0/0` and `::/0`, which are every address too: list the hosts or networks that
  need the export (`NFS_CLIENTS=192.0.2.0/24`).

A later version will not start SMB with neither `SMB_USER` nor `SMB_GUEST=1`, and will not start NFS without
`NFS_CLIENTS`; `SMB_GUEST=1` and `NFS_CLIENTS=*` will stay available as explicit choices. Adding the
two lines you want now (`SMB_GUEST=1` and `NFS_CLIENTS=*` keep today's behaviour) makes that change a
non-event. Publishing the ports on one address only (`-p 192.0.2.10:445:445`) or a firewall limits who can
reach them as well. `deploy/test-exposure-warnings.sh` tests the warnings. Every NFS client is mapped to the `nobody` user (`all_squash`),
which is all a read-only share needs.

### Memory

The sizing figures in this section were measured on 0.4.1; later versions use the same or less
(measurements: [record](notes/deployment-measurements.md)).

The default cache of 32 MiB (`SACDFS_CACHE_MB`, `--cache-mb`) suits a NAS, and is 16 MiB under a memory limit below 256 MiB ([Under a memory limit](#under-a-memory-limit)). The cache holds
decoded frames so that a client re-reading the same part of a file does not decode it again;
players read ahead, so a small cache costs little. 32 MiB is the smallest size that reads,
seeks and scans within 5 % of a 256 MiB cache ([performance](notes/performance-measurements.md#cache-size-150));
at 16, several fast readers of one image are about 10 % slower, and below that WAV straight
reads slow down several times.

Peak resident memory of sacdfs with the bench images (five discs, 186 files):

| `SACDFS_CACHE_MB` | import replay (Roon's reads: 768 KiB at the start, 36 KiB at the middle, 33 KiB at the end of each file) | Plex-like scan (the first and last 128 KiB of every file) |
|---|---|---|
| `8` | 21 MiB | 23 MiB |
| `32` (default) | 45 MiB | 46 MiB |
| `256` | 108 MiB | 66 MiB |
| `256` with 0.3.0 | 134 MiB | 103 MiB |

A scan that reads only the ends of files stays under 50 MiB on a small library. A scan that reads
whole files, which a media server does when it re-analyses or upgrades its library, holds more:
more readers at once hold more frames, and WAV holds more than DSF. Real servers on a NAS showed
160 MB for a Plex upgrade scan that read 18.25 GiB over 801 opened files, 85 MB for a Roon import
after an upgrade and 72 MB after 2.4 days of Roon running. With the default cache, one scanning
server peaks near 100 MiB on a library of about 400 images, four scanners at once add about 30 MiB
(so about 130 MiB), and every image beyond about 400 adds about 53 KiB (see
[Small NAS: sizing](#small-nas-sizing)). Reading whole files holds 6 to 10 MiB more since 0.4.1
(longer read-ahead); the planning figure still holds. The process keeps 70 threads after a listing on
a 32-thread host and 23 to 27 on 2 to 4 CPUs.

The cache's memory is its limit (its frames live in their own memory mappings, which never pass
`SACDFS_CACHE_MB`), and the rest of sacdfs takes about 13 MiB here, a little more for each
image listed (its TOC, text and track lists) and for each frame decoded at once. After 60 s
without reads sacdfs gives the cache and its decoders back: about 11 MiB idle on a small
library like the bench discs (see
[design](design.md#memory-the-default-cache-and-the-fixed-overhead-150)). With no memory limit,
what the listing holds is not given back, so the idle size grows with the library: 39 MiB at 10
minutes idle on a 395-image library (0.4.1). Limiting open images
(`SACDFS_MAX_OPEN_IMAGES`) makes no measurable difference: an open image costs about 30 KB.

### Under a memory limit

sacdfs reads the limit of its cgroup at startup: a container's `--memory`, or a systemd unit's
`MemoryMax=` or `MemoryHigh=`. It sets four things from it, and the container a fifth. With no
limit, none of this applies.

| What | With a limit |
|---|---|
| Cache of frames (`--cache-mb`) | 16 MiB below 256 MiB, else 32 |
| Decoder threads (`--threads`) | one per CPU, at most one per 64 MiB of the limit, and at least 2 |
| Memory for what listed images hold (`--listing-mb`) | 3/8 of the limit, at least 8 MiB |
| Memory watch | see below |
| NFS-Ganesha's cache of entries, in the container | what an eighth of the limit holds at about 2 KiB each: 16,384 entries at 256 MiB, against its default of 100,000. From about 1.5 GiB, its default |

An option you set yourself always wins. *Why 32 MiB from 256 MiB up (#271):* through the Linux
kernel SMB client, 16 MiB made whole-file WAV copies 12 to 31 % slower than 32 at limits of 256
and 512 MiB, and a player beside four copies on 2 slow cores stalled longer
([performance](notes/performance-measurements.md#one-reader-over-smb-by-release-and-the-cache-under-a-memory-limit-271-2026-11-14)).
The larger cache takes about 16 MiB more, which the memory watch below gives back above 85 % of
the limit. Below 256 MiB, 16 MiB was kept; it wasn't measured there.

**Listings.** A listed image holds its TOC and text, and for each of its files a header, tag and
node: about 56 KiB per image with DSF and WAV shown. Past the budget, the images not used lately
are dropped. sacdfs keeps only their names, about 3.5 KiB per image, and reads the TOC again the
next time anything of the image is asked for. A client sees the same names, inode numbers, sizes
and times, and the same bytes. An image with a file open stays. So a smaller budget makes going
back over the library slower; it doesn't change what's served. See the
[design](design.md#memory-a-budget-for-listings) for why.

**At startup**, if the whole library listed in memory wouldn't fit, sacdfs says so in the log,
with the size that would fit:

```text
memory limit 256 MiB: listing all 5000 images in memory would take about 317 MiB, so 96 MiB of listings are kept and images not used lately are read again when next used; going through the whole library again will be slower; to avoid that, raise the limit to about 396 MiB
```

**The memory watch.** sacdfs reads the cgroup's anonymous and shared memory once a second, and
four times a second above half the limit. That read wakes no disk. It counts everything in the
limit, including Samba and NFS, and acts on what it finds:

| In use | What sacdfs does |
|---|---|
| over 75% | keeps listings to a quarter of their budget, until use falls below 75% |
| over 85% | also gives up the cache of frames and the decoders not in use; a reader decodes again |
| over 93% | also refuses new listings and opens with `ENOMEM`, logged as a warning at most once a minute. Files already open go on being read, and what is already listed stays listed |

A client that gets `ENOMEM` can try again; it isn't told that anything is missing, and the error
isn't remembered once memory is back. This is the last step before an out-of-memory kill, which
would end the service for every client.

**The memory watch has a limit.** It frees only what sacdfs holds. Something else in the same limit
that goes on taking whatever is freed can still get something killed: a test process that kept
refilling the limit to 94% was killed first, and in one run of two the servers were too, and the
container stopped.

**What was measured** (sacdfs under a memory limit with its client in the same limit, listing and stating
every file while a paced reader played a 6-channel WAV; synthetic libraries of links to real discs, single
runs on busy machines, so the times show scale only; the tables and the rest are in
[the record](notes/deployment-measurements.md#memory-under-a-limit)):

| Limit | Images | 0.4.0 | 0.4.1-rc.2 | 0.4.1-rc.3 | With the budget |
|---:|---:|---|---|---|---|
| 256 MiB | 1,600 | 128 MiB | 125 MiB | 110 MiB | 93 MiB |
| 256 MiB | 5,000 | killed after about 91,000 of 123,974 files | killed after about 90,000 | killed | 119 MiB |
| 256 MiB | 20,000 | killed after about 83,000 of 495,874 files | killed after about 80,000 | killed after about 84,000 | 171 MiB |
| 512 MiB | 5,000 | 310 MiB | 314 MiB | 316 MiB | 203 MiB |

- **In the container at 256 MiB, default settings,** with a client in user space over SMB: 5,000 images
  (123,974 files) listed with no errors at a peak of 146 MiB for the whole limit, and 20,000 images
  (495,874 files) at 195 MiB, the player's worst read 141 and 56 ms. With real kernel SMB and NFS clients
  listing the library at once, 20,000 images: nothing killed, a peak of 193 MiB (sacdfs 135, NFS-Ganesha
  51, Samba 13).
- **Lower limits.** With 5,000 images, listing worked at 128 and 96 MiB. At 64 MiB, of three runs one
  worked, one stopped short with `ENOMEM`, and one was killed, as the startup warning says can happen.
- **A refused request.** `ENOMEM` reaches a local client as is. Samba and NFS-Ganesha pass it on as a
  server error, and the Linux clients report `Remote I/O error` (`EREMOTEIO`), at once and with no retry.
  A file already open goes on being read, and everything works again once memory is back.
- **Many fast readers on real clients: a known limit.** At 256 MiB, 4 unpaced readers of 6-channel WAVs
  peaked at 120 MiB and 8 at 166 MiB, with no errors. With 16, the kernel killed Samba's process for the
  client in every round, because Samba held over 100 MiB of reads, which sacdfs can't free. Readers got
  errors and the container stayed up. For that many fast readers, raise the limit.
- **`--tags` with cover images.** With 400 KiB covers in every disc's tags, a listing at 5,000 images
  and 256 MiB took about 68 s a pass against about 3 s without tags, at a peak of 218 MiB, because dropped
  images read their covers again and copy them into each file's tag.
- **After a kill** (`--restart=always`, 5,000 images, 256 MiB) sacdfs served again about 2 s later, with no
  restart loop. Over a library past its budget a second pass reads TOCs again: 3.0 s against 2.8 s at
  5,000 images and 512 MiB; on a slow disk with nothing cached it could take as long as the first pass
  (not measured).

### Small NAS: sizing

What a small NAS needs for the container, measured on 0.4.1 (single runs; the container runs of the
listing budget are in [Under a memory limit](#under-a-memory-limit), and CPU limits weren't re-run for
it). The container was limited to 2 or 4 CPUs of Gracemont E-cores (about 2.7 GHz under load) and to the
memory below; SMB was over loopback, and the library was on network-attached disks. The figures are
container limits, not whole-box RAM: a NAS's own services need their share, and whole-box sizes were
not tested.

| | CPUs | Limit for sacdfs plus Samba | Library |
|---|---|---|---|
| Minimum | 2 E-cores (rig A below) | 256 MiB | up to about 1,800 images in memory; larger libraries work, and read TOCs again ([Under a memory limit](#under-a-memory-limit)) |
| Recommended | 4 cores | 512 MiB | up to about 3,600 images in memory, and larger libraries the same way |

Add about 40 MiB if NFS is on (`NFS=1`, the default); under a limit, NFS-Ganesha peaked at 51 MiB with a client going through 20,000 images. To set such a limit,
for example `podman run --cpus 2 --memory 256m ...` (or `docker run`, with the same options).

**Sizing rule, with no bound on listings.** 100 MiB (the peak while scanning, up to about 400 images, with the default
cache of 32), plus 53 KiB for every image beyond those, plus 30 MiB if four scanners run at once.
The rule is an upper estimate: it came out 10 to 35 MiB above the measured sizes at 2,000, 3,500
and 5,000 images. `SACDFS_FORMATS=dsf` cuts the memory of the listing by about a third (89 to 61
MiB at 1,600 images).

**Where a limit breaks.**
- Through 0.4.1, at 256 MiB with the default cache: 2,000 images worked (151 MiB), 3,500 worked
  near the limit (231 MiB), and 5,000 were killed for lack of memory during the listing. An
  out-of-memory kill takes down the whole service (sacdfs, Samba and NFS), and the runtime restarts
  the container. From 0.5.0 listings are kept to a budget: see
  [Under a memory limit](#under-a-memory-limit).
- Floors, with 395 images on 2 E-cores: 128 MiB survived every scan (118 MiB at cache 32, 90 at
  cache 8). 96 MiB played, but a whole-file scan killed it. 64 MiB was killed during playback.
  Do not size a container to these floors.

**Playback.** One player reading as fast as it can, default cache, no other load, in times real time
(the page cache does not change it). Two machines, both on E-cores, differ by a constant factor: A is a
mobile Intel Core i9's E-cores, with the container on the same host; B is a 15 W Intel Core i5's E-cores
in a NAS, with a client on another host over wired SMB. Neither is an N100. On 2 E-cores and 256 MiB,
stereo and 6-channel DST, DSF and WAV, one or two players and no other load had no late reads with a
0.25 s buffer.

| 6-channel | 2 cores, 256 MiB, A | 4 cores, 512 MiB, A | 4 cores, 512 MiB, B | 2 cores, 256 MiB, B |
|---|---|---|---|---|
| DSF | 11.8 | 22.0 | 17.1 | 9.1 |
| WAV | 9.7 | 18.3 | 14.1 | 7.5 |

**Whole-file scans beside a player.** Through 0.4.1, a client that read whole files (a library import
that copies or fingerprints them) starved a 6-channel WAV player on 2 and on 4 cores: with 4 scanners
the player ran at 0.28 to 0.43 times real time at the default cache. Since 0.5.0 sacdfs lets the player
go first: a 6-channel WAV player beside 1 or 4 whole-file scanners holds real time (1.00 times, at most
0.75 s behind on a NAS with a Core i5-1235U, over SMB and NFS; one run of seven with four scanners on 2
cores fell to 0.88 times), and a scan alone runs as fast. A player that buffers ahead (8, 32 or 64 MiB
read at once, then in real time) counts as a scanner until its pace settles and is not hurt. Roon, Plex
and other real players doing the same were not tested. The scan runs are in
[the record](notes/deployment-measurements.md#small-nas-sizing-the-rigs-and-the-whole-file-scan-runs).

**Idle.** sacdfs used 0.007 % of a CPU and woke 1.5 times a second; 5 minutes of `strace` showed no
image reads and no metadata calls, so sacdfs itself does not keep a disk awake. Not tested: a connected
client that polls listings, and `--tags`. The cache and decoder memory is given back after 60 to 75 s of
idle; the memory of the listing is not, beyond its budget under a limit (39 MiB idle at 10 minutes on a
395-image library).

**Mount time.** On an emulated single disk (one request at a time, 15 ms per seek, 120 MB/s) with
nothing cached, mounting a library of 122,676 files took 194 s. That is a model, not a real disk, but
it is longer than the 60 s the container used to wait, so the container now waits for
`SACDFS_MOUNT_TIMEOUT` seconds (default 300).

### Starting playback on a slow CPU

On a CPU that decodes 6-channel DST only about twice as fast as it plays (a 32-bit Atom NAS), playback
holds once it runs, but starting a track from stopped can glitch for a few seconds: the player asks for
its first seconds as fast as it can, to fill its buffer. sacdfs decodes the start of a track ahead:
once a player that began at the start of a file reads on past its first 1 MiB, the next frames, up to 8 s
of audio (`--start-burst-secs`), are decoded in slices on all decoder threads. Where it measures that it
decodes slower than `--start-burst` (3.5 times real time), the run goes to the end at once. A library
scan or a tagger, which reads a file's head and leaves, starts none.

- **What it did:** on two E-cores limited to 0.45 of a CPU (6-channel DST at about 2 times real time, as
  the Atom does), the seconds of playback stalled in the first 25 s fell from 5.6 to 14.9 s to 0.2 to
  0.9 s for DSF, and from 7.4 to 8.6 s to 0.1 to 0.3 s at 0.54 of a CPU; WAV from 14.3 to 16.1 s to 3.6
  to 9.5 s.
- **`--threads`** sets how many frames decode at once: on a 2-core Atom with Hyper-Threading, 4 is right.
  It does not start while another reader is playing, so a second player starting beside a first is not
  helped.
- **`--cache-mb`:** the decode-ahead stays within a quarter of the cache. At the default 32 MiB that is
  about 4 s of 6-channel DSF and the full 8 s of stereo; `--cache-mb 64` or 128 gives 6-channel files
  all 8 s. With a cache under about 7 MiB (6 channels, 4 threads) it is off.
- **6-channel WAV on such a CPU** is made at only 1.05 to 1.4 times real time, so its start still
  stalls: a CPU that decodes slower than a player asks can only serve it at its own speed. Serve `dsf`
  there (6-channel DSF decodes at 1.7 to 1.9 times), or set `--pcm-rate 88200` (21 s of audio in 13.3 s
  against 15.1 s), and see [Players that scan the library](#players-that-scan-the-library-mpd-moode-volumio-jellyfin-plex).
- **Keeping the heads:** the idle release keeps the most recently read file heads (up to half the cache
  and at most 32 MiB), because a player re-reads the album's heads at each track start; memory pressure
  still drops them. The first start after a mount decodes the heads once.

Neither a real player nor an Atom was measured; the replays used traces from one. The measurements are
in [the record](notes/slow-cpu-playback.md).

## Running it

### Docker or Podman

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
docker run -d --name sacdfs --restart unless-stopped \
  --device /dev/fuse --cap-drop ALL \
  --cap-add SYS_ADMIN --cap-add DAC_OVERRIDE --cap-add DAC_READ_SEARCH \
  --cap-add SETUID --cap-add SETGID --cap-add NET_BIND_SERVICE --cap-add SETPCAP \
  --security-opt no-new-privileges:true --security-opt apparmor=unconfined \
  -p 445:445 -p 2049:2049 \
  -v /path/to/images:/images:ro \
  -v sacdfs-cache:/cache \
  sacdfs
```

The options are explained under [Privileges](#privileges). On an SELinux host, add `:z` to the
images volume only if the directory may be relabelled (`-v /path/to/images:/images:ro,z`); don't
relabel a directory that other services or a network share use. The other choices are under
[Privileges](#privileges), SELinux.

For a health check under Podman, add `--health-cmd /usr/local/bin/healthcheck.sh
--health-interval 30s --health-timeout 10s --health-start-period 300s --health-retries 3`
(Docker reads it from the image); see the [Docker and Podman guide](install/docker-podman.md).

If the host already serves SMB or NFS itself, ports 445 and 2049 are taken. Either give the
container its own IP address (a `macvlan` network, or publish on an extra address of the
host: `-p 192.0.2.20:445:445 -p 192.0.2.20:2049:2049`, with the host's own services bound to
its main address), or publish other ports (`-p 10445:445 -p 12049:2049`). Linux and macOS
clients can use other ports. Windows 11 build 26200 also mounted a share on another port with `net use` and `/TCPPORT:` (see the [client notes](clients.md#windows-explorer-powershell-and-robocopy); other Windows builds were not tried).

### Compose

`deploy/compose.yaml` builds and runs the image with the settings above:

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
SACD_IMAGES=/path/to/images docker compose -f deploy/compose.yaml up -d --build
docker compose -f deploy/compose.yaml logs -f
```

Edit its `environment:` section for the settings. It works with `podman compose` too
(rootful, for NFS).

For a NAS (Synology, QNAP, UGREEN, TerraMaster, ASUSTOR, Unraid, OpenMediaVault, and any host
that already serves SMB or NFS), `deploy/nas-compose.yaml` runs the published image, with ports
10445 and 12049 and the health check. Its one line to edit is the path of your images; see
[Docker and Podman, Compose](install/docker-podman.md#compose) for where it was checked.

### TrueNAS SCALE

sacdfs is in the community train of the TrueNAS apps catalog: install it from Apps, Discover
Apps ([guide](install/truenas-scale.md#install-from-the-apps-screen)). The steps below are the
custom-app route, for settings the catalog form doesn't have.

These steps follow TrueNAS SCALE 24.10 ("Electric Eel") and later, whose apps run on Docker. They were
tested on TrueNAS SCALE 25.10 with the published 0.1.0 image, installed through the API call behind
"Install via YAML" with the YAML below and other ports (step 2): both shares served a 154-image
library, and the app turned healthy within a minute. The names of screens and fields may differ
between releases.

1. **The image.** Use the published one, `ghcr.io/dsd-toolbox/sacdfs:<version>`. TrueNAS
   cannot build images: for a build of your own, build it elsewhere (above) and push it to
   a registry the NAS can reach, or load it from a file in a shell on the NAS
   (`docker load`).
2. **Ports.** TrueNAS's own SMB and NFS services hold ports 445 and 2049 on all its
   addresses while they run, so an app can't publish those ports as well. There are three
   ways around it:
   - **Other ports** (the simplest; changes nothing else on the NAS): publish, for example,
     `"10445:445"` and `"12049:2049"` in `ports`. Linux clients then mount with `port=12049`
     (NFS) or `port=10445` (SMB), and macOS with `port=` for NFS or `smb://nas:10445/sacd` for
     SMB ([below](#on-other-ports)). Windows 11 build 26200 mounted one on another port with
     `net use ... /TCPPORT:` (tested on 0.4.1-rc.1, [client notes](clients.md#windows-explorer-powershell-and-robocopy));
     if your Windows build refuses, use one of the other two ways.
   - **An address of its own:** add an alias IP address to the network interface (Network,
     Interfaces), and bind TrueNAS's SMB and NFS services to the main address only (in each
     service's settings, "Bind IP Addresses"). Then publish sacdfs's ports on the alias, as in
     the YAML below. This changes the NAS's network and service settings.
   - **If you don't use TrueNAS's own SMB and NFS services:** leave them stopped and publish
     `"445:445"` and `"2049:2049"`.
   - **For apps on the same NAS only** (Roon, for example; see
     [below](#roon-on-the-same-nas)): give the app's container a fixed address on a Docker
     network of its own. Another app on the NAS reaches sacdfs there on port 445 itself, and
     nothing clashes with TrueNAS's services. LAN clients can't reach that address; for them,
     use one of the ways above.
3. **Install it with YAML.** Apps, Discover Apps, Custom App, then "Install via YAML" (the
   form-based custom app may not offer every setting below). Paste a Compose file like
   this, with your dataset path and, if you use an alias address, the address in `ports`:

   ```yaml
   services:
     sacdfs:
       # facts:release repo=dsd-toolbox/sacdfs fmt='image: ghcr.io/dsd-toolbox/sacdfs:{version}'
       image: ghcr.io/dsd-toolbox/sacdfs:0.10.0
       # /facts
       restart: unless-stopped
       devices:
         - /dev/fuse
       cap_drop:
         - ALL
       cap_add:                     # why each one: see Privileges, above
         - SYS_ADMIN
         - DAC_OVERRIDE
         - DAC_READ_SEARCH
         - SETUID
         - SETGID
         - NET_BIND_SERVICE
         - SETPCAP
       security_opt:
         - no-new-privileges:true
         - apparmor=unconfined
       ports:                       # with an alias address; or "10445:445", "12049:2049"
         - "192.0.2.20:445:445"
         - "192.0.2.20:2049:2049"
       volumes:
         - /mnt/pool/music/sacd:/images:ro
         - /mnt/pool/apps/sacdfs/cache:/cache
       environment:
         SACDFS_FORMATS: dsf,wav
         SACDFS_FLATTEN: "1"
         SMB_USER: music
         SMB_PASSWORD: change-me
         NFS_CLIENTS: 192.0.2.0/24
       healthcheck:
         test: ["CMD", "/usr/local/bin/healthcheck.sh"]
         interval: 30s
         timeout: 10s
         start_period: 300s
   ```

   - The images' dataset is mounted read-only (`:ro`); sacdfs never writes to it.
   - The cache directory is a dataset or directory of its own (create it first); it holds
     the seek index, a few MB for a large library.
   - `SACDFS_CACHE_MB` is left out: the default, 32 MiB (16 under a memory limit below 256 MiB, [Under a memory limit](#under-a-memory-limit)), keeps a scan that reads only the ends of files under 50 MiB of memory on a small library (the bench discs), and whole-file reads up to about 100 MiB at about 400 images; more images take more ([Memory](#memory), [Small NAS: sizing](#small-nas-sizing)).
   - `SACDFS_THREADS` limits how many cores sacdfs may use for decoding while a client
     reads, if the NAS has other work to do.
4. **Check it.** The app's logs show sacdfs's image count, then `mounted`, then Samba and
   NFS-Ganesha starting (`NFS SERVER INITIALIZED`). The app turns healthy within a minute.
   NFS-Ganesha also logs a few `CRIT` lines about D-Bus, `Cannot register NFS V4 on UDP` and
   a warning about `PR_SET_IO_FLUSHER`. They are harmless: the container has no D-Bus (it is
   used only for Ganesha's admin interface), NFS 4 runs over TCP, and the flusher setting
   matters only to a server that is written to.
   - `NFS_CLIENTS` with the clients' own addresses works with published ports: Docker keeps
     the client's address.
   - A restart (stop, start) takes about 5 s, and the shares answer within about 7 s.

The same YAML, without the TrueNAS paths, works on other NAS systems that run Docker
(Unraid, Synology Container Manager, OpenMediaVault), as far as they allow `/dev/fuse` and
the capabilities.

### Roon on the same NAS

The steps are in the [Roon guide](install/roon.md). What to know when Roon runs as an app on the same
NAS as sacdfs (tested with Roon Server's official image as a TrueNAS app with host networking):

- **Why a container-network address:** Roon's "Add network share" has no port field, so it needs SMB on
  port 445, which TrueNAS's own SMB service already holds. Give sacdfs a fixed address on a Docker
  network of its own (a `networks:` entry with an `ipv4_address` on a subnet nothing else on the NAS
  uses); Roon, on the host network, reaches it there on 445 (the example address is in the guide).
- **Roon's container needs the right to mount SMB.** Roon on Linux mounts a network share with the
  kernel's CIFS client inside its own container. Without the right it fails with `could not mount ...;
  tried SMB versions 3, 2.1, 2.0, 1.0` and `Unable to apply new capability set`. Add
  `cap_add: [SYS_ADMIN, DAC_READ_SEARCH]` and `security_opt: [apparmor=unconfined]` to the **Roon** app;
  Roon then logs `[roon/cifs] Connected`. This gives Roon's container the same rights as sacdfs's: a
  trade-off, and Roon's own way of reading network shares.
- **Show DSF only** (`SACDFS_FORMATS: dsf`). With both formats, every track appears twice in Roon, which
  plays DSD natively and converts it to PCM where an endpoint needs that.
- **Discs you have also extracted.** If the same disc is also in your library as extracted files, Roon
  merges the two into one album and plays whichever copy it makes primary, hiding the other. In a test it
  chose sacdfs's copy for some albums and the library's for others. Removing the extracts (the space
  sacdfs saves) removes the ambiguity.
- **Folder art** works: `folder.jpg`, `cover.jpg` and the other sidecar files next to the images are on
  the share, byte for byte, so Roon shows your own art instead of its online art. With
  `SACDFS_FLATTEN: "1"` the art of a disc's folders sits next to its `Stereo` and `Multichannel` folders.
  `SACDFS_SIDECARS` changes which files pass. The cover images are also inside each `Stereo` and
  `Multichannel` folder, so servers that look only beside the audio find them; a cover that is not named
  `cover.*` is also shown as `cover.jpg` (or `.png`, `.webp`) there, which MPD needs. Images, covers and
  playlists added to or removed from the share later show up within a few seconds, with no restart.
- **Playlists** work: an `.m3u` or `.m3u8` file next to the images is on the share, so Roon, which imports
  playlist entries only from inside the same storage location, imports it. Write its entries as relative
  paths inside the share, as sacdfs names its files (`Album/Stereo/01 - Title.dsf` with `--flatten`, for a
  playlist in the artist's folder); sacdfs never rewrites them.
- **Roon's background audio analysis** reads every track in full, so sacdfs decodes each one as Roon adds
  it. On a NAS-class CPU, multichannel DST areas decode at about 40 times real time. Expect a burst of CPU
  load after adding a large library, or set the analysis speed lower in Roon's settings.

### Players on the same host (no SMB hop)

A player that runs on the same host as sacdfs's container (Jellyfin, Navidrome, Lyrion, MPD as
containers, or as TrueNAS apps) can read sacdfs's mount directly, with no SMB or NFS in between
([#186](https://github.com/dsd-toolbox/sacdfs/issues/186)). The mount is shared through a directory on
the host:

```text
 host directory /mnt/pool/apps/sacdfs-mnt
   sacdfs container:  bound over /srv, rshared   -> sacdfs mounts /srv/sacd, which appears on the host
   player container:  bound at /music, ro,rslave -> the player reads /music/sacd
```

- **sacdfs's container** binds an empty host directory over `/srv` with `rshared` propagation.
  sacdfs mounts at `/srv/sacd` as always, and the mount appears in the host directory as `sacd`.
  From 0.5.0 the container makes `sacd` there itself. With 0.4.1 and earlier images, make it first
  (`mkdir /mnt/pool/apps/sacdfs-mnt/sacd`), or the container stops with an error.
- **The player** binds the **same directory** (the parent of `sacd`), read-only, with `rslave`
  propagation, and its library is `/music/sacd`. Each new mount of sacdfs (after a restart, an
  update, a crash) then shows up in the player by itself.
- **Don't bind `sacd` itself, nor the directory without `rslave`.** Either way the player keeps the
  mount it saw when it started. When sacdfs restarts, that mount is dead in the player
  (`Transport endpoint is not connected`, or files not found) until the player is restarted. It also
  holds the old sacdfs up: its stop then waits for the runtime's stop timeout (10 s), so every
  restart of sacdfs takes that long. Tested with a container on TrueNAS bound like a catalog app's
  host path (Docker's default propagation) and on Podman.
- **SMB and NFS still work** from the same container, for other clients; turn them off with
  `SMB=0` and `NFS=0` if only same-host players read it.
- **The NAS's own SMB share** of the host directory serves the mount on port 445 (TrueNAS:
  [truenas-scale.md](install/truenas-scale.md#share-through-truenass-own-smb-port-445)). While sacdfs is not
  mounted, the entry point leaves the mount point `sacd` with mode 000, so a share or player that
  starts first (a NAS's SMB at boot) gets an access error there, not an empty folder that a player
  could take for an empty library (#522).
- **Permissions.** The container's sacdfs runs with `--allow-other`, and every file is
  `r--r--r--` and every folder `r-xr-xr-x`, so a player running as any user can read them: tested
  as root, uid 1000 and TrueNAS's apps user (568).
- **Rootful only.** Under rootless Podman the mount reached neither the host nor another rootless
  container of the same user, so this needs rootful Docker or Podman (`sudo podman`), as on a NAS.
- **The host directory must be on a mount with shared propagation.** Check it with
  `findmnt -o TARGET,PROPAGATION -T DIR` (`shared`), or, where there is no `findmnt`, with
  `grep " DIR " /proc/self/mountinfo` (`shared:N` among the optional fields). Without it, sacdfs's
  mount reaches neither the host nor the player. systemd makes the root mount shared, so most Linux
  hosts have it; NAS systems differ:

  | System | Shared? | How it was checked |
  |---|---|---|
  | TrueNAS SCALE 25.10 | yes (a dataset under `/mnt`) | this recipe, on the NAS |
  | Fedora 45 | yes (`/home`) | this recipe, rootful Podman |
  | TerraMaster TOS 7.0 | yes (`/` and the volume) | mount table read in a VM |
  | Synology DSM 7.4 | **no** (`/` and `/volume1` private) | mount table read in a VM |
  | ASUSTOR ADM 5.1 | **no** (`/` and `/volume1` private) | mount table read, and the workaround below run, in a VM |
  | QNAP QTS and QuTScloud, UGREEN UGOS, Unraid, OpenMediaVault | not checked | |

  **Workaround where it isn't shared:** make the host directory a shared mount of its own, as root,
  before the containers start, and again after every boot (it doesn't persist; how to run it at boot
  differs per NAS and is untested):

  <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
  ```sh
  # the host directory that sacdfs's /srv and the player bind, for example /volume1/sacdfs-mnt
  mount --bind /volume1/sacdfs-mnt /volume1/sacdfs-mnt
  mount --make-rshared /volume1/sacdfs-mnt
  ```

  Run on ASUSTOR ADM 5.1.4 in a VM with plain mount namespaces (no Docker there): without it, neither
  the host directory nor the player ever showed the mount; with it, both showed the tree from 2 s after
  sacdfs started and across a stop and start, and a DSF file read through the player had the same SHA-256
  as through the host directory. Not run: Docker or Podman on such a host, and the workaround at boot
  ([record](notes/deployment-measurements.md#the-workaround-where-propagation-is-not-shared)).

With Docker or Podman (on SELinux hosts add `--security-opt label=disable` to both). These options
were run with `sudo podman run` on Fedora 45, with Jellyfin as the player; Docker was run through the
Compose file below, on TrueNAS:

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
mkdir -p /srv/sacdfs-mnt
docker run -d --name sacdfs --restart unless-stopped \
  --device /dev/fuse --cap-drop ALL \
  --cap-add SYS_ADMIN --cap-add DAC_OVERRIDE --cap-add DAC_READ_SEARCH \
  --cap-add SETUID --cap-add SETGID --cap-add NET_BIND_SERVICE --cap-add SETPCAP \
  --security-opt no-new-privileges:true --security-opt apparmor=unconfined \
  -e SACDFS_FORMATS=dsf -e SACDFS_FLATTEN=1 \
  -v /path/to/images:/images:ro -v sacdfs-cache:/cache \
  -v /srv/sacdfs-mnt:/srv:rshared \
  sacdfs
docker run -d --name jellyfin ... -v /srv/sacdfs-mnt:/music:ro,rslave jellyfin/jellyfin
# library folder in the player: /music/sacd
```

**Start sacdfs before the player.** A player started first sees an empty `sacd` folder (or none,
before sacdfs's first start), and some players act on that (below). In one Compose file, make the
player wait for sacdfs's health check:

```yaml
services:
  sacdfs:
    # facts:release repo=dsd-toolbox/sacdfs fmt='image: ghcr.io/dsd-toolbox/sacdfs:{version}'
    image: ghcr.io/dsd-toolbox/sacdfs:0.10.0
    # /facts
    # needed with 0.4.1 and earlier images only (0.5.0 makes /srv/sacd itself); or make sacd in the host directory first
    entrypoint: ["bash", "-c", "mkdir -p /srv/sacd 2>/dev/null; exec /usr/local/bin/entrypoint.sh"]
    restart: unless-stopped
    devices:
      - /dev/fuse
    cap_drop: [ALL]
    cap_add: [SYS_ADMIN, DAC_OVERRIDE, DAC_READ_SEARCH, SETUID, SETGID, NET_BIND_SERVICE, SETPCAP]
    security_opt:
      - no-new-privileges:true
      - apparmor=unconfined
    volumes:
      - /mnt/pool/music:/images:ro
      - sacdfs-cache:/cache
      - /mnt/pool/apps/sacdfs-mnt:/srv:rshared
    environment:
      SACDFS_FORMATS: dsf
      SACDFS_FLATTEN: "1"
    healthcheck:
      test: ["CMD", "/usr/local/bin/healthcheck.sh"]
      interval: 30s
      timeout: 10s
      start_period: 300s
      # start_interval: 2s   # Docker 25 / Compose 2.20 or later only: see below
  navidrome:
    image: deluan/navidrome:latest
    restart: unless-stopped
    depends_on:
      sacdfs:
        condition: service_healthy
    ports:
      - "4533:4533"
    volumes:
      - /mnt/pool/apps/sacdfs-mnt:/music:ro,rslave
      - nd-data:/data
    environment:
      ND_MUSICFOLDER: /music/sacd
      ND_DATAFOLDER: /data
      ND_SCANSCHEDULE: "0"         # no periodic scans: see below
volumes:
  sacdfs-cache:
  nd-data:
```

Without `start_interval`, the player waits for sacdfs's first regular health check, up to 30 s (the
interval) after the mount. With Docker Engine 25 or later and a Compose that accepts it, uncomment
`start_interval`: the check then runs every 2 s while sacdfs starts, so the player starts a few seconds
after the mount. It is commented out because an older Compose refuses the whole file (Compose 2.17.3 and
2.19.1 stop with "services.sacdfs.healthcheck Additional property start_interval is not allowed"; 2.29.1
accepts it), and NAS systems often lag behind Docker's releases. With the line commented out,
`docker compose config` accepts the file on all three, and on `docker-compose` 1.27.4 and 1.29.2. The file
was installed on TrueNAS SCALE 25.10.7 as one custom app with a small test library (8 images, 230 DSF
files) and the 0.4.1 image: sacdfs mounted, Navidrome was ready 4 s later and its first scan found all
230 files, and again after the app was stopped and started. On TrueNAS, changing sacdfs's image in that
app recreated both containers.

**Two separate TrueNAS apps** work the same way (tested: a sacdfs app and a player app binding the
same dataset), but TrueNAS doesn't order separate apps at boot. TrueNAS's catalog apps (Plex,
Jellyfin, Navidrome from Discover Apps) have no propagation setting for host paths (read from their
catalog schemas on 25.10.7), so they bind as Docker's default does: they need a restart after each
restart of sacdfs, as above. Install the player as a custom app with `ro,rslave` instead. Put the
host directory in a dataset of its own (for example `pool/apps/sacdfs-mnt`), not one that TrueNAS
shares. Roon and Plex were not tested this way.

**When sacdfs restarts.** What a player bound with `ro,rslave` saw, on TrueNAS SCALE 25.10.7
(Docker, the 0.4.1 image, and 0.4.0 for the downgrade) and on Fedora 45 (rootful Podman 6.1, this
release's entry point):

| What happened to sacdfs | What the player saw | Without the tree | Player restart |
|---|---|---|---|
| Restart, recreate, or a new image (`podman restart`; TrueNAS redeploy, image change 0.4.1 to 0.4.0 and back) | an empty `sacd` folder, then the tree | 0.3 s (Podman); 2.2 to 2.5 s (TrueNAS) | not needed |
| Stopped, then started (TrueNAS app stop and start) | an empty folder while stopped | while stopped (7 s) | not needed |
| Killed (`SIGKILL` to sacdfs; the restart policy started the container again) | `Transport endpoint is not connected`, then the tree; sacdfs detached the dead mount at start | 0.4 to 2 s (Podman, 3 rounds); 2.7 s (TrueNAS) | not needed |
| Restart while a file is open (a stream playing) | the open file reads on until the runtime's stop timeout (10 s) kills sacdfs, then fails with an I/O error; the folder is empty meanwhile | 10.3 s (Podman); 12.2 s (TrueNAS) | not needed, but the track stops and must be started again |

So the tree comes back by itself every time, but an open file doesn't survive a restart: over the
direct mount, an update while something plays cuts that track, where the
[Linux SMB and NFS clients](#smb-and-restarts) read on. A Navidrome stream (raw DSF) was cut that way,
and a stream started after the restart was byte-identical to one from before. If the container is
removed by a kill and not started again, a dead mount stays in the host directory until sacdfs
starts there again, or `umount -l` removes it.

**What players did while sacdfs was away:**

- **Navidrome 0.64.2** (TrueNAS): a scan while the folder was empty removed every track and album
  from its lists. The next scan with sacdfs back brought all 230 back with the same ids, and a star
  and a play count set before were kept. A scan while the mount was dead failed (`transport endpoint is
  not connected`) and left the library as it was. Keep periodic scans off, or rare, and start
  Navidrome after sacdfs.
- **Jellyfin 12.4** (rootful Podman, as uid 1000): a library scan while the folder was empty kept
  all 93 tracks and 7 albums, and so did scans after a restart. Jellyfin refuses to add a library
  folder that doesn't exist (`400 Bad Request`); started before sacdfs's first start, it needs `sacd`
  made in the host directory first. Started first with an empty `sacd`, it found all 93 tracks once
  sacdfs ran and the library was scanned again.

**Direct mount or SMB on the same NAS.** The direct mount imports faster, and the NAS does far less work
for it. Navidrome 0.64.2 imported a library of 416 images (9,822 DSF and WAV files) in 45.1 s through the
direct mount and 61.8 s through sacdfs's own SMB share on the same NAS (TrueNAS SCALE 25.10.7, hard-disk
pool, 0.4.1). SMB made sacdfs serve 5,802 MB for the import against 5.4 MB, with 223 s of sacdfs CPU
against 3.2 s: the kernel SMB client reads ahead in large blocks, so for each file sacdfs reads and serves
about 600 KB and decodes it for the WAV and DST files, where a player needs only a few hundred bytes of
header and tags. A file opens and starts 10 to 25 times sooner through the direct mount (first byte of a
stereo DSF track 1.6 ms against 25.7 ms). Both routes read faster than any track plays (a stereo DSF track
at 64 fs plays at about 0.7 MB/s, a 6-channel 176.4 kHz WAV at about 3.2 MB/s). Not measured: Plex, Roon
and Jellyfin this way, and playback through a player's own streaming. The tables and method are in
[the record](notes/deployment-measurements.md#direct-mount-or-smb-on-the-same-nas).

### Multichannel copies and music servers

Navidrome, Lyrion (LMS), MPD and MinimServer all showed a disc's Stereo and Multichannel
copies as one album: merged, with each track up to four times, or as two albums with the same
name. So sacdfs adds ` (Multichannel)` to the album tag of the multichannel files by default
(DSF and WAV; stereo files are unchanged), and the servers list two albums. Set
`SACDFS_MC_ALBUM_SUFFIX: "0"` to keep the disc's album name; then rescan, since the files'
modification times do not move when you switch. When 0.2.0 introduced the suffix, the files'
mtimes and NFS generations moved once, so servers rescanned them.

**Plex: turn on "Prefer local metadata".** Plex keeps the two copies as two albums, since they
are in different folders, but its default music agent (Plex Music) replaces each album's title
with the title of the release it matches online. Both copies match the same release, so they
show as two albums with the same name, and the ` (Multichannel)` suffix is not seen. In a
Plex 1.43.5 test of 10 discs (6 with a multichannel area, #138), the default library showed
each of the 6 titles twice. With "Prefer local metadata" on (library settings, Advanced; the
library pref `respectTags`), or with the "Plex Personal Media" agent, all 6 showed as "Album"
and "Album (Multichannel)", with the right tracks in each, and the Plex Music agent still
fetches the art and reviews. For an existing library, turn the setting on and run "Refresh
All Metadata" on the library: the titles change without a rescan. sacdfs needs no other
setting for this; the stereo and multichannel files already have different album tags.

## Mounting the shares on clients

`nas` is the address or name of the container (or of its alias address). The SMB share is
`sacd` and the NFS export `/sacd` (`SHARE_NAME`). The step-by-step guides are
[Linux](install/linux-client.md), [macOS](install/macos.md) and [Windows](install/windows.md); this
section keeps the reference behind them.

### Linux

NFS (package `nfs-utils` or `nfs-common`):

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sudo mkdir -p /mnt/sacd
sudo mount -t nfs4 -o ro,vers=4.2 nas:/sacd /mnt/sacd
# /etc/fstab:
# nas:/sacd  /mnt/sacd  nfs4  ro,vers=4.2,_netdev,nofail  0 0
```

SMB (package `cifs-utils`):

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sudo mount -t cifs //nas/sacd /mnt/sacd -o ro,guest,vers=3.1.1
# with SMB_USER: keep the password in a file readable only by root
#   /root/.sacd-smb:  username=music
#                     password=...
sudo mount -t cifs //nas/sacd /mnt/sacd -o ro,credentials=/root/.sacd-smb,vers=3.1.1,uid=1000
```

**Add `rsize=262144` to an SMB mount that a player scans or that copies files.** The kernel client's
reads are then 256 KiB at most and its read-ahead 512 KiB (by default 4 and 8 MiB), so it fetches far less
audio around a tag reader's reads. On a NAS, a header-and-tags scan then made sacdfs serve 262 KB per file
instead of 1,835 KB and use about a seventh of the CPU, copies of WAV files ran at 101 to 109 MB/s instead
of 51 to 81, and a player's reads were unchanged. `cache=none` cuts a scan further (99 KB per file), but
then every read waits a round trip. If every client is Linux, the share can do it for all of them instead:
`SMB_EXTRA_GLOBAL=smb2 max read = 262144`. Measured on 0.6.2 with a Linux 6.19 client, and again on 0.6.3
and main with a Linux 7.2 client, with the same result. An importer that reads 1 MiB at a time itself
(beets) gains less: about half the bytes and CPU instead of a seventh. Windows needs no setting: its shell
reads about 261 KB of each WAV file for tags, and the share setting only made its copies a little slower,
so the container leaves it off. macOS was not measured
([record](notes/deployment-measurements.md#rsize-on-an-smb-mount)).

File managers open `smb://nas/sacd` directly.

### On other ports

If the container publishes other ports (TrueNAS, step 2), give them to the client:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sudo mount -t nfs4 -o ro,vers=4.2,port=12049 nas:/sacd /mnt/sacd
sudo mount -t cifs //nas/sacd /mnt/sacd -o ro,credentials=/root/.sacd-smb,vers=3.1.1,port=10445
smbclient //nas/sacd -p 10445 -U music        # or smb://nas:10445/sacd in a file manager
```

On macOS, NFS takes `port=12049` in its `-o` options and SMB takes `smb://nas:10445/sacd`.

### Media servers in containers on a client host

If sacdfs runs on the host and a container (Jellyfin, Plex, MPD) reads its mount, do not
bind-mount the mount point itself, nor the parent without `rslave`: the container keeps its own
copy of the mount. If sacdfs crashes and is started again, every read in that container fails
with "Socket not connected"; if it is stopped cleanly, the old sacdfs process keeps running to
serve that container, which never sees the new one. Bind the parent directory with `rslave`
propagation, so the new mount shows up inside the container (tested with rootless Podman on
0.3.0-rc.1, see [clients](clients.md#general-recommendations)):

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
# sacdfs mounted at /srv/sacd/music; bind /srv/sacd, not /srv/sacd/music
podman run -v /srv/sacd:/media:ro,rslave ...
```

In Compose: `- /srv/sacd:/media:ro,rslave`. With sacdfs in its own container on the same host,
see [Players on the same host](#players-on-the-same-host-no-smb-hop).

### macOS

- **SMB:** Finder, Go, Connect to Server (⌘K), `smb://nas/sacd`; "Connect as Guest", or the
  `SMB_USER` name and password.
- **NFS** (macOS speaks NFS 4.0): `sudo mount -t nfs -o vers=4,ro,resvport nas:/sacd /Volumes/sacd`
  after `sudo mkdir /Volumes/sacd`; or Finder's Connect to Server with `nfs://nas/sacd`.
- **Accented names over SMB:** the share serves names precomposed (NFC), and macOS lists them
  decomposed (NFD). Opening a name by the listed spelling always works. Opening it by its
  precomposed spelling (a player's database, a playlist, a typed path) fails for a name with
  accents while the macOS client has that folder's listing cached, and works otherwise. The
  server is not asked, so no sacdfs or Samba setting changes it. In `~/Library/Preferences/nsmb.conf`,
  `[default]` with `dir_cache_off=yes` turned the client's folder cache off, and every name
  then opened by both spellings (357 of 357, on macOS 27.2 in a VM on Apple hardware, not on a physical Mac or
  other macOS versions). Walking 13,547 entries took the same time (17 s); a second walk is no
  longer served from the cache (5 s with it). Not run: Finder, NFS, other macOS releases.
- **A player beside copies over SMB can wait for seconds; mount over NFS for that.** The macOS SMB client
  reads ahead in growing windows and keeps about 32 reads of 1 MiB in flight on the one connection, so
  when copies run beside a player the server answers the copies' reads first and the player waits behind
  them. No Samba setting tried helped (fewer SMB credits made it worse). With a reader at the 6-channel
  176.4 kHz rate beside four copies, its worst read was 0.67 to 0.88 s over SMB at full speed (about 230
  MB/s) and 2.3 to 2.9 s with the link limited to 600 Mbit/s, against 9 to 10 ms and 31 to 55 ms over NFS
  4.0; copies take the same time over both. Use the NFS mount above for a Mac that plays while it copies.
  Measured on macOS 27.2 in a VM on Apple hardware; not run: macOS 15, a physical Mac, Finder copies,
  player apps.
- **After a restart of the container** an SMB mount on macOS drops and has to be mounted again: see
  [SMB and restarts](#smb-and-restarts).

### Windows

Explorer: `\\nas\sacd`, or map it to a drive letter: `net use S: \\nas\sacd /persistent:yes`
(add `/user:music *` to be asked for the `SMB_USER` password).

Current Windows versions refuse guest access to SMB shares (Windows 11 24H2 and later, and
the Enterprise and Education editions of Windows 10 and 11). Set `SMB_USER` and
`SMB_PASSWORD` for Windows clients rather than relaxing that policy.

### Players that scan the library (MPD, moOde, Volumio, Jellyfin, Plex)

Run the container with `SACDFS_FORMATS=dsf` (`--format dsf`) for a library that MPD scans. MPD
plays DSF natively, as DoP or native DSD depending on the output. MPD's first database scan
(and any rebuild with a cold cache) opens every file through FFmpeg, which probes about 5 MB
of each WAV file. Each WAV file must then be converted from the SACD image for those 5 MB,
although its tags and duration are in the first bytes. In a test of 93 tracks on 0.3.0-rc.1
the first scan took 5.6 s with `dsf,wav` and 0.55 s with `dsf`, about 10 times as long, and
sacdfs used 19 CPU-seconds against 1.6. Incremental updates are unaffected (0 opens). If some other client needs WAV files, run
a second container (or mount) with `dsf,wav` for it.

Jellyfin behaves the same way: in its first scan on 0.3.0-rc.1 sacdfs served 17.9 MiB for 93
DSF files and 648.5 MiB with `dsf,wav`, because its ffprobe reads about 7 MB of each WAV file
(sacdfs used 1 CPU-second against 24 to 26). Use `dsf` unless it needs WAV files. Jellyfin's
LUFS normalisation reads every file about twice (39.8 GiB for 22.0 GiB of DSF files in the
same test), and Plex's nightly deep analysis reads every file once (on 0.1.1): turn them off,
or use a 16 MiB `--cache-mb` as on a NAS ([clients](clients.md#jellyfin)).

**On a slow NAS, use `dsf`.** On a 32-bit Atom NAS, or any CPU that converts 6-channel DST to WAV at
about real time, every WAV file a scan probes costs seconds of the whole CPU, and the scan competes with
playback. Neither keeping decoded heads nor reading ahead less changes that: the scanners read 5 to 9 MB
of each WAV file, and the cost is the audio the scanner asks for. Navidrome reads only about 0.2 MB of
each WAV file and needs no change. In first scans of three real discs with sacdfs held to 0.12 of a CPU,
MPD 0.24.19 took about 1 s with `dsf` and 70 to 75 s with WAV, Jellyfin 12.4 38 s with `dsf` and 139 to
154 s with WAV, and Navidrome 4 to 6 s with any format. Rescans were not measured; MPD's incremental
update reads nothing ([record](notes/deployment-measurements.md#mpd-and-jellyfin-scans-and-slow-nas-cpus)).

### File names over SMB

Track titles may contain characters Windows doesn't allow in file names: `" * : < > ? \ |`.
Over NFS the names are exactly sacdfs's. Over SMB, `SMB_NAME_MAPPING` chooses how they look:

- `sfm` (the default): each such character is sent as the private-use character that macOS
  and the Linux kernel client (its default `mapposix` option) turn back into the real one,
  so they show the real name. Windows shows a placeholder glyph instead of the character,
  and opens the file normally.
- `fullwidth`: each is shown as its full-width look-alike (`：` for `:`), which reads well
  everywhere. But a title that already holds one of those look-alikes, as Japanese titles
  often do, then cannot be opened, so it is not the default.
- `none`: Samba's own fallback, a short mangled name (`0JL0SQ~I.DSF`).

Clients built on Samba's libsmbclient (`smbclient`, and many players and file managers) don't
map them back. With `sfm` they show the private-use character, as Windows does, and must ask
for a name in that same form: a name typed with the real `:` is not found.

### Read-only and free space

The share can't be written. What clients are told about it (#217), measured on the Linux kernel
client and gvfs 1.62 with `smbclient` and Samba 4.24:

| What | Over SMB | Over NFS |
|---|---|---|
| A file or folder | the read-only attribute (`R`), from its mode: `-r-xr-xr-x` on the kernel client, `access::can-write` FALSE for files in gvfs | no write bits, `-r--r--r--` |
| The volume | `FILE_READ_ONLY_VOLUME`, because the FUSE mount is read-only | read-only export |
| Size, used, free | size and used are the total of the image files found at mount, rounded to a block size; 0 free | the same |

Limits of the clients, which the server can't change:

- gvfs's `filesystem::readonly` stays FALSE: libsmbclient never sets the flag it comes from. gvfs reports
  `access::can-write` for regular files only, so a file manager may still offer to paste into a folder;
  the write is refused.
- `df -i` over SMB shows 0 inodes: the kernel client reports 0 for SMB, with any server.
- `df` shows 100 % used, as for an ISO or any read-only medium: there is no space to write to.

A file copied from the kernel client with plain `cp` keeps the missing write bit (`chmod u+w` it to
edit the copy). **Untested** on Windows and macOS, including how each shows the attribute and whether
copies keep it, and with Roon and Plex, whichever platform they run on. To go back to no
attribute: `SMB_EXTRA_GLOBAL=map readonly = no`.

### What a listing costs over SMB

Samba serves the share from the FUSE mount, so every SMB request becomes one or more requests to
sacdfs. Up to 0.4.1 a listing cost about three of them per file or folder, most of them the same
question asked again. Counted with the kernel's `fuse:fuse_request_send` tracepoint on 95 images (284
folders, 2,412 entries), `ls -lR` took 6,897 requests to sacdfs on 0.4.1 (2.86 per entry) and 1,765 on
0.5.0 (0.73 per entry). Since 0.5.0:

- **Access checks and a name per file:** gone. The kernel checks the modes itself, each entry's
  attributes come with the folder's listing, and a track's name is kept for a day instead of 2 s.
- **Free space:** the container's Samba asks sacdfs at most once a minute (`dfree cache time = 60`).
- **Listings come from the kernel's cache** until a folder changes: sacdfs checks a re-read folder when
  it is opened, and lets the kernel keep its copy of the listing if it is the same.
- **No `STATFS` per folder:** the container's share sets `vfs_default:VFS_OPEN_HOW_RESOLVE_NO_XDEV = no`,
  because Samba otherwise checks every folder it reopens for an automount point, and there are none.
- **No directory leases:** the container sets `smb3 directory leases = no`. With leases, the Linux
  kernel client and Windows keep a folder's listing for as long as they keep using that folder, and Samba
  can't tell them it changed, because it breaks a directory lease only for a change made through Samba
  itself, and images and art change behind its back. A new image showed 3 s after it was added without
  leases (Linux 0.4 to 1.7 s, Windows 5 to 8 s), and not within 150 s with them, for a client that
  listed the folder every second. No sacdfs or Samba setting can fix that: a FUSE file system can't raise
  a kernel change notification, and Samba's `kernel change notify` never breaks a lease.
- **What leases off costs:** the same requests to sacdfs for the Linux kernel client (about 2 % more SMB2
  requests for a repeated `ls -lR`). Windows opens and closes a folder for each file it asks about:
  Explorer's thumbnail pass over 1,640 files took about 13 % more requests and 0 to 10 % more time (on
  0.6.0, with a smaller tree, it took four times the requests). The container keeps leases off.

If new images are rare and you can live with them showing late, turn the leases back on for Windows:
`SMB_EXTRA_GLOBAL=smb3 directory leases = yes` (it comes after the container's own line, so it wins). A
Linux kernel client can opt out on its own side: mount with `nohandlecache` and it shows a new image at
its next listing, leases or not. macOS was not measured. Measured with Samba 4.24.7 on 0.4.1 to 0.6.3;
the counts and timings are in [the record](notes/samba-listing-cost.md).

**If you run your own Samba** on a sacdfs mount instead of the container, put the container's settings in
`smb.conf`. In `[global]`:

```ini
ea support = no
store dos attributes = no
map archive = no
kernel change notify = no
dfree cache time = 60
smb3 directory leases = no
```

and in the share's own section (it applies to that share only, so no other share loses its automount
check):

```ini
vfs_default:VFS_OPEN_HOW_RESOLVE_NO_XDEV = no
```

Measured with sacdfs 0.5.0-rc.1: without the first five, `ls -lR` costs 7,195 requests (2.98 per entry)
instead of 1,765, mostly two `LISTXATTR` per entry, and `stat -f` reaches sacdfs every time. They were
measured as a group, not one by one. Adding `vfs objects = streams_xattr` with them changed nothing (1,743). The last two were measured in the container only (Samba 4.24.7), one by one, as above;
`vfs_default:VFS_OPEN_HOW_RESOLVE_NO_XDEV` is a Samba option meant for testing, and a Samba that no longer
knows it ignores it. Measured on Linux clients only: the macOS client that showed the highest counts in
#205, Windows, and Roon's and Plex's own scans have not been run with these changes; the scan above is a
script.

## Client-side: images on hard disks over NFS

This guide is about running sacdfs on the NAS. If you run it on a Linux client instead, over an NFS share
of images on hard disks, these are the measured findings (four players and a tagger, an emulated hard
disk; [record](notes/performance-measurements.md#client-side-where-the-slow-reads-come-from-71)):

- **Once a player is playing, its reads are fast:** under 0.5 ms each, with four players and
  a tagger at once, in every setting tried. sacdfs decodes 1 to 2 s ahead of each player and
  the NFS client reads the image ahead of that.
- **Starting playback is what the disks slow down.** A cold seek reads the image several
  times, one disk seek each. When four players start at the same instant, their seeks queue
  on the disks, and a player's 2 s buffer is full only after 0.27 to 0.31 s, single reads
  taking up to 116 to 156 ms. Players started 2 s apart took 87 to 126 ms to fill their
  buffers. Players buffer more than that, so it delays the start of playback, not the music
  once it plays.
- **Keep the defaults.** None of these improved the start-up, and some made it worse:
  - a larger NFS client read-ahead (`read_ahead_kb` of the mount: 1 MiB made the worst read
    up to 313 ms);
  - `rsize` below the default 1 MiB, and `nconnect=4`;
  - `--threads 4` (it made every start-up read slower), and `--cache-mb 1024`.
- **What does help:**
  - keep the seek index (the default; `--index-cache off` turns it off): a seek that the
    index knows reads the image once instead of 3 to 5 times;
  - more disks working at once, or a NAS cache that holds the images;
  - best of all, run sacdfs on the NAS ([above](#deploying-sacdfs-on-a-nas)), where sacdfs's
    reads of the image don't cross the network.

## Logging

Everything the container runs logs to standard output (`docker logs sacdfs`, `podman logs sacdfs`, or
the logs view of the NAS's app screen). The levels are environment variables:

| What | Variable | Default | More detail |
|---|---|---|---|
| sacdfs | `SACDFS_VERBOSE` | `1` (`-v`) | `2` (`-vv`); `0` for warnings only |
| Samba | `SMB_LOG_LEVEL` | `1` | `3` for a problem, up to 99 |
| NFS-Ganesha | `NFS_LOG_LEVEL` | `EVENT` | `DEBUG`, `FULL_DEBUG` |

At a normal start the log shows sacdfs's image count, then `mounted`, then Samba and NFS-Ganesha
starting (`NFS SERVER INITIALIZED`). NFS-Ganesha also logs a few `CRIT` lines about D-Bus, `Cannot
register NFS V4 on UDP` and a warning about `PR_SET_IO_FLUSHER`. They are harmless: the container has no
D-Bus (it is used only for Ganesha's admin interface), NFS 4 runs over TCP, and the flusher setting
matters only to a server that is written to. A unit run under systemd logs to the journal
(`journalctl -u sacdfs`). The exact log lines of the problems sacdfs reports, and what to do about each,
are in [Troubleshooting](troubleshooting.md).

## Upgrades and restarts

To move a running container to a new release, change its image to
`ghcr.io/dsd-toolbox/sacdfs:<version>` (see [The published image](#the-published-image)) and recreate
it. Keep the `/cache` volume: it holds the seek index, so a seek that the index knows reads the image once
instead of 3 to 5 times. A restart (stop, start) takes about 5 s, and the shares answer within about 7 s.

- **NFS clients** keep reading, with no remount ([NFS and restarts](#nfs-and-restarts)).
- **Linux and Windows SMB clients** carry on by themselves; **macOS SMB clients have to mount the share
  again** ([SMB and restarts](#smb-and-restarts)).
- **Players that read the mount directly on the same host** keep working across a restart, but an open
  file doesn't survive it ([when sacdfs restarts](#players-on-the-same-host-no-smb-hop)).
- **Moving from 0.4.1 or earlier to a later release,** NFS clients get "stale file handle" once (below).
- **From 0.5.0** the container makes the mount point `sacd` itself when `/srv` is bound from the host;
  with 0.4.1 and earlier images, make it first.

### SMB and restarts

What clients did when the container restarted (about 8 s):

| Client | What happened | Run on |
|---|---|---|
| Linux kernel client, SMB 3.1.1 | an open file reads on, `stat` and `ls` work, without a remount | 0.4.1-rc.1, by `restart` and by recreating the container |
| Linux gvfs 1.62 | the next listing works, without a remount | same |
| Windows 11 build 26200 | a handle open during the restart fails; the mapped drive then works, with sizes and times unchanged | 0.4.1-rc.1, by restart |
| Plex on a kernel CIFS mount | recovered by itself | 0.1.1, a restart mid-test ([clients](clients.md#plex)) |
| macOS, `mount_smbfs`, in VMs on Apple hardware | **the mount drops and doesn't come back**, with no hang. Mounting it again works | macOS 15.7 and 27.2 on 0.4.0 to 0.4.1-rc.1, again on 0.7.2 and 0.8.0, restart of about 8 s |

**After an upgrade (a new image, or a restart), a macOS client has to mount the share again** (Finder:
Go, Connect to Server; or `mount_smbfs`). That is the documented answer, not a bug that a setting is known
to fix: the cause is in the macOS client's own reconnect, and no server setting tried here changes it.
Whether `mount_smbfs` options change the drop was not tested. A read right after a restart can return no
data once, and was correct 3 s later. sacdfs can't prevent it: the container's SMB service is gone for a
few seconds during a restart. The same mount also disappeared twice without any restart ("Socket is not
connected"), which is not explained ([record](notes/deployment-measurements.md#smb-restarts-macos-072-and-080)).
What's known about the shipped Samba configuration:

- **Durable handles can't survive a restart, under any setting here.** Samba grants them (they're on by
  default), and a raw SMB2 client reconnected one after dropping its connection. After a restart it gets
  "not found", because Samba empties its table of open files when it starts afresh, even with the file
  kept on disk. The server's log then shows `smb2srv_open_recreate_fn: ... NT_STATUS_NOT_FOUND`: this is
  expected. `durable handles = no` and `kernel oplocks = yes` only stop them being granted, and
  `posix locking = no` changes nothing. The Linux kernel client recovered the same way with
  `durable handles = no` or `smb2 leases = no`.
- **The server's identity can change.** Samba's SMB server GUID is made from its NetBIOS name, which is
  the container's host name by default. It stays the same on a restart and changes when the
  container is recreated (which is what an image upgrade does: a new container with a new random
  host name). Linux clients don't mind either way. To keep it the same, give the container a fixed
  host name (`--hostname sacdfs` for `docker run` and `podman run`; `hostname: sacdfs` in a Compose
  file, left commented in the shipped files) or set `SMB_EXTRA_GLOBAL=netbios name = sacdfs`. Checked
  on `main` (the 0.6.0 line) with rootless Podman (a raw SMB2 NEGOTIATE reads the GUID): the
  GUID was the container's random id before, and stayed `sacdfs` across a recreate with either
  setting. The GNOME gvfs client (`gio list smb://...`) listed the share again after a recreate and
  after a restart with either setting. The Linux kernel client with these two settings was not run
  again for this change (it needs root). Don't give two containers on one network the same name.
- **Why it isn't the default.** The fixed name is only known to help clients that compare the GUID,
  and no client here does: macOS keeps dropping the mount on a restart, where the GUID doesn't
  change anyway. A shipped default that no result supports would also give two sacdfs containers the
  same identity.

None of these settings has been run on macOS, so none is recommended for it.

### NFS and restarts

An NFS client keeps its file handles across a restart of the container. So after a NAS reboot
or an update, NFS clients go on reading the files they had open, and `stat` and `ls` of the
same paths work, with the same inode, modification time and size, without a remount. SMB clients differ, and macOS needs a remount: see
[SMB and restarts](#smb-and-restarts).

Tested on the Linux kernel client with NFS 4.0, 4.1 and 4.2 under rootful Podman 6.1, and 4.2 under
Docker 29, for `restart`, for stop and start, and for removing and recreating the container (Podman) with
the same image volume. The same runs in CI on every pull request ([container tests](development.md#container-tests-in-ci)).

Two things do give "stale file handle":

- **An image whose file changed** (size or modification time) gets new file handles for its
  files, so a client holding an old one gets that error instead of other data. Other images'
  files aren't affected. The path itself works again at once.
- **Moving to the first release with this fix, once.** 0.4.1 and earlier put the mount's device
  number in each handle, so clients of those releases get "stale file handle" when the first
  fixed container starts, even if their handles survived restarts before. Remount, or
  reopen the file if the mount still answers. Later restarts and updates keep the handles.

*Why it depended on the runtime before (#218):* each handle from NFS-Ganesha holds its own id for
the backing filesystem. A FUSE mount has none, so Ganesha took the mount's device number, which is
the lowest number free when the mount is made. Under Podman the number changed on most restarts here
(157 to 159, say), and every handle went stale. Under Docker it stayed the same, which was luck:
when the test took the number away on purpose, Docker's clients went stale as well. `Filesystem_Id` doesn't help: it's only what clients see as the filesystem id.

The container speaks only NFSv4 (`Protocols = 4`); NFSv3 can't be tried against it.

## systemd unit

Without a container, on a NAS or Linux host with systemd, sacdfs runs from the unit in the release
archive ([deploy/systemd/sacdfs.service](../deploy/systemd/sacdfs.service); steps in
[install/nas-binary.md](install/nas-binary.md#start-at-boot-and-stop-safely)). Since 0.6.4
it limits what sacdfs may do, with every systemd option that keeps the mount visible to the rest of
the system. `systemd-analyze security sacdfs` rates it 4.4 ("OK"; measured offline with systemd 262, which rated the 0.9.0 unit 4.0: 0.9.1 adds `CAP_SETPCAP` to the bounding set and allows `capset` under the system-call filter), from 9.6 ("UNSAFE") before. Other systemd versions score slightly differently.

| Option | What it does |
|---|---|
| `CapabilityBoundingSet=CAP_SYS_ADMIN CAP_DAC_OVERRIDE CAP_SETPCAP` | sacdfs has only the right to mount (which it drops once the mount exists, with `CAP_SETPCAP`), and to read the images (and write the index cache and tags folders) whatever their owner and mode |
| `NoNewPrivileges=yes` | no setuid or file-capability program can raise its privileges. sacdfs mounts as root with `mount(2)`, not through the setuid `fusermount3` |
| `DevicePolicy=closed`, `DeviceAllow=/dev/fuse rw` | no device but `/dev/fuse` and the usual pseudo devices (`/dev/null`, `/dev/urandom`...) |
| `RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6` | the journal and systemd's notify socket, and MusicBrainz lookups (`--musicbrainz`) |
| `SystemCallFilter=~@clock @cpu-emulation @debug @module @obsolete @privileged @raw-io @reboot @swap`, `SystemCallErrorNumber=EPERM` | a deny list: those calls fail with `EPERM` |
| `SystemCallFilter=capset` | an exception to the deny list above (`capset` is in `@privileged`): sacdfs and its unmount helper give up capabilities with it, `CAP_SYS_ADMIN` once the mount exists. Without this line the helper cannot start under the unit (its `capset` fails, the log says `could not harden itself (step 3)`) and sacdfs keeps `CAP_SYS_ADMIN`, as before 0.9.1: found by running the unit on RHEL 9.8 |
| `SystemCallArchitectures=native`, `LockPersonality=yes`, `MemoryDenyWriteExecute=yes`, `RestrictNamespaces=yes`, `RestrictRealtime=yes`, `RestrictSUIDSGID=yes`, `ProtectClock=yes`, `ProtectHostname=yes` | each closes a kind of call sacdfs never makes |
| `Environment=XDG_CACHE_HOME=/var/cache`, `CacheDirectory=sacdfs` | the seek index cache in `/var/cache/sacdfs`, since a service has no `HOME` (#465; `--index-cache` in `SACDFS_OPTIONS` overrides it). The installer's `--uninstall` deletes it. systemd before v235 ignores `CacheDirectory=`, and sacdfs makes the folder itself |
| `PermissionsStartOnly=yes` | the helper lines (`modprobe fuse` when `/dev/fuse` is missing, `mkdir`, `umount -l` after a stop) run without these limits, so `modprobe` can still load FUSE |

**Left out, on purpose:**

- **Options that give the service its own mount namespace.** With these, the FUSE mount is made in that namespace, and no other program sees it. Each was tried on its own and hid the mount:
  - `ProtectSystem=`, `ProtectHome=`, `PrivateTmp=`
  - `ProtectKernelTunables=`, `ProtectKernelModules=`, `ProtectKernelLogs=`
  - `ProtectControlGroups=`, `ProtectProc=`, `PrivateIPC=`
  - `PrivateDevices=`, which also stops the service from starting, since it hides `/dev/fuse`
  - the untried `ProcSubset=`, `PrivateMounts=` and `ReadOnlyPaths=` work the same way.
- **`PrivateNetwork=`, `IPAddressDeny=`:** `--musicbrainz` needs the network.
- **`@mount` and `@resources` in the call filter:** sacdfs mounts and unmounts, and the lookup worker lowers its priority with `setpriority`.
- **An allow list (`SystemCallFilter=@system-service`):** a systemd that doesn't know a group drops it from the list. Under an allow list, sacdfs would then be allowed too little and killed; a deny list then just filters less.

**Old systemd.** A systemd that doesn't know an option logs `Unknown lvalue` (or, for a call
group, `Failed to parse system call, ignoring`) and runs the unit without it. ReadyNAS OS 6.10's
systemd 230 knows only `CapabilityBoundingSet=`, `NoNewPrivileges=`, the device and address-family
options, `SystemCallArchitectures=` and `PermissionsStartOnly=`; the rest are ignored there.

**Where it was checked** (#387). Release 0.6.3's binary ran on the corpus under the old unit and the new one, on:

| System | systemd |
|---|---|
| Fedora 44 | 259 |
| RHEL 10.1 | 257 |
| TerraMaster TOS 7.0 | 249 |
| Debian 12 with UGREEN's kernel | 252 |
| ReadyNAS OS 6.10 | 230 |

Each was in a VM, not on the vendor's hardware. On each system, these passed under both units:

- the unit started;
- the mount was visible on the host;
- another user outside the service read it: on Fedora and RHEL from another systemd service, on the NAS systems from a shell;
- every file was byte-identical: 457 tracks against the corpus manifest on Fedora and RHEL, and all 914 files against a reference on the NAS systems;
- a restart worked;
- a stop removed the mount;
- the index cache was written;
- after sacdfs was killed (`SIGKILL`), systemd restarted it and the dead mount was cleared.

Also checked:

- **Process limits**, read from `/proc`: sacdfs's bounding set held only those two capabilities on every system, while the helper lines kept the full set.
- **MusicBrainz:** a `sacdfs tags fetch` lookup under the same options reached MusicBrainz (DNS and HTTPS), on RHEL 10.

The CI job that installs with the unit (`installer`, `host-systemd`) and `systemd-analyze verify` (`ci`) run on every pull request.

## Troubleshooting

The log lines the container prints for a missing device or capability, a port in use, a stalled disk,
a slow mount and the like, with what to do about each, are in [Troubleshooting](troubleshooting.md).
The container's tests (what CI runs against every image) are described in
[Development](development.md#container-tests-in-ci).

## See also

- [Install guide](install/README.md)
- [Troubleshooting](troubleshooting.md)
- [Options](options.md)
- [Clients](clients.md)
- [User guide](user-guide.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
