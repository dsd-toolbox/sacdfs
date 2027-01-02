[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Install on a NAS by hand

# Install on a NAS by hand

This page installs sacdfs from the release archive on a NAS you reach over SSH, step by
step. [The installer](README.md#the-installer-one-line) does the same in one line; use this
page if you want to do each step yourself. It takes about 15 minutes.

The steps are the same on every NAS except for a few things: the path of the data volume,
how FUSE is loaded, and how the NAS starts a program at boot. First read the section for
your system, then do the steps:
[Synology DSM](#synology-dsm) · [QNAP](#qnap) · [ASUSTOR ADM](#asustor-adm) ·
[TerraMaster TOS](#terramaster-tos) · [UGREEN UGOS Pro](#ugreen-ugos-pro) ·
[Netgear ReadyNAS OS 6](#netgear-readynas-os-6) · [OpenMediaVault](#openmediavault).

## What you need

- **An SSH login with administrator rights.** SSH is a way to type commands on the NAS from
  another computer. Turn it on in the settings of your NAS (the section for your system says
  where, if we know it), then
  type `ssh admin@192.0.2.20` in a terminal (Windows: PowerShell; macOS: Terminal), with
  your administrator's name and the address of your NAS.
- **Root.** `id -u` must print `0`. If it prints another number, type `sudo -i`.
- **The path of your data volume.** The steps use `/volume1`. Type your own everywhere.
- **A folder of images.** The steps use `/volume1/music`. sacdfs finds `.iso` files there
  and in every folder below it.
- **A 64-bit Intel or AMD processor:** `uname -m` prints `x86_64`. If it prints `aarch64`,
  write `aarch64` for `x86_64` in the file names. If it prints `i686`, see
  [32-bit x86](packages.md#32-bit-x86).

## Steps

Steps 1 to 4 are the same everywhere. After step 4, a system with systemd (TerraMaster,
UGREEN, ReadyNAS) goes on with [Steps with systemd](#steps-with-systemd). Synology, QNAP
and ASUSTOR go on with step 5.

1. **Check that FUSE is there.** FUSE is the part of the system that lets sacdfs show files.

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   ls -l /dev/fuse
   ```

   *You should see* a line starting with `crw`. If you see `No such file or directory`, type
   `modprobe fuse` and look again.
2. **Make the folders and go into the first.** The tracks will appear in `/volume1/sacd`.
   Keep both folders at the top of the data volume, not inside a shared folder: root runs
   these files, so nobody else may be able to change them.

   <!-- docs-run: setup="dnf -y -q install sudo tar iproute wget less && echo assumeyes=True >> /etc/dnf/dnf.conf && mkdir -p /volume1/music /etc/systemd/system" -->
   ```sh
   mkdir -p /volume1/sacdfs/cache /volume1/sacd
   cd /volume1/sacdfs
   ```
3. **Download sacdfs and its checksum file.**

   <!-- docs-run: -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-linux.tar.gz\ncurl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-linux.tar.gz.sha256'
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.5/sacdfs-0.12.5-x86_64-linux.tar.gz
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.5/sacdfs-0.12.5-x86_64-linux.tar.gz.sha256
   # /facts
   ```
4. **Check the download.**

   <!-- docs-run: -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='sha256sum -c sacdfs-{version}-x86_64-linux.tar.gz.sha256'
   sha256sum -c sacdfs-0.12.5-x86_64-linux.tar.gz.sha256
   # /facts
   ```

   *You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-x86_64-linux.tar.gz: OK`' -->`sacdfs-0.12.5-x86_64-linux.tar.gz: OK`<!-- /facts -->.
5. **Unpack it and copy out the program and its start script.** (Use `cp`: on TerraMaster `install` is a different tool.)

   <!-- docs-run: -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='tar -xzf sacdfs-{version}-x86_64-linux.tar.gz\ncp sacdfs-{version}-x86_64-linux/sacdfs sacdfs-{version}-x86_64-linux/sacdfs-ctl /volume1/sacdfs/'
   tar -xzf sacdfs-0.12.5-x86_64-linux.tar.gz
   cp sacdfs-0.12.5-x86_64-linux/sacdfs sacdfs-0.12.5-x86_64-linux/sacdfs-ctl /volume1/sacdfs/
   # /facts
   /volume1/sacdfs/sacdfs --version
   ```

   *You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs {version}`' -->`sacdfs 0.12.5`<!-- /facts -->.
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

   Other [options](../options.md) go into `SACDFS_OPTIONS`, separated by spaces.
7. **Start sacdfs.**

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   SACDFS_CONF=/volume1/sacdfs/sacdfs.conf /volume1/sacdfs/sacdfs-ctl start
   ls /volume1/sacd
   ```

   *You should see* `sacdfs started`, then one folder per image. sacdfs goes on running
   after you log out.
8. **Make it start with the NAS.** Do the start-up step in the section for your system,
   below. Until then sacdfs does not come back after a restart.
9. **Share the folder.** Share `/volume1/sacd` with the file sharing of your NAS (SMB or
   NFS), read-only, and open it from your player ([players](../clients.md)).

### Steps with systemd

For TerraMaster, UGREEN, ReadyNAS and other systems with systemd. Do steps 1 to 4 first.
systemd then starts sacdfs at boot and stops it cleanly.

1. **Unpack the program and the service file and put them in place.**

   <!-- docs-run: -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='tar -xzf sacdfs-{version}-x86_64-linux.tar.gz'
   tar -xzf sacdfs-0.12.5-x86_64-linux.tar.gz
   # /facts
   mkdir -p /usr/local/bin
   # facts:release repo=dsd-toolbox/sacdfs fmt='cp sacdfs-{version}-x86_64-linux/sacdfs /usr/local/bin/sacdfs\ncp sacdfs-{version}-x86_64-linux/sacdfs.service /etc/systemd/system/sacdfs.service'
   cp sacdfs-0.12.5-x86_64-linux/sacdfs /usr/local/bin/sacdfs
   cp sacdfs-0.12.5-x86_64-linux/sacdfs.service /etc/systemd/system/sacdfs.service
   # /facts
   /usr/local/bin/sacdfs --version
   ```

   *You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs {version}`' -->`sacdfs 0.12.5`<!-- /facts -->. (`/usr/local/bin` may not exist on your system; the `mkdir -p` makes it.)
2. **Write the settings file.** Change the two paths to yours.

   <!-- docs-run: -->
   ```sh
   cat > /etc/default/sacdfs <<'EOF'
   SACDFS_IMAGES='/volume1/music'
   SACDFS_MOUNT='/volume1/sacd'
   EOF
   ```
3. **Start sacdfs, and make it start with the NAS.**

   <!-- docs-run: skip="starts a systemd service, which the docs-run container does not have" -->
   ```sh
   systemctl daemon-reload
   systemctl enable --now sacdfs
   systemctl is-active sacdfs
   ls /volume1/sacd
   ```

   *You should see* `active`, then one folder per image.
4. **Share the folder,** as in step 9 above.

`systemctl stop sacdfs` stops it, `systemctl start sacdfs` starts it again, and
`journalctl -u sacdfs` shows its log.

## Start at boot and stop safely

Without systemd, the script `sacdfs-ctl` starts and stops sacdfs. The NAS runs it at boot
and at shut-down, with `SACDFS_CONF` set to your settings file:

| Command | What it does |
|---|---|
| `sacdfs-ctl start` | loads FUSE if needed and starts sacdfs. The log is `/var/log/sacdfs.log` |
| `sacdfs-ctl stop` | asks sacdfs to stop and waits up to 30 seconds for open files |
| `sacdfs-ctl status` | says whether sacdfs runs and the folder is mounted |
| `sacdfs-ctl restart` | stop, then start |

<!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
```sh
SACDFS_CONF=/volume1/sacdfs/sacdfs.conf /volume1/sacdfs/sacdfs-ctl stop
```

**Never stop sacdfs with `kill -9`.** It then cannot unmount, and everything that touches
the folder fails with `Transport endpoint is not connected` until someone runs `umount -l`
on it. A plain `kill` is safe.

On a system that has no section below, put the `start` line into its start-up script and
the `stop` line into its shut-down script, if it has one. We have not tried this on other
systems.

## Synology DSM

- **Paths:** `/volume1`, as in the steps.
- **SSH:** in DSM, Control Panel, Terminal & SNMP, tick "Enable SSH service".
- **FUSE:** DSM does not load it. In step 1 type `modprobe fuse` first. If `/dev/fuse` is
  still missing, type `insmod /lib/modules/fuse.ko`. `/dev/fuse` must be there before the
  first start. `sacdfs-ctl` loads FUSE at every later start; 0.12.5 and earlier try only
  `modprobe`.
- **Start and stop with the NAS (step 8):** two tasks in DSM's Task Scheduler. The
  shut-down task matters: it stops sacdfs cleanly.

  <!-- docs-run: skip="runs on the NAS's own operating system, which is not available here" -->
  ```sh
  mkdir -p /usr/syno/etc/esynoscheduler
  esynoscheduler --create task_name=sacdfs-start event=bootup enable=true owner='{"0":"root"}' \
    operation_type=script operation='SACDFS_CONF=/volume1/sacdfs/sacdfs.conf /volume1/sacdfs/sacdfs-ctl start'
  esynoscheduler --create task_name=sacdfs-stop event=shutdown enable=true owner='{"0":"root"}' \
    operation_type=script operation='SACDFS_CONF=/volume1/sacdfs/sacdfs.conf /volume1/sacdfs/sacdfs-ctl stop'
  esynoscheduler --list
  ```

  *You should see* both tasks. You can make the same tasks in Control Panel, Task
  Scheduler, Create, Triggered Task, User-defined script, with the user `root`.
- **Restart:** use `synopoweroff -r`, not `reboot`. A plain `reboot` skips the shut-down
  task.
- **Remove:** `esynoscheduler --delete task_name=sacdfs-start` and the same for
  `sacdfs-stop`.

- **Share the folder (step 9):** share `/volume1/sacd` with DSM's own file sharing (SMB or
  NFS). We have not tried this step: our virtual machine has neither DSM's web screens nor
  its SMB service, so we cannot give the clicks. What we did try there, with sacdfs 0.12.5:
  DSM's NFS server, started by hand, gave another computer a DSF and a WAV file over NFSv4
  without an error in a single byte. sacdfs runs as root, so other users and services
  of the NAS can read the folder. The way of sharing that is tested is the
  [container](docker-podman.md), with its own shares on ports 10445 and 12049. If you get it to work, or not, please tell us in the
  [NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml).
- **Permission denied when a share or an app opens the folder:** sacdfs was started
  without being root. Type `id -u` (it must print `0`), stop sacdfs and start it again.

Run by us on DSM 7.4.1 in a virtual machine, not on Synology hardware, with sacdfs 0.6.0:
the steps above, and the boot task after a restart. Not run: the shut-down task on its own,
DSM's web screens, SMB, and Container Manager. With 0.12.5, in such a virtual machine: the
installer with `--method ctl`, after FUSE was loaded by hand, and reading the files. The boot
task could not be checked in that run.

## QNAP

- **Paths:** sacdfs's files go into `/share/CACHEDEV1_DATA/.sacdfs`, the tracks appear in
  `/share/CACHEDEV1_DATA/sacd`. Write these for `/volume1/sacdfs` and `/volume1/sacd` in
  every step. Your images are in a shared folder, for example
  `/share/CACHEDEV1_DATA/Multimedia/music`. Use the path with `CACHEDEV1_DATA`, not
  `/share/Multimedia`, which is a link.
- **Login:** on QNAP `admin` is root.
- **FUSE:** QNAP has it. Nothing to load.
- **In step 2,** also type `chmod 0755 /share/CACHEDEV1_DATA/.sacdfs`.
- **Start with the NAS (step 8).** First switch on "Run user defined processes during
  startup" (Control Panel, System, Hardware, General), or type:

  <!-- docs-run: skip="runs on the NAS's own operating system, which is not available here" -->
  ```sh
  setcfg Misc Autorun TRUE -f /etc/config/uLinux.conf
  ```

  Then write `autorun.sh`. QNAP runs it early, before the data volume is ready, so the
  script waits for the volume, up to 10 minutes. The file is on a small flash partition,
  which these commands open and close:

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

  QNAP has no shut-down script. Its own restart sends every program a stop signal, and
  sacdfs unmounts on it.
- **Share the folder (step 9):** in Control Panel, Shared Folders, make a shared folder
  named `sacd` on the same volume. We could not test reading it from another
  computer: our virtual machine has no SMB service, and its NFS server did not start.
- **Remove:** delete `autorun.sh` the same way (`mount`, delete the file, `umount`). If it
  holds other lines, delete only the sacdfs block.

Run by us on QuTScloud 5.2.9 in a virtual machine, not on QNAP hardware, with sacdfs 0.6.0
and 0.6.3. With 0.12.5, in such a virtual machine: the installer with `--method ctl`, and
reading the files on it; the start after a restart was not checked. QTS and QuTS hero may
differ.

## ASUSTOR ADM

- **Paths:** `/volume1`, as in the steps.
- **FUSE:** ADM has it. Nothing to load.
- **If `curl` or `umount` is "not found",** type
  `export PATH=$PATH:/usr/builtin/bin:/usr/builtin/sbin`.
- **Start and stop with the NAS (step 8):** ADM runs every `S` file in
  `/usr/local/etc/init.d` at start-up and every `K` file at shut-down. One file does both:

  <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
  ```sh
  cat > /usr/local/etc/init.d/S99sacdfs <<'EOT'
  #!/bin/sh
  export SACDFS_CONF=/volume1/sacdfs/sacdfs.conf
  case $1 in
      start | stop | restart | status) exec /volume1/sacdfs/sacdfs-ctl "$1" ;;
  esac
  EOT
  chmod +x /usr/local/etc/init.d/S99sacdfs
  ln -s S99sacdfs /usr/local/etc/init.d/K01sacdfs
  ```
- **Remove:** `rm /usr/local/etc/init.d/S99sacdfs /usr/local/etc/init.d/K01sacdfs`.

Run by us on ADM 5.1.4 in a virtual machine, not on ASUSTOR hardware, with sacdfs 0.6.0.
The stop at shut-down was not checked.

## TerraMaster TOS

- **Paths:** `/Volume1`, with a capital V. Write `/Volume1/sacdfs`, `/Volume1/sacd` and
  `/Volume1/music` in the steps.
- **FUSE:** TOS has it. Nothing to load.
- **Start with the NAS:** TOS has systemd. Use [Steps with systemd](#steps-with-systemd).
- **Copy with `cp`,** as the steps do. On TOS, `install` is a different program.
- **NFS:** set the export in TOS's own NFS settings. A line added to `/etc/exports` by hand
  is lost when the NFS service restarts.

Run by us on TOS 7.0 in a virtual machine, not on TerraMaster hardware, with sacdfs 0.6.0.

<!-- docs-lint: ignore heading-case -- UGOS Pro is the product name -->
## UGREEN UGOS Pro

- **Paths:** `/volume1`, as in the steps. Check with `ls /` that your system has it.
- **FUSE:** UGREEN's kernel has it. Nothing to load.
- **Start with the NAS:** UGOS Pro has systemd. Use
  [Steps with systemd](#steps-with-systemd).

Not run on UGOS Pro or on UGREEN hardware. Run by us on Debian 12 with UGREEN's kernel in a
virtual machine, with sacdfs 0.6.0.

## Netgear ReadyNAS OS 6

- **Paths:** `/data`. Write `/data/sacdfs`, `/data/sacd` and `/data/music` in the steps.
- **FUSE:** it is built into the kernel. Nothing to load.
- **Start with the NAS:** ReadyNAS OS 6 has systemd. Use
  [Steps with systemd](#steps-with-systemd). Its old systemd logs `Unknown lvalue` for
  some lines of the service file and runs it without them.

Run by us on ReadyNAS OS 6.10.10 in a virtual machine, not on Netgear hardware, with
sacdfs 0.6.0.

## OpenMediaVault

On OpenMediaVault, run sacdfs as a container from OMV's Compose plugin. The steps above do
not apply.

1. In System, Plugins, install `openmediavault-omvextrasorg` (from the omv-extras
   [install script](https://github.com/OpenMediaVault-Plugin-Developers/installScript) if
   it is missing), then `openmediavault-compose`.
2. In Storage, Shared Folders, make a folder `compose` for Compose's own files.
3. In Services, Compose, Settings, choose the `compose` folder, press Save, then Reinstall
   Docker.
4. In Services, Compose, Files, press Add. Name the file `sacdfs` and paste the content of
   [deploy/nas-compose.yaml](../../deploy/nas-compose.yaml). Change the marked line to the
   absolute path of your images folder. Set `SMB_USER` and `SMB_PASSWORD`, and
   `NFS_CLIENTS`: the container starts no share without them
   ([who can reach the shares](../deployment.md#who-can-reach-the-shares)).
5. Press Save, select the file and press Up.

*You should see* the file listed as running, and `sudo docker ps` shows the container as
`(healthy)` within a minute. The shares are on ports 10445 (SMB) and 12049 (NFS). To update,
change the image tag in the file and press Up again.

Run by us on OMV 8.6 in a virtual machine with sacdfs 0.4.0, not with the present Compose
file.

## Update

Stop sacdfs (`sacdfs-ctl stop`, or `systemctl stop sacdfs`), go into its folder
(`cd /volume1/sacdfs`), do steps 3 to 5 again (with systemd: steps 3 and 4, then step 1 of
[Steps with systemd](#steps-with-systemd)), and start it again. The settings file and the
start-up hook stay as they are. The program cannot be replaced while it runs, which is why
you stop it first.

## Remove

1. Stop sacdfs and remove the start-up hook of your system (its section says how). With
   systemd:

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   systemctl disable --now sacdfs
   rm /etc/systemd/system/sacdfs.service /etc/default/sacdfs /usr/local/bin/sacdfs
   systemctl daemon-reload
   ```
2. Delete the two folders: `rm -r /volume1/sacdfs /volume1/sacd`. The second is empty once
   sacdfs has stopped. Your images stay.

If you installed with the installer, run it with `--uninstall` instead.

## If something goes wrong

- **You see:** `sacdfs: FUSE is not loaded: /dev/fuse does not exist.` **Do this:**
  `modprobe fuse`, on a Synology `insmod /lib/modules/fuse.ko` if that fails, then start
  sacdfs again.
- **You see:** `no properly formatted SHA256 checksum lines found`, or
  `gzip: stdin: not in gzip format`. **Do this:** the download saved an error page. Delete
  the two files and do step 3 again later.
- **You see:** `the folder to mount on, /volume1/sacd, does not exist.` **Do this:**
  `mkdir -p /volume1/sacd`, then start sacdfs again.
- **You see:** `./sacdfs: not found`. **Do this:** use the full path,
  `/volume1/sacdfs/sacdfs`.
- **You see:** `Permission denied` when a share or an app opens the folder. **Do this:**
  sacdfs was not started as root. Stop it, check that `id -u` prints `0`, and start it
  again.
- **You see:** `sacdfs-ctl: not run as root: ... can be written by its group or by other users`.
  **Do this:** another user could change a file that root runs. Do what the message says,
  or move sacdfs's folder to the top of the data volume.
- **You see:** `umount: ... Device or resource busy`. **Do this:** a share, an app or your
  own login is inside the folder. Stop that, or type `cd /`, then try again.
- **You see:** `Illegal instruction`. **Do this:** you have the `x86_64-v3` archive on a
  CPU without AVX2. Use the `x86_64` archive ([archives](packages.md#binaries)).
- **You see:** `systemctl is-active sacdfs` prints `failed`. **Do this:** read
  `journalctl -u sacdfs -n 20`. The usual cause is a wrong path in `/etc/default/sacdfs`.
  Correct it and type `systemctl restart sacdfs`.
- **Anything else:** [troubleshooting](../troubleshooting.md).

## See also

- [The installer](README.md#the-installer-one-line)
- [Release archives](packages.md#binaries)
- [The container](../deployment.md)
- [Players](../clients.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
