[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Synology DSM: install sacdfs

# Synology DSM: install sacdfs

sacdfs shows your SACD images (`.iso` files) as folders of DSF and WAV files that any player can read. This page installs it from the release file and starts it by itself whenever the NAS starts, with DSM's Task Scheduler.

The steps that are the same on every NAS are on [the shared NAS page](nas-binary.md); this page says when to go there. [The installer](README.md#the-installer-one-line) does all of it in one line; by hand it takes about 15 minutes.

**Tested:** 0.6.0, on DSM 7.4.1 in a VM, not on Synology hardware: every step below, including the boot task after a restart. Not tested: the shut-down task on its own, DSM's web screens, SMB, Container Manager, `sudo -i`. [Record](../notes/install-tests.md#synology-dsm).

## What you need

- A Synology NAS with an Intel or AMD chip (`uname -m` in step 1 prints `x86_64`).
- An administrator login over SSH. SSH is a way to type commands on the NAS from another computer.
- A folder of SACD images on the NAS. This page uses `/volume1/music`; change it to yours.
- About 100 MB free on `/volume1`.

## Steps

1. **Log in over SSH as root.** In DSM, Control Panel, Terminal & SNMP, tick "Enable SSH service". On your computer (Windows: PowerShell; macOS: Terminal) type `ssh admin@192.0.2.20` (replace `admin` with your NAS administrator's name and `192.0.2.20` with its address), then `sudo -i` and your password. Check:

   <!-- docs-run: -->
   ```sh
   id -u && uname -m
   ```

   *You should see* `0` and `x86_64`.
2. **Load FUSE.** FUSE is the part of the system that lets sacdfs show files. DSM does not load it, so this replaces step 1 of the shared page.

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   modprobe fuse
   ls -l /dev/fuse
   ```

   *You should see* a line starting with `crw`.
3. **Install and start sacdfs.** Open [the shared NAS page](nas-binary.md#steps) and do its steps 2 to 7 in order: make the folders, download, check, unpack, write the settings file, start. DSM's paths are the ones written there, `/volume1` and `/volume1/music`; change only the images folder, in step 6, to yours. Then come back here.

   *You should see* `sacdfs started`, then one folder per image in `/volume1/sacd`.
4. **Make it start and stop with the NAS.** These two commands make DSM's Task Scheduler run the script at start-up and at shut-down. The shut-down task matters: it stops sacdfs cleanly.

   <!-- docs-run: skip="runs on the NAS's own operating system, which is not available here" -->
   ```sh
   mkdir -p /usr/syno/etc/esynoscheduler
   esynoscheduler --create task_name=sacdfs-start event=bootup enable=true owner='{"0":"root"}' \
     operation_type=script operation='SACDFS_CONF=/volume1/sacdfs/sacdfs.conf /volume1/sacdfs/sacdfs-ctl start'
   esynoscheduler --create task_name=sacdfs-stop event=shutdown enable=true owner='{"0":"root"}' \
     operation_type=script operation='SACDFS_CONF=/volume1/sacdfs/sacdfs.conf /volume1/sacdfs/sacdfs-ctl stop'
   esynoscheduler --list
   ```

   *You should see* both tasks listed. The same tasks can be made in Control Panel, Task Scheduler, Create, Triggered Task, User-defined script, user `root`, event Boot-up (and Shut-down for the stop task).
5. **Restart the NAS the way DSM does, and look again.** Use this command, not `reboot`: a plain `reboot` skips the shut-down task and kills sacdfs without unmounting.

   <!-- docs-run: skip="runs on the NAS's own operating system, which is not available here" -->
   ```sh
   synopoweroff -r
   ```

   Wait about 3 minutes, log in again, and run `ls /volume1/sacd`. *You should see* the same folders.

## Check it worked

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
ls /volume1/sacd
```

*You should see* your images as folders. To play, share `/volume1/sacd` with DSM's own file sharing (SMB or NFS) and open it from your player: [the player guides](README.md#which-player-or-music-server).

## Update

Follow [Update](nas-binary.md#update) on the shared page: stop sacdfs, download and unpack the new release, start it. The settings file and the two Task Scheduler tasks stay as they are.

## Remove

Stop sacdfs, delete the two tasks, then delete the folders (`/volume1/sacd` is empty once sacdfs has stopped). Your images stay.

<!-- docs-run: skip="runs on the NAS's own operating system, which is not available here" -->
```sh
SACDFS_CONF=/volume1/sacdfs/sacdfs.conf /volume1/sacdfs/sacdfs-ctl stop
esynoscheduler --delete task_name=sacdfs-start
esynoscheduler --delete task_name=sacdfs-stop
rm -r /volume1/sacdfs /volume1/sacd
```

## If something goes wrong

- **You see:** `sacdfs: FUSE is not loaded: /dev/fuse does not exist.` **Do this:** `modprobe fuse` (step 2), then start sacdfs again ([step 7](nas-binary.md#steps) of the shared page). The start script does this by itself at start-up.
- **You see:** `Permission denied` when a share or an app opens the folder. **Do this:** you started sacdfs without being root. Run `id -u` (it must print `0`), stop sacdfs and start it again.
- **Anything else** (a bad download, a busy folder, `Illegal instruction`): [If something goes wrong](nas-binary.md#if-something-goes-wrong) on the shared page.

## Details

- **Why `/volume1/sacdfs` and not `/root`:** `/root` says "FOR SYSTEM USE ONLY" on DSM and the system folders are small. Keep sacdfs on the data volume.
- **Why `modprobe fuse`:** DSM has FUSE 2's `fusermount` but not FUSE 3's `fusermount3`, and does not load FUSE. As root sacdfs needs neither tool. `sacdfs-ctl` loads FUSE at every start.
- **Why `--index-cache`:** a Task Scheduler task has no `HOME`, so without it sacdfs logs "no seek index cache" and works without one.
- **Container Manager:** untested. It needs a DSM storage volume, and DSM's own file services use ports 445 and 2049, which is why [deploy/nas-compose.yaml](../../deploy/nas-compose.yaml) publishes 10445 and 12049. Whether Container Manager allows `/dev/fuse` and `SYS_ADMIN` is unknown. See [docker-podman.md](docker-podman.md#compose).

Reports from real hardware are welcome through the [NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml).

## See also

- [Shared NAS steps](nas-binary.md)
- [Install guide](README.md)
- [Deployment reference](../deployment.md)
- [Beta testing](../beta-testing.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
