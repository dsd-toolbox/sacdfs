[sacdfs](../../README.md) › [Documentation](../README.md) › Install

# Install sacdfs

sacdfs runs on the computer that holds your SACD images, normally your NAS. On a NAS or a
Linux computer the installer sets it up with one line. For other systems, or to do it by
hand, find yours under [Pick a guide](#pick-a-guide).

## The installer: one line

The installer finds out what system it runs on and sets sacdfs up to match. It takes about
5 minutes.

### What you need

- A NAS or computer that runs Linux, with a 64-bit Intel, AMD or ARM processor.
- An administrator login over SSH. SSH is a way to type commands on the NAS from another
  computer. You switch it on in the settings of the NAS (on Synology DSM: Control Panel,
  Terminal & SNMP, "Enable SSH service").
- The folder that holds your images. This page uses `/volume1/music`; type your own.

### Program or container

The installer can run sacdfs in two ways. It chooses by itself:

- **Docker or Podman is on the system:** it sets up the sacdfs container. The container
  shares the tracks itself, over SMB on port 10445 and NFS on port 12049.
- **Otherwise:** it installs sacdfs as a program. The tracks are then a folder on the NAS,
  and you share that folder with the NAS's own file sharing, on the usual port 445.

Roon and the SMB storage of TrueNAS apps cannot name a port: they need port 445. Windows
opens `\\nas\sacd` on port 445 too. If you use one of these and your NAS has Docker or
Podman, tell the installer to install the program: add `--method ctl` on Synology, QNAP
and ASUSTOR, and `--method systemd` on other systems with systemd, at the end of the lines
in steps 2 and 3. The dry run in step 2 prints a line starting `Route:` that says which way
you get.

### Steps

1. **Log in over SSH.** On your computer (Windows: PowerShell; macOS: Terminal) type
   `ssh admin@192.0.2.20`, with the name of your NAS administrator in place of `admin` and
   the address of your NAS in place of `192.0.2.20`.
2. **See what it would do.** This changes nothing:

   <!-- docs-run: setup="dnf -y -q install sudo tar iproute wget less && echo assumeyes=True >> /etc/dnf/dnf.conf && mkdir -p /volume1/music /etc/systemd/system" -->
   ```sh
   curl -fsSL https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh \
     | sudo sh -s -- --iso-dir /volume1/music --dry-run
   ```

   *You should see* a line that names your system and ends `(dry run: nothing is changed)`,
   a line starting `Route:`, then the changes it would make. Leave out `sudo` if you are root already (`id -u` prints
   `0`).
3. **Install.** The same line without `--dry-run`:

   <!-- docs-run: skip="installs sacdfs for real, which needs /dev/fuse and a mount; the docs-run container has neither" -->
   ```sh
   curl -fsSL https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh \
     | sudo sh -s -- --iso-dir /volume1/music
   ```

   *You should see* a line starting `Done.` It names either a folder with the tracks (for
   example `/volume1/sacd`), or an SMB and an NFS address with a user name and a password.
   **Write the password down:** it is shown only this once.

sacdfs now starts by itself whenever the NAS starts.

On TrueNAS SCALE and Unraid the installer changes nothing and names the guide to follow.

### Check it worked

- **It named a folder:** type `ls` and the folder that the installer printed, for example
  `ls /volume1/sacd`. *You should see* one folder per disc. Share that folder read-only
  with the file sharing of your NAS (SMB or NFS). sacdfs runs as root there, so every user
  and the NAS's file services can read the folder. We have not tried the sharing screens of
  each NAS: [NAS by hand](nas-binary.md) says for each system what we ran.
- **It named addresses:** mount one from another computer
  ([how](../deployment.md#mounting-the-shares-on-clients)).

Then set up your player: [players](../clients.md).

### After the installer

The line starting `Route:` in the installer's output says how sacdfs runs. That decides
where its settings and its log are.

| Route | Settings | Log | After a change |
|---|---|---|---|
| `container` | `compose.yaml` in sacdfs's folder (for example `/volume1/sacdfs/compose.yaml`), the lines under `environment:` ([all settings](../deployment.md#settings)) | `docker logs sacdfs` or `sudo podman logs sacdfs` | `sudo docker compose -p sacdfs -f /volume1/sacdfs/compose.yaml up -d`, with the Compose command that the `Route:` line names in place of `docker compose` |
| `release binary with sacdfs-ctl` (Synology, QNAP, ASUSTOR, Linux without systemd) | `sacdfs.conf` in sacdfs's folder (for example `/volume1/sacdfs/sacdfs.conf`) | `/var/log/sacdfs.log` | `sudo SACDFS_CONF=/volume1/sacdfs/sacdfs.conf /volume1/sacdfs/sacdfs-ctl restart` |
| `release binary under systemd` | `/etc/default/sacdfs` | `journalctl -u sacdfs` | `sudo systemctl restart sacdfs` |

For the two program routes, [options](../options.md) go into one line of the settings
file, separated by spaces. This line shows DSF files only, puts both areas of a disc under
one album folder, and logs more:

```text
SACDFS_OPTIONS='--format dsf --flatten -v'
```

The players page writes settings as container variables. `SACDFS_FORMATS=dsf` there is
`--format dsf` here, and `SACDFS_FLATTEN=1` is `--flatten`.

The installer writes these files again when you run it, for an update too. It keeps the
folders and the logins of the shares, and nothing else. Make your change again afterwards.

### Update and remove

- **Update:** run the install line again with the same options. Add `--dry-run` first to
  see what would change. sacdfs stops for a few seconds; a Mac that plays over SMB must
  connect to the share again afterwards.
- **Remove:** run the install line with `--uninstall` at the end. Your images stay.

### What it changes

| Your system | What the installer sets up | Where the tracks appear |
|---|---|---|
| Docker or Podman is installed | the sacdfs container, which shares the tracks over SMB (port 10445) and NFS (port 12049) | at those two addresses |
| Synology, ASUSTOR, UGREEN | the program in `/volume1/sacdfs`, started by the NAS at boot | `/volume1/sacd` |
| QNAP | the program in `/share/CACHEDEV1_DATA/.sacdfs`, started by `autorun.sh` | `/share/CACHEDEV1_DATA/sacd` |
| TerraMaster | `/usr/local/bin/sacdfs` and a systemd service | `/Volume1/sacd` |
| ReadyNAS | `/usr/local/bin/sacdfs` and a systemd service | `/data/sacd` |
| Other Linux with systemd | `/usr/local/bin/sacdfs` and a systemd service | `/srv/sacd` |
| Other Linux without systemd | the program in `/opt/sacdfs`. Nothing starts it at boot: the installer prints the line to add to your own start-up script | `/srv/sacd` |

- It never writes into your images folder.
- It checks the download against a checksum that is built into the installer.
- Only root can change the sacdfs files, because root runs them at every start. If another
  user can write to a folder on the path, the installer stops, changes nothing, and names
  the folder and the fix.
- `--mount` and `--prefix` choose other folders. `--method compose`, `--method systemd` and
  `--method ctl` choose the way to run it
  ([program or container](#program-or-container)). `sh install.sh --help` lists every
  option, once you have the file ([read it before you run it](#read-it-before-you-run-it)).
- With the container, `--smb-user`, `--smb-guest` and `--nfs-clients` choose who can reach
  the shares ([who can reach the shares](../deployment.md#who-can-reach-the-shares)).

### Read it before you run it

<!-- docs-run: setup="dnf -y -q install sudo tar iproute wget less && echo assumeyes=True >> /etc/dnf/dnf.conf && mkdir -p /volume1/music /etc/systemd/system" -->
```sh
curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh
curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh.sha256
sha256sum -c install.sh.sha256
less install.sh
sudo sh install.sh --iso-dir /volume1/music --dry-run
```

*You should see* `install.sh: OK` from the third line. With the GitHub CLI,
`gh attestation verify install.sh -R dsd-toolbox/sacdfs` also shows that the release
workflow of this repository built the file.

### If something goes wrong

- **You see:** `sacdfs is installed as root, and you aren't`. **Do this:** type the line it
  prints underneath, which adds `sudo`. Nothing was changed.
- **You see:** `curl: command not found`. **Do this:** download with `wget`, then run it. Do
  not pipe `wget` into `sh`: a failed download would then end without an error.

  <!-- docs-run: skip="installs sacdfs for real, which needs /dev/fuse and a mount; the docs-run container has neither" -->
  ```sh
  wget -O install.sh https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh && sudo sh install.sh --iso-dir /volume1/music
  ```
- **You see:** it stops with a block of system details and a link. **Do this:** sacdfs does
  not run on that system yet, and nothing was changed. Paste the block into the
  [unsupported system form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=unsupported-system.yml).
  The block holds no host name, address, user name or folder. This line prints the same
  block on any Linux system:

  <!-- docs-run: -->
  ```sh
  curl -fsSL https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh | sh -s -- --report
  ```
- **Anything else:** [troubleshooting](../troubleshooting.md).

## Pick a guide

| You have | Guide |
|---|---|
| A NAS or Linux computer with SSH, the quick way | [The installer](#the-installer-one-line), above |
| Synology, QNAP, ASUSTOR, TerraMaster, UGREEN, ReadyNAS, OpenMediaVault or another NAS, by hand | [NAS by hand](nas-binary.md) |
| TrueNAS SCALE | [TrueNAS SCALE](truenas-scale.md) |
| Unraid | [container, Unraid section](docker-podman.md#unraid) |
| A Linux computer with Docker or Podman | [container](docker-podman.md) |
| Fedora, RHEL, Debian or Ubuntu, as a package | [packages](packages.md) |
| Another Linux computer, a Raspberry Pi, a 32-bit x86 NAS, or a build from source | [release archive or source](packages.md#the-release-archive) |
| A Windows PC that holds the images | [Windows](windows.md) |
| A Mac that holds the images | [macOS](macos.md) |

**Port 445.** Roon and the SMB storage of TrueNAS apps always use port 445 for SMB, and so
does `\\nas\sacd` in Windows. The installer's container is on port 10445, so they cannot
reach it. Windows 11 (build 26200) can map a drive on another port with
`net use S: \\nas\sacd /TCPPORT:10445`; older builds may not. Where sacdfs runs as a
program on the NAS, the NAS's own SMB service shares the folder on port 445
([program or container](#program-or-container)).

The earlier pages for one NAS each now point into [NAS by hand](nas-binary.md):
[Synology](synology.md), [QNAP](qnap.md), [ASUSTOR](asustor.md),
[TerraMaster](terramaster.md), [UGREEN](ugreen-ugos.md), [ReadyNAS](readynas.md),
[OpenMediaVault](openmediavault.md); and [the installer in detail](installer.md) points to
this page.

## Which player or music server

Settings for Roon, Plex, Jellyfin, Navidrome, Lyrion, MPD and others are on the
[players](../clients.md) page.

## Tell us about your NAS

We do not have every vendor's hardware: most NAS systems were tried in virtual machines
only. If you run sacdfs on a NAS, please say how it went in the
[NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml):
the system's version, how sacdfs was started, and what worked.

## See also

- [NAS by hand](nas-binary.md)
- [The container](../deployment.md)
- [User guide](../user-guide.md)
- [Players](../clients.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
