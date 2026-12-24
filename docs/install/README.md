[sacdfs](../../README.md) › [Documentation](../README.md) › Install

# Install sacdfs

sacdfs shows your SACD images (`.iso` files) as folders of DSF and WAV files that players read. It runs next to the images, normally on the NAS that holds them. On a NAS or Linux computer the installer sets it up in one line; for anything else, or to do it by hand, find your device in the table.

## Pick a guide

| You have | Guide |
|---|---|
| Any NAS or Linux computer you reach over SSH, the quick way | [The installer](#the-installer-one-line), below |
| Synology DSM, by hand | [synology.md](synology.md) |
| QNAP QTS or QuTS hero, by hand | [qnap.md](qnap.md) |
| ASUSTOR ADM, by hand | [asustor.md](asustor.md) |
| TerraMaster TOS, by hand | [terramaster.md](terramaster.md) |
| UGREEN UGOS Pro, by hand (untested on UGOS Pro) | [ugreen-ugos.md](ugreen-ugos.md) |
| Netgear ReadyNAS OS 6, by hand | [readynas.md](readynas.md) |
| Another NAS with SSH, by hand | [nas-binary.md](nas-binary.md) |
| TrueNAS SCALE | [truenas-scale.md](truenas-scale.md) |
| Unraid (untested on Unraid) | [unraid.md](unraid.md) |
| OpenMediaVault | [openmediavault.md](openmediavault.md) |
| A Linux computer with Docker or Podman (it shares the discs over SMB and NFS) | [docker-podman.md](docker-podman.md) |
| A Linux computer without a container (a PC, a Raspberry Pi) | [binary.md](binary.md) |
| Fedora, RHEL, Debian or Ubuntu, as a package with a systemd service | [packages.md](packages.md) |
| A Mac that holds the images | [macos.md](macos.md) |
| A Windows PC that holds the images | [windows.md](windows.md) |
| Another Linux computer that should play the discs from a sacdfs server | [linux-client.md](linux-client.md) |

What the TrueNAS and Unraid app-store entries hold is in [store-apps.md](store-apps.md). To play the discs on a Windows PC or Mac from a sacdfs server, see [mounting the shares on clients](../deployment.md#mounting-the-shares-on-clients).

Some clients cannot name a port: Windows drive mapping, Roon's "Add network share" and Plex's SMB storage always use port 445. A NAS's own file sharing holds 445, so sacdfs's SMB share is on 10445 and those clients cannot reach it. On TrueNAS SCALE, let TrueNAS share sacdfs's files on 445 ([truenas-scale.md](truenas-scale.md#share-through-truenass-own-smb-port-445); checked with a Linux SMB client and the Plex app, not with Windows or Roon). The table says what each NAS has; where there is no route, name the port ([linux-client.md](linux-client.md#on-other-ports)).

| NAS | How sacdfs runs | Route to port 445 | Checked |
|---|---|---|---|
| TrueNAS SCALE | container (app) | TrueNAS's own SMB service shares sacdfs's files ([guide](truenas-scale.md#share-through-truenass-own-smb-port-445)) | yes: a Linux SMB client and the Plex app; not Windows, not Roon |
| Synology, QNAP, ASUSTOR, TerraMaster, UGREEN, ReadyNAS, any other NAS with the release file | a program on the NAS; the files are a folder of the NAS | share that folder with the NAS's own SMB service, which is on 445 (the last step of each guide) | partly: ReadyNAS's own Samba, and ASUSTOR's Samba with a hand-made configuration on another port, served the folder to a client on the NAS itself ([record](../notes/install-tests.md)); no vendor's sharing screens, no Windows or Roon client |
| Unraid, OpenMediaVault, and the container route on any NAS | container, SMB on 10445 | none as published. The general way is an address of its own for the container, or the NAS's own SMB service turned off ([deployment guide](../deployment.md#docker-or-podman)) | no: not tried on any of these systems |

The TrueNAS route needs the app's mount folder to be visible to the NAS's own SMB service; whether Unraid's or OpenMediaVault's container managers allow the same is not known.

## The installer: one line

One line typed on the NAS or Linux computer finds out what it runs on and sets sacdfs up the way the guide for that system does. About 5 minutes. What it does on each system, and where it puts the files: [the installer in detail](installer.md).

**Tested:** 0.6.2 (dry run, install, second run, uninstall) on Synology DSM 7.4.1, QNAP QuTScloud 5.2.9, ASUSTOR ADM 5.1.4, TerraMaster TOS 7.0, ReadyNAS OS 6.10.10, OpenMediaVault 8.6 and Debian 12 with UGREEN's kernel, all in VMs, and a dry run on one TrueNAS SCALE 25.10; power cycles on 0.6.3; folder-safety checks on a 0.6.4 development build. Not tested: Unraid, a QNAP restart, aarch64 hardware, real NAS hardware. [Record](../notes/install-tests.md#the-installer).

### What you need

- A NAS or computer running Linux. The installer does not set up a Mac or a Windows PC: each has its own guide ([windows.md](windows.md), [macos.md](macos.md)), and either can play the discs over the network from a NAS ([platforms](../../README.md#platforms)).
- A login over SSH (a way to type commands on the NAS from another computer) as an administrator.
- The folder that holds your SACD images. This page uses `/volume1/music`; change it to yours.

### Steps

1. **Log in over SSH.** On your computer (Windows: PowerShell; macOS: Terminal) type `ssh admin@192.0.2.20` (replace `admin` with your NAS administrator's name and `192.0.2.20` with its address).
2. **See what it would do.** Type this, with your folder. It changes nothing:

   <!-- docs-run: setup="dnf -y -q install sudo tar iproute wget less && echo assumeyes=True >> /etc/dnf/dnf.conf && mkdir -p /volume1/music /etc/systemd/system" -->
   ```sh
   curl -fsSL https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh \
     | sudo sh -s -- --iso-dir /volume1/music --dry-run
   ```

   *You should see* `sacdfs installer: ... detected (dry run: nothing is changed)`, followed
   by the changes it would make. Leave out `sudo` if you are already root (`id -u` prints `0`;
   on QNAP the `admin` login is).
3. **Install.** The same line without `--dry-run`:

   <!-- docs-run: skip="installs sacdfs for real, which needs /dev/fuse and a mount; the docs-run container has neither" -->
   ```sh
   curl -fsSL https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh \
     | sudo sh -s -- --iso-dir /volume1/music
   ```

   *You should see* a line starting `Done.` It names either the folder that holds the DSF and
   WAV files (for example `/volume1/sacd`) or, with Docker or Podman, the SMB and NFS addresses
   to give a player, and the SMB user and password. sacdfs then starts by itself whenever the NAS
   starts.

   **Write the password down:** the installer makes one and shows it only this once. It is also in
   the Compose file the installer names, which only root can read.

   On TrueNAS or Unraid the installer changes nothing and names the guide to follow instead:
   [truenas-scale.md](truenas-scale.md) or [unraid.md](unraid.md).

### Check it worked

- **It named a folder:** list it, for example `ls /volume1/sacd`. *You should see* one folder
  per disc. Share that folder with the NAS's own file sharing (SMB or NFS), as you share any
  other folder.
- **It named SMB and NFS addresses:** mount one from another computer
  ([Linux](linux-client.md#on-other-ports), [Windows and macOS](../deployment.md#mounting-the-shares-on-clients)).

Then set up your player: [which player](#which-player-or-music-server).

### Update

Run the same install line again, with the same options. It replaces the files that differ and leaves the rest; add `--dry-run` first to see which. Before you do, see [Before you upgrade](#before-you-upgrade).

### Remove

Run the install line with `--uninstall` at the end. Your images stay.

### If something goes wrong

- **You see:** `sacdfs is installed as root, and you aren't`. **Do this:** type the line it
  prints underneath, which adds `sudo`. Nothing was changed.
- **You see:** `curl: command not found`. **Do this:** download it with `wget`, then run it
  (don't pipe `wget` into `sh`):

  <!-- docs-run: skip="installs sacdfs for real, which needs /dev/fuse and a mount; the docs-run container has neither" -->
  ```sh
  wget -O install.sh https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh && sudo sh install.sh --iso-dir /volume1/music
  ```
- **You see:** it stops with a block of system details and a link. **Do this:** sacdfs doesn't
  run on that system yet, and nothing was changed. Paste the block into the
  [unsupported system form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=unsupported-system.yml).
- **Anything else** (the mount is empty, a player cannot connect, an error in the log): see
  [Troubleshooting](../troubleshooting.md).

## Which player or music server

| Player | Guide |
|---|---|
| Roon | [roon.md](roon.md) |
| Plex | [plex.md](plex.md) |
| Jellyfin | [jellyfin.md](jellyfin.md) |
| Navidrome | [navidrome.md](navidrome.md) |
| Lyrion (Logitech Media Server) | [lms.md](lms.md) |
| MPD, moOde or Volumio | [mpd.md](mpd.md) |
| Something else | [clients](../clients.md) lists what was tried |

## Before you upgrade

A new image, a new binary or a restart interrupts SMB and NFS for about 5 to 8 seconds. Linux and Windows clients carry on by themselves. **A macOS client loses the SMB share and must mount it again** after every upgrade or restart. Stop sacdfs the way your guide says ([why](nas-binary.md#steps)).

Upgrading from 0.4.0 with albums catalogued by beets-pysacd: follow [these steps](../user-guide.md#upgrading-from-040-with-beets-pysacd) ("Upgrading from 0.4.0 with beets-pysacd") before any `beet update`.

Every setting and the reasons for it: [deployment guide](../deployment.md). What each player was tested with: [clients](../clients.md). Have a NAS we have not run on? Reports from real hardware are welcome through the [NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml); see [beta testing](../beta-testing.md).

## See also

- [The installer in detail](installer.md)
- [User guide](../user-guide.md)
- [Clients](../clients.md)
- [Deployment reference](../deployment.md)
- [Install test records](../notes/install-tests.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
