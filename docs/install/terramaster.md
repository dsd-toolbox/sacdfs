[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › TerraMaster TOS: install sacdfs

# TerraMaster TOS: install sacdfs

sacdfs shows your SACD images (`.iso` files) as folders of DSF and WAV files that any player can read. This page installs it from the release file, starts it by itself whenever the NAS starts (as a systemd service), and names which step of [the shared NAS page](nas-binary.md) to do next. [The installer](README.md#the-installer-one-line) does all of it in one line; by hand it takes about 15 minutes.

**Tested:** 0.6.0, on TOS 7.0 in a VM, not on TerraMaster hardware: every step below, including the service after a restart; the service unit with its hardening options on 0.6.3. Not tested: the volume made by TOS's Storage Manager (the data volume was mounted before TOS started), whether the unit waits for the volume on real hardware, whether a TOS update keeps the unit file, TOS's own NFS and SMB settings. [Record](../notes/install-tests.md#terramaster-tos).

## What you need

- A TerraMaster NAS with an Intel or AMD chip (`uname -m` in step 1 prints `x86_64`).
- An administrator login over SSH. SSH is a way to type commands on the NAS from another computer.
- A folder of SACD images on the NAS. This page uses `/Volume1/music` (note the capital V); change it to yours.
- About 100 MB free on `/Volume1`.

## Steps

1. **Log in over SSH as root.** In TOS's Control Panel, Terminal, switch on SSH. On your computer (Windows: PowerShell; macOS: Terminal) type `ssh admin@192.0.2.20` (replace `admin` with your NAS administrator's name and `192.0.2.20` with its address), then `sudo -i` and your password. TOS has FUSE and `fusermount3`, so skip step 1 of the shared page. Check:

   <!-- docs-run: setup="dnf -y -q install sudo tar iproute wget less && echo assumeyes=True >> /etc/dnf/dnf.conf && mkdir -p /volume1/music /etc/systemd/system" -->
   ```sh
   id -u && uname -m
   ```

   *You should see* `0` and `x86_64`.
2. **Make the folders, download and check.** On [the shared NAS page](nas-binary.md#steps), do steps 2, 3 and 4 in order, with `/Volume1` in place of `/volume1`: 2 make the folders, 3 download, 4 check.
3. **Install and start the service.** TOS uses systemd, so on the same page do [B1 to B3](nas-binary.md#steps-with-systemd), not steps 5 to 9, again with `/Volume1` in place of `/volume1` (in the settings file of B2 and the `ls` of B3). B1 uses `cp` and not `install`, which on TOS is TerraMaster's own tool, and makes `/usr/local/bin`, which TOS does not have.

   *You should see* `active`, then one folder per image in `/Volume1/sacd`.
4. **Restart the NAS, and look again.** systemd stops sacdfs cleanly on a restart.

   <!-- docs-run: skip="runs on the NAS's own operating system, which is not available here" -->
   ```sh
   reboot
   ```

   Wait about 3 minutes, log in again, and run `systemctl is-active sacdfs` and `ls /Volume1/sacd`. *You should see* `active` and the same folders.

## Check it worked

<!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
```sh
systemctl is-active sacdfs
ls /Volume1/sacd
```

*You should see* `active` and your images as folders. To play, share `/Volume1/sacd` with TerraMaster's own file sharing (SMB or NFS) and open it from your player: [the player guides](README.md#which-player-or-music-server).

## Update

Follow [Update](nas-binary.md#update) on the shared page (steps 3, 4 and B1, then `systemctl restart sacdfs`). The settings file stays as it is.

## Remove

Follow [Remove](nas-binary.md#remove) on the shared page for systemd (`systemctl disable --now sacdfs`, delete the unit, the settings file and the program), with `/Volume1` for the folders.

## If something goes wrong

- **You see:** `systemctl is-active sacdfs` prints `failed` or `activating`. **Do this:** type `journalctl -u sacdfs -n 20` and read the last lines. The usual cause is a wrong path in `/etc/default/sacdfs` (B2); fix it and type `systemctl restart sacdfs`.
- **You see:** `sacdfs: FUSE is not loaded: /dev/fuse does not exist.` **Do this:** `modprobe fuse`, then `systemctl restart sacdfs`. The unit also does this by itself at start-up.
- **You see:** `Permission denied` when a share or an app opens the folder. **Do this:** sacdfs must run as root, as the unit does. A sacdfs you started by hand as another user, without `--allow-other`, is the usual cause: `systemctl stop sacdfs`, `umount /Volume1/sacd` if it is still mounted, then `systemctl start sacdfs`.
- **You see:** `flag provided but not defined: -m`. **Do this:** you used `install`, which on TOS is TerraMaster's own tool. Use `cp`.
- **Anything else** (a bad download, a busy folder, `Illegal instruction`): [If something goes wrong](nas-binary.md#if-something-goes-wrong) on the shared page.

## Details

- **A line added to `/etc/exports` by hand does not last:** it stayed while NFS ran, but every restart of the NFS service left the file empty. Use TOS's own NFS settings.
- **Container route:** TerraMaster's Container Manager and Docker Engine come from the App Center and need a volume made with TOS's Storage Manager first; the Docker Engine is a separate App Center entry, so install both. [deploy/nas-compose.yaml](../../deploy/nas-compose.yaml) runs as published with only the images path changed (`/Volume1/music`), with `docker compose up -d` over SSH. TOS's own file services use 445 and 2049, so the file publishes 10445 and 12049. `mount.cifs` stopped with "not installed setuid root" even as root, so use `smbclient` to test SMB from the NAS. More: [docker-podman.md](docker-podman.md#compose). The Container Manager screens were not tested.

Reports from real hardware are welcome through the [NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml).

## See also

- [Shared NAS steps](nas-binary.md)
- [Install guide](README.md)
- [Deployment reference](../deployment.md)
- [Beta testing](../beta-testing.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
