[sacdfs](../../README.md) › [Documentation](../README.md) › [Notes](README.md) › Install test records

# Install test records

This is the record of what each install guide was checked on, kept for the maintainers: the version, the system, the numbers and what was not run. The guides themselves carry one `Tested` line each.

The text under each heading is moved unchanged from the guide it belongs to, so version numbers and "this guide" refer to the guide as it was when the check was made.

## The installer

**Security checks of the installer (0.6.4 development build).**

*(Checked on a 0.6.4 development build: in the BusyBox and Fedora 44 test containers that CI
runs (deploy/ci-install-security-steps.sh: refusals, the folder names above, settings files of
0.6.3, a wrong or missing built-in checksum, the move from a QNAP shared folder and from an
ASUSTOR `--prefix` in one, `--uninstall` of both); and in VMs, not on the vendor's hardware, on
QNAP QuTScloud 5.2.9 (a hand-made ext4 volume: a 0.6.3 install in the shared folder moved,
`autorun.sh` rewritten and run as at start-up, a fresh install from an `R&B` folder,
`--uninstall`), TerraMaster TOS 7.0 (a volume made by TOS: the systemd route upgraded from 0.6.3,
`Rock & Roll` and `Live (1972)` read through systemd's settings file, a 0.6.3 `--prefix` in the
TOS shared folder `public` refused and then moved, `--uninstall`) and Synology DSM 7.4.1 (a
0.6.3 install with `--prefix` in a shared folder moved, both Task Scheduler tasks replaced, a
restart that started the new one, `--uninstall`). Each time all 28 DSF and WAV files of three
corpus images were identical to a reference. Also on ReadyNAS OS 6.10.10 (systemd 230; Debian's
`/usr/local` and `/usr/local/bin` are `root:staff` 2775 there; those two are accepted only while
the `staff` group has no members, listed or as a primary group, including directory-service
ones, and otherwise refused with the members named): the
systemd route upgraded from 0.6.3, single-quoted `Rock & Roll` and `Live (1972)` read by systemd,
a fresh install, `--uninstall`; and on ASUSTOR ADM 5.1.4: a 0.6.3 install with `--prefix` in a
shared folder moved through `S99sacdfs`, the boot scripts and a restart starting the new one, a
fresh install from `R&B`, `--uninstall`. Not checked: a restart on QNAP (QuTScloud in the VM
didn't keep its settings across one), QNAP's own volumes and their folder modes, UGREEN and
OpenMediaVault in VMs, the container route on a NAS, and systemd 215 itself (its source reads
single-quoted values the same way, for the characters the installer allows).)*

**Read it before you run it (0.6.2).**

*(Checked on 0.6.2 from the `latest` address in both forms above, and the
attestation passes; see [the installer on 0.6.2](test-results.md#results-installer-on-062).)*

**`wget | sh`, and the BusyBox `wget` (0.6.2).**

(checked on 0.6.2-rc.1 in that BusyBox image).
*(Checked on 0.6.2 as a dry run with the NAS's own `wget`, GNU Wget, on QNAP QuTScloud, Synology
DSM, TerraMaster TOS, ReadyNAS OS, Debian 12 with UGREEN's kernel and OpenMediaVault 8, in VMs,
not on the vendor's hardware; and with BusyBox 1.37's `wget` in a test container, where it stops
with status 1 and runs nothing.)*

**A download cut short (0.6.3).**

*(Checked with BusyBox 1.37 `sh`, dash and bash, in
the BusyBox and Fedora 44 test containers that CI runs, and from the 0.6.3-rc.1 release on QNAP
QuTScloud and Synology DSM in VMs, not on the vendor's hardware; 0.6.2's installer doesn't have this
check.)*

**`--report` and unsupported systems.**

*(0.6.3 and older don't have `--report`. Checked with BusyBox 1.37 `sh`, dash and bash, in the
BusyBox and Fedora 44 test containers that CI runs, with a fake `uname`, `getconf` and `ldd`:
armv7l, aarch64 with 32-bit programs, glibc 2.12 and musl each stop with status 1, the
block and the link, i686 and x86-64 with 32-bit programs with the `i686` archive's name and
link instead (from 0.7.1), and a local server the installer was pointed at got no request. The same
cases, `--report` and the whole install cycle with the 0.6.3 release were also run on QNAP
QuTScloud 5.2.9 (BusyBox, no systemd; a hand-made ext4 volume) and TerraMaster TOS 7.0
(systemd), checked in VMs, not on the vendor's hardware. The 32-bit x86 stop was also run in a
CentOS 7 i386 userland with no network, under `linux32` and without it. Not run: an i686 kernel,
32-bit ARM or musl systems, other NAS systems.)*

**Where the installer was checked,** on the 0.6.2 release from GitHub, in both forms (the
one-liner, and download, check, run): a dry run that changed nothing, the install, all 28 DSF and
WAV files of three conformance-corpus images identical to a reference, a second run that changed
nothing, `--uninstall` back to the start (and again, with nothing to remove), and the images
folder unchanged. Details: [the installer on 0.6.2](test-results.md#results-installer-on-062).

| System | Route it took | Result |
|---|---|---|
| Synology DSM 7.4.1, in a VM | `sacdfs-ctl`, Task Scheduler tasks | pass |
| QNAP QuTScloud 5.2.9, in a VM (a hand-made ext4 volume) | `sacdfs-ctl`, `autorun.sh` | pass |
| ASUSTOR ADM 5.1.4, in a VM | `sacdfs-ctl`, `init.d` | pass |
| TerraMaster TOS 7.0, in a VM (a volume made by TOS) | systemd | pass |
| ReadyNAS OS 6.10.10, in a VM (a volume made by the vendor's tool) | systemd | pass |
| Debian 12 with UGREEN's kernel, in a VM (not UGOS Pro) | systemd | pass |
| OpenMediaVault 8.6 on Debian 13, in a VM (a file system made by OpenMediaVault) | systemd | pass |
| TrueNAS SCALE 25.10, on a NAS running it, as a normal user | points to the Apps screen, changes nothing | pass |
| Fedora 44 for aarch64, in a container under `qemu-user` | `sacdfs-ctl` (the aarch64 archive) | pass |

The VMs ran each vendor's OS, not on the vendor's hardware. On 0.6.2-rc.1 the same cycle also
passed on Fedora 45 (systemd and Docker Compose) and in a UBI 7 container
([results](test-results.md#results-062-rc1-gate)), and CI runs it on every change to `deploy/`
in BusyBox, Fedora and UBI 7 containers and on its runner with systemd and Docker Compose. With the 0.6.3 release files, a full power cycle after the install was run on Synology DSM,
ASUSTOR ADM, TerraMaster TOS, ReadyNAS OS and Debian 12 with UGREEN's kernel, and the container
route with Docker on ASUSTOR ADM, in VMs: each time sacdfs came back by itself with the same files
([results](test-results.md#results-installer-restarts-and-the-container-route-on-nas-vms-main-063-release-files)).
Not checked: Unraid, the container route on other NAS systems (QNAP Container Station and
Synology Container Manager don't install in the VMs), a QNAP restart, aarch64 hardware, real NAS
hardware, and QTS or UGOS Pro themselves.

## Synology DSM

### What was checked

Checked on DSM 7.4.1 (kernel 4.4) in a VM, not on Synology hardware. Storage setup and app stores weren't exercised.

*0.6.0 run, from a clean system:* steps 1 (the `id -u` check only) to 10 as written, with the published 0.6.0 archive, using three images of the conformance corpus (22 DSF and WAV files). The checksum was `OK`, `--version` printed `sacdfs 0.6.0`, and all 22 files hashed identically to a reference read by a Linux host with the same release. After `synopoweroff -r`, the boot task had sacdfs mounted again when the VM was 2 minutes up, with the same 22 files identical; `sacdfs-ctl stop` while idle took 1.0 s and left no mount. The shut-down task's effect wasn't looked at separately on 0.6.0 (see below).

*Earlier versions:* with 0.5.0 the same steps (by hand, `/volume1`) gave all 22 files of two test images identical to the reference; a non-root user got "Permission denied" without `--allow-other` and could read with it; NFSv3 with `/volume1/sacd 127.0.0.1(ro,fsid=4242,no_subtree_check)` in `/etc/exports` and `mount -t nfs -o vers=3,nolock,ro` read all files, NFSv4 gave `mount.nfs: Protocol not supported`. The Task Scheduler tasks were checked on a 0.6.0 development build.

**Not checked:** DSM's web screens (Control Panel menus, Task Scheduler, Shared Folder and file-service settings), whether DSM keeps or rewrites a hand-made `/etc/exports`, SMB (the VM had no `smbd`), a client on another machine, and `sudo -i`.

- **Task Scheduler instead of the commands:** Control Panel, Task Scheduler, Create, Triggered Task, User-defined script, user `root`, event Boot-up (and the same with Shut-down for the stop task) gives the same tasks *(the menus weren't seen)*. Boot-up tasks ran about two minutes after power-on. In the VM `/usr/syno/etc/esynoscheduler` was missing and `mkdir -p` made it; real DSM is expected to have it.

## ASUSTOR ADM

### What was checked

Checked on ADM 5.1.4 in a VM, not on ASUSTOR hardware. Storage setup and app stores weren't exercised: ADM's first-run setup, tried with two extra SATA disks, listed no disks, so no volume was made with ADM's own tools.

*0.6.0 run, from a clean system:* steps 1 (the `id -u` check only) to 10 as written, with the published 0.6.0 archive, using three images of the conformance corpus (22 DSF and WAV files). The checksum was `OK`, `--version` printed `sacdfs 0.6.0`, and all 22 files hashed identically to a reference read by a Linux host with the same release. After `reboot`, `S99sacdfs` had started sacdfs by itself when the VM was 1 minute up (one sacdfs process, one mount), with the same 22 files identical. The stop on shut-down wasn't looked at on 0.6.0.

*Earlier versions:* with 0.5.0 the same steps (by hand) gave all 22 files of two test images identical to the reference. A Samba guest share of `/volume1/sacd` (ADM's Samba 4.20, a minimal hand-made `smb.conf` on port 4450, mounted on the NAS with `mount.cifs`) read all 22 files with `--allow-other`; without it the mount failed with "Permission denied". With 0.4.1-rc.3 an NFSv3 export, mounted on the same system, was correct after `modprobe nfsd nfsv3 cifs`. The `init.d` files were checked on a 0.6.0 development build: sacdfs mounted at boot (18 files identical) and `signal 15: unmounting` was logged after a restart from ADM.

**Not checked:** ADM's web screens, `sudo -i`, a client on another machine, and whether `/usr/local/etc/init.d` survives an ADM update.

### Container route

ADM's Docker package (Docker CE 25.0.5, Compose v2.24.7) ran [deploy/nas-compose.yaml](../../deploy/nas-compose.yaml), the one Compose file for every NAS container manager, as a Compose project. Put it in a folder of its own (for example `/volume1/docker/sacdfs/compose.yaml`), change the one marked line, `/volume1/music`, to your images folder, and run:

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
docker compose up -d
docker inspect -f '{{.State.Health.Status}}' sacdfs
```

*You should see* `healthy` within a minute or so (31 to 40 s in the checks). `docker logs sacdfs` shows the number of image files, `mounted`, the SMB share and `NFS SERVER INITIALIZED`. Ports 10445 and 12049 are used because ADM's own services hold 445 and 2049; clients name the port ([linux-client.md](../install/linux-client.md#on-other-ports)). `apparmor=unconfined` is for NAS systems with AppArmor; ADM has none and Docker accepted it. More: [docker-podman.md](../install/docker-podman.md).

What was run (0.5.0 image, in the VM): healthy 40 s after `up`; SMB on 10445 mounted on the NAS with `mount.cifs` (`port=10445,guest,ro,vers=3.0`) read all 22 files identical; a 457-track corpus (914 files) over SMB and over NFS 4.2 on 12049 (from a Fedora 44 container with `--network host`, since ADM's `mount` has no NFSv4) matched the SHA-256 of a Linux client on another system; `docker compose restart` was back in 1 s and healthy 31 s later; `docker stop` 2 s after a start, 15 times, took over 10 s in 3 cases with the 0.5.0 image (fixed in 0.6.0: [docker-podman.md](../install/docker-podman.md#update)).
In the VM, App Central's Docker package wouldn't install (`apkg --install` exited with 22 and no message), so Docker was started with the package's own `CONTROL/start-stop.sh start`, which needs `/usr/builtin/sbin` on the PATH ("iptables not found" otherwise) and the package's `bin` folder ("invalid userland-proxy-path" otherwise); this is not a recommendation. Whether App Central does all this on a real NAS, and the ADM Docker app's own screens, weren't checked.

- **ADM ran `S99sacdfs start` twice** at each boot in the VM, a second apart or in the same second. `sacdfs-ctl` takes a lock, so the second run says "already running" and does nothing. Without a lock, 20 of 25 pairs of starts at once left two sacdfs processes, and one kept a mount that `stop` didn't reach.

## QNAP

### What was checked

Checked on QuTScloud 5.2.9 (kernel 5.10) in a VM, not on QNAP hardware. QuTScloud wouldn't make a storage pool in the VM, so the data volume was an ext4 file system made by hand, mounted at `/share/CACHEDEV1_DATA` early in each start by a `crontab` line (the stand-in for a volume QNAP mounts itself), and the shared folder `Multimedia` was a folder on it.

*0.6.0 run, from a clean system:* steps 1 (the `id -u` check only) to 11 as written, with the published 0.6.0 archive, using three images of the conformance corpus (22 DSF and WAV files). The checksum was `OK`, `--version` printed `sacdfs 0.6.0`, and all 22 files hashed identically to a reference read by a Linux host with the same release. After `reboot` (which QuTScloud in the VM only carried out about 22 minutes after the VM started; see below), `autorun.sh` had started sacdfs by itself when checked 9 minutes into the new start, with `Autorun = TRUE` still set and the same 22 files identical. Step 11 says to wait 5 to 10 minutes; the earlier 0.6.0-development check saw it after about 2.5 minutes, this check only looked at 9. Stopping on a restart wasn't looked at on this run.

*0.6.4 changes (sacdfs's folder moved out of the shared folder):* steps 3 to 8 and 10 as now written were run with the published 0.6.3 archive on the same VM and hand-made volume: `ls -ld` showed `drwxr-xr-x` (on that volume, made by `mke2fs`; a volume made by QNAP may differ), the checksum was `OK`, sacdfs started with the single-quoted settings and the index cache, all 28 files of three corpus images were identical to a reference, and the new `autorun.sh`, run as QNAP runs it at start-up, started it again. A restart wasn't checked: QuTScloud in this VM state didn't keep "Run user defined processes" or the crontab across a restart. The move of an earlier install with the installer is in [where the files go](../install/installer.md#where-the-files-go). Not checked: QNAP's Shared Folders screen for the new `sacd` folder.

*Earlier versions:* with 0.5.0, steps 1 to 9 of the old guide (by hand) read all 22 files of two test images identical to the reference and survived logging out and in. With the pull request's build before that, QuTScloud's own NFS server (NFSv3, explicit `fsid=`), mounted on the same system, gave the same bytes as a current Linux system for two test images and a real DST disc. `autorun.sh` was checked on a 0.6.0 development build: `Autorun = TRUE` stayed set across restarts, sacdfs mounted by itself about 2.5 minutes after the VM started (16 files of two test images identical), and QNAP's power-off of the VM stopped it cleanly (`signal 15: unmounting`, file system clean at the next start).

**Not checked:** the QNAP web screens (including the "run user defined processes" menu), a non-root user (QuTScloud has no `su`), SMB (no Samba server ran), QNAP's own shared-folder and NFS settings, a client on another machine, and a volume made by QNAP's Storage Manager.

### Container route

Container Station 3.1.4 came from QNAP's App Center (`qpkg_cli -g container-station` downloads the package; `qpkg_cli -m <the downloaded file>` installed it, because `qpkg_cli -a` stayed "waiting for install") on the hand-made volume. It gave Docker 27.1.2 and Compose v5.1.1; its Docker engine wasn't running after the install, and `supervisorctl start docker` started it (the web interface's first-run step presumably does that; it wasn't used). [deploy/nas-compose.yaml](../../deploy/nas-compose.yaml) ran as published, with only the images path changed, with `docker compose up -d` over SSH (QNAP's own file services use 445 and 2049, so the file publishes 10445 and 12049). With the published 0.5.0 image: healthy 18 s after `up` (pull included); SMB on 10445 (`smbclient` in a throwaway Alpine container on the host network) read all 16 files of two test images identical; `docker compose restart` healthy after 17 s; `docker compose stop` 0.3 s, exit status 0. Not checked: the Container Station screens, NFS, a client on another machine, and anything on hardware. See [docker-podman.md](../install/docker-podman.md).

- **QuTScloud is slow in the VM:** about 22 minutes to finish starting, because it waits for a licence check that has no answer. `autorun.sh` ran after about 2.5 minutes, but a restart or power-off asked for sooner waits until the 22 minutes are over (`reboot` and `qreboot` did nothing visible meanwhile). A real QNAP isn't expected to do this. The volume was also not QNAP's: the first-run setup partitions the disks but makes no volume, and `qcli_pool` stops with "read limitation error!" (no licence installed; activating one needs a QNAP account).

## TerraMaster TOS

### What was checked

Checked on TOS 7.0 in a VM, not on TerraMaster hardware. For the release binary, storage setup (a pool and volume made with TOS's own Storage Manager) and the App Center weren't exercised; the data volume was mounted before TOS started, not by TOS's storage manager.

*0.6.0 run, from a clean system:* steps 1 (the `id -u` check only) to 9 as written, with the published 0.6.0 archive, using three images of the conformance corpus (22 DSF and WAV files). The checksum was `OK`, `--version` printed `sacdfs 0.6.0`, `systemctl is-active` printed `active`, and all 22 files hashed identically to a reference read by a Linux host with the same release. After `reboot` the service was `active` when the VM was 1 minute up, with the same 22 files identical; `systemctl stop` while idle took under 0.1 s and left no mount. This run found that `/usr/local/bin` doesn't exist on TOS, which is why step 6 has `mkdir -p /usr/local/bin`.

*The unit with its hardening options (0.6.4, #387):* the 0.6.3 binary under the old unit and under the new one, on TOS 7.0 (systemd 249) from a clean system, in a VM, not on TerraMaster hardware. Each started; the mount was visible on the NAS and read by another user; all 914 files of the corpus hashed identically to a reference; a restart, a stop (mount gone), the index cache and a restart after `kill -9` all worked. Under the new unit sacdfs held only the capabilities to mount and to read (from `/proc`). systemd 249 knows every option in the unit. See [systemd unit](../deployment.md#systemd-unit).

*Earlier versions:* with 0.5.0 the old steps (by hand, `/Volume1`) read all 22 files of two test images identical to the reference. NFS (`/Volume1/sacd 127.0.0.1(ro,fsid=4242,no_subtree_check)` in `/etc/exports`, `exportfs -ra`, mounted on the NAS itself as NFSv3 and NFSv4) read all 22 files identical over each. With 0.4.1-rc.3 a Samba share of the mount (one read-only guest share) read with `smbclient` gave correct files. The unit was checked on a 0.5.0 binary: `systemctl stop` while idle unmounted at once; a sacdfs killed with `kill -9` was started again by the unit 7 s later; a dead mount left behind was cleared at the next start; after a restart of the VM the service was active; stopping with a file held open took the full 30 s, after which systemd killed sacdfs and no mount was left.

**Not checked:** whether the unit waits for the volume on real hardware, whether a TOS update keeps the unit file, TOS's own NFS and SMB settings, and a client on another machine.

### Container route

TerraMaster's Container Manager and Docker Engine come from the App Center and need a volume made with TOS's Storage Manager first; the Docker Engine is a separate App Center entry, so install both (in the VM: Docker 29.4.0, Compose v5.1.2). [deploy/nas-compose.yaml](../../deploy/nas-compose.yaml) ran as published, with only the images path changed to `/Volume1/music`, from `/Volume1/docker/sacdfs/compose.yaml`, with `docker compose up -d` over SSH (TOS's own file services use 445 and 2049, so the file publishes 10445 and 12049). With the published 0.5.0 image: healthy 8 s after `up`; SMB on 10445 (`smbclient`), a 457-track corpus (914 files) matched the reference checksums, 0 failures; `docker compose restart` healthy again, same SHA-256; `docker compose stop` 2 s, exit 0; `docker stop` 2 s after a fresh start, 5 times: the first took 11 s (the 0.5.0 image's stop delay, fixed in 0.6.0), the others under 0.8 s. `mount.cifs` stopped with "not installed setuid root" even as root, cause unknown, so `smbclient` was used. Not checked: the Container Manager screens, NFS, a client on another machine, hardware. See [docker-podman.md](../install/docker-podman.md).

## UGOS Pro on UGREEN

### What was checked

**Not checked on UGOS Pro itself.** The check ran on a Linux system with UGREEN's kernel and packages in a VM, without the UGOS apps, web interface or Docker. It says that UGREEN's kernel runs sacdfs; it says nothing about UGOS Pro's own tools. Nobody has run sacdfs on UGOS Pro and reported back.

*The unit with its hardening options (0.6.4, #387):* the 0.6.3 binary under the old unit and under the new one, on Debian 12 with UGREEN's kernel (systemd 252) from a clean system, in a VM, not on UGOS Pro or UGREEN hardware. Each started; the mount was visible on the NAS and read by another user; all 914 files of the corpus hashed identically to a reference; a restart, a stop (mount gone), the index cache and a restart after `kill -9` all worked. Under the new unit sacdfs held only the capabilities to mount and to read (from `/proc`). systemd 252 knows every option in the unit. See [systemd unit](../deployment.md#systemd-unit).

*0.6.0 run:* steps 1 (the `id -u` check only) to 8 as written on that Debian system, then step 9 by shutting the VM down and starting it again, using three images of the conformance corpus (22 DSF and WAV files). The checksum was `OK`, `--version` printed `sacdfs 0.6.0`, `systemctl is-active` printed `active`, and all 22 files hashed identically to a reference read by a Linux host with the same release. After the restart the service was `active` with the same 22 files identical. (In the VM a plain `reboot` didn't mount the data disk again, so the unit started with no images folder and stopped; a real NAS mounts its volume at start-up. Whether UGOS Pro's volume is ready before the unit starts wasn't checked.)

*Earlier versions:* with 0.5.0 the old steps read all 22 files of two test images identical to the reference; 0.4.1-rc.3 served NFSv3, NFSv4 and SMB loopback mounts correctly there.

**Not checked:** UGOS Pro's SSH switch and settings screens, `sudo -i` on UGOS, where UGOS keeps its volume (UGOS Pro normally uses `/volume1`; check yours with `ls /`), whether UGOS keeps `/etc/systemd/system` and `/usr/local/bin` across updates, and containers.

## Netgear ReadyNAS OS 6

### What was checked

Checked on ReadyNAS OS 6.10.10 (Debian 8: glibc 2.19, kernel 4.4, systemd 230) in a VM, not on the vendor's hardware. The data volume was a plain ext4 volume at `/data`, not one made by the vendor's tools. (A later try with two extra SATA disks made a RAID 1 volume with the vendor's `volume_util`, which came up as a Btrfs `/data`; the sacdfs checks were not repeated on it.) The web interface was not set up or used; app stores weren't exercised.

*The unit with its hardening options (0.6.4, #387):* the 0.6.3 binary under the old unit and under the new one, on ReadyNAS OS 6.10.10 (systemd 230) from a clean system, in a VM, not on the vendor's hardware. Each started; the mount was visible on the NAS and read by another user; all 914 files of the corpus hashed identically to a reference; a restart, a stop (mount gone), the index cache and a restart after `kill -9` all worked. Under the new unit sacdfs held only the capabilities to mount and to read (from `/proc`). systemd 230 doesn't know most of the newer options: it logs `Unknown lvalue` for each and runs the unit without them. See [systemd unit](../deployment.md#systemd-unit).

*0.6.0 run, from a clean system:* steps 1 (the `id -u` check only) to 9 as written, with the published 0.6.0 archive, using three images of the conformance corpus (22 DSF and WAV files). Downloading and checking the archive on the NAS itself worked (an earlier check had copied the binary in). The checksum was `OK`, `--version` printed `sacdfs 0.6.0`, `systemctl is-active` printed `active`, and all 22 files hashed identically to a reference read by a Linux host with the same release. After `reboot` the service was `active` when the VM was 2 minutes up, with the same 22 files identical.

*Earlier versions:* 0.5.0 ran on glibc 2.19. The unit was checked on a 0.5.0 binary: the first start took 15.3 s (cause not looked into); all 22 files of two test images identical to the reference; `systemctl stop` while idle took 0.0 s with no mount left; with a file held open it took 30.2 s, then systemd killed sacdfs, no mount left; after `kill -9` the unit had it running again 7 s later; a dead mount was cleared at the next start; after a restart of the VM the service started on its own during boot (about 1.5 minutes into this VM's slow boot). `sacdfs-ctl` worked here too ([nas-binary.md](../install/nas-binary.md#start-at-boot-and-stop-safely)).

**Not checked:** the vendor's web interface and add-ons, volumes made by ReadyNAS itself, a client on another machine, hardware, and the container route.

- **Sharing with ReadyNAS's own Samba** (Samba 4.8, reads `/etc/frontview/samba/Shares.conf`): in the VM, appending

  ```ini
  [sacd]
   path = /data/sacd
   read only = yes
   guest ok = yes
  ```

  to that file and running `smbcontrol smbd reload-config` made the share appear, and `smbclient //127.0.0.1/sacd -N` read one DSF file identical to the reference (sacdfs ran as root, with `--allow-other`). Not checked: whether the web interface rewrites `Shares.conf` (it probably does when you change shares there), a client on another machine, and NFS.

## Any other NAS or Linux box with SSH (shared steps)

### What was checked

*This page, 0.6.0:* steps 1 to 7 and 9 as written (`/volume1`, root over SSH, the release downloaded from GitHub) on a Linux system with UGREEN's kernel in a VM: checksum `OK`, `sacdfs 0.6.0`, `sacdfs-ctl status` printed `running` (exit 0) and, after `stop`, `not running` (exit 3), and all 22 files of three conformance-corpus images were identical to a reference. Then the systemd lines in [Start at boot and stop safely](../install/nas-binary.md#start-at-boot-and-stop-safely) as written: `active`, same 22 files. Not run: step 8 as such, and the page on any system but that one.

*Each guide* was followed as written, as root over SSH, from a clean system, with the 0.6.0 release downloaded from GitHub, in a VM, not on the vendor's hardware; storage setup and app stores weren't exercised. The results for each system are in its guide: [Synology DSM 7.4.1](#synology-dsm), [QNAP QuTScloud 5.2.9](#qnap), [ASUSTOR ADM 5.1.4](#asustor-adm), [TerraMaster TOS 7.0](#terramaster-tos), [UGREEN's kernel (not UGOS itself)](#ugos-pro-on-ugreen), [ReadyNAS OS 6.10.10](#netgear-readynas-os-6).

Earlier, with 0.5.0 on the first five, the checksum was `OK`, `--version` printed `sacdfs 0.5.0`, and all 22 DSF and WAV files of two synthetic test images read back identical to a reference; only the path changed per system, and Synology also needed `modprobe fuse`. 0.5.0 is the first release that runs on QNAP's older system (glibc 2.17 and up; [binary.md](../install/binary.md#binaries)); on Synology, ASUSTOR and TerraMaster 0.4.1 also works.

**Not checked:** the vendors' settings pages (SSH, file sharing), `sudo -i`, a client on another machine, and any ARM NAS.

What was checked for the unit and the script (0.5.0 binary, in VMs): the unit on TerraMaster TOS, UGREEN's kernel and ReadyNAS OS 6 read all 22 files of two test images identically; start under 1 s (ReadyNAS 15.3 s the first time); idle stop under 0.1 s; with a file held open the stop took 30.1 to 30.3 s, then systemd killed sacdfs and no mount was left; after `kill -9` the unit had sacdfs running again 7 s later; a dead mount was cleared at the next start. `sacdfs-ctl` on ADM, QuTScloud, DSM, ReadyNAS and a Debian 8 container: files identical; start and idle stop 1 s; held-open stop 31 to 32 s, then forced, no mount left; start after `kill -9` cleared the leftover mount; exit codes 0, 1 and 3 as in the table. Not checked: the unit on systemd 215 (the oldest checked was 230).

## Linux without a container

### What was checked

0.6.0 release archive, steps 1 to 6 as written, as a normal user on Fedora 45 (FUSE 3.18):
checksum `OK`, `--version` printed `sacdfs 0.6.0`, 22 of 22 files of two test images identical to a
reference. 0.7.2 release archive (x86_64), steps 2 to 6 on Fedora 45 as a normal user: checksum `OK`,
`--version` printed `sacdfs 0.7.2`, the test corpus (455 DSF and 455 WAV files) listed, one disc's files
identical to those served by the 0.7.2 container. Not checked on 0.6.0: aarch64, the `x86_64-v3` build, `cargo install`, and other
distributions. Options: [options.md](../options.md).

**Where it was checked.** The x86_64 builds mount the test corpus in a UBI 7 container (glibc 2.17)
with the same bytes as on a current system, and on QNAP's QuTScloud 5.2.9 (glibc 2.21;
[qnap.md](../install/qnap.md)). The 0.4.1 builds (glibc 2.28) were tested on the oldest of RHEL 8, Debian 10,
Ubuntu 20.04 and Fedora 29 with their own kernels (4.18 to 5.4) and `fusermount3` (3.3 to 3.9):
mounting in the foreground and background, with and without `--allow-other`, identical reads, and a
clean stop on SIGTERM with a file open ([testing](../design.md#oldest-distributions)).

*Checked:* in CI, the whole test suite on every pull request, and on each release the packaged
binary serves the test corpus with the x86_64 build's bytes. Before 0.7.1, the same build on an
i9-13900H served the corpus (910 files) and three real discs (94 DSF and WAV files) with the bytes
of the x86_64 build. Test builds of the same recipe ran on an ASUSTOR AS-302T (Atom D2700, ADM) in
[#456](https://github.com/dsd-toolbox/sacdfs/issues/456), and on CentOS 7 i386 (kernel 3.10) in a VM,
where the audit crash above was seen. Not checked: other 32-bit systems, and multichannel WAV
playing in real time on an Atom.

Tested on 0.4.0: `cargo install --locked sacdfs` in a clean `rust:1.99.1` container, with no other
packages, installs a working `sacdfs`. Running the tests: [CONTRIBUTING.md](../../CONTRIBUTING.md).

## Docker or Podman

### What was checked

- **0.7.2, rootless Podman** on Fedora 45 (SELinux), as a normal user: step 2's Podman block
  without `sudo`, with `-p 10445:445` and the [rootless options](../install/docker-podman.md#options), against the test corpus:
  healthy after about 40 s, `135 image files` and `mounted` in the log; one disc's 6 DSF and WAV
  files read over SMB with `smbclient` were identical to the 0.7.2 release binary's own mount;
  `podman stop` took 0.3 s. Not run on 0.7.2: rootful Podman, Docker, NFS.
- **0.6.1, rootless Podman 6.1.3** on Fedora 45 (SELinux), as a normal user: step 1 for the
  [other ports](../install/docker-podman.md#other-ports), step 2's Podman block without `sudo`, with `-p 10445:445` and the
  [rootless options](../install/docker-podman.md#options) (`-e NFS=0`, no NFS port), step 3, and the log check: healthy after
  about 30 s, `3 image files` and `mounted` in the log. Read over SMB 3 with `smbclient` (not a kernel
  mount, so not step 4), all 30 DSF and WAV files of three test images were identical to the 0.6.1
  release binary's own mount. `podman stop` took 1.5 s and the container was healthy again after
  `podman start`. Not run on 0.6.1: rootful Podman, Docker, NFS, and the three problems.
- **0.6.0, steps 1 to 4 as written** with rootful Podman 6.1.3 on Fedora 45 (SELinux): healthy after
  about 40 s. NFS 4.2 and SMB 3.1.1 clients on the same host read all 22 files of two test images,
  identical to a reference made with the release binary. `podman restart` and `podman stop` each took
  under half a second.
- **0.6.0 with Docker** on the same host (the Docker block of step 2): healthy in about 10 s, an NFS mount listed all 22 files, `docker stop` took 0.3 s.
- The three problems above, as shown, were reproduced on 0.6.0 (port in use, no health options, no
  security option).
- Earlier: 0.5.0 under rootful and rootless Podman (rootless over SMB only), 0.4.0 with Docker 29 on
  Debian 13 (`apparmor=unconfined`), and Compose with Docker Compose 5.7.0 against Podman, and on
  ASUSTOR ADM ([asustor.md](../install/asustor.md)). `podman-compose` was not run.
- Not checked: rootless Podman for NFS, and a macOS client re-mounting is from VMs on Apple hardware
  with no later re-test.

Checked with the published 0.5.0 image on a 457-track corpus: Docker Compose 5.7.0 against rootful Podman
(healthy after 33 s; SMB and NFSv4.2 mounts each matched the corpus manifest for all 457 tracks), against
rootless Podman on a second host (SMB only), and Docker Compose 2.24.7 on ASUSTOR ADM in a VM
([asustor.md](../install/asustor.md)). Not re-run on 0.6.0.

### Stopping and restarting

With nothing running in it, `stop` and `restart` take under a second: the entry point stops the servers,
then sacdfs. Open files over SMB and NFS do not delay it. `stop_grace_period` in the Compose file is 30 s:
the entry point waits up to 10 s for the servers to let go of the mount, and sacdfs then exits within
`SACDFS_STOP_GRACE` (10 s) even if a process on the same computer still holds a file open (#276).
Raise the period if you raise the grace. In 0.5.0 and earlier, a stop within a few seconds of the start
sometimes took 10 s or more, and Podman, whose default stop timeout is 10 s, killed the container
(`StopSignal SIGTERM failed to stop container ... resorting to SIGKILL`); the container came back healthy
either way. The entry point of 0.6.0 no longer waits for a mount that is already gone. Why macOS must
mount again after a restart (it may drop the share; mount it again from Finder or with `mount_smbfs`): [SMB and restarts](../deployment.md#smb-and-restarts).

## Linux packages

- **Checked** with the 0.6.5 packages built by the release workflow from the 0.6.5 archives:
  install, verify, upgrade from a 0.6.4 package and removal in containers of UBI 9, UBI 10,
  Fedora 44 and 45, Debian 12 and 13, Ubuntu 22.04 and 24.04 (x86_64 and aarch64); and the
  steps above, the service at boot, an upgrade while it runs and removal under systemd on
  RHEL 10 (10.3 packages, SELinux enforcing) and Debian 13, in VMs. The download, check and
  install steps were run against the published 0.6.5 files on UBI 10 and Debian 13 (x86_64),
  and `gh attestation verify` on all five. The COPR steps were run (as root, x86_64) in
  containers: `dnf copr enable` on Fedora 44 and 45; the `.repo` file and the
  `rhel-N-x86_64` form on UBI 9 and UBI 10, standing in for RHEL; and a downloaded `.rpm`
  replaced by the COPR build on `dnf upgrade` (UBI 10). Not run on aarch64. **0.7.2:** the download, check
  and install steps against the published x86_64 files on UBI 10 and Debian 13 (containers):
  `OK`, `sacdfs 0.7.2`, and the settings file and unit in place; the COPR repository has 0.7.2-1
  for every chroot listed above.

## Linux client mounts

### What was checked

- 0.6.0 on Fedora 45: NFS 4.2 and SMB 3.1.1 mounted by hand on the server's own computer, 22 of 22
  files identical to the reference. Mounting SMB printed `could not connect to ::1` (the client tries
  IPv6 first), then worked.
- 0.4.0 on a Fedora 44 VM against a container on another host: both shares from `/etc/fstab`, back
  after a reboot, and a reboot with the server down did not hang. Other ports and an SMB user were
  checked against the TrueNAS app.
- Not checked: `x-systemd.automount` with NFS (SMB only), and distributions other than Fedora as clients.

More about clients and other systems: [deployment guide](../deployment.md#mounting-the-shares-on-clients).

## macOS

**Walk on 0.10.2 (issue 219).** A fresh clone of the macOS 27.2 VM on Apple Silicon, over SSH, deleted afterwards. Worked as written: steps 1 to 5 (download; `shasum -c` OK; unpack and `sacdfs-nfs --version`; start with `mounted on /Users/you/SACD` and `serving ... on 127.0.0.1:20501`, no Gatekeeper prompt for a `curl` download; 3 image folders, `Stereo` and `Multichannel`, 22 files, writes refused); step 6 with SIGINT in place of Control-C (`unmounted`, mount gone). The signature and notarisation checks pass. The port-in-use message and a restart during a read (the read waits, then finishes with the same hash) are as the guide says. All 22 files (DSD and DST images, `.dsf` and `.wav`) read to the end have the same SHA-256 as the Linux 0.10.2 FUSE mount of the same images. Not run: the launch agent (the plist is written and looks right, but `launchctl load -w` fails over SSH with `Bootstrap failed: 125: Domain does not support specified action`; it needs a login session on the screen); a browser download, Finder, players, sleep and wake (need the screen); the Intel archive (no Intel Mac); `gh attestation verify` (no `gh` login in the VM); the options (`--port`, `-o`, `--allow-other`, `--format`, `--pcm-rate`), a second user, building from source, the upsampled view. Observed, to be reproduced before an issue is filed: after `kill -9`, a restart and then SIGTERM, the log said `unmounted` but the mount stayed listed for about 40 s and `ls` gave `Input/output error`; directory dates in the mount showed 9 Dec 2026 while the VM clock said 7 Dec 2026.

- **What was checked with 0.7.0-rc.1** (macOS 27.2 in a VM on Apple hardware, Apple Silicon,
  from the command line, as the user): all 910 corpus files through the `sacdfs-nfs` mount are
  byte-identical to the Linux read of the same release, names look up in NFC and NFD, writes are
  refused, a read during a 20 s restart waits and completes with the same bytes, and the launch
  agent loads and unloads with `launchctl` (not across a real logout). 0.7.0-rc.2 changed only
  the read path and was not checked on macOS; its Linux bytes are rc.1's.

- **What was checked with 0.6.5** (macOS 27.2 in a VM on Apple hardware, Apple Silicon, from
  the command line, as the user, with no root): the archive from the release run, checked with
  its `.sha256`, unpacked and started as in steps 2 to 6:
  - every one of the 910 corpus files is byte-identical to the Linux hashes of the same release
    run;
  - the mount is read-only (`touch` fails with "Read-only file system") and its size is the
    images' total;
  - Control-C unmounts before sacdfs stops;
  - the launch agent, loaded and unloaded with `launchctl` (not across a real logout and
    login);
  - Gatekeeper turned on: a download without the quarantine mark (`curl`) starts; one with it
    (as a browser sets it) doesn't, until the mark is removed before unpacking.

- **What was checked on 5 Dec 2026 from source** (commit b483377, v0.10.1-rc36; macOS 27.2, Apple
  Silicon, in a VM with 4 CPUs and 8 GB): `cargo build --locked --release --features nfs --bins`;
  `tests/upsample.rs` (11 passed), `tests/nfs.rs` (11 passed, 1 ignored) and `tests/macos-nfs.sh`
  (all checks passed: 910 hashes, another user refused, restart with an open file, SIGTERM
  unmounts). The upsampled view was mounted by the system's NFS client with
  `--upsample dsd128,dsd256 --upsample-cache DIR`: 212 view folders over the corpus, one DSD128
  file read twice with the same SHA-256, one DSD256 file read, server memory 30 MB. Not yet
  checked there: the hash of a view file against a Linux mount, memory and speed with real
  albums, `tests/upsample_memory.rs` and `tests/upsample_mount.rs` (Linux only), macOS 15, and
  an Intel Mac. Intel stays checked only by the release's own test on GitHub's runner.

- **The release's own test** ran `tests/macos-nfs.sh` on each archive, on GitHub's macOS 26
  (Apple Silicon) and macOS 15 (Intel) runners: 910 files hashed, all 1,252 names found in both
  Unicode forms, another user refused, the server killed and started again mid-read with the
  same bytes, and SIGTERM unmounting. That is the only check of the Intel archive.

- **Checked before 0.6.5, built from source** (same VM): a read during a 20 s restart waits and
  completes; sacdfs killed for good: reads fail after about a minute and macOS unmounts the
  folder; two users each with their own mount at once, neither able to read the other's; no
  `._` files.

- **Checked elsewhere:** WAV files over 4 GiB (RF64, at `--pcm-rate 352800`) through the same
  server with Linux's NFS client: byte-identical to FUSE, also across the 4 GiB mark. No corpus
  image is that long, and real discs don't go into the VM.

- **Not checked yet:** the Intel archive on a Mac, the Finder, Quick Look, Gatekeeper's dialog
  on a screen, "Connect to Server" (`nfs://localhost:PORT/`), players (Audirvana, Roon Bridge,
  Swinsian and others), sleep and wake (the VM without a screen doesn't sleep), a real login,
  speed against Linux on real discs, and macOS older than 15. They need a Mac with a screen and
  real discs: a VM with graphics, or a Mac set aside for tests.

If you started the program before removing the mark, macOS refused it. In the VM (no screen),
the program waited instead of starting, and macOS kept refusing that copy even after the mark
was removed; a fresh unpack into another folder started. What macOS shows on a screen, and its
"Open Anyway" button in System Settings, were not checked.

About 10 minutes and about 2 GB of disk for Apple's command line tools and Rust. Checked on
macOS 27.2 in a VM on Apple hardware with sacdfs before 0.6.5, not with 0.6.5; the VM got the
command line tools with `softwareupdate`, because the `xcode-select --install` window needs a
screen.

## Windows

**Walk on 0.10.2 (issue 219).** Windows 11 26H2 build 26300, x64, standard user, WinFsp 2.2.26323 already installed, over SSH. Worked as written: steps 2 to 6 (download with `curl.exe`; checksum `True`; unpack and unblock, `sacdfs-win --version` printing `sacdfs-win 0.10.2`; mount on `S:`; one folder per disc, `Stereo` and `Multichannel`, `.dsf` and `.wav` per track, files read to the end, writes refused). As administrator over SSH: the launcher registration (five registry values) and copy to `C:\Program Files`, `launchctl start sacdfs music SOURCE S:` printing `OK` with 3 folders and 22 files, `stop` printing `OK` with the drive gone; a source with a trailing backslash and a drive root (through `subst X:`); a standard user starting and stopping its own launcher mount; `sacdfs-all` as SYSTEM (mount visible and readable to every user, log in `C:\ProgramData\sacdfs.log`, a standard user cannot stop it, `KO launcher: error 5`); a Windows service made with `sc.exe create`; the removal steps. Not run: step 1 (that PC has no winget, and installing needs an administrator); step 7 (no real console over SSH; inconclusive); the logon task firing at a real logon (it registers, Ready, trigger enabled; with an S4U principal its action ran and mounted); the NAS section (no share); Explorer, covers and the administrator-window case (need a desktop session). Findings applied to the guide: winget missing on some Windows 11 installs, the WinFsp installer name, the log-line prefix and the missing `The service sacdfs has been started.` line, a launcher mount visible only in the starting user's logon session, `Start-ScheduledTask` for a user logged on at the screen only (result 267011), `Cannot find path` in the removal steps, the `sc.exe` command (from `cmd.exe`) and its removal, `KO launcher: error 2` with exit code 0 for a name not registered or not running. Also applied to the guide: the Options section now says that `--help` leaves out the tuning options and names the Linux index folder, and that the seek index folder on Windows is `%LOCALAPPDATA%\sacdfs`, made when the first index is kept (no such folder existed after mounting and reading in the walk). Still to walk, by a person at the screen: step 1 with winget, step 7 (Ctrl+C), Explorer, the logon trigger, the macOS launch agent and a browser download.

- **What was checked with 0.7.0-rc.1:** steps 1 to 7 as a standard user on Windows 11 in a VM
  (checksum, unpack, drive letter, Explorer, Ctrl+C): all 186 files of five real discs, and two
  RF64 files over 4 GiB, hash like the Linux build's read. Explorer's Title and Album columns
  show accented titles. With 0.7.0-rc.2: checksum, unpack, mount and the same hashes. A SOURCE ending in a backslash, a drive root and a `subst` drive
  mount through WinFsp.Launcher.

- **What was checked with 0.6.5:** the steps above as a standard user, with the 0.6.5 release zip, on
  Windows 11 25H2 (build 26200) and Windows 10 22H2 (build 19045) in VMs, not on physical
  hardware: the launcher (as a user and as SYSTEM), the logon task across a restart, a Windows
  service (Windows 11), a NAS share as SOURCE (path and mapped drive), hibernating with the drive
  mounted, the removal steps (Windows 10), Explorer as a normal user (listing, thumbnails of
  covers, the details pane, large icons), and audio played to the VM's sound device, recorded and
  compared with the same file played from a local copy (byte-identical in foobar2000). Not run:
  sleep (S3), because the VMs don't wake from it, with or without sacdfs. Plus the checks the
  `windows` workflow runs on every change: every file of the test corpus byte-identical to the
  Linux mount, end of file, names in any case, refused writes, the WinFsp notice, and a clean stop
  on Ctrl+C and Ctrl+Break; and, through the launcher with a `--log-file` after `%1 %2`, a
  folder ending with a backslash and a drive root (`subst`) as SOURCE, each mounted with every
  file and stopped (#466). That workflow runs on GitHub's Windows Server runner; the
  backslash fix has not been run on Windows 10 or 11.

## TrueNAS SCALE

### What was checked

**TrueNAS's own SMB share, on 0.7.0 (#522):** TrueNAS SCALE 25.10.8 in a VM, through the API calls behind the screens (not the web screens). sacdfs installed from a copy of the catalog app with the Mount Folder option of [deploy/truenas/sacdfs](../../deploy/truenas/sacdfs/), rendered by TrueNAS itself, which binds the dataset over `/srv` with `rshared` as the YAML above does; the 136 conformance-corpus images. The SMB share was created while sacdfs was stopped; with the mount present TrueNAS refused it. Over TrueNAS's SMB on 445, as a TrueNAS user with a user-space Linux client (not Windows, Roon or a kernel mount), all 910 DSF and WAV files were identical to a reference, with the Apple-style encoding on (without it, one title holding `:` had a mangled name); writes were refused. Throughput through the VM's user-mode network: 52 to 62 MB/s against 43 to 51 MB/s from the app's own share on 10445, same files. The same 910 files after an app stop and start, a redeploy (the container replaced, as in an update) and two TrueNAS restarts (all files on 445 83 s after the restart call); TrueNAS raised no alert. The Plex catalog app (stable train) with an SMB share storage to the NAS's own address read all 910 files identical, also after sacdfs restarts and TrueNAS restarts; with the dataset as a Host Path it saw `Transport endpoint is not connected` after a sacdfs restart, and an empty folder after a TrueNAS restart. A custom app binding the dataset with `rslave` (uid 568) read them all throughout. TrueNAS's NFS export of the dataset showed `sacd` empty, and of `sacd` itself was refused (NFSv3) or empty (NFSv4.2). The YAML of step 4, with the test's paths and network, installed through the call behind Install via YAML: healthy, NFS on 12049 started, and the same 910 files identical over 445, in the `rslave` app and in Plex. Not run: Windows, Roon or a real Plex scan, macOS, the web screens, a kernel NFS mount of the app's export.

**Catalog app, on 0.7.0:** TrueNAS SCALE 25.10.8 in a VM, not on a TrueNAS appliance, with its standard catalog (no local copy). After a catalog sync, sacdfs was listed in the community train at 0.7.0 (app version 1.0.1), image pinned by digest. It was installed through the API calls behind Apps, Discover Apps, Install (the web screens were not clicked through), as a guest, with the 136 conformance-corpus images in a host-path dataset and SMB on 10445. The app was healthy 11.7 s after the install call, image pull included, with all capabilities dropped but the seven it needs, no new privileges and the images read-only. Over SMB, read as a guest with a user-space client (not a kernel mount), all 910 DSF and WAV files were identical to a reference made with the same image, and a write was refused. A stop took 1.2 s, a start 0.8 s, and the app was healthy 2.9 s after the start, with the same 910 files. Uninstalling, with images and volumes removed, took 1.6 s and left the images unchanged. Not run on 0.7.0: the web screens, NFS, an SMB user, a TrueNAS restart, an update through the catalog, a Windows or macOS client.

**On 0.6.3:** TrueNAS SCALE 25.10.8 in a VM, not on a TrueNAS appliance. The YAML of step 3, with the 0.6.3 image, an images dataset holding three conformance-corpus images and `NFS_CLIENTS: "*"`, installed as a custom app through the API call behind "Install via YAML" (the web screens were not clicked through). The app was **Running** 22 s after the call, image pull included. The logs showed `3 image files`, `mounted`, the SMB share with its user and `NFS SERVER INITIALIZED`. Over SMB on 10445 all 28 DSF and WAV files were identical to a reference; over NFS on 12049 too, read with a user-space NFSv4 client (libnfs) in a container, not a kernel mount. A stop took 2.5 s, a start 1.5 s, and the share answered 0.6 s after the start. After a restart of TrueNAS the app came back by itself; SMB answered 72 s after the restart began, with the same 28 files over SMB and NFS. Not run on 0.6.3: the web screens, a Windows or macOS client, a kernel NFS mount, an update of the app.

**Earlier:** Validated on TrueNAS SCALE 25.10 as a custom app installed from the YAML above (through the API call behind "Install via YAML"), with the published **0.4.0** image, on a library of 414 images. The app was running within 10 seconds and the logs showed what the check above lists. The share listed over SMB on 10445, and a DSF file (starting `DSD `) and a WAV file (starting `RIFF`) read in full. A stop took 2.1 s, a start 1.2 s, and the share answered 1.6 s after the start returned. NFS on 12049 was validated with 0.4.0-rc.2 (a Linux client mounted it and read stereo and multichannel files); with 0.4.0 only a successful NFS RPC to the port was checked, because the host used for that run cannot mount NFS. Screen names may differ between releases. Not run for 0.5.0 to 0.6.2.

## Unraid

### What was checked

*Not checked on Unraid at all:* loading the file in the Docker tab, whether Unraid lets the container use `/dev/fuse` and `SYS_ADMIN`, the Community Applications listing, the icon in Unraid, and NFS from the template. *Run elsewhere:* the template's container, with its Extra Parameters, ports, paths and variables, was started with rootful Podman on a Linux host (Fedora), with the **0.5.0** image and a test set of 135 image files (not 0.6.0). It turned healthy, and the SMB share on 10445 listed the folders and the 457 DSF files, as a guest. **Re-run on 0.6.3:** the template's Extra Parameters, read from the file, with its ports, paths and variables (an SMB user and password set), with rootless Podman on Fedora 45 and three corpus images: healthy in about 6 s; over SMB on the template's port, as the user, all 28 DSF and WAV files identical to a reference, and a wrong password refused; a stop took 0.5 s and the container was healthy again about 2 s after a start. NFS not checked. More on the template, the icon and the checks with the stores' tooling: [store-apps.md](../install/store-apps.md#unraid-install-from-the-template-file).

## OpenMediaVault

### What was checked

Validated on OpenMediaVault 8.6 (Debian 13) in a VM, with the omv-extras Compose plugin (`openmediavault-compose` 8.2) and Docker 29, running a sacdfs **0.4.0** build (`main`). The steps were run through the same calls the web interface makes. The container turned healthy, and NFS and SMB clients read every DSF track of two test discs, matching the reference hashes (29 of 29 over each). OMV's own SMB and NFS services were off. The test VM, a plain Debian 13, got OMV and omv-extras together from the install script above. Not run again for 0.5.0 or 0.6.0.

**OMV 7 (Debian 12, kernel 6.1).** Images up to 0.6.4 serve SMB there, but every NFS listing fails with "Unknown error 524" (#439); use 0.6.5 or later. The 0.6.5 image was checked on Debian 12 with its stock 6.1 kernel in a VM, not on OMV 7, under Docker 20.10 with Docker Compose 1.29 and under Podman 4.3: with `deploy/nas-compose.yaml`, every corpus file hashed the same over NFS, over SMB and inside the container.

**Which file was run where.** That validation used an earlier Compose file (the 0.4.0 image, ports 445 and 2049, OMV's SMB and NFS off). The current file, `deploy/nas-compose.yaml` (ports 10445 and 12049), was not run through OMV's Compose plugin; the same file was run with Docker Compose and Podman elsewhere ([asustor.md](../install/asustor.md#container-route), [docker-podman.md](../install/docker-podman.md)). Not tried: running beside OMV's own SMB or NFS services on those ports.

## Roon

### What was checked

- Roon Server 2.x (its official image) as an app on the same NAS as sacdfs, over SMB. On 0.2.0: Roon imported the tracks, folder art, `Artwork/` trees and a relative-path playlist with all of its entries, picked up an upgrade by itself at its 4-hourly scan, and kept playing through a sacdfs restart.
- On 0.4.1-rc.1 (Roon 2.74 build 1719): the whole library, 4,902 DSF files on both 0.4.0 and 0.4.1 and no album lost; a Force Rescan afterwards took 3.2 s and reported no changes. Peak RSS over about 4 hours was 88 MB at the default cache.
- Not run: Roon on a machine other than the NAS, a restart during a scan. Full results: [clients.md](../clients.md#roon).

## Plex

### What was checked

- 0.1.1: Plex Media Server 1.43.5 as an app on the same NAS over SMB (CIFS, read-only): 406 of 406 tracks found (35 images), codec shown as DSD, durations within 12 ms of the TOC; a sacdfs restart was recovered by Plex's CIFS mount by itself.
- 0.2.0-rc.4: the whole 291-image tree scanned without errors (3,216 tracks).
- 0.4.1-rc.1: 5,132 tracks in 466 albums; upgrading from 0.4.0 named all 279 untitled tracks; rolling back and forward restored every count. Playback through a Plex client was not tested on that candidate.
- Not run: Plex on 0.6.0, and 20 of the 291 images were not seen in one run (cause not found). Full results: [clients.md](../clients.md#plex).

## Jellyfin

### What was checked

- 0.6.0 (published image), Jellyfin 12.4.0, rootless Podman on Fedora; sacdfs in a rootful Podman container, shares mounted with SMB 3.1.1. A 4-disc test set (13 tracks): all 13 found, 6 albums (2 named "... (Multichannel)"), cover art picked up for 4 albums, a stream and an MP3 transcode returned data, and sacdfs restarted under the running container with all 13 files still listed. The library was created and scanned through the API.
- Earlier, on 0.4.0-rc.2 and 0.4.1 with the 5-disc test set: 93 of 93 tracks with `dsf` (186 of 186 with `dsf,wav`), transcoded playback and seeks. Full numbers: [clients.md](../clients.md#jellyfin).
- Not run: Jellyfin reading the SMB or NFS share on a NAS from another machine, and the web-interface clicks.

## Lyrion (Logitech Media Server)

### What was checked

- 0.6.0 (published image), Lyrion 9.1.1, rootless Podman on Fedora; sacdfs in a rootful Podman container, shares mounted with SMB 3.1.1. A 4-disc test set (13 tracks): all 13 found in 6 albums (2 named "... (Multichannel)"), artwork for 4 albums, and sacdfs restarted under the running container with all 13 files still listed. No player was run, so playback was not checked on 0.6.0.
- Earlier, on 0.4.0-rc.2 and 0.4.1 with the 5-disc test set and squeezelite 2.0 (with DSD support): 93 of 93 tracks with `dsf` (186 of 186 with `dsf,wav`), first scan 1.1 s, a rescan with nothing changed read nothing, native DSD playback. Full numbers: [clients.md](../clients.md#lyrion--logitech-media-server).
- Not run: Lyrion reading the SMB or NFS share on a NAS from another machine, a DSD plugin for players without DSD, and the web-interface clicks.

## MPD, moOde and Volumio

### What was checked

- 0.6.0 (published image), MPD 0.24.18 and mpc 0.35 (Fedora 44 packages) in a rootless Podman container as the package's `mpd` user, with a null output; sacdfs in a rootful Podman container, shares mounted with SMB 3.1.1. A 4-disc test set (13 tracks): `mpc update` found all 13 in 6 albums (2 named "... (Multichannel)"), `albumart` returned the cover for the two areas checked (`cover.png` and `folder.png` sources), a 5-channel DSF showed `audio: dsd64:5`, and sacdfs restarted under the running container with all 13 files still listed.
- Earlier, on 0.4.0-rc.2 and 0.4.1-rc.1 with the 5-disc test set: first scan 0.34 s for 93 tracks with `dsf` against 3.6 s with `dsf,wav` (quiet desktop host), `dsd64:2` and `dsd64:6` playing, seeks working. Full numbers: [clients.md](../clients.md#mpd-moode-volumio).
- Not run: moOde and Volumio, a real sound output, DoP or native DSD to a DAC, MPD reading the SMB or NFS share on a NAS from another machine.

## Navidrome

### What was checked

- 0.6.0 (published image), Navidrome 0.64.2, rootless Podman on Fedora; sacdfs in a rootful Podman container, shares mounted with SMB 3.1.1. A 4-disc test set (13 tracks): all 13 found in 6 albums (2 named "... (Multichannel)"), cover art for 4 albums, a full scan took 0.24 s, and sacdfs restarted under the running container with all 13 files still listed. The admin user and scan were done through the API.
- Earlier, on 0.4.0-rc.2 and 0.4.1 with the 5-disc test set: 93 of 93 tracks (186 of 186 with `dsf,wav`), folder art used, renamed and removed images followed, streams and transcodes played. Full numbers: [clients.md](../clients.md#navidrome).
- Not run: Navidrome reading the SMB or NFS share on a NAS from another machine, and the web-interface clicks.

## See also

- [Install guides](../install/README.md)
- [Store submissions](store-submissions.md)
- [Test plan](../test-plan.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
