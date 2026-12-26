[sacdfs](../README.md) › [Documentation](README.md) › Deploying sacdfs on a NAS

# Deploying sacdfs on a NAS

The reference for running sacdfs on a server: the container and what it needs from the host, every
setting, memory and CPU sizing, players on the same host, what clients need to know, restarts and
upgrades, and the systemd unit for running without a container.

> **Installing?** Start with the short [install guides](install/README.md): one per NAS system
> and music server, with numbered steps and a check that it works. This page is the
> reference behind them. If something fails, see [Troubleshooting](troubleshooting.md).

sacdfs can run in two places:

- **On the NAS, next to the images (this page).** sacdfs runs in a container and shares its mount
  over SMB and NFS, so every client (Linux, macOS, Windows, phones, network players) sees ordinary
  DSF and WAV files. sacdfs's own reads of the image stay on the NAS, so a seek costs its few
  milliseconds plus one network round trip: 5 to 6 ms for a cold seek over SMB on a gigabit LAN,
  and 15 to 61 ms on a NAS with hard disks, depending on whether the NAS has that part of the image
  cached ([performance](performance.md)).
- **On a Linux client,** reading the images from a network share, as in the
  [user guide](user-guide.md). Every read of an image is then a network round trip. It works, and
  what is slower is starting a track, not playing it: see
  [Client-side: images on hard disks over NFS](#client-side-images-on-hard-disks-over-nfs).

On a Windows PC sacdfs runs as `sacdfs-win` ([Windows guide](install/windows.md)) and on a Mac as
`sacdfs-nfs` ([macOS guide](install/macos.md)); neither is covered here.

Where a section rests on a test, it names the version and the system. The container was tested on
current kernels only; the release binary on kernels back to 4.18. Not tested: macOS and Windows
clients on physical hardware, rootless Podman for NFS, and the same-host recipe on most NAS systems.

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
- **The SMB and NFS servers are inside the container** because an appliance NAS's own services
  share only its own datasets, and a FUSE mount inside an app container is not visible to them by
  default. Serving from inside the container depends on nothing in the host but Docker or Podman.
  The mount can also be made visible on the host, for players that run there
  ([Players on the same host](#players-on-the-same-host-no-smb-hop)) or for TrueNAS's own SMB
  service ([TrueNAS guide](install/truenas-scale.md#share-through-truenass-own-smb-port-445)).
- **NFS is served by NFS-Ganesha,** a user-space server, not the kernel's. It asks nothing of the
  host (the kernel server needs the `nfsd` module loaded and, in practice, a privileged container),
  needs one capability, and stops with the container. The kernel server is faster in general, but
  here sacdfs's decoding sets the pace, not the server. The container speaks NFSv4 only.
- Everything logs to standard output (`docker logs sacdfs`).
- A health check (`/usr/local/bin/healthcheck.sh`) passes while sacdfs answers, every server is
  running, smbd is listening and NFS-Ganesha answers an NFSv4 request. Docker and Podman only show
  an unhealthy container, they do not restart it by themselves
  ([what to do](troubleshooting.md#clients-cannot-connect-or-find-no-files)). If sacdfs, smbd or NFS-Ganesha stops, the container stops
  the others and exits, so the runtime's restart policy brings it back.
- **On start,** sacdfs mounts first, and only then do Samba and NFS-Ganesha start. **On stop**
  (`SIGTERM`, `docker stop`) the servers stop first, then sacdfs unmounts and writes its seek
  index. A server is never left serving an empty directory, and a restart never mounts over an
  old mount: the entry point clears a stale mount before it starts sacdfs.

## The published image

Each release publishes the image to GitHub's container registry as one multi-arch tag for
**x86_64 and arm64** (the runtime picks the right one). Each is built for a generic CPU, and
published only after the share test (SMB and NFS) passed on that very image:

<!-- docs-run: skip="needs a container engine and the GitHub CLI signed in" -->
```sh
# facts:release repo=dsd-toolbox/sacdfs fmt='docker pull ghcr.io/dsd-toolbox/sacdfs:{version}       # a release; :latest is the newest\ngh attestation verify oci://ghcr.io/dsd-toolbox/sacdfs:{version} -R dsd-toolbox/sacdfs'
docker pull ghcr.io/dsd-toolbox/sacdfs:0.12.4       # a release; :latest is the newest
gh attestation verify oci://ghcr.io/dsd-toolbox/sacdfs:0.12.4 -R dsd-toolbox/sacdfs
# /facts
```

The attestation shows which commit and workflow built the image. In the commands on this page,
use `ghcr.io/dsd-toolbox/sacdfs:<version>` where they say `sacdfs`, or
[build the image yourself](#building-the-image). Releases up to 0.7.2 were published to
`ghcr.io/aclater/sacdfs`. That name gets no new tags (verify the old ones with `--owner aclater`): change a container that
still uses it to the name above.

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
  -e SMB_USER=music -e SMB_PASSWORD=choose-a-password \
  -e NFS_CLIENTS=192.0.2.0/24 \
  -v /path/to/images:/images:ro \
  -v sacdfs-cache:/cache \
  sacdfs
```

Each option is explained under [Privileges](#privileges), and the install steps, with a check that
it works, are in the [Docker and Podman guide](install/docker-podman.md).

- **SELinux hosts:** see [SELinux](#selinux) for how to let the container read the images.
- **Podman:** the published image is in the OCI format, which has no field for a health check. Add
  `--health-cmd /usr/local/bin/healthcheck.sh --health-interval 30s --health-timeout 10s
  --health-start-period 300s --health-retries 3`. Docker reads the check from the image.
- **If the host already serves SMB or NFS itself,** ports 445 and 2049 are taken. Publish other
  ports (`-p 10445:445 -p 12049:2049`), or give the container an address of its own: a `macvlan`
  network, or an extra address of the host (`-p 192.0.2.20:445:445 -p 192.0.2.20:2049:2049`, with
  the host's own services bound to its main address). Linux and macOS clients can name a port
  ([On other ports](#on-other-ports)). Windows 11 build 26200 mounted a share on another port with
  `net use` and `/TCPPORT:`; other Windows builds were not tried
  ([client notes](clients.md#windows-explorer-powershell-and-robocopy)).

### Compose

`deploy/compose.yaml` builds the image from a checkout and runs it with the options above:

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
SACD_IMAGES=/path/to/images docker compose -f deploy/compose.yaml up -d --build
docker compose -f deploy/compose.yaml logs -f
```

Edit its `environment:` section for the settings. It works with `podman compose` too (rootful,
for NFS).

For a NAS, or any host that already serves SMB or NFS, `deploy/nas-compose.yaml` runs the
published image on ports 10445 and 12049, with the health check. The one line to edit is the path
of your images ([Docker and Podman guide](install/docker-podman.md#compose)).

### TrueNAS SCALE

sacdfs is in the community train of the TrueNAS apps catalog. The
[TrueNAS guide](install/truenas-scale.md) has the steps for the catalog app and for a custom app
installed from YAML, which you need for settings the catalog form does not have. Any setting on
this page can go into that YAML; it also runs on other NAS systems that have Docker (Unraid,
Synology Container Manager, OpenMediaVault), as far as they allow `/dev/fuse` and the
capabilities.

TrueNAS's own SMB and NFS services hold ports 445 and 2049 on all its addresses while they run.
The ways around that:

| Way | What it takes | Who can reach the share |
|---|---|---|
| Other ports: `"10445:445"` and `"12049:2049"` in `ports` | nothing else on the NAS changes | every client that can name a port ([On other ports](#on-other-ports)) |
| TrueNAS's own SMB service shares sacdfs's mount | a dataset bound over `/srv` ([guide](install/truenas-scale.md#share-through-truenass-own-smb-port-445)) | SMB clients on port 445; TrueNAS's NFS service cannot share it |
| An address of its own: an alias IP on the interface, TrueNAS's SMB and NFS bound to the main address only ("Bind IP Addresses"), and sacdfs's ports published on the alias (`"192.0.2.20:445:445"`) | a change to the NAS's network and service settings | every client, on the standard ports |
| TrueNAS's own SMB and NFS left stopped, `"445:445"` and `"2049:2049"` published | you must not need those services | every client, on the standard ports |
| A fixed address on a Docker network of the app's own | a `networks:` entry in the YAML ([Roon guide](install/roon.md)) | other apps on the same NAS only, on port 445 |

`NFS_CLIENTS` with the clients' own addresses works with published ports: Docker keeps the
client's address. The install from YAML was tested on TrueNAS SCALE 25.10 with other ports: both
shares served a 154-image library, and the app turned healthy within a minute.

## Privileges

The container drops the runtime's whole default set of capabilities and adds back only the
seven its programs need. The Compose files, the TrueNAS app and the Unraid template set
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
| sacdfs | `SYS_ADMIN` and `SETPCAP` until the mount exists, then `DAC_OVERRIDE` only |
| smbd | `SETUID`, `SETGID`, `NET_BIND_SERVICE` |
| NFS-Ganesha | `DAC_READ_SEARCH` only: the export is read-only, and Ganesha takes on a client's identity only to create files |
| the entry point | `SYS_ADMIN`, `DAC_OVERRIDE`, `SETPCAP`, and what it hands on |

With `NFS=0` nothing keeps `DAC_READ_SEARCH`, and with `SMB=0` nothing keeps `SETUID`, `SETGID` or
`NET_BIND_SERVICE`. A container started with the runtime's default set (an older Compose file)
holds no more than these either: the entry point drops the rest from itself at its start. Without
`SETPCAP` the container still runs, each program with the container's whole set, and the log says
so in a warning.

**sacdfs, the process that parses the disc images, runs as root and gives up what it can** (from
0.9.1; the same applies under the [systemd unit](#systemd-unit)):

- **It drops `SYS_ADMIN` once the mount exists.** Every thread is cut to `DAC_OVERRIDE` (or
  `DAC_READ_SEARCH`, only where `DAC_OVERRIDE` is not held), with the bounding set cut too, so a
  program it started would get nothing back, and with `no_new_privs` set. The log says `dropped
  CAP_SYS_ADMIN ... in N threads`; each thread's sets can be read in `/proc/PID/task/*/status`.
  `DAC_OVERRIDE` stays so that sacdfs can read images whatever their owner, and write the index
  cache and the tags folder.
- **A small helper process unmounts for it.** sacdfs starts it before any thread exists. The helper
  keeps `SYS_ADMIN`, can unmount only the one mount point it was started for, and runs under a
  seccomp filter that allows eight system calls. It detaches the mount on a stop, and also when
  sacdfs dies, so a crash does not leave a "Transport endpoint is not connected" mount. It
  refuses, and logs why, if the path is no longer the mount it recorded.
- **It keeps `SYS_ADMIN`,** and says why in the log (`keeping CAP_SYS_ADMIN: ...`), where no helper
  is armed to unmount for it (a kernel before 4.11, or a helper that could not start), on ARM (the
  helper has not yet been run as root on ARM hardware of our own), and when `SACDFS_KEEP_SYS_ADMIN=1` is set. That variable is
  an escape hatch: if the drop breaks something on your system, set it and
  [tell us](https://github.com/dsd-toolbox/sacdfs/issues).
- **If the helper could not be armed,** the line before that one says where it stopped and how long
  each step took, for example `unmount helper: cannot arm: no answer in 5 s, while reading the mount
  table (...)`. The mount works and sacdfs unmounts it by itself. Please send us that line. Arming
  that worked but took a second or more is logged as `arming was slow`. With 0.9.1 to 0.12.0 this happened
  on every system with audit rules for system calls loaded (`auditctl -l` lists them).
- **If the helper is gone** (the log says `the unmount helper ended without being asked to`),
  sacdfs cannot unmount at a stop (`cannot unmount ... from here`), and the mount is left for the
  container's entry point, the unit's `ExecStopPost` or `umount -l`.
- **A seccomp deny-list** goes on all of sacdfs's threads once it has mounted. The system calls
  that a compromised sacdfs would use to leave a container or widen its rights, and that sacdfs
  never makes after it has mounted, fail with `EPERM`:
  - `open_by_handle_at` and `name_to_handle_at`;
  - `mount` and the new mount API (`fsopen`, `fsconfig`, `fsmount`, `fspick`, `move_mount`,
    `open_tree`, `mount_setattr`), and `umount2` once `SYS_ADMIN` is dropped;
  - `ptrace`, `process_vm_readv`, `process_vm_writev`, `perf_event_open`, `userfaultfd`, `bpf`;
  - `setns`, `unshare`, `pivot_root`, `chroot`, and `clone` with a namespace flag (`clone3` fails
    with `ENOSYS`, so that the C library falls back to `clone`);
  - `keyctl`, `add_key`, `request_key`, `io_uring_setup`, `io_uring_enter`, `io_uring_register`;
  - `init_module`, `finit_module`, `delete_module`, `kexec_load`, `kexec_file_load`, `reboot`,
    `swapon`, `swapoff`, and on x86 `iopl` and `ioperm`.

  A process that calls through another system call ABI than its own (32-bit `int 0x80` on x86_64,
  the x32 ABI) is killed. Everything else is allowed, so the container runtime's own seccomp
  profile stays what limits the rest; both apply. Where the filter cannot be installed, sacdfs
  logs a warning and goes on without it. On aarch64 the same list is installed (without
  `iopl` and `ioperm`, which do not exist there); a process on another ABI is killed. Tested on x86_64,
  32-bit x86 and aarch64 (`tests/deny_list.rs`).

The reasons for each of these choices are in the [design](design.md#deployment-on-a-nas-the-container)
and in [SECURITY.md](../SECURITY.md#privileges-of-the-mount-process), which also says what is planned.
All seven capabilities were shown to be needed by leaving each out in turn, and NFS-Ganesha and smbd
were checked to refuse writes with their reduced sets
([record](notes/deployment-measurements.md#privileges-the-capability-drop-the-unmount-helper-and-the-deny-list-in-full)).

### SELinux

On Fedora and RHEL in enforcing mode the container runs under its normal label (`container_t`)
and mounts FUSE there. Only the images folder's label matters: `container_t` may read files
labelled `container_file_t` or `container_ro_file_t`. Any other label (a home folder, a Samba
share's `samba_share_t`) gives `/images: Permission denied`. Choose one:

- **Relabel the folder:** `:z` on the volume (`-v /path/to/images:/images:ro,z`), or `chcon -R -t
  container_ro_file_t`. This changes what other services on the host may read, so do not relabel
  a folder that other services or a network share use.
- **Label it `public_content_t`** and run `setsebool -P container_read_public_content on`.
- **Turn labelling off for this container:** `--security-opt label=disable`. The folder's labels
  stay as they are, and the container runs without SELinux confinement.

### Rootful or rootless

Docker on a NAS is rootful, and everything works there. Under rootless Podman, SMB works and NFS
does not: `open_by_handle_at(2)` needs `CAP_DAC_READ_SEARCH` in the host's user namespace, which a
rootless container does not have. Run it rootful (`sudo podman ...`) for NFS, or set `NFS=0` and
leave out `DAC_READ_SEARCH`.

Checked on 0.6.4 with Docker and rootful Podman on Ubuntu (AppArmor; x86_64 and arm64) and on
Fedora 44 (SELinux enforcing), and with rootless Podman for SMB.

## Settings

All settings are environment variables.

| Variable | Default | Meaning |
|---|---|---|
| `SACDFS_SOURCE` | `/images` | where the images are inside the container (mount the host directory here, read-only) |
| `SACDFS_FORMATS` | `dsf,wav` | `--format`: `dsf`, `wav` or both |
| `SACDFS_PAUSES` | (dropped) | `--pauses`: `dropped`, or `kept` to serve each track with its pause |
| `SACDFS_PCM_RATE` | (176400) | `--pcm-rate`: `88200`, `176400` or `352800` |
| `SACDFS_PCM_CUTOFF` | (40) | `--pcm-cutoff`: `40`, `30` or `wide` |
| `SACDFS_PCM_FILTER` | (precise; fast on 32-bit x86) | `--pcm-filter`: `precise` or `fast` |
| `SACDFS_PCM_GAIN` | (0) | `--pcm-gain` in dB, -60 to +24 |
| `SACDFS_FLATTEN` | `0` | `1` for `--flatten` |
| `SACDFS_MC_ALBUM_SUFFIX` | `1` | `0` for `--no-multichannel-album-suffix`: leave the album tag of the multichannel files as the disc has it, without ` (Multichannel)` (see [the client notes](#multichannel-copies-and-music-servers)) |
| `SACDFS_TAGS` | (none) | `--tags`: the tags directory inside the container, for example `/tags` (mount a host directory there; read-only is enough unless `SACDFS_MUSICBRAINZ` is on); see the [tags page](tags.md#your-own-tags---tags) |
| `SACDFS_MUSICBRAINZ` | `0` | `1` for `--musicbrainz`: look up discs without track titles, album or artist on MusicBrainz in the background, and write what matches to `SACDFS_TAGS`, which must then be mounted read-write. The container needs outbound HTTPS to musicbrainz.org. Off by default; see the [tags page](tags.md#in-the-background---musicbrainz) for what is sent |
| `SACDFS_LOOKUP_NAME` | `0` | with `SACDFS_MUSICBRAINZ=1`: `1` for `--musicbrainz=name` (also search by album and artist) |
| `SACDFS_LOOKUP_DURATIONS` | `0` | with `SACDFS_MUSICBRAINZ=1`: `1` for `--musicbrainz=durations` (also ask by the tracks' start times) |
| `SACDFS_SIDECARS` | (`default`) | `--sidecars`: which folder art, scans and playlists are passed through next to the images, for example `default,cue` or `none` ([user guide](user-guide.md#sidecar-files-art-scans-playlists)) |
| `SACDFS_AREAS` | (`both`) | `--areas`: `both`, `stereo` or `multichannel`, which areas of a disc to show. The other area is left out of the files, the upsampled view and `SACDFS_FLATTEN`, so that players that scan both folders show each disc once. A disc that has only the other area still shows that one. A value other than these three stops the container with the reason in the log |
| `SACDFS_UPSAMPLE` | (off) | `--upsample`: also show each disc's stereo area as DSD128, DSD256 and/or DSD512 DSF files: `dsd128`, `dsd256`, `dsd512` or a comma-separated list. A file is made, into a cache folder, when its audio is first read. Linux x86_64 and aarch64, macOS and Windows x86_64 ([user guide](user-guide.md#listening-in-dsd128-dsd256-and-dsd512---upsample)) |
| `SACDFS_UPSAMPLE_CACHE`, `SACDFS_UPSAMPLE_CACHE_GB`, `SACDFS_UPSAMPLE_KEEP_FREE_GB`, `SACDFS_UPSAMPLE_WAIT`, `SACDFS_UPSAMPLE_RENDERS` | (as the options) | with `SACDFS_UPSAMPLE`: `--upsample-cache` (the folder, by default `upsample` under `/cache`; keep it on a volume), `--upsample-cache-gb`, `--upsample-keep-free-gb`, `--upsample-wait` and `--upsample-renders` ([options](options.md)) |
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
| `SMB_USER` | (required unless `SMB_GUEST=1` or `SMB=0`) | a user name: the share then needs it and `SMB_PASSWORD` (or `SMB_PASSWORD_FILE`), and refuses guests. With neither this nor `SMB_GUEST=1` the entry point refuses to start SMB |
| `SMB_GUEST` | | `1` to allow guest access on purpose when `SMB_USER` is unset. Ignored (with a warning) when `SMB_USER` is set |
| `SMB_PASSWORD` / `SMB_PASSWORD_FILE` | | the password, or a file holding it (for Docker or Podman secrets) |
| `SMB_NAME_MAPPING` | `sfm` | how names with characters Windows forbids are shown; see [below](#file-names-over-smb) |
| `SMB_LOG_LEVEL` | `1` | Samba's `log level`: a number from 0 to 99; anything else is ignored with a warning, and `1` is used |
| `SMB_EXTRA_GLOBAL` | | extra lines for smb.conf's `[global]` section (for example `server min protocol = SMB3`); several lines are taken, one setting per line, ending in LF, CRLF or CR. From a line that opens a section (starts with `[`) on, the value is ignored, with a warning |
| `NFS_CLIENTS` | (required unless `NFS=0`) | who may mount over NFS: a comma-separated list of hosts, networks (`192.0.2.0/24`) or `*`. Unset, the entry point refuses to start NFS; `*`, `0.0.0.0/0` or `::/0` starts with a warning |
| `NFS_LOG_LEVEL` | `EVENT` | NFS-Ganesha's log level: `NULL`, `FATAL`, `MAJ`, `CRIT`, `WARN`, `EVENT`, `INFO`, `DEBUG`, `MID_DEBUG` (or `M_DBG`) or `FULL_DEBUG` (or `F_DBG`), in any case; anything else is ignored with a warning, and `EVENT` is used |

The shares are always read-only, and every NFS client is mapped to the `nobody` user
(`all_squash`), which is all a read-only share needs.

### Who can reach the shares

The container does not start a share that would be open to everyone by default. SMB needs a user
or an explicit choice of guest access, and NFS, which has no passwords (`sec=sys`), needs a list of
clients. Without them the entry point exits with one of these messages:

- `SMB: neither SMB_USER nor SMB_GUEST=1 is set ...`: set `SMB_USER` and `SMB_PASSWORD` (or
  `SMB_PASSWORD_FILE`) to require a login, or `SMB_GUEST=1` to say that guest access is meant, or
  `SMB=0` to run without SMB. `SMB_GUEST=1` changes nothing else.
- `NFS: NFS_CLIENTS is not set ...`: list the hosts or networks that need the export
  (`NFS_CLIENTS=192.0.2.0/24`), or `NFS_CLIENTS=*` to say that every host is meant, or turn NFS off
  with `NFS=0`.

`NFS_CLIENTS` with a `*`, `0.0.0.0/0` or `::/0` in it still starts, and the log warns about it at
every start.

Publishing the ports on one address only (`-p 192.0.2.10:445:445`) or a firewall also limits who
can reach them.

**Upgrading from 0.11 or earlier:** a container that ran with neither setting stops at start with
the message above. The [installer](install/installer.md#who-can-reach-the-shares) sets both when you
run it again. By hand, add `SMB_GUEST=1` and `NFS_CLIENTS=*` to keep today's behaviour, or set the
user and the clients you want.

## Memory

The default cache of 32 MiB (`SACDFS_CACHE_MB`, `--cache-mb`) suits a NAS; under a memory limit
below 256 MiB it is 16 MiB ([Under a memory limit](#under-a-memory-limit)). The cache holds decoded
frames, so that a client re-reading the same part of a file does not decode it again. Players
read ahead, so a small cache costs little: 32 MiB is the smallest size that reads, seeks and scans
within 5 % of a 256 MiB cache. At 16, several fast readers of one image are about 10 % slower, and
below that WAV straight reads slow down several times.

Peak resident memory of sacdfs with five discs (186 files), measured on 0.4.1; later versions use
the same or less:

| `SACDFS_CACHE_MB` | An import that reads the start, middle and end of each file | A scan that reads the first and last 128 KiB of each file |
|---|---|---|
| `8` | 21 MiB | 23 MiB |
| `32` (default) | 45 MiB | 46 MiB |
| `256` | 108 MiB | 66 MiB |

What to plan for, with the default cache:

- **A scan that reads only the ends of files** stays under 50 MiB on a small library.
- **A scan that reads whole files,** which a media server does when it analyses or re-imports its
  library, holds more: more readers at once hold more frames, and WAV holds more than DSF. One
  scanning server peaks near 100 MiB on a library of about 400 images, and four scanners at once
  add about 30 MiB. Real servers on a NAS showed 160 MB for a Plex scan that read 18 GiB over 801
  files, 85 MB for a Roon import and 72 MB after 2.4 days of Roon running.
- **Every image beyond about 400** adds about 53 KiB for its listing
  ([Small NAS: sizing](#small-nas-sizing)).
- **Idle:** after 60 s without reads sacdfs gives the cache and its decoders back, to about
  11 MiB on a small library. With no memory limit, what the listing holds is not given back, so
  the idle size grows with the library: 39 MiB on a 395-image library.

The cache never passes `SACDFS_CACHE_MB`; the rest of sacdfs takes about 13 MiB, a little more
for each image listed and each frame decoded at once. Limiting open images
(`SACDFS_MAX_OPEN_IMAGES`) makes no measurable difference: an open image costs about 30 KB. The
measurements are in [the record](notes/deployment-measurements.md).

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

An option you set yourself always wins. The cache is 32 MiB from 256 MiB up because 16 MiB made
whole-file WAV copies over SMB 12 to 31 % slower at limits of 256 and 512 MiB.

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
that goes on taking whatever is freed can still get something killed, sacdfs and the container
included.

**What to expect**, with libraries of 1,600 to 20,000 images
([record](notes/deployment-measurements.md#memory-under-a-limit)):

- **In the container at 256 MiB, default settings,** a client could list and read the attributes
  of every file of 5,000 images at a peak of 146 MiB for the whole limit, and of 20,000 images
  at 195 MiB, with no errors, while a player played a 6-channel WAV. Before 0.5.0 (no budget for
  listings), 5,000 images at 256 MiB got the container killed.
- **Lower limits.** With 5,000 images, listing worked at 128 and 96 MiB. At 64 MiB the results
  varied, from success to a kill, as the startup warning says can happen.
- **A refused request.** `ENOMEM` reaches a local client as is. Samba and NFS-Ganesha pass it on
  as a server error, and Linux clients report `Remote I/O error`, at once and with no retry. A
  file already open goes on being read, and everything works again once memory is back.
- **Many fast readers over SMB: a known limit.** At 256 MiB, 4 to 8 readers copying 6-channel
  WAVs as fast as they could worked (peaks of 120 and 166 MiB). With 16, the kernel killed
  Samba's process for the client, because Samba held over 100 MiB of reads, which sacdfs can't
  free. The container stayed up. For that many fast readers, raise the limit.
- **`--tags` with large covers** makes listings much slower under a tight limit (about 68 s a
  pass against 3 s for 5,000 images with 400 KiB covers), because dropped images read their
  covers again.
- **After an out-of-memory kill** with `--restart=always`, sacdfs served again about 2 s later.

## Small NAS: sizing

What a small NAS needs for the container. The figures are limits for the container, not the RAM
of the whole box: a NAS's own services need their share, and whole-box sizes were not tested.

| | CPUs | Limit for sacdfs plus Samba | Library |
|---|---|---|---|
| Minimum | 2 E-cores (machine A below) | 256 MiB | up to about 1,800 images in memory; larger libraries work, and read TOCs again ([Under a memory limit](#under-a-memory-limit)) |
| Recommended | 4 cores | 512 MiB | up to about 3,600 images in memory, and larger libraries the same way |

Add about 40 MiB if NFS is on (`NFS=1`, the default). To set such a limit: `podman run --cpus 2
--memory 256m ...` (or `docker run`, with the same options).

**Sizing rule with no limit set.** 100 MiB (the peak while scanning, up to about 400 images, with
the default cache of 32), plus 53 KiB for every image beyond those, plus 30 MiB if four scanners
run at once. The rule is an upper estimate: it came out 10 to 35 MiB above the measured sizes at
2,000, 3,500 and 5,000 images. `SACDFS_FORMATS=dsf` cuts the memory of the listing by about a
third.

**Do not go below 256 MiB.** With 395 images on 2 cores, 128 MiB survived every scan, 96 MiB
played but was killed by a whole-file scan, and 64 MiB was killed during playback. An
out-of-memory kill takes down the whole service (sacdfs, Samba and NFS) until the runtime restarts
the container.

**Playback speed.** One player reading as fast as it can, 6-channel DST, default cache, no other
load, in times real time. Machine A is the E-cores of a mobile Intel Core i9, with the client on
the same host; machine B is the E-cores of a 15 W Intel Core i5 in a NAS, with the client on
another host over wired SMB. Neither is an N100.

| 6-channel | 2 cores, 256 MiB, A | 4 cores, 512 MiB, A | 4 cores, 512 MiB, B | 2 cores, 256 MiB, B |
|---|---|---|---|---|
| DSF | 11.8 | 22.0 | 17.1 | 9.1 |
| WAV | 9.7 | 18.3 | 14.1 | 7.5 |

On 2 cores and 256 MiB, one or two players of stereo or 6-channel DST, as DSF or WAV, had no late
reads with a 0.25 s buffer.

**A whole-file scan beside a player.** sacdfs lets the player go first: a 6-channel WAV player
beside 1 or 4 clients that read whole files (a library import that copies or fingerprints them)
holds real time, at most 0.75 s behind on a NAS with a Core i5-1235U over SMB and NFS, and a scan
alone runs as fast as before. One run of seven with four scanners on 2 cores fell to 0.88 times
real time. A player that buffers ahead (8 to 64 MiB read at once, then in real time) counts as a
scanner until its pace settles and is not hurt. Roon, Plex and other real players doing the same
were not tested.

**Idle.** sacdfs used 0.007 % of a CPU and woke 1.5 times a second, with no reads of the images,
so sacdfs itself does not keep a disk awake. Not tested: a connected client that polls listings,
and `--tags`.

**Mount time.** sacdfs lists every image before it mounts. On a model of a single hard disk with
nothing cached, a library of 122,676 files took 194 s. The container waits `SACDFS_MOUNT_TIMEOUT`
seconds (default 300) for the mount; raise it, and the health check's start period with it, for a
larger library on slow disks.

The figures were measured on 0.4.1 ([record](notes/deployment-measurements.md#small-nas-sizing-the-rigs-and-the-whole-file-scan-runs)).

## Starting playback on a slow CPU

On a CPU that decodes 6-channel DST only about twice as fast as it plays (a 32-bit Atom NAS),
playback holds once it runs, but starting a track can stutter for a few seconds: the player asks
for its first seconds as fast as it can, to fill its buffer. sacdfs therefore decodes the start
of a track ahead. Once a player that began at the start of a file reads on past its first 1 MiB,
the next frames, up to 8 s of audio (`--start-burst-secs`), are decoded on all decoder threads.
It does this only where it measures that it decodes slower than players read (`--start-burst`,
3.5 times real time). A library scan or a tagger, which reads a file's head and leaves, starts
none.

- **What it does:** with 6-channel DST decoding at about 2 times real time, the playback stalled
  in the first 25 s of a DSF track fell from between 5.6 and 14.9 s to under 1 s. For WAV it fell
  from about 15 s to between 3.6 and 9.5 s.
- **`--threads`** sets how many frames decode at once: on a 2-core Atom with Hyper-Threading, 4 is
  right.
- **`--cache-mb`:** the decode-ahead stays within a quarter of the cache. At the default 32 MiB
  that is about 4 s of 6-channel DSF and the full 8 s of stereo; `--cache-mb 64` or 128 gives
  6-channel files all 8 s. With a cache under about 7 MiB it is off.
- **6-channel WAV on such a CPU** is made at only 1.05 to 1.4 times real time, so its start still
  stalls: a CPU that decodes slower than a player asks can only serve it at its own speed. Serve
  `dsf` there (6-channel DSF decodes at 1.7 to 1.9 times real time), or set `--pcm-rate 88200`,
  which cut the time to make the audio by about 12 %. See also
  [Players that scan the library](#players-that-scan-the-library-mpd-moode-volumio-jellyfin-plex).
- **A second player** starting while a first is playing is not helped: the decode-ahead does not
  start while another reader is playing.
- **Going back to a track** is fast: sacdfs keeps the most recently read file heads (up to half
  the cache, at most 32 MiB) when it is idle, because a player re-reads the album's heads at each
  track start.

These figures come from replays of a player's recorded reads on fast cores held to a fraction of
a CPU. Neither a real player nor an Atom was measured ([record](notes/slow-cpu-playback.md)).

## Players on the same host (no SMB hop)

A player that runs on the same host as sacdfs's container (Jellyfin, Navidrome, Lyrion or MPD as
containers, or as TrueNAS apps) can read sacdfs's mount directly, with no SMB or NFS in between.
The mount is shared through a directory on the host:

```text
 host directory /mnt/pool/apps/sacdfs-mnt
   sacdfs container:  bound over /srv, rshared   -> sacdfs mounts /srv/sacd, which appears on the host
   player container:  bound at /music, ro,rslave -> the player reads /music/sacd
```

- **sacdfs's container** binds an empty host directory over `/srv` with `rshared` propagation.
  sacdfs mounts at `/srv/sacd` as always, and the mount appears in the host directory as `sacd`.
- **The player** binds the **same directory** (the parent of `sacd`), read-only, with `rslave`
  propagation, and its library is `/music/sacd`. Each new mount of sacdfs (after a restart, an
  update, a crash) then shows up in the player by itself.
- **Don't bind `sacd` itself, nor the directory without `rslave`.** Either way the player keeps
  the mount it saw when it started. When sacdfs restarts, that mount is dead in the player
  (`Transport endpoint is not connected`, or files not found) until the player is restarted, and
  every stop of sacdfs waits for the runtime's stop timeout.
- **Start sacdfs before the player.** While sacdfs is not mounted, the entry point leaves the
  mount point `sacd` with mode 000, so a player or share that starts first gets an access error
  there, not an empty folder that it could take for an empty library.
- **SMB and NFS still work** from the same container, for other clients; turn them off with
  `SMB=0` and `NFS=0` if only same-host players read it.
- **Any user can read it:** the container's sacdfs runs with `--allow-other`, every file is
  `r--r--r--` and every folder `r-xr-xr-x`.
- **Rootful only.** Under rootless Podman the mount reached neither the host nor another rootless
  container of the same user.
- **The host directory must be on a mount with shared propagation.** Check it with
  `findmnt -o TARGET,PROPAGATION -T DIR` (`shared`), or, where there is no `findmnt`, with
  `grep " DIR " /proc/self/mountinfo` (`shared:N` among the optional fields). Without it,
  sacdfs's mount reaches neither the host nor the player. systemd makes the root mount shared, so
  most Linux hosts have it; NAS systems differ:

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

  The workaround was run on ASUSTOR ADM 5.1.4 in a VM with plain mount namespaces, not with Docker
  or Podman on such a host
  ([record](notes/deployment-measurements.md#the-workaround-where-propagation-is-not-shared)).

With Docker or Podman, run sacdfs as under [Docker or Podman](#docker-or-podman) with one more
volume, and bind the same directory into the player (on SELinux hosts add `--security-opt
label=disable` to both containers):

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
mkdir -p /srv/sacdfs-mnt
docker run -d --name sacdfs ... -v /srv/sacdfs-mnt:/srv:rshared sacdfs
docker run -d --name jellyfin ... -v /srv/sacdfs-mnt:/music:ro,rslave jellyfin/jellyfin
# library folder in the player: /music/sacd
```

In one Compose file, make the player wait for sacdfs's health check:

```yaml
services:
  sacdfs:
    # facts:release repo=dsd-toolbox/sacdfs fmt='image: ghcr.io/dsd-toolbox/sacdfs:{version}'
    image: ghcr.io/dsd-toolbox/sacdfs:0.12.4
    # /facts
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
      # start_interval: 2s   # Docker 25 and a Compose that knows it: see below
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

Without `start_interval`, the player waits for sacdfs's first regular health check, up to 30 s
after the mount. With `start_interval` the check runs every 2 s while sacdfs starts, so the player
starts a few seconds after the mount. It is commented out because an older Compose refuses the
whole file (2.17.3 and 2.19.1 did; 2.29.1 accepts it), and NAS systems often lag behind Docker's
releases.

**On TrueNAS,** install the two as one custom app with this YAML, or as two custom apps that bind
the same dataset; TrueNAS does not order separate apps at boot. Put the host directory in a
dataset of its own (for example `pool/apps/sacdfs-mnt`), not one that TrueNAS shares. TrueNAS's
catalog apps (Plex, Jellyfin, Navidrome from Discover Apps) have no propagation setting for host
paths, so they need a restart after each restart of sacdfs: install the player as a custom app
with `ro,rslave` instead.

**When sacdfs restarts,** a player bound with `ro,rslave` gets the tree back by itself and needs
no restart:

| What happened to sacdfs | What the player sees | For how long |
|---|---|---|
| Restarted, recreated, or moved to a new image | an empty `sacd` folder, then the tree | 0.3 to 2.5 s |
| Stopped, then started | an empty folder | while it is stopped |
| Killed, and started again by the restart policy | `Transport endpoint is not connected`, then the tree | 0.4 to 2.7 s |
| Restarted while a file is open (a track playing) | the open file reads on for up to the stop timeout, then fails with an I/O error | 10 to 12 s |

An open file does not survive a restart: an update while something plays cuts that track, where
the [Linux SMB and NFS clients](#smb-and-restarts) read on. If the container is removed after a
kill and not started again, a dead mount stays in the host directory until sacdfs starts there
again or `umount -l` removes it.

**What a player does while sacdfs is away** depends on the player. Navidrome 0.64.2, scanning
while the folder was empty, removed every track and album from its lists; the next scan with
sacdfs back restored them with the same ids, stars and play counts. Keep its periodic scans off
or rare (`ND_SCANSCHEDULE: "0"` above). Jellyfin 12.4 kept its library through such a scan, but
refuses to add a library folder that does not exist yet. Tested on TrueNAS SCALE 25.10 (Docker)
and Fedora 45 (rootful Podman); Roon and Plex were not tested this way
([record](notes/deployment-measurements.md#same-host-players-restarts-and-what-players-did)).

**Direct mount or SMB on the same NAS?** Use the direct mount where the player allows it. A
Navidrome import of 416 images took 45 s through the direct mount and 62 s through sacdfs's SMB
share on the same NAS, and SMB cost sacdfs 223 s of CPU against 3 s, because the kernel SMB client
reads ahead about 600 KB of every file where the player needs a few hundred bytes of header and
tags. Both routes read faster than any track plays
([record](notes/deployment-measurements.md#direct-mount-or-smb-on-the-same-nas)).

### Roon on the same NAS

Roon's "Add network share" has no port field, so it needs SMB on port 445, and Roon's container
needs the right to mount SMB. Serve `dsf` only (`SACDFS_FORMATS: dsf`), or every track appears
twice. The steps, what Roon does with the share, and the problems you may meet are in the
[Roon guide](install/roon.md); the notes on what was tested are in the
[client notes](clients.md#roon).

## Mounting the shares on clients

`nas` is the address or name of the container. The SMB share is `sacd` and the NFS export `/sacd`
(`SHARE_NAME`). A Linux client has a step-by-step guide; for a Mac or a Windows PC, this section
is the guide.

### Linux

The steps, with a password file for `SMB_USER` and the `/etc/fstab` lines, are in the
[Linux client guide](install/linux-client.md). In short:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sudo mount -t nfs4 -o ro,vers=4.2 nas:/sacd /mnt/sacd
sudo mount -t cifs //nas/sacd /mnt/sacd -o ro,guest,vers=3.1.1
```

**Add `rsize=262144` to an SMB mount that a player scans or that copies files.** By default the
kernel client reads 4 MiB at a time and reads ahead 8 MiB, so it fetches far more audio than a tag
reader asks for, and sacdfs decodes all of it. With `rsize=262144` a header-and-tags scan made
sacdfs serve 262 KB per file instead of 1,835 KB and use about a seventh of the CPU; copies of WAV
files ran at 101 to 109 MB/s instead of 51 to 81, and a player's reads were unchanged. If every
client is Linux, the share can set it for all of them: `SMB_EXTRA_GLOBAL=smb2 max read = 262144`.
Windows needs no setting, and macOS was not measured
([record](notes/deployment-measurements.md#rsize-on-an-smb-mount)).

File managers open `smb://nas/sacd` directly.

### On other ports

If the container publishes other ports, give them to the client:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sudo mount -t nfs4 -o ro,vers=4.2,port=12049 nas:/sacd /mnt/sacd
sudo mount -t cifs //nas/sacd /mnt/sacd -o ro,guest,vers=3.1.1,port=10445
smbclient //nas/sacd -p 10445 -U music        # or smb://nas:10445/sacd in a file manager
```

On macOS, NFS takes `port=12049` in its `-o` options and SMB takes `smb://nas:10445/sacd`. On Windows
11 build 26200, `net use` took `/TCPPORT:10445`; if your Windows build refuses, give the container
port 445 ([TrueNAS SCALE](#truenas-scale) lists the ways).

### macOS

- **SMB:** Finder, Go, Connect to Server (⌘K), `smb://nas/sacd`; "Connect as Guest", or the
  `SMB_USER` name and password.
- **NFS** (macOS speaks NFS 4.0): `sudo mount -t nfs -o vers=4,ro,resvport nas:/sacd /Volumes/sacd`
  after `sudo mkdir /Volumes/sacd`; or Finder's Connect to Server with `nfs://nas/sacd`.
- **Use NFS for a Mac that plays while it copies.** Over SMB, a player beside four copies waited
  0.7 to 2.9 s for its worst read, against 9 to 55 ms over NFS; copies take the same time over
  both. No Samba setting tried helped
  ([record](notes/deployment-measurements.md#macos-smb-beside-copies)).
- **After a restart of the container** an SMB mount on macOS drops and has to be mounted again
  ([SMB and restarts](#smb-and-restarts)).
- **Accented names over SMB:** a name opened by the spelling macOS lists always works. A name
  with accents opened by its precomposed spelling (from a player's database, a playlist, a typed
  path) can fail while macOS has that folder's listing cached. No server setting changes it;
  `dir_cache_off=yes` under `[default]` in `~/Library/Preferences/nsmb.conf` on the Mac does
  ([client notes](clients.md#macos)).

All of this was measured on macOS in a VM on Apple hardware, from the command line; not on a
physical Mac, and not with Finder or player apps.

### Windows

Explorer: `\\nas\sacd`, or map it to a drive letter: `net use S: \\nas\sacd /persistent:yes`
(add `/user:music *` to be asked for the `SMB_USER` password).

Current Windows versions refuse guest access to SMB shares (Windows 11 24H2 and later, and
the Enterprise and Education editions of Windows 10 and 11). Set `SMB_USER` and
`SMB_PASSWORD` for Windows clients rather than relaxing that policy.

### Media servers in containers on a client host

If sacdfs runs on a host and a container on that host (Jellyfin, Plex, MPD) reads its mount, bind
the mount point's parent directory with `rslave`, not the mount point itself:

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
# sacdfs mounted at /srv/sacd/music; bind /srv/sacd, not /srv/sacd/music
podman run -v /srv/sacd:/media:ro,rslave ...
```

Otherwise the container keeps its own copy of the mount: after sacdfs restarts, every read in
that container fails or goes to the old process. In Compose: `- /srv/sacd:/media:ro,rslave`. With
sacdfs in a container of its own on the same host, see
[Players on the same host](#players-on-the-same-host-no-smb-hop).

### Players that scan the library (MPD, moOde, Volumio, Jellyfin, Plex)

**Serve `dsf` only (`SACDFS_FORMATS=dsf`) to a library that MPD or Jellyfin scans,** unless a
client needs WAV files. Both probe each file through FFmpeg, which reads 5 to 9 MB of a WAV file,
and sacdfs must convert those megabytes from the image although the tags and duration are in the
first bytes. A DSF file costs a fraction of that:

| First scan | With `dsf` | With `dsf,wav` |
|---|---|---|
| MPD, 93 tracks | 0.55 s, 1.6 CPU-seconds in sacdfs | 5.6 s, 19 CPU-seconds |
| Jellyfin, 93 tracks | 17.9 MiB served, 1 CPU-second | 648.5 MiB served, 24 to 26 CPU-seconds |

- **On a slow NAS the difference decides whether a scan is usable.** With sacdfs held to 0.12 of a
  CPU, a first scan of three discs took MPD about 1 s with `dsf` and 70 to 75 s with WAV, and
  Jellyfin 38 s against 139 to 154 s. The scan also competes with playback.
- **Navidrome** reads only about 0.2 MB of each WAV file and needs no change. MPD's incremental
  updates read nothing.
- **If some other client needs WAV files,** run a second container (or mount) with `dsf,wav` for
  it.
- **Turn off analysis that reads every file,** or expect the load: Jellyfin's LUFS normalisation
  reads every file about twice, and Plex's nightly deep analysis reads every file once
  ([client notes](clients.md#jellyfin)).

The measurements are in
[the record](notes/deployment-measurements.md#mpd-and-jellyfin-scans-and-slow-nas-cpus).

### Multichannel copies and music servers

Navidrome, Lyrion, MPD and MinimServer showed a disc's Stereo and Multichannel copies as one
album, with each track up to four times. So sacdfs adds ` (Multichannel)` to the album tag of the
multichannel files by default, and the servers list two albums. Set `SACDFS_MC_ALBUM_SUFFIX: "0"`
to keep the disc's album name, then rescan: the files' modification times do not move when you
switch.

**Plex: turn on "Prefer local metadata"** (library settings, Advanced), or use the "Plex Personal
Media" agent. Plex's default music agent replaces each album's title with the title of the
release it matches online, so both copies show under the same name. For an existing library,
turn the setting on and run "Refresh All Metadata" ([client notes](clients.md#plex)).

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

The share cannot be written, and clients are told so: every file and folder has the read-only
attribute over SMB and no write bits over NFS, and the volume reports itself read-only. Size and
used space are the total of the image files found at mount, with 0 free, so `df` shows 100 % used,
as for any read-only medium.

- A file manager on gvfs may still offer to paste into a folder; the write is refused.
- A file copied with `cp` from a Linux SMB mount keeps the missing write bit: `chmod u+w` the copy
  to edit it.
- To serve files without the read-only attribute: `SMB_EXTRA_GLOBAL=map readonly = no`.

Measured on Linux clients; how Windows and macOS show the attribute was not tested
([record](notes/deployment-measurements.md#read-only-and-free-space-what-clients-are-told)).

### What a listing costs over SMB

Samba serves the share from the FUSE mount, so every SMB request becomes requests to sacdfs. The
container's Samba is set up to keep those few: `ls -lR` of 95 images (2,412 entries) costs sacdfs
1,765 requests, 0.73 per entry. The settings that matter to an operator:

- **Directory leases are off** (`smb3 directory leases = no`), so that a new image shows up. With
  leases, the Linux kernel client and Windows keep a folder's listing for as long as they use the
  folder, and Samba cannot tell them it changed, because the images change behind its back.
  Without leases a new image showed within seconds (Linux 0.4 to 1.7 s, Windows 5 to 8 s); with
  them, not within 150 s. The cost is small: nothing for the Linux kernel client, and about 13 % more
  requests for Windows Explorer's thumbnail pass.
- **To turn leases back on** for Windows, if new images are rare and may show late:
  `SMB_EXTRA_GLOBAL=smb3 directory leases = yes`. A Linux kernel client can opt out of leases on
  its own side with the mount option `nohandlecache`.
- **Free space** is asked of sacdfs at most once a minute (`dfree cache time = 60`).

macOS was not measured. The counts, and what each setting saves, are in
[the record](notes/samba-listing-cost.md).

**If you run your own Samba** on a sacdfs mount instead of the container, put the container's
settings in `smb.conf`. Without the first five, the same `ls -lR` costs four times the requests.
In `[global]`:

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

`vfs_default:VFS_OPEN_HOW_RESOLVE_NO_XDEV` is a Samba option meant for testing; a Samba that no
longer knows it ignores it.

## Client-side: images on hard disks over NFS

If you run sacdfs on a Linux client instead, over an NFS share of images on hard disks, this is
what to expect (measured with four players and a tagger on an emulated hard disk;
[record](notes/performance-measurements.md#client-side-where-the-slow-reads-come-from-71)):

- **Once a player is playing, its reads are fast:** under 0.5 ms each. sacdfs decodes 1 to 2 s
  ahead of each player, and the NFS client reads the image ahead of that.
- **Starting playback is what the disks slow down.** A cold seek reads the image several times,
  one disk seek each. When four players start at the same instant, a player's 2 s buffer is full
  after about 0.3 s, with single reads of up to 156 ms. This delays the start of a track, not the
  music once it plays.
- **Keep the defaults.** A larger NFS read-ahead, a smaller `rsize`, `nconnect=4`, `--threads 4`
  and `--cache-mb 1024` did not improve the start, and some made it worse.
- **What helps:** the seek index (on by default), with which a seek reads the image once instead
  of 3 to 5 times; more disks working at once, or a NAS cache that holds the images; and, best of
  all, running sacdfs on the NAS, where its reads of the image do not cross the network.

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
register NFS V4 on TCP` and a warning about `PR_SET_IO_FLUSHER`. They are harmless: the container has no
D-Bus (it is used only for Ganesha's admin interface) and no port mapper (NFS 4 clients do not ask
one), and the flusher setting matters only to a server that is written to. A unit run under systemd logs to the journal
(`journalctl -u sacdfs`). The exact log lines of the problems sacdfs reports, and what to do about each,
are in [Troubleshooting](troubleshooting.md).

## Upgrades and restarts

To move a running container to a new release, change its image to
`ghcr.io/dsd-toolbox/sacdfs:<version>` and recreate it. Keep the `/cache` volume: it holds the
seek index, with which a seek reads the image once instead of 3 to 5 times. A restart takes about
5 s, and the shares answer within about 7 s.

| Client | Across a restart or an upgrade |
|---|---|
| NFS (Linux kernel client, NFS 4.0 to 4.2) | open files read on; no remount |
| SMB, Linux kernel client and gvfs | open files read on, listings work; no remount |
| SMB, Windows 11 | a handle open during the restart fails; the mapped drive then works |
| SMB, macOS | **the mount drops; mount the share again** |
| A player on the same host, on the direct mount | the tree comes back by itself; an open file is cut ([above](#players-on-the-same-host-no-smb-hop)) |

### SMB and restarts

Linux and Windows clients reconnect by themselves. Plex on a kernel CIFS mount recovered by
itself too.

**A macOS client has to mount the share again** after a restart or an upgrade of the container
(Finder: Go, Connect to Server; or `mount_smbfs`). The mount drops without a hang, and mounting
again works at once. The cause is in the macOS client's own reconnect: the container's SMB service
is gone for a few seconds during a restart, and no server setting tried here changes what the
client does then. Seen on macOS 15.7 and 27.2 in VMs on Apple hardware, on 0.4.0 to 0.8.0.

After a restart the server's log shows `smb2srv_open_recreate_fn: ... NT_STATUS_NOT_FOUND` for
clients that try to reopen a file. That is expected: Samba cannot keep open files across its own
restart, under any setting. What was tried, including a fixed server name, is in
[the record](notes/deployment-measurements.md#smb-and-restarts-what-was-tried-on-the-server).

### NFS and restarts

An NFS client keeps its file handles across a restart of the container. After a NAS reboot or an
update, NFS clients go on reading the files they had open, and `stat` and `ls` of the same paths
work, with the same inode, modification time and size, without a remount. Tested on the Linux
kernel client with NFS 4.0, 4.1 and 4.2 under Docker and rootful Podman, for a restart, a stop
and start, and removing and recreating the container; CI repeats it on every pull request.

It works because the export has the same fixed filesystem id on every start and its file handles
carry no device number: a FUSE mount has no stable one
([design](design.md#deployment-on-a-nas-the-container)).

Two things do give "stale file handle":

- **An image whose file changed** (size or modification time) gets new file handles for its
  files, so a client holding an old one gets that error instead of other data. Other images'
  files are not affected, and the path itself works again at once.
- **The first start after an upgrade from 0.4.1 or earlier,** once. Remount, or reopen the file.

## systemd unit

Without a container, on a NAS or Linux host with systemd, sacdfs runs from the unit in the
release archive ([deploy/systemd/sacdfs.service](../deploy/systemd/sacdfs.service); steps in the
[NAS binary guide](install/nas-binary.md#start-at-boot-and-stop-safely)). The unit limits what
sacdfs may do with every systemd option that keeps the mount visible to the rest of the system.
`systemd-analyze security sacdfs` rates it 4.4 ("OK") with systemd 262, against 9.6 ("UNSAFE")
for a unit without these options; other systemd versions score slightly differently.

| Option | What it does |
|---|---|
| `CapabilityBoundingSet=CAP_SYS_ADMIN CAP_DAC_OVERRIDE CAP_SETPCAP` | sacdfs has only the right to mount (which it drops once the mount exists, with `CAP_SETPCAP`), and to read the images (and write the index cache and tags folders) whatever their owner and mode |
| `NoNewPrivileges=yes` | no setuid or file-capability program can raise its privileges. sacdfs mounts as root with `mount(2)`, not through the setuid `fusermount3` |
| `DevicePolicy=closed`, `DeviceAllow=/dev/fuse rw` | no device but `/dev/fuse` and the usual pseudo devices (`/dev/null`, `/dev/urandom`...) |
| `RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6` | the journal and systemd's notify socket, and MusicBrainz lookups (`--musicbrainz`) |
| `SystemCallFilter=~@clock @cpu-emulation @debug @module @obsolete @privileged @raw-io @reboot @swap`, `SystemCallErrorNumber=EPERM` | a deny list: those calls fail with `EPERM` |
| `SystemCallFilter=capset` | an exception to the deny list above (`capset` is in `@privileged`): sacdfs and its unmount helper give up capabilities with it, `CAP_SYS_ADMIN` once the mount exists. Without this line the helper cannot start under the unit (its `capset` fails, the log says `could not harden itself (step 3)`) and sacdfs keeps `CAP_SYS_ADMIN`, as before 0.9.1: found by running the unit on RHEL 9.8 |
| `SystemCallArchitectures=native`, `LockPersonality=yes`, `MemoryDenyWriteExecute=yes`, `RestrictNamespaces=yes`, `RestrictRealtime=yes`, `RestrictSUIDSGID=yes`, `ProtectClock=yes`, `ProtectHostname=yes` | each closes a kind of call sacdfs never makes |
| `Environment=XDG_CACHE_HOME=/var/cache`, `CacheDirectory=sacdfs` | the seek index cache in `/var/cache/sacdfs`, since a service has no `HOME` (`--index-cache` in `SACDFS_OPTIONS` overrides it). The installer's `--uninstall` deletes it. systemd before v235 ignores `CacheDirectory=`, and sacdfs makes the folder itself |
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

Checked with the 0.6.3 binary in VMs of Fedora 44, RHEL 10.1, TerraMaster TOS 7.0, Debian 12 with
UGREEN's kernel and ReadyNAS OS 6.10 (systemd 230 to 259): the unit started, the mount was visible
to other users on the host, every file was byte-identical, a stop removed the mount, and after a
`SIGKILL` systemd restarted sacdfs and the dead mount was cleared
([record](notes/deployment-measurements.md#the-systemd-unit-where-it-was-checked)). CI installs
with the unit and runs `systemd-analyze verify` on every pull request.

## Building the image

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
git clone https://github.com/dsd-toolbox/sacdfs && cd sacdfs
podman build --format docker -t sacdfs .      # or: docker build -t sacdfs .
```

`--format docker` keeps the health check, which the OCI image format has no field for. To install
the image on a NAS that cannot build, push it to a registry the NAS can pull from, or move it as a
file: `podman save sacdfs | gzip > sacdfs.tar.gz`, then `docker load < sacdfs.tar.gz` on the NAS.

- **CPU.** On x86_64 the build is for generic x86-64; the WAV converter already uses AVX2 where
  the CPU has it. On a NAS with an AVX2 CPU (most Intel and AMD CPUs since about 2015, including
  the Intel N100 family), `--build-arg RUSTFLAGS="-C target-cpu=x86-64-v3"` builds all of sacdfs
  for it. Do not run that build on an older CPU: it stops with an illegal-instruction error. On
  arm64 the build uses the toolchain's default target.
- **Bases.** The build stage is UBI 10 with its Rust toolchain. The runtime stage is Fedora 45,
  because UBI has no Samba or NFS server and NFS-Ganesha is not in RHEL at all
  ([design](design.md#deployment-on-a-nas-the-container)). Both are pinned by digest in
  `Containerfile`, and Dependabot proposes updates.
- **NFS-Ganesha** is Fedora's package, built again as part of the image with one fix that Fedora and
  the project itself do not have yet (`deploy/ganesha`): without it, a client that closes a file after
  a minute or more of silence can stop NFS for everybody. It adds about two minutes to a build. If the
  fix no longer applies to a newer package, the build stops and says so. The patch is in the image too,
  in `/usr/share/licenses/sacdfs`.
- **Security updates.** The runtime stage upgrades the base's packages as it is built (`dnf
  upgrade`), so an image has Fedora's fixes as of its build date, not of the pin. A weekly
  workflow (`image-scan.yml`) scans the latest published image and fails on High or Critical
  findings that have a fix.
- **Kernels.** The image brings its own `fusermount3`; only the FUSE side of the kernel is the
  host's. The container was tested on current kernels only.

### AcoustID and the container

The image does not carry Chromaprint's `fpcalc`, which `sacdfs tags fetch --acoustid` needs (a
lookup by audio fingerprint, run by hand or from cron, never by the mount; see the
[tags page](tags.md#by-audio-fingerprint---acoustid)). Fedora's `chromaprint-tools` needs FFmpeg's
libraries, which took a test image from about 409 MB to 800 MB: that doubles every pull for a
last-resort step few run. Instead:

- run `sacdfs tags fetch --acoustid` on a host that has `fpcalc` (Fedora: `dnf install
  chromaprint-tools`), with the same images and the tags directory the container reads; or
- build an image of your own on top of this one, with `RUN dnf -y install chromaprint-tools` in a
  Containerfile that starts `FROM` it. This was not run as such; the same install in the runtime
  stage was.

## See also

- [Install guides](install/README.md)
- [Troubleshooting](troubleshooting.md)
- [Performance](performance.md)
- [Clients](clients.md)
- [The measurement record](notes/deployment-measurements.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
