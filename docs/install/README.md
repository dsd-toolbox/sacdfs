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

The installer can run sacdfs in two ways:

- **Docker or Podman is on the system:** it sets up the sacdfs container. The container
  shares the tracks itself, over SMB on port 10445 and NFS on port 12049.
- **Otherwise:** it installs sacdfs as a program. The tracks are then a folder on the NAS,
  and you share that folder with the NAS's own file sharing, on the usual port 445.

Roon, the SMB storage of TrueNAS apps and a Windows drive letter on `\\nas\sacd` need
port 445, so they cannot use the container. **If you play with Roon, or want a Windows drive
letter, add `--method ctl` (Synology, QNAP, ASUSTOR) or `--method systemd` (other systems
with systemd) to both install lines** in steps 2 and 3. Where Docker or Podman is present and
you run the installer in a terminal, it asks which route you want. Without a terminal it
takes the container and prints how to take the other. A later run without `--method` keeps
the route that is already installed and asks nothing. To change the route later, run
`--uninstall` first (this also removes saved copies of settings files, so copy out any
lines you want to keep), then install again with `--method compose`, `--method ctl` or
`--method systemd`. The dry run in step 2 prints a line starting `Route:` that says which
way you get.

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

   *You should see* lines like these. Here, on a Linux computer without Docker or Podman,
   the program is the route:

   ```text
   sacdfs installer: Linux detected (dry run: nothing is changed)
   Route: release binary with sacdfs-ctl, files in /opt/sacdfs
     would write: /opt/sacdfs/sacdfs
     would write: /opt/sacdfs/sacdfs.conf
     would run: mkdir -p /srv/sacd
   ```

   Leave out `sudo` if you are root already (`id -u` prints `0`).
3. **Install.** The same line without `--dry-run`:

   <!-- docs-run: skip="installs sacdfs for real, which needs /dev/fuse and a mount; the docs-run container has neither" -->
   ```sh
   curl -fsSL https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh \
     | sudo sh -s -- --iso-dir /volume1/music
   ```

   *You should see* a line starting `Done.` It names either a folder with the tracks (for
   example `/volume1/sacd`), or an SMB and an NFS address with a user name and a password.
   **Write the password down:** it is shown only this once. The last line says how to stop
   sacdfs.

sacdfs now starts by itself whenever the NAS starts.

On TrueNAS SCALE and Unraid the installer changes nothing and names the guide to follow.

### Check it worked

- **It named a folder:** type `ls` and the folder that the installer printed, for example
  `ls /volume1/sacd`. *You should see* one folder per disc. Share that folder read-only
  with the file sharing of your NAS (SMB or NFS). sacdfs runs as root there, so every user
  and the NAS's file services can read the folder. We have not tried sharing this folder through the
  file sharing of a NAS (DSM, QTS and the others), so we cannot give those steps. The way of
  sharing that is tested is the container: its own SMB share on port 10445 and NFS share on
  port 12049 are tested by CI on every release. Use it when your player or computer can name a
  port ([mounting the shares](../deployment.md#mounting-the-shares-on-clients)); Roon and a
  Windows drive letter on `\\nas\sacd` cannot.
- **It named addresses:** mount one from another computer
  ([how](../deployment.md#mounting-the-shares-on-clients)).

Then set up your player: [players](../clients.md).

### After the installer

The line starting `Route:` in the installer's output says how sacdfs runs. That decides
where its settings and its log are.

| Route | Settings | Log | Restart after a change | Stop |
|---|---|---|---|---|
| `container` | `compose.yaml` in sacdfs's folder (for example `/volume1/sacdfs/compose.yaml`), the lines under `environment:` ([all settings](../deployment.md#settings)) | `docker logs sacdfs` or `sudo podman logs sacdfs` | `sudo docker compose -p sacdfs -f /volume1/sacdfs/compose.yaml up -d`, with the Compose command that the `Route:` line names in place of `docker compose` | the same line with `down` in place of `up -d` |
| `release binary with sacdfs-ctl` (Synology, QNAP, ASUSTOR, Linux without systemd) | `sacdfs.conf` in sacdfs's folder (for example `/volume1/sacdfs/sacdfs.conf`) | `/var/log/sacdfs.log` | `sudo SACDFS_CONF=/volume1/sacdfs/sacdfs.conf /volume1/sacdfs/sacdfs-ctl restart` | the same line with `stop` |
| `release binary under systemd` | `/etc/default/sacdfs` | `journalctl -u sacdfs` | `sudo systemctl restart sacdfs` | `sudo systemctl stop sacdfs` |

Never stop sacdfs with `kill -9`.

**To change an option** on the two program routes, add one line to the end of the settings
file and restart. The installer's file holds only lines that start with `SACDFS_IMAGES`,
`SACDFS_MOUNT`, `SACDFS_BIN` and `SACDFS_INDEX_CACHE`; they stay as they are. This line shows
DSF files only:

```text
SACDFS_OPTIONS='--format dsf'
```

Several [options](../options.md) go into the same line, separated by spaces, for example
`SACDFS_OPTIONS='--format dsf -v'`; `-v` makes the log say more. You can add the line
without an editor. Type your own settings file in place of `/volume1/sacdfs/sacdfs.conf`:

<!-- docs-run: skip="changes the settings file of an installed sacdfs, which the docs-run container does not have" -->
```sh
echo "SACDFS_OPTIONS='--format dsf'" | sudo tee -a /volume1/sacdfs/sacdfs.conf
```

The [players](../clients.md) page writes settings as container variables: `SACDFS_FORMATS=dsf`
there is `--format dsf` here, and `SACDFS_FLATTEN=1` is `--flatten`.

When you run the installer again, also for an update, it writes these files again and
keeps only the folders and the logins of the shares. Before it replaces `sacdfs.conf`,
`/etc/default/sacdfs` or `compose.yaml`, it saves the old file beside it, for example
`sacdfs.conf.saved-20261224-203000`, readable by root only, and names the copy in its
output. Add your line again from that copy. The newest five copies of each file are kept.
A run that changes nothing saves nothing. `--uninstall` removes the copies and names them.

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

It never writes into your images folder, and it checks the download against a checksum
that is built into the installer. Root runs these files at every start, so the installer
checks that its folder, the mount folder and every folder above them up to `/` (through
symbolic links) are owned by root and not writable by their group or by other users, and
that the mount folder is not a link. A folder with the sticky bit (such as `/tmp`) is
allowed, except that a folder the installer would make may not go directly inside one.
Otherwise it stops, changes nothing, and names the folder and the fix. When changing routes
with `--method compose` or `--method ctl` on an older install, it removes the old container
(if Docker or Podman answers) or stops the old `sacdfs-ctl` and removes its start-at-boot
hook, including one that points to a deleted or empty old folder (`--uninstall` removes such
a hook too). With the container, `--smb-user`, `--smb-guest` and `--nfs-clients` choose who
can reach the shares ([who can reach the shares](../deployment.md#who-can-reach-the-shares)).

### Read it before you run it

Download the installer and its checksum, check it, read it, and run the dry run from the
file. `sh install.sh --help` lists every option.

<!-- docs-run: setup="dnf -y -q install sudo tar iproute wget less && echo assumeyes=True >> /etc/dnf/dnf.conf && mkdir -p /volume1/music /etc/systemd/system" -->
```sh
curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh
curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh.sha256
sha256sum -c install.sh.sha256
less install.sh
sudo sh install.sh --iso-dir /volume1/music --dry-run
```

*You should see* `install.sh: OK` from the third line.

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

Windows 11 (build 26200) can also map a drive on the container's port with
`net use S: \\nas\sacd /TCPPORT:10445`; older builds may not.

To hear about a new version before it is out, see
[before a new version](../beta-testing.md#before-a-new-version).

## See also

- [NAS by hand](nas-binary.md)
- [The container](../deployment.md)
- [User guide](../user-guide.md)
- [Players](../clients.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
