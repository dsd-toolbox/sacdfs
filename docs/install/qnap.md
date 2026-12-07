[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › QNAP: install sacdfs

# QNAP: install sacdfs

sacdfs shows your SACD images (`.iso` files) as folders of DSF and WAV files that any player can read. This page installs it from the release file and starts it by itself whenever the NAS starts, with QNAP's `autorun.sh`.

Only the download is on [the shared NAS page](nas-binary.md); every other step is here, with QNAP's own paths. [The installer](README.md#the-installer-one-line) does all of it in one line; by hand it takes about 15 minutes.

**Tested:** 0.6.0 on QuTScloud 5.2.9 in a VM, not on QNAP hardware (QTS and QuTS hero may differ), with a hand-made ext4 volume: every step below, and steps 2 to 6 and 8 again on 0.6.3. Not tested: a restart that keeps the settings (QuTScloud lost them), QNAP volumes, the QNAP web screens, SMB, QTS and QuTS hero. [Record](../notes/install-tests.md#qnap).

## What you need

- A QNAP NAS with an Intel or AMD chip (`uname -m` in step 1 prints `x86_64`).
- An administrator login over SSH. SSH is a way to type commands on the NAS from another computer.
- A folder of SACD images on the NAS, in a QNAP shared folder. This page uses a folder `music` in the shared folder `Multimedia`; change the paths to yours.
- About 100 MB free on the data volume.

## Steps

1. **Log in over SSH as `admin`.** In QNAP's Control Panel, Network & File Services, Telnet / SSH, tick "Allow SSH connection". On your computer (Windows: PowerShell; macOS: Terminal) type `ssh admin@192.0.2.20` (replace `192.0.2.20` with your NAS's address). On QNAP `admin` is root, and QNAP has FUSE, so there is nothing to load. Check:

   <!-- docs-run: -->
   ```sh
   id -u && uname -m
   ```

   *You should see* `0` and `x86_64`.
2. **Make the folders and go into the first.** sacdfs's own files go in a hidden folder at the top of the data volume, `/share/CACHEDEV1_DATA/.sacdfs`, next to QNAP's own `.qpkg`: not in a shared folder, and not in QNAP's system folders, which are on a small RAM disk. Root runs these files at every start, so only root may be able to change them. `/share/CACHEDEV1_DATA/sacd` is where the DSF and WAV files will appear; anything already in it is hidden while sacdfs runs.

   <!-- docs-run: skip="QNAP's own volume path, /share/CACHEDEV1_DATA, which the docs-run container does not have" -->
   ```sh
   ls -ld /share/CACHEDEV1_DATA
   mkdir -p /share/CACHEDEV1_DATA/.sacdfs/cache /share/CACHEDEV1_DATA/sacd
   chmod 0755 /share/CACHEDEV1_DATA/.sacdfs
   cd /share/CACHEDEV1_DATA/.sacdfs
   ```

   *You should see* a line starting `drwxr-xr-x` with the owner `admin`. If it starts `drwxrwxrwx` or similar, other users can write there: use another folder that only `admin` can change, and the same in every step below.
3. **Download and check the archive.** Stay in this folder, `/share/CACHEDEV1_DATA/.sacdfs`, and do steps 3 and 4 of [the shared NAS page](nas-binary.md#steps) (download, check) as written there. Then come back here.

   *You should see* `OK` from the check.
4. **Unpack it and copy out the program and its start script.**

   <!-- docs-run: skip="copies into QNAP's own volume path, which the docs-run container does not have" -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='tar -xzf sacdfs-{version}-x86_64-linux.tar.gz\ncp sacdfs-{version}-x86_64-linux/sacdfs sacdfs-{version}-x86_64-linux/sacdfs-ctl /share/CACHEDEV1_DATA/.sacdfs/'
   tar -xzf sacdfs-0.10.2-x86_64-linux.tar.gz
   cp sacdfs-0.10.2-x86_64-linux/sacdfs sacdfs-0.10.2-x86_64-linux/sacdfs-ctl /share/CACHEDEV1_DATA/.sacdfs/
   # /facts
   /share/CACHEDEV1_DATA/.sacdfs/sacdfs --version
   ```

   *You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs {version}`' -->`sacdfs 0.10.2`<!-- /facts -->.
5. **Write the settings file.** Change the first line to your images folder. Keep each path in single quotes.

   <!-- docs-run: skip="writes into QNAP's own volume path, which the docs-run container does not have" -->
   ```sh
   cat > /share/CACHEDEV1_DATA/.sacdfs/sacdfs.conf <<'EOF'
   SACDFS_IMAGES='/share/CACHEDEV1_DATA/Multimedia/music'
   SACDFS_MOUNT='/share/CACHEDEV1_DATA/sacd'
   SACDFS_BIN='/share/CACHEDEV1_DATA/.sacdfs/sacdfs'
   SACDFS_OPTIONS='--index-cache /share/CACHEDEV1_DATA/.sacdfs/cache'
   EOF
   ```

   `/share/CACHEDEV1_DATA/Multimedia` and not `/share/Multimedia`: the second is a link, and the mount is listed under the real path.
6. **Start sacdfs.**

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   SACDFS_CONF=/share/CACHEDEV1_DATA/.sacdfs/sacdfs.conf /share/CACHEDEV1_DATA/.sacdfs/sacdfs-ctl start
   ls /share/CACHEDEV1_DATA/sacd
   ```

   *You should see* `sacdfs started`, then one folder per image. Each holds `Stereo` and, on multichannel discs, `Multichannel`, with files like `01 - Title.dsf` and `01 - Title.wav`. sacdfs goes on running after you log out. If `sacdfs-ctl` says `not run as root: ...`, a folder on the way can be changed by other users: it names the folder and the fix.
7. **Switch on "run user defined processes".** QNAP only runs start-up scripts when this is on. Type:

   <!-- docs-run: skip="runs on the NAS's own operating system, which is not available here" -->
   ```sh
   setcfg Misc Autorun TRUE -f /etc/config/uLinux.conf
   ```

   (The same switch is in the QNAP settings: Control Panel, System, Hardware, General, "Run user defined processes during startup".)
8. **Make it start with the NAS.** QNAP runs `autorun.sh` early at start-up, before the data volume is ready, so this script waits for the volume (up to 10 minutes) in the background and then starts sacdfs. The file lives on a small flash partition, which these commands open and close.

   <!-- docs-run: skip="runs on the NAS's own operating system, which is not available here" -->
   <!-- docs-lint: ignore placeholder -- the shell variables belong to the autorun script, and the boot partition differs per QNAP model -->
   ```sh
   mount $(/sbin/hal_app --get_boot_pd port_id=0)6 -t ext2 /tmp/config
   cat > /tmp/config/autorun.sh <<'EOF'
   #!/bin/sh
   (
     D=/share/CACHEDEV1_DATA/.sacdfs
     i=0
     while [ ! -x "$D/sacdfs-ctl" ] && [ $i -lt 120 ]; do sleep 5; i=$((i + 1)); done
     SACDFS_CONF="$D/sacdfs.conf" "$D/sacdfs-ctl" start
   ) > /tmp/sacdfs-autorun.log 2>&1 &
   EOF
   chmod +x /tmp/config/autorun.sh
   umount /tmp/config
   ```

   QNAP has no shut-down hook; its own restart sends every program a polite stop signal, and sacdfs unmounts cleanly on it.
9. **Restart the NAS, and look again.**

   <!-- docs-run: skip="runs on the NAS's own operating system, which is not available here" -->
   ```sh
   reboot
   ```

   Wait 5 to 10 minutes, log in again, and run `ls /share/CACHEDEV1_DATA/sacd`. *You should see* the same folders.

## Moving an earlier install out of the shared folder

If you installed with 0.6.3 or earlier, sacdfs's files are in the shared folder `Multimedia`, where share users could replace them. Run [the installer](README.md#the-installer-one-line) again, or by hand stop sacdfs with `kill $(cat /var/run/sacdfs.pid)` (do not run the old `sacdfs-ctl`: someone may have changed it), delete `/share/CACHEDEV1_DATA/Multimedia/sacdfs`, and do steps 2 to 9 above. Then point your players at the new `sacd` folder.

## Check it worked

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
ls /share/CACHEDEV1_DATA/sacd
```

*You should see* your images as folders. To play, share the `sacd` folder with QNAP's own file sharing (SMB or NFS): in Control Panel, Shared Folders, make a shared folder named `sacd` on the same volume, which is `/share/CACHEDEV1_DATA/sacd`, and open it from your player: [the player guides](README.md#which-player-or-music-server).

## Update

Stop sacdfs (the first command under [Remove](#remove)), do steps 3 and 4 above with the new release, then start it again (step 6). The settings file and `autorun.sh` stay as they are.

## Remove

Stop sacdfs:

<!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
```sh
SACDFS_CONF=/share/CACHEDEV1_DATA/.sacdfs/sacdfs.conf /share/CACHEDEV1_DATA/.sacdfs/sacdfs-ctl stop
```

Then remove `autorun.sh` the way step 8 made it (`mount`, delete the file, `umount`; if it holds anything else, delete only the sacdfs block), switch "run user defined processes" off again if nothing else needs it (`setcfg Misc Autorun FALSE -f /etc/config/uLinux.conf`), then delete `/share/CACHEDEV1_DATA/.sacdfs` and `/share/CACHEDEV1_DATA/sacd`. Your images stay.

## If something goes wrong

- **You see:** `` weak version `GLIBC_2.28' not found ``. **Do this:** that is sacdfs 0.4.1 or older, which needs a newer system library than QNAP has. Use 0.5.0 or newer.
- **You see:** `sacdfs: the folder to mount on, ..., does not exist.` **Do this:** `mkdir -p /share/CACHEDEV1_DATA/sacd` (step 2).
- **You see:** `./sacdfs: not found`. **Do this:** use the full path, `/share/CACHEDEV1_DATA/.sacdfs/sacdfs`.
- **Anything else** (a bad download, `Permission denied`, a busy folder, `Illegal instruction`): [If something goes wrong](nas-binary.md#if-something-goes-wrong) on the shared page, with QNAP's paths.

## Container route

QNAP's Container Station, from the App Center, gives Docker and Compose. [deploy/nas-compose.yaml](../../deploy/nas-compose.yaml) runs as published with only the images path changed, with `docker compose up -d` over SSH. QNAP's own file services use ports 445 and 2049, so the file publishes 10445 and 12049. More: [docker-podman.md](docker-podman.md#compose). Container Station's own screens were not tested.

Reports from real hardware are welcome through the [NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml), with the system's version, how sacdfs was started, and what worked.

## See also

- [Shared NAS steps](nas-binary.md)
- [Install guide](README.md)
- [Deployment reference](../deployment.md)
- [Beta testing](../beta-testing.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
