[sacdfs](../README.md) › [Documentation](README.md) › The container

# The container

The reference for sacdfs in a container: what it does, every setting, the rights it needs, who
can reach its shares, memory, how clients mount the shares, and what happens at a restart.

To install it, use the [installer](install/README.md), or the steps for
[Docker or Podman](install/docker-podman.md), [TrueNAS SCALE](install/truenas-scale.md) or
[Unraid](install/unraid.md). If something fails, see [troubleshooting](troubleshooting.md).

## What the container does

- It takes your images read-only from the host, at `/images`.
- sacdfs shows them as tracks at `/srv/sacd` inside the container.
- A Samba server (SMB, port 445) and an NFS-Ganesha server (NFSv4, port 2049) in the same
  container share that folder, read-only. The SMB share is `sacd`, the NFS export `/sacd`.
- A volume at `/cache` keeps the seek index, so seeks stay fast after an update.
- Everything logs to the container's log. A health check passes while the mount answers and
  both servers listen. If one of the three programs stops, the container stops, and the
  restart policy starts it again.

The servers are inside the container because a NAS's own file sharing cannot see a mount made
inside an app container. If the NAS already uses ports 445 and 2049, publish the container's
ports as 10445 and 12049, as `deploy/nas-compose.yaml` and the installer do.

## The published image

Each release publishes one image for x86-64 and ARM 64-bit:

<!-- docs-run: skip="needs a container engine and the GitHub CLI signed in" -->
```sh
# facts:release repo=dsd-toolbox/sacdfs fmt='docker pull ghcr.io/dsd-toolbox/sacdfs:{version}       # a release; :latest is the newest\ngh attestation verify oci://ghcr.io/dsd-toolbox/sacdfs:{version} -R dsd-toolbox/sacdfs'
docker pull ghcr.io/dsd-toolbox/sacdfs:0.12.2       # a release; :latest is the newest
gh attestation verify oci://ghcr.io/dsd-toolbox/sacdfs:0.12.2 -R dsd-toolbox/sacdfs
# /facts
```

The second line shows which commit and workflow built the image. Releases up to 0.7.2 were
published as `ghcr.io/aclater/sacdfs`. That name gets no new versions: change a container that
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
  ghcr.io/dsd-toolbox/sacdfs:latest
```

`192.0.2.0/24` stands for your own network: the address of your computer with the last number
replaced by `0/24`. The steps, with a check that it works, are in the
[Docker and Podman guide](install/docker-podman.md).

- **Podman** needs the health check on the command line:
  `--health-cmd /usr/local/bin/healthcheck.sh --health-interval 30s --health-timeout 10s
  --health-start-period 300s --health-retries 3`. Docker reads it from the image.
- **Fedora and RHEL (SELinux):** write `--security-opt label=disable` in place of
  `apparmor=unconfined` ([SELinux](#selinux)).
- **Compose:** [deploy/nas-compose.yaml](../deploy/nas-compose.yaml) is the same container as
  a Compose file, on ports 10445 and 12049 ([guide](install/docker-podman.md#compose)).

### TrueNAS SCALE

sacdfs is in the community train of the TrueNAS apps catalog. TrueNAS's own SMB and NFS
services hold ports 445 and 2049. Either use other ports, or let TrueNAS's own SMB service
share sacdfs's files on port 445. Both ways are in the
[TrueNAS guide](install/truenas-scale.md).

## Settings

All settings are environment variables. A value in brackets is the default of the sacdfs
option behind it ([options](options.md)).

| Variable | Default | Meaning |
|---|---|---|
| `SACDFS_SOURCE` | `/images` | where the images are inside the container |
| `SACDFS_FORMATS` | `dsf,wav` | `--format`: `dsf`, `wav` or both |
| `SACDFS_PAUSES` | (dropped) | `--pauses`: `dropped` or `kept` |
| `SACDFS_PCM_RATE` | (176400) | `--pcm-rate`: `88200`, `176400` or `352800` |
| `SACDFS_PCM_CUTOFF` | (40) | `--pcm-cutoff`: `40`, `30` or `wide` |
| `SACDFS_PCM_FILTER` | (precise) | `--pcm-filter`: `precise` or `fast` |
| `SACDFS_PCM_GAIN` | (0) | `--pcm-gain` in dB, -60 to 24 |
| `SACDFS_FLATTEN` | `0` | `1` for `--flatten` |
| `SACDFS_MC_ALBUM_SUFFIX` | `1` | `0` leaves ` (Multichannel)` off the album tag of multichannel files |
| `SACDFS_SIDECARS` | (default) | `--sidecars`: which cover art and other files show next to the tracks |
| `SACDFS_TAGS` | (none) | `--tags`: the folder of your tags files inside the container, for example `/tags` ([tags](tags.md)) |
| `SACDFS_MUSICBRAINZ` | `0` | `1` for `--musicbrainz`. The tags folder must then be writable, and the container needs to reach musicbrainz.org |
| `SACDFS_LOOKUP_NAME`, `SACDFS_LOOKUP_DURATIONS` | `0` | with `SACDFS_MUSICBRAINZ=1`: `1` also searches by album and artist, or by track times |
| `SACDFS_UPSAMPLE` | (off) | `--upsample`: `dsd128`, `dsd256`, `dsd512` or several with commas |
| `SACDFS_UPSAMPLE_CACHE`, `SACDFS_UPSAMPLE_CACHE_GB`, `SACDFS_UPSAMPLE_KEEP_FREE_GB`, `SACDFS_UPSAMPLE_WAIT`, `SACDFS_UPSAMPLE_RENDERS` | (as the options) | the `--upsample-*` options. The cache folder is `upsample` under `/cache` by default |
| `SACDFS_CACHE_MB` | (32) | `--cache-mb`. Leave it out on a NAS ([Memory](#memory)) |
| `SACDFS_LISTING_MB` | (no bound) | `--listing-mb`: memory for what listed images hold ([Under a memory limit](#under-a-memory-limit)) |
| `SACDFS_THREADS` | (one per CPU) | `--threads`: decoding threads |
| `SACDFS_START_BURST`, `SACDFS_START_BURST_SECS` | (3.5, 8) | `--start-burst`, `--start-burst-secs` ([Starting playback on a slow CPU](#starting-playback-on-a-slow-cpu)) |
| `SACDFS_MAX_OPEN_IMAGES` | (64) | `--max-open-images` |
| `SACDFS_REQUEST_TIMEOUT` | (30) | `--request-timeout` in seconds: a read that waits longer for the images fails and is logged, so a stalled disk does not hang the client |
| `SACDFS_STOP_GRACE` | (10) | `--stop-grace` in seconds. Keep the container's stop timeout at least 10 s longer |
| `SACDFS_MOUNT_TIMEOUT` | `300` | seconds the container waits for sacdfs to mount. Raise it, and the health check's start period, for a very large library on slow disks |
| `SACDFS_INDEX_CACHE` | `/cache` | `--index-cache`; `off` keeps none |
| `SACDFS_VERBOSE` | `1` | `0` warnings only, `1` (`-v`), `2` (`-vv`) |
| `SMB` | `1` | `0` turns the SMB server off |
| `NFS` | `1` | `0` turns the NFS server off |
| `SHARE_NAME` | `sacd` | the SMB share name and the NFS export path |
| `SMB_USER` | (none) | the user who may log in. Needs a password |
| `SMB_PASSWORD`, `SMB_PASSWORD_FILE` | (none) | the password, or a file that holds it |
| `SMB_GUEST` | (off) | `1` allows access without a login, when `SMB_USER` is not set |
| `SMB_NAME_MAPPING` | `sfm` | how names with characters Windows forbids are shown ([File names over SMB](#file-names-over-smb)) |
| `SMB_LOG_LEVEL` | `1` | Samba's log level, 0 to 99 |
| `SMB_EXTRA_GLOBAL` | (none) | extra lines for the `[global]` section of Samba's settings |
| `NFS_CLIENTS` | (none) | who may mount over NFS: hosts or networks with commas between them, or `*` |
| `NFS_LOG_LEVEL` | `EVENT` | NFS-Ganesha's log level, for example `DEBUG` |

The shares are always read-only.

### Who can reach the shares

The container does not start a share that is open to everyone unless you say so.

- **SMB** needs `SMB_USER` with a password, or `SMB_GUEST=1`. With neither, the container
  stops with `SMB: neither SMB_USER nor SMB_GUEST=1 is set`.
- **NFS** has no passwords, so it needs the list of clients in `NFS_CLIENTS`, for example
  `192.0.2.0/24`. Without it the container stops with `NFS: NFS_CLIENTS is not set`. `*` means
  every host and is accepted, with a warning in the log.
- `SMB=0` or `NFS=0` turns a server off.

Windows 11 (24H2 and later) refuses SMB shares without a login, so set a user for Windows
clients.

**Updating from 0.11 or earlier:** a container that had neither setting no longer starts. Run
the [installer](install/installer.md#who-can-reach-the-shares) again, which sets both, or add
the settings by hand. `SMB_GUEST=1` and `NFS_CLIENTS=*` keep the old behaviour.

## Privileges

The container drops every capability and adds back the seven it needs. The Compose files, the
TrueNAS app and the Unraid template do this already. It is never run with `--privileged`.

| What | Why |
|---|---|
| `--device /dev/fuse` | sacdfs is a FUSE file system |
| `SYS_ADMIN` | to mount it |
| `DAC_OVERRIDE` | to read the images whoever owns them on the host |
| `DAC_READ_SEARCH` | the NFS server opens files by file handle. Not needed with `NFS=0` |
| `SETUID`, `SETGID` | the SMB server acts as the user who connects |
| `NET_BIND_SERVICE` | the SMB server listens on port 445 |
| `SETPCAP` | to take away from each program the capabilities it does not need |
| `no-new-privileges` | no program in the container can gain more rights |
| `apparmor=unconfined` | Docker's default AppArmor profile forbids mounting. Only for hosts with AppArmor (Debian, Ubuntu, TrueNAS SCALE) |

### Capabilities

Each program in the container keeps only its own part:

| Program | Capabilities |
|---|---|
| sacdfs | `SYS_ADMIN` and `SETPCAP` until the mount exists, then `DAC_OVERRIDE` only |
| Samba | `SETUID`, `SETGID`, `NET_BIND_SERVICE` |
| NFS-Ganesha | `DAC_READ_SEARCH` |

- sacdfs, the program that reads the disc images, gives up `SYS_ADMIN` as soon as it has
  mounted. A small helper process keeps the right to unmount that one mount, and nothing else.
  The log says `dropped CAP_SYS_ADMIN`.
- After mounting, sacdfs also blocks the system calls it never needs, such as mounting,
  tracing other processes and loading kernel modules.
- On ARM, sacdfs keeps `SYS_ADMIN` and installs no such block, because the helper and the
  block have not been run as root on ARM hardware by us. The log says
  `keeping CAP_SYS_ADMIN` with the reason.
- If the drop causes a problem on your system, `SACDFS_KEEP_SYS_ADMIN=1` turns it off. Please
  [tell us](https://github.com/dsd-toolbox/sacdfs/issues) when you need it.
- Without `SETPCAP` the container still runs, each program with all seven, and the log warns.

<!-- TODO-RELEASE: 0.12.2 gives up CAP_SYS_ADMIN also on systems with audit rules (0.9.1 to 0.12.0 kept it there, with a 10-second wait at start); the text above is written for 0.12.2 -->

More on what sacdfs may do: [SECURITY.md](../SECURITY.md).

### SELinux

On Fedora and RHEL the container may read only folders with a container label. Choose one:

- `--security-opt label=disable` for this container. The labels of your folder stay.
- `:z` on the volume (`-v /path/to/images:/images:ro,z`). This relabels the folder, so do not
  use it for a folder that other services share.

### Rootful or rootless

Run the container as root (Docker's normal way, or `sudo podman`). Under rootless Podman, SMB
works and NFS does not: set `NFS=0` and leave out `DAC_READ_SEARCH`.

## Memory

With the default settings sacdfs needs about 50 MiB for a small library while a player or a
scan reads, and about 100 MiB while a music server reads whole files of a library of about 400
images. Each image beyond 400 adds about 53 KiB. When nothing has been read for 60 seconds,
sacdfs gives its cache back. These figures were measured on 0.4.1 and are not measured again
for each release.

### Under a memory limit

sacdfs reads the memory limit of its container at start (`--memory`) and sizes itself to it:
a smaller cache below 256 MiB, fewer decoding threads, and a bound on what it remembers of
listed images. An option you set yourself wins.

- If the whole library does not fit, the log says so at start and names the limit that would
  fit. Everything still works; going through the whole library again is slower.
- Near the limit, sacdfs first gives memory back. Above 93 % it refuses new opens with
  "out of memory" for a moment, so that the kernel does not kill the container. Files that are
  open go on playing.

### Small NAS: sizing

Limits for the container, not the memory of the whole NAS:

| | CPUs | Memory limit | Library held in memory |
|---|---|---|---|
| Minimum | 2 | 256 MiB | about 1,800 images |
| Recommended | 4 | 512 MiB | about 3,600 images |

- Add about 40 MiB when NFS is on.
- Larger libraries work with these limits; sacdfs then reads a disc's contents again when it
  is next used.
- Do not go below 256 MiB. In our test with 395 images, 96 MiB was enough to play but not for
  a scan of whole files.
- With `SACDFS_FORMATS=dsf` the listing needs about a third less memory.

Measured on 0.4.1 with limits set by the container engine on a PC; not on NAS hardware.

## Starting playback on a slow CPU

On a CPU that decodes multichannel DST only a little faster than it plays, such as a 32-bit
Atom, a track can stutter in its first seconds: the player reads fast to fill its buffer.
sacdfs therefore decodes the first seconds of a track ahead when it measures that it is
slower than players read.

- Set `SACDFS_THREADS` to the number of CPU threads (4 on a 2-core Atom with Hyper-Threading).
- `SACDFS_CACHE_MB=64` lets it decode ahead the full 8 seconds of a 6-channel track.
- Serve DSF only (`SACDFS_FORMATS=dsf`) on such a CPU. Converting 6-channel audio to WAV is
  barely faster than playback there. `SACDFS_PCM_RATE=88200` helps a little.

This was measured by replaying a player's recorded reads on fast cores held to a fraction of
a CPU. It was not measured on an Atom NAS.

## Players on the same host (no SMB hop)

A music server that runs as a container on the same host can read sacdfs's mount directly.

1. Make an empty folder on the host, for example `/srv/sacdfs-mnt`.
2. Bind it into sacdfs's container over `/srv`, with `rshared`. The tracks then appear on the
   host in `/srv/sacdfs-mnt/sacd`.
3. Bind the same folder into the player, read-only, with `rslave`. The player's library is the
   folder `sacd` in it.

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
mkdir -p /srv/sacdfs-mnt
docker run -d --name sacdfs ... -v /srv/sacdfs-mnt:/srv:rshared ghcr.io/dsd-toolbox/sacdfs:latest
docker run -d --name jellyfin ... -v /srv/sacdfs-mnt:/music:ro,rslave jellyfin/jellyfin
```

The dots stand for the other options of each container, as under
[Docker or Podman](#docker-or-podman). In the player, the library folder is `/music/sacd`.

- **Bind the folder, not `sacd` inside it, and do not leave out `rslave`.** Otherwise the
  player keeps the mount it saw when it started, and reads fail after sacdfs restarts.
- **Start sacdfs first.** In Compose, let the player depend on sacdfs with
  `condition: service_healthy`.
- While sacdfs is not mounted, the folder `sacd` refuses access, so a player does not take it
  for an empty library.
- A restart of sacdfs cuts a track that is playing. The folder is back within about 3 seconds.
- It needs a rootful engine, and a host folder on a mount with shared propagation. Check with
  `findmnt -o TARGET,PROPAGATION -T /srv/sacdfs-mnt`: it must say `shared`. If the container's
  log warns that `/srv` is bound without shared propagation, run these two lines as root
  before the containers start, after every boot:

  <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
  ```sh
  mount --bind /srv/sacdfs-mnt /srv/sacdfs-mnt
  mount --make-rshared /srv/sacdfs-mnt
  ```

- On TrueNAS, install the player as a custom app, so that you can set `rslave`. The catalog
  apps have no such setting.
- A scan by a music server while sacdfs is stopped sees an empty folder. Some servers then
  remove the albums from their lists until the next scan. Keep automatic scans rare.

Run by hand on TrueNAS SCALE 25.10 with Docker and on Fedora with rootful Podman, with Jellyfin
and Navidrome. The script `deploy/ci-same-host-test.sh` repeats the recipe; no CI job runs it
at present.

### Media servers in containers on a client host

The same rule holds when sacdfs runs as a program on the host, not in a container: bind the
folder above the mount point into the player with `rslave`, for example
`-v /srv/sacd:/media:ro,rslave` for a mount at `/srv/sacd/music`.

## Mounting the shares on clients

`nas` stands for the name or address of the computer that runs the container. The SMB share is
`sacd`, the NFS export `/sacd`.

### Linux

Install the mount tools. Fedora or RHEL:

<!-- docs-run: setup="dnf -y -q install sudo tar iproute wget less && echo assumeyes=True >> /etc/dnf/dnf.conf && mkdir -p /volume1/music /etc/systemd/system" -->
```sh
sudo dnf install nfs-utils cifs-utils
```

Debian or Ubuntu:

<!-- docs-run: group=deb-linux-client image=debian setup="apt-get update -qq && apt-get install -y -qq sudo curl ca-certificates && echo 'APT::Get::Assume-Yes \"true\";' > /etc/apt/apt.conf.d/90yes" -->
```sh
sudo apt install nfs-common cifs-utils
```

Make a folder and mount, over NFS (the second line) or SMB (the third). One is enough:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sudo mkdir -p /mnt/sacd
sudo mount -t nfs4 -o ro,vers=4.2 nas:/sacd /mnt/sacd
sudo mount -t cifs //nas/sacd /mnt/sacd -o ro,guest,vers=3.1.1,rsize=262144
```

*You should see* nothing: the prompt comes back. `ls /mnt/sacd` then shows one folder per disc.

`rsize=262144` matters for SMB when a player scans the share: without it the Linux client
fetches several megabytes of each file where the scan needs only the tags, and sacdfs has to
decode all of it.

To mount at every start, add one of these lines to `/etc/fstab`:

```text
nas:/sacd   /mnt/sacd  nfs4  ro,vers=4.2,_netdev,nofail  0 0
//nas/sacd  /mnt/sacd  cifs  ro,guest,vers=3.1.1,rsize=262144,_netdev,nofail,x-systemd.automount  0 0
```

### A password for SMB

If the share has a user (`SMB_USER`), keep the login in a file that only root can read. Open
the file:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sudoedit /root/.sacd-smb
```

Type two lines, with the user and password of your share after the `=` signs:

```text
username=music
password=choose-a-password
```

Then mount with it:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sudo chmod 600 /root/.sacd-smb
sudo mount -t cifs //nas/sacd /mnt/sacd -o ro,credentials=/root/.sacd-smb,vers=3.1.1,rsize=262144
```

In `/etc/fstab`, write `credentials=/root/.sacd-smb` in place of `guest`.

### On other ports

If the container publishes ports 10445 and 12049, name them:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sudo mount -t nfs4 -o ro,vers=4.2,port=12049 nas:/sacd /mnt/sacd
sudo mount -t cifs //nas/sacd /mnt/sacd -o ro,credentials=/root/.sacd-smb,vers=3.1.1,rsize=262144,port=10445
```

A file manager takes `smb://nas:10445/sacd`.

### macOS

- **SMB:** in Finder, Go, Connect to Server, `smb://nas/sacd` (or `smb://nas:10445/sacd`).
- **NFS:** `sudo mkdir /Volumes/sacd`, then
  `sudo mount -t nfs -o vers=4,ro,resvport nas:/sacd /Volumes/sacd`. Add `,port=12049` after
  `resvport` for the other port.
- After a restart of the container, a Mac loses an SMB mount and must connect again
  ([SMB and restarts](#smb-and-restarts)).

Run from the command line on macOS in a virtual machine on Apple hardware, on 0.4.0 to 0.8.0.
Not run with Finder.

### Windows

In Explorer, open `\\nas\sacd`, or give it a drive letter:

```text
net use S: \\nas\sacd /user:music * /persistent:yes
```

Windows then asks for the password. Windows drive mapping uses port 445. If the container is
on port 10445, Windows 11 (build 26200) took `net use S: \\nas\sacd /TCPPORT:10445`; older
builds may not. Then give the container port 445, or on TrueNAS share through
[TrueNAS's own SMB](install/truenas-scale.md#share-through-truenass-own-smb-port-445).

### Players that scan the library (MPD, moOde, Volumio, Jellyfin, Plex)

Serve DSF only (`SACDFS_FORMATS=dsf`) to a library that a music server scans. Several servers
read megabytes of every WAV file during a scan, and sacdfs must convert all of that. The
settings for each server are on the [players](clients.md) page.

### File names over SMB

Track titles can hold characters that Windows forbids in file names, such as `:` and `?`.
Over NFS the names are unchanged. Over SMB, `SMB_NAME_MAPPING` sets how they look:

- `sfm` (the default): macOS and Linux show the real name. Windows shows a placeholder sign
  for the character and opens the file normally.
- `fullwidth`: the character is shown as a wide look-alike, which reads well everywhere. A
  title that already holds such a look-alike, as Japanese titles often do, then cannot be
  opened.
- `none`: Samba's short replacement names, such as `0JL0SQ~I.DSF`.

## Restarts and updates

To update, change the image to the new version and create the container again. Keep the
`/cache` volume. Stop the container with `docker stop`, never with `docker kill`: a kill
leaves a dead mount behind. A restart takes about 5 seconds, and the shares answer again
within about 8 seconds.

### SMB and restarts

- Linux and Windows clients reconnect by themselves. On Windows, a file that was open during
  the restart fails once.
- **A Mac loses the share and must connect again** (Finder: Go, Connect to Server). This comes
  from the macOS SMB client; no server setting we tried changes it. Seen on macOS 15.7 and
  27.2 in virtual machines on Apple hardware, with 0.4.0 to 0.8.0.

### NFS and restarts

A Linux NFS client keeps its open files across a restart and reads on, without a remount.
The script `deploy/ci-restart-test.sh` checks this for SMB and NFS; no CI job runs it at
present. A file whose image changed gets "stale file handle" once; open it again.

## Logging

The container's log (`docker logs sacdfs`) holds the lines of all three programs. At a normal
start it shows the number of images, `mounted`, then the two servers starting, the last with
`NFS SERVER INITIALIZED`. A few `CRIT` lines of NFS-Ganesha about D-Bus and
`Cannot register NFS V4 on UDP` are harmless.

For more detail set `SACDFS_VERBOSE=2`, `SMB_LOG_LEVEL=3` or `NFS_LOG_LEVEL=DEBUG`.

## systemd unit

Without a container, the release archive and the packages carry a systemd unit
([deploy/systemd/sacdfs.service](../deploy/systemd/sacdfs.service)). It gives sacdfs only the
rights to mount and to read the images, and blocks groups of system calls sacdfs never makes.
It does not use options that give the service its own mount namespace, such as
`ProtectSystem=` or `PrivateTmp=`: the mount would then be invisible to every other program.
A systemd that does not know one of the options logs `Unknown lvalue` and runs the unit
without it.

## Building the image

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
git clone https://github.com/dsd-toolbox/sacdfs && cd sacdfs
podman build --format docker -t sacdfs .
```

`--format docker` keeps the health check. With Docker: `docker build -t sacdfs .`

### AcoustID and the container

The image does not hold `fpcalc`, which a lookup by audio fingerprint needs
([tags](tags.md#by-audio-fingerprint---acoustid)). Run `sacdfs tags fetch --acoustid` on a
computer that has it, with the same images and the tags folder that the container reads.

## See also

- [Install guide](install/README.md)
- [Players](clients.md)
- [Options](options.md)
- [Troubleshooting](troubleshooting.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
