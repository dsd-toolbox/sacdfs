[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › UGREEN UGOS Pro: install sacdfs

# UGREEN UGOS Pro: install sacdfs

sacdfs shows your SACD images (`.iso` files) as folders of DSF and WAV files that any player can read. This page installs it from the release file and starts it by itself whenever the NAS starts, as a systemd service.

The download steps are on [the shared NAS page](nas-binary.md); this page says when to go there. [The installer](README.md#the-installer-one-line) does all of it in one line; by hand it takes about 15 minutes.

**Tested:** 0.6.0, on a Linux system with UGREEN's kernel (Debian 12) in a VM, not on UGOS Pro and not on UGREEN hardware: every step below, including the service after a restart; the service unit with its hardening options on 0.6.3. Not tested: UGOS Pro itself (its SSH switch and screens, where it keeps its volume, whether it keeps the unit and `/usr/local/bin` across updates, its Docker app). [Record](../notes/install-tests.md#ugos-pro-on-ugreen).

## What you need

- A UGREEN NAS running UGOS Pro with an Intel or AMD chip (`uname -m` in step 1 prints `x86_64`). UGOS Pro is Debian-based and uses systemd, like the system the steps were run on.
- An administrator login over SSH. SSH is a way to type commands on the NAS from another computer.
- A folder of SACD images on the NAS. This page uses `/volume1/music`; change it to yours. It assumes UGOS Pro keeps its data volume at `/volume1`: check yours with `ls /`.
- About 100 MB free on `/volume1`.

## Steps

1. **Log in over SSH as root.** In UGOS Pro's settings, switch on SSH (Control Panel, Terminal). On your computer (Windows: PowerShell; macOS: Terminal) type `ssh admin@192.0.2.20` (replace `admin` with your NAS administrator's name and `192.0.2.20` with its address), then `sudo -i` and your password. UGREEN's kernel has FUSE, so there is nothing to load. Check:

   <!-- docs-run: setup="dnf -y -q install sudo tar iproute wget less && echo assumeyes=True >> /etc/dnf/dnf.conf && mkdir -p /volume1/music /etc/systemd/system" -->
   ```sh
   id -u && uname -m
   ```

   *You should see* `0` and `x86_64`.
2. **Make the folders and go into the first.** `/volume1/sacd` is where the DSF and WAV files will appear; anything already in it is hidden while sacdfs runs. Keep both folders at the top of the data volume, not inside a shared folder: sacdfs runs as root, and anyone who can write inside a shared folder could replace them ([why](installer.md#where-the-files-go)).

   <!-- docs-run: -->
   ```sh
   mkdir -p /volume1/sacdfs /volume1/sacd
   cd /volume1/sacdfs
   ```
3. **Download, check and put the program in place.** Open [the shared NAS page](nas-binary.md#steps) and do three of its steps here, in `/volume1/sacdfs`: step 3 (download), step 4 (check), then, further down that page, [B1](nas-binary.md#steps-with-systemd) (unpack the program and the systemd unit). Nothing in them needs changing. Then come back here.

   *You should see* `OK` from the check, and the version from `/usr/local/bin/sacdfs --version`.
4. **Write the settings file.** Change the first line to your images folder.

   <!-- docs-run: -->
   ```sh
   cat > /etc/default/sacdfs <<'EOF'
   SACDFS_IMAGES='/volume1/music'
   SACDFS_MOUNT='/volume1/sacd'
   EOF
   ```
5. **Start sacdfs, and make it start with the NAS.**

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   systemctl daemon-reload
   systemctl enable --now sacdfs
   systemctl is-active sacdfs
   ls /volume1/sacd
   ```

   *You should see* `active`, then one folder per image. Each holds `Stereo` and, on multichannel discs, `Multichannel`, with files like `01 - Title.dsf` and `01 - Title.wav`.
6. **Restart the NAS, and look again.** systemd stops sacdfs cleanly on a restart.

   <!-- docs-run: skip="runs on the NAS's own operating system, which is not available here" -->
   ```sh
   reboot
   ```

   Wait about 3 minutes, log in again, and run `systemctl is-active sacdfs` and `ls /volume1/sacd`. *You should see* `active` and the same folders.

To stop sacdfs by hand, type `systemctl stop sacdfs` (it waits up to 30 seconds for open files, then clears the mount); to start it again, `systemctl start sacdfs`. Never stop it with `kill -9`: that leaves a dead mount behind, and everything that touches `/volume1/sacd` fails with `Transport endpoint is not connected` until someone runs `umount -l` on it.

## Check it worked

<!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
```sh
systemctl is-active sacdfs
ls /volume1/sacd
```

*You should see* `active` and your images as folders. To play, share `/volume1/sacd` with UGREEN's own file sharing (SMB or NFS) and open it from your player: [the player guides](README.md#which-player-or-music-server).

## Update

Stop sacdfs (`systemctl stop sacdfs`), go into its folder (`cd /volume1/sacdfs`), do step 3 again with the new release, then `systemctl start sacdfs`. The settings file stays as it is.

## Remove

Stop sacdfs and take it out of the start-up, then delete its files and the two folders. Your images stay.

<!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
```sh
systemctl disable --now sacdfs
rm /etc/systemd/system/sacdfs.service /etc/default/sacdfs /usr/local/bin/sacdfs
systemctl daemon-reload
rm -r /volume1/sacdfs /volume1/sacd
```

`/volume1/sacd` is empty once sacdfs has stopped. If you installed with [the installer](README.md#the-installer-one-line), run its `--uninstall` instead.

## If something goes wrong

- **You see:** `systemctl is-active sacdfs` prints `failed` or `activating`. **Do this:** type `journalctl -u sacdfs -n 20` and read the last lines. The usual cause is a wrong path in `/etc/default/sacdfs` (step 4); fix it and type `systemctl restart sacdfs`.
- **You see:** `sacdfs: FUSE is not loaded: /dev/fuse does not exist.` **Do this:** `modprobe fuse`, then `systemctl restart sacdfs`. The unit also does this by itself at start-up.
- **You see:** `Permission denied` when a share or an app opens the folder. **Do this:** sacdfs must run as root, as the unit does. A sacdfs you started by hand as another user, without `--allow-other`, is the usual cause: `systemctl stop sacdfs`, `umount /volume1/sacd` if it is still mounted, then `systemctl start sacdfs`.
- **Anything else** (a bad download, a busy folder, `Illegal instruction`): [If something goes wrong](nas-binary.md#if-something-goes-wrong) on the shared page.

## Details

- **Container route (UGOS Pro's Docker app), untested:** sacdfs's container needs `/dev/fuse` and the capabilities `SYS_ADMIN` (and `DAC_READ_SEARCH` for NFS); whether UGOS Pro's Docker app allows that is not known. In the Docker app, create a project from [deploy/nas-compose.yaml](../../deploy/nas-compose.yaml) (menu names not seen) and change the one marked line to your images folder. It publishes ports 10445 and 12049 because UGOS's own file services use 445 and 2049. See [docker-podman.md](docker-podman.md#compose).

Reports from real hardware, especially on UGOS Pro itself, are welcome through the [NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml).

## See also

- [Shared NAS steps](nas-binary.md)
- [Install guide](README.md)
- [Deployment reference](../deployment.md)
- [Beta testing](../beta-testing.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
