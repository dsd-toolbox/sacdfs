[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Any other NAS or Linux box with SSH: install sacdfs

# Any other NAS or Linux box with SSH: install sacdfs

sacdfs shows your SACD images (`.iso` files) as folders of DSF and WAV files that any player can read. This page installs the release file by hand on a NAS that has no guide of its own, or on a Linux box you reach over SSH.

It also holds the steps that the NAS guides share ([Synology](synology.md), [QNAP](qnap.md), [ASUSTOR](asustor.md), [TerraMaster](terramaster.md), [UGREEN](ugreen-ugos.md), [ReadyNAS](readynas.md)): if you have one of those, start in its guide, which sends you here for the steps it needs. [The installer](README.md#the-installer-one-line) does all of it in one line, and [docker-podman.md](docker-podman.md) covers a NAS with a container app. By hand it takes about 10 minutes.

**Tested:** 0.6.0, on a Linux system with UGREEN's kernel in a VM: steps 1 to 7 and 9, and the systemd lines of B1 to B4. Not tested: step 8 on this page (it is checked per system in the NAS guides), any ARM NAS, systemd 215, the vendors' settings pages. [Record](../notes/install-tests.md#any-other-nas-or-linux-box-with-ssh-shared-steps).

## What you need

- **An SSH login with administrator rights.** SSH is a way to type commands on the NAS from another computer. Turn it on in your NAS's settings (its help covers where), then log in from a terminal (Windows: PowerShell; macOS: Terminal) with `ssh admin@192.0.2.20` (replace `admin` with your NAS administrator's name and `192.0.2.20` with its address).
- **Root.** The commands below run as root, the all-powerful account. `id -u` must print `0`. If it prints another number, type `sudo -i`, enter your password, and check again.
- **Your data volume's path.** The examples use `/volume1` (Synology, ASUSTOR, UGREEN). TerraMaster uses `/Volume1`, ReadyNAS `/data`, and QNAP a shared folder such as `/share/CACHEDEV1_DATA/Multimedia`. Replace `/volume1` everywhere with yours.
- **A folder of images.** The examples use `/volume1/music`; sacdfs looks for `.iso` files there and in every folder below it.
- **An Intel or AMD chip:** `uname -m` prints `x86_64`. On `aarch64` write `aarch64` for `x86_64` in the file names (no ARM NAS was checked). On `i686`, a 32-bit system, use the `i686` archive: [32-bit x86](binary.md#32-bit-x86).

## Steps

Steps 1 to 4 are the same on every system. After step 4, a system with systemd (`systemctl --version` works: TerraMaster, UGREEN, ReadyNAS OS 6, Debian-based systems) goes to [B1](#steps-with-systemd); any other goes on with step 5.

1. **Check that FUSE is there.** FUSE is the part of the system that lets sacdfs show files.

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   ls -l /dev/fuse
   ```

   *You should see* a line starting with `crw`. If you see `No such file or directory`, type `modprobe fuse` and check again.
2. **Make the folders and go into the first.** Keep sacdfs on the data volume, not in `/root` or `/usr/local/bin` (on some NAS systems those are small or read-only). `/volume1/sacd` is where the DSF and WAV files will appear; anything already in it is hidden while sacdfs runs. Keep both folders at the top of the data volume, `/volume1`, not inside a shared folder: sacdfs runs as root, and anyone who can write inside a shared folder could replace them ([why](installer.md#where-the-files-go)). `ls -ld /volume1` should show `drwxr-xr-x` and the owner `root`.

   <!-- docs-run: setup="dnf -y -q install sudo tar iproute wget less && echo assumeyes=True >> /etc/dnf/dnf.conf && mkdir -p /volume1/music /etc/systemd/system" -->
   ```sh
   mkdir -p /volume1/sacdfs/cache /volume1/sacd
   cd /volume1/sacdfs
   ```
3. **Download sacdfs and its checksum file.**

   <!-- docs-run: -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-linux.tar.gz\ncurl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-linux.tar.gz.sha256'
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.10.3/sacdfs-0.10.3-x86_64-linux.tar.gz
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.10.3/sacdfs-0.10.3-x86_64-linux.tar.gz.sha256
   # /facts
   ```

   *You should see* two progress tables and no line starting `curl: (`.
4. **Check the download.**

   <!-- docs-run: -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='sha256sum -c sacdfs-{version}-x86_64-linux.tar.gz.sha256'
   sha256sum -c sacdfs-0.10.3-x86_64-linux.tar.gz.sha256
   # /facts
   ```

   *You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-x86_64-linux.tar.gz: OK`' -->`sacdfs-0.10.3-x86_64-linux.tar.gz: OK`<!-- /facts -->.
5. **Unpack it and copy out the program and its start script.** (Use `cp`: on TerraMaster `install` is a different tool.)

   <!-- docs-run: -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='tar -xzf sacdfs-{version}-x86_64-linux.tar.gz\ncp sacdfs-{version}-x86_64-linux/sacdfs sacdfs-{version}-x86_64-linux/sacdfs-ctl /volume1/sacdfs/'
   tar -xzf sacdfs-0.10.3-x86_64-linux.tar.gz
   cp sacdfs-0.10.3-x86_64-linux/sacdfs sacdfs-0.10.3-x86_64-linux/sacdfs-ctl /volume1/sacdfs/
   # /facts
   /volume1/sacdfs/sacdfs --version
   ```

   *You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs {version}`' -->`sacdfs 0.10.3`<!-- /facts -->.
6. **Write the settings file.** Change the first line to your images folder.

   <!-- docs-run: -->
   ```sh
   cat > /volume1/sacdfs/sacdfs.conf <<'EOF'
   SACDFS_IMAGES='/volume1/music'
   SACDFS_MOUNT='/volume1/sacd'
   SACDFS_BIN='/volume1/sacdfs/sacdfs'
   SACDFS_OPTIONS='--index-cache /volume1/sacdfs/cache'
   EOF
   ```
7. **Start sacdfs.**

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   SACDFS_CONF=/volume1/sacdfs/sacdfs.conf /volume1/sacdfs/sacdfs-ctl start
   ls /volume1/sacd
   ```

   *You should see* `sacdfs started`, then one folder per image. Each holds `Stereo` and, on multichannel discs, `Multichannel`, with files like `01 - Title.dsf` and `01 - Title.wav`. sacdfs goes on running after you log out. As root it lets every user on the NAS read the files.
8. **Make it start with the NAS.** Until you do this, sacdfs does not come back after a restart. The NAS's own start-up tool runs `sacdfs-ctl` with `SACDFS_CONF` set; see [Start at boot and stop safely](#start-at-boot-and-stop-safely) for the tools of Synology, QNAP and ASUSTOR and for any other system.
9. **To stop sacdfs,** type the line below. **Never stop sacdfs with `kill -9` or `killall -9`:** that gives it no chance to unmount, the mount stays behind with nobody serving it, and everything that touches the folder (a file manager, a share, a player) fails with `Transport endpoint is not connected` until someone runs `umount -l` on it. A plain `kill` or `killall sacdfs` is safe.

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   SACDFS_CONF=/volume1/sacdfs/sacdfs.conf /volume1/sacdfs/sacdfs-ctl stop
   ```

   *You should see* it return within a second or two. A file still open makes it wait up to 30 seconds, then it clears the mount.

### Steps with systemd

For a system with systemd. Do steps 1 to 4 first, in `/volume1/sacdfs` (on TerraMaster `/Volume1/sacdfs`, on ReadyNAS `/data/sacdfs`). The unit is the file that tells systemd how to run sacdfs; it expects the program at `/usr/local/bin/sacdfs` and the settings at `/etc/default/sacdfs`, so these steps do not use `sacdfs-ctl`.

**B1. Unpack the program and the unit and put them in place.**

<!-- docs-run: -->
```sh
# facts:release repo=dsd-toolbox/sacdfs fmt='tar -xzf sacdfs-{version}-x86_64-linux.tar.gz'
tar -xzf sacdfs-0.10.3-x86_64-linux.tar.gz
# /facts
mkdir -p /usr/local/bin
# facts:release repo=dsd-toolbox/sacdfs fmt='cp sacdfs-{version}-x86_64-linux/sacdfs /usr/local/bin/sacdfs\ncp sacdfs-{version}-x86_64-linux/sacdfs.service /etc/systemd/system/sacdfs.service'
cp sacdfs-0.10.3-x86_64-linux/sacdfs /usr/local/bin/sacdfs
cp sacdfs-0.10.3-x86_64-linux/sacdfs.service /etc/systemd/system/sacdfs.service
# /facts
/usr/local/bin/sacdfs --version
```

*You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs {version}`' -->`sacdfs 0.10.3`<!-- /facts -->. (`/usr/local/bin` may not exist on your system; the `mkdir -p` makes it.)

**B2. Write the settings file.** Change the two paths.

<!-- docs-run: -->
```sh
cat > /etc/default/sacdfs <<'EOF'
SACDFS_IMAGES='/volume1/music'
SACDFS_MOUNT='/volume1/sacd'
EOF
```

**B3. Start sacdfs, and make it start with the NAS.**

<!-- docs-run: skip="starts a systemd service, which the docs-run container does not have" -->
```sh
systemctl daemon-reload
systemctl enable --now sacdfs
systemctl is-active sacdfs
ls /volume1/sacd
```

*You should see* `active`, then one folder per image, as in step 7.

**B4. To stop it,** `systemctl stop sacdfs` (it waits up to 30 seconds for open files, then clears the mount); to start it again, `systemctl start sacdfs`; the log is `journalctl -u sacdfs`. Do not use `kill -9` (see step 9).

## Check it worked

<!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
```sh
SACDFS_CONF=/volume1/sacdfs/sacdfs.conf /volume1/sacdfs/sacdfs-ctl status
ls /volume1/sacd
```

*You should see* `sacdfs is running ... mounted on /volume1/sacd` and your images as folders. (With systemd: `systemctl is-active sacdfs` prints `active`.) To play, share `/volume1/sacd` with your NAS's own file sharing (SMB or NFS; [NFS notes](../user-guide.md#sharing-the-mount-over-nfs)) and open it from your player: [the player guides](README.md#which-player-or-music-server).

## Start at boot and stop safely

With systemd, B3 and B4 above do both: the unit starts sacdfs at boot and stops it cleanly. Without systemd, `sacdfs-ctl` is a short script for BusyBox `sh`, used in steps 7 and 9:

| Command | What it does | Exit code |
|---|---|---|
| `sacdfs-ctl start` | Loads FUSE if needed, makes the folder, starts sacdfs with a pid file (`/var/run/sacdfs.pid`) and a log (`/var/log/sacdfs.log`). Refuses if sacdfs already runs. Clears a leftover mount first. | 0 started, 1 failed |
| `sacdfs-ctl stop` | Sends SIGTERM and waits up to 30 s for the process to exit and the mount to go. Only then detaches the mount and uses SIGKILL. | 0 stopped, 1 failed |
| `sacdfs-ctl status` | Says whether sacdfs runs and the folder is mounted. | 0 running, 3 not running, 1 half-way (for example a dead mount) |
| `sacdfs-ctl restart` | stop, then start. | as for the two |

`SACDFS_PIDFILE` and `SACDFS_LOG` in the settings file move the pid file and log. One `sacdfs-ctl` runs at a time (a lock folder next to the pid file): a second `start` or `stop` waits for the first, which matters on ASUSTOR, whose start-up runs the script twice. The NAS's own start-at-boot tool runs the script with `SACDFS_CONF` set:

| System | The tool | Guide |
|---|---|---|
| Synology DSM | Task Scheduler boot-up and shut-down tasks | [synology.md](synology.md) |
| QNAP | `autorun.sh`, once "run user defined processes" is on | [qnap.md](qnap.md) |
| ASUSTOR ADM | `S99sacdfs` and `K01sacdfs` in `/usr/local/etc/init.d` | [asustor.md](asustor.md) |

Any other system: use its start-up hook to run `SACDFS_CONF=/volume1/sacdfs/sacdfs.conf /volume1/sacdfs/sacdfs-ctl start`, and its shut-down hook, if it has one, to run the same with `stop`. Nobody has tried this on another system.

## Update

Stop sacdfs (step 9, or B4), go into its folder (`cd /volume1/sacdfs`), do steps 3 to 5 again with the new release (with systemd, steps 3, 4 and B1), then start it (step 7, or `systemctl start sacdfs`). Your settings file and the start-at-boot hook stay as they are. Copying over the program while it runs fails with `Text file busy`, which is why it is stopped first.

## Remove

1. Stop sacdfs (step 9, or B4) and remove the start-at-boot hook of your NAS (its guide says how). With systemd: `systemctl disable --now sacdfs`, then delete `/etc/systemd/system/sacdfs.service`, `/etc/default/sacdfs` and `/usr/local/bin/sacdfs`, and run `systemctl daemon-reload`.
2. Delete the folders: `rm -r /volume1/sacdfs /volume1/sacd` (the second is empty once sacdfs has stopped). Your images stay.

If you installed with [the installer](README.md#the-installer-one-line), run its `--uninstall` instead.

## If something goes wrong

- **You see:** `sacdfs: FUSE is not loaded: /dev/fuse does not exist.` **Do this:** `modprobe fuse`, then step 7 again.
- **You see:** `sha256sum: ... no properly formatted SHA256 checksum lines found`, or `gzip: stdin: not in gzip format`. **Do this:** the download saved an error page (GitHub may have been down). Delete the two downloaded files and run step 3 again later.
- **You see:** `curl: (28) Operation timed out`. **Do this:** GitHub did not answer; try again later.
- **You see:** `sacdfs: the folder to mount on, /volume1/sacd, does not exist.` **Do this:** `mkdir -p /volume1/sacd` (step 2), then step 7 again.
- **You see:** `./sacdfs: No such file or directory` or `not found`. **Do this:** `./` means "in this folder", and sacdfs is in another. Use the full path: `/volume1/sacdfs/sacdfs`.
- **You see:** `sacdfs: a user other than root needs FUSE's mount helper, fusermount3, and it isn't installed ...`. **Do this:** you are not root and the NAS has no mount helper for other users. `sudo -i`, then step 7 again.
- **You see:** `Permission denied` when a share, an app or another user opens the folder. **Do this:** sacdfs was not started as root, or with `--no-allow-other`. `umount /volume1/sacd`, check `id -u` prints `0`, then start it again as in step 7.
- **You see:** `sacdfs-ctl: not run as root: /volume1/... can be written by its group or by other users ...`. **Do this:** another user could change a file root runs. Do what the message says (`chmod go-w` or `chown 0` on that folder), or move sacdfs's folder to the top of the data volume.
- **You see:** `umount: ... Device or resource busy`. **Do this:** something is using the folder: a share, an app, or a login whose current folder is inside it. Stop that, or `cd /`, then `umount` again.
- **You see:** `... a sacdfs mount of this user's is still mounted there ...`. **Do this:** sacdfs already runs on that folder. `sacdfs-ctl stop` or `umount /volume1/sacd` first.
- **You see:** `flag provided but not defined: -m` (TerraMaster). **Do this:** on TOS, `install` is TerraMaster's own tool. Use `cp`, as in step 5.
- **You see:** `` weak version `GLIBC_2.28' not found `` (QNAP). **Do this:** that is sacdfs 0.4.1 or earlier; use 0.5.0 or later.
- **You see:** `Illegal instruction`. **Do this:** the `x86_64-v3` build on a CPU without AVX2. Use the `x86_64` build ([binary.md](binary.md#binaries)).
- **You see:** the systemd unit logs `Unknown lvalue` lines. **Do this:** nothing. A systemd too old for some hardening options skips them and runs the unit anyway.

## Details

### Options and reasons

- **`--allow-other`** lets users other than root read the files. Without it only root can, and SMB guests and NFS get "Permission denied". It is the default when sacdfs runs as root, so the settings file does not name it.
- **`--index-cache`:** a boot script has no `HOME`, so without it sacdfs logs "no seek index cache" and works without one. The cache folder keeps seeks fast after a remount. The systemd unit keeps its cache in `/var/cache/sacdfs`.
- **Settings file next to the program:** `/etc/default` is not kept across restarts on all NAS systems (QNAP's is a RAM disk), so `SACDFS_CONF` names this file. The systemd unit reads `/etc/default/sacdfs` instead (the example is `sacdfs.conf.example` in the archive and in [`deploy`](../../deploy)).
- **`SACDFS_OPTIONS`** takes any other [options](../options.md), separated by spaces. Keep the file to plain `NAME=value` lines: systemd reads it too.
- **The settings file is data, not a script.** `sacdfs-ctl` reads it as `NAME=value` lines and never runs it as shell code. A value may be in single quotes (`'/volume1/R&B'`; keep `'` and `\` out of paths, because `sacdfs-ctl` and systemd read them differently), in double quotes without `$` or `` ` ``, or bare. It knows `SACDFS_IMAGES`, `SACDFS_MOUNT`, `SACDFS_OPTIONS`, `SACDFS_INDEX_CACHE`, `SACDFS_BIN`, `SACDFS_PIDFILE`, `SACDFS_LOG` and `SACDFS_STOP_WAIT`; it ignores other names with a warning, and stops on `$(...)`, `` `...` `` or a line it cannot read.
- **Only root may be able to change what root runs.** Run as root, `sacdfs-ctl` refuses to start, stop or report if the settings file, the program, `sacdfs-ctl` itself, or any folder above them is owned by another user or writable by its group or by others (a folder with the sticky bit, such as `/tmp`, is allowed). The message names the folder and the fix. This is why sacdfs's folder sits at the top of the data volume and not inside a shared folder ([GHSA-wfjg-pqhm-4mm2](https://github.com/dsd-toolbox/sacdfs/security/advisories/GHSA-wfjg-pqhm-4mm2)).
- **After a restart,** a mount that sacdfs left behind is cleared by the next start. A client on macOS must mount its share again after any sacdfs restart ([deployment guide](../deployment.md#smb-and-restarts)).
- **The systemd unit** loads FUSE if `/dev/fuse` is missing, makes the folder to mount on, restarts sacdfs if it crashes, clears any mount left behind after a stop, and limits what sacdfs may do (only the rights to mount and to read your images, no devices but `/dev/fuse`, a system call filter). If a file on the mount is still open at stop, sacdfs exits `--stop-grace` seconds (10 by default) after SIGTERM; if you raise it, raise `TimeoutStopSec` and `SACDFS_STOP_WAIT` too. What each option does: [systemd unit](../deployment.md#systemd-unit).
- **Containers instead:** [docker-podman.md](docker-podman.md) and the NAS guides' container sections.

## See also

- [Install guide](README.md)
- [The installer](installer.md)
- [Deployment reference](../deployment.md)
- [Beta testing](../beta-testing.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
