[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › ASUSTOR ADM: install sacdfs

# ASUSTOR ADM: install sacdfs

sacdfs shows your SACD images (`.iso` files) as folders of DSF and WAV files that any player can read. This page installs it from the release file and starts it by itself whenever the NAS starts, with a start-up file in ADM's `init.d`.

The steps that are the same on every NAS are on [the shared NAS page](nas-binary.md); this page says when to go there. [The installer](README.md#the-installer-one-line) does all of it in one line; by hand it takes about 15 minutes.

**Tested:** 0.6.0, on ADM 5.1.4 in a VM, not on ASUSTOR hardware: every step below, including the start at boot after a restart; the container route on 0.5.0, with Docker started by hand in the VM. Not tested: the stop at shut-down, ADM's web screens, `sudo -i`, the 32-bit `i686` archive, whether `/usr/local/etc/init.d` survives an ADM update, installing ADM's Docker app from App Central. [Record](../notes/install-tests.md#asustor-adm).

## What you need

- An ASUSTOR NAS with an Intel or AMD chip (`uname -m` in step 1 prints `x86_64`). On a 32-bit model (it prints `i686`, as the AS-302T does), use the `i686` archive: `i686` in place of `x86_64` in the file names of the shared page ([32-bit x86](binary.md#32-bit-x86)).
- An administrator login over SSH. SSH is a way to type commands on the NAS from another computer.
- A folder of SACD images on the NAS. This page uses `/volume1/music`; change it to yours.
- About 100 MB free on `/volume1`.

## Steps

1. **Log in over SSH as root.** In ADM, Settings, Services, Terminal, tick "Enable SSH service". On your computer (Windows: PowerShell; macOS: Terminal) type `ssh admin@192.0.2.20` (replace `admin` with your NAS administrator's name and `192.0.2.20` with its address), then `sudo -i` and your password. Check:

   <!-- docs-run: -->
   ```sh
   id -u && uname -m
   ```

   *You should see* `0` and `x86_64`. If `curl` or `umount` is "not found", see the first item under [If something goes wrong](#if-something-goes-wrong).
2. **Install and start sacdfs.** Open [the shared NAS page](nas-binary.md#steps) and do its steps 2 to 7 in order: make the folders, download, check, unpack, write the settings file, start. (ADM has FUSE, so its step 1 is not needed.) ADM's paths are the ones written there, `/volume1` and `/volume1/music`; change only the images folder, in step 6, to yours. Then come back here.

   *You should see* `sacdfs started`, then one folder per image in `/volume1/sacd`.
3. **Make it start and stop with the NAS.** ADM runs every `S??*` file in `/usr/local/etc/init.d` with `start` at start-up, and every `K??*` file with `stop` at shut-down (it waits up to 60 seconds). One file does both.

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
   ls -l /usr/local/etc/init.d
   ```

   *You should see* `S99sacdfs` and the link `K01sacdfs`. ADM runs `S99sacdfs start` twice at each boot; `sacdfs-ctl` takes a lock, so the second run says "already running" and does nothing.
4. **Restart the NAS, and look again.** Restart it from ADM's web page, or type:

   <!-- docs-run: skip="runs on the NAS's own operating system, which is not available here" -->
   ```sh
   reboot
   ```

   Wait about 2 minutes, log in again, and run `ls /volume1/sacd`. *You should see* the same folders.

## Check it worked

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
ls /volume1/sacd
```

*You should see* your images as folders. To play, share `/volume1/sacd` with ADM's own file sharing (SMB or NFS) and open it from your player: [the player guides](README.md#which-player-or-music-server).

## Update

Follow [Update](nas-binary.md#update) on the shared page: stop sacdfs, download and unpack the new release, start it. The settings file and the `init.d` files stay as they are.

## Remove

Stop sacdfs, delete the two start-up files, then delete the folders (`/volume1/sacd` is empty once sacdfs has stopped). Your images stay.

<!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
```sh
SACDFS_CONF=/volume1/sacdfs/sacdfs.conf /volume1/sacdfs/sacdfs-ctl stop
rm /usr/local/etc/init.d/S99sacdfs /usr/local/etc/init.d/K01sacdfs
rm -r /volume1/sacdfs /volume1/sacd
```

## If something goes wrong

- **You see:** `command not found` for a tool such as `curl` or `umount`. **Do this:** ADM keeps some tools in `/usr/builtin/bin` and `/usr/builtin/sbin`, which may not be on an SSH session's PATH. Type `export PATH=$PATH:/usr/builtin/bin:/usr/builtin/sbin` and try again.
- **You see:** `Permission denied` when a share or an app opens the folder. **Do this:** you started sacdfs without being root. Run `id -u` (it must print `0`), stop sacdfs and start it again.
- **Anything else** (a bad download, a busy folder, `Illegal instruction`): [If something goes wrong](nas-binary.md#if-something-goes-wrong) on the shared page.

## Container route

Docker on ADM runs [deploy/nas-compose.yaml](../../deploy/nas-compose.yaml) as a Compose project: put it in a folder of its own (for example `/volume1/docker/sacdfs/compose.yaml`), change the one marked line, `/volume1/music`, to your images folder, and run:

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
docker compose up -d
docker inspect -f '{{.State.Health.Status}}' sacdfs
```

*You should see* `healthy` within a minute or so. `docker logs sacdfs` shows the number of image files, `mounted`, the SMB share and `NFS SERVER INITIALIZED`. Ports 10445 and 12049 are used because ADM's own services hold 445 and 2049; clients name the port ([linux-client.md](linux-client.md#on-other-ports)). `apparmor=unconfined` is for NAS systems with AppArmor; ADM has none and Docker accepted it. More: [docker-podman.md](docker-podman.md#compose).

Reports from real hardware are welcome through the [NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml).

## See also

- [Shared NAS steps](nas-binary.md)
- [Install guide](README.md)
- [Deployment reference](../deployment.md)
- [Beta testing](../beta-testing.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
