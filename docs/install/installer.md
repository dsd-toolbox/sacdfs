[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › The installer in detail

# The installer in detail

`install.sh` finds out what it runs on and sets sacdfs up the way the guide for that system does. This page says what it does on each system, where it puts the files, what it checks before it writes anything, and how to read it before you run it. The one-line quick start is in the [install guide](README.md#the-installer-one-line).

## What it does

- **Docker or Podman with Compose answers:** runs the container from [deploy/nas-compose.yaml](../../deploy/nas-compose.yaml) with your folder, and shares the discs over SMB on port 10445 and NFS on port 12049 (`--share smb`, `nfs` or `both`, the default). Those are not the standard ports: Roon and a Windows drive letter need SMB on port 445, so for them take the route without a container (see [Changing the route later](#changing-the-route-later)). With a terminal, the installer asks which route you want and says this in one line each; without one (a script, a scheduled job) it takes the container and prints how to take the other.
- **Synology, QNAP, ASUSTOR without containers:** the release binary and `sacdfs-ctl` in a folder at the top of the images' volume (`sacdfs`; on QNAP the hidden `.sacdfs`), started at boot by the NAS's own hook (Task Scheduler, `autorun.sh`, `init.d`), as in each NAS's guide; see [Where the files go](#where-the-files-go).
- **TerraMaster, UGREEN, ReadyNAS and other Linux with systemd:** the release binary and the systemd unit, as in [terramaster.md](terramaster.md).
- **TrueNAS and Unraid:** nothing. Their apps belong in their own screens; it points to [truenas-scale.md](truenas-scale.md) or [unraid.md](unraid.md).

It downloads the release archive it was published with (`--version` picks another), checks it against the checksum built into the release's `install.sh`, and tries the binary before installing anything. It never writes under `--iso-dir`. A second run changes nothing, `--uninstall` removes what it installed (your images stay), and `--help` lists the rest (`--mount`, `--prefix`, `--share-name`, `--method`, `--platform`, `--archive`, `--report`). If you are not root, it stops before changing anything and prints the exact line to run with `sudo`.

On QNAP, the installer switches on "Run user defined processes" if it is off, so that `autorun.sh` starts sacdfs at boot. `--uninstall` switches it off again only if the installer switched it on and `autorun.sh` runs nothing else; otherwise it leaves it on and says why.

## Changing the route later

The route is chosen on the first run: the container where Docker or Podman answers, otherwise the release binary (systemd or `sacdfs-ctl`). A later run without `--method` keeps the route that is there and asks nothing. To move from one to the other, remove the old one and install the new one. Your images are never touched.

1. Remove what the installer installed: `sudo sh install.sh --uninstall` (or the same one-line command with `--uninstall` at the end). This removes every route's files and the saved copies of the settings. The container route's password goes with its Compose file, so a new one is made and shown once on the next container install. The container's index cache volume stays; `docker volume rm sacdfs_sacdfs-cache` removes it.
2. Install the other route with the same `--iso-dir` and `--method`:
   - to the container: `--method compose`;
   - to the binary: `--method systemd`, or `--method ctl` on Synology, QNAP and ASUSTOR.

The container route shares on ports 10445 and 12049. The binary routes mount the folder, and you share it with the system's own file sharing, on port 445 for SMB, as in [the guide for your system](README.md). Settings you added to `sacdfs.conf` (or the Compose file) by hand are not carried over from one route to the other, and `--uninstall` removes the saved copies too: copy them somewhere else before step 1.

Sharing the mount folder through the NAS's own file sharing (DSM, QTS) has not been tried on a real or virtual Synology or QNAP. The container's own shares are the tested way on those systems.

## Who can reach the shares

This is about the container route; without a container your NAS's own file sharing decides. The container starts neither share without an answer to this question, so the installer always gives one:

| | Without an option | To choose |
|---|---|---|
| SMB | the user `sacdfs` with a password the installer makes | `--smb-user NAME` for another user (with a new password), `--smb-guest` for a share without a password, open to everyone on your network (Windows 11 refuses such shares) |
| NFS, which has no passwords | the private IPv4 network the computer is on, such as `192.0.2.0/24` | `--nfs-clients LIST`: hosts or networks separated by commas, or `*` for every host |

- **The password** is shown once, at the end of the run that makes it. It is kept only in the Compose file (`compose.yaml` in the `--prefix` folder), which only root can read. To use a password of your own, change `SMB_PASSWORD` there and run the installer again. There is no option for it, because other users could read it in the list of processes.
- **A second run keeps** the user, the password, guest access, the NFS clients and which servers run (`--share`), as the Compose file has them. Other changes you made in that file are not kept, but a copy of the old file is saved beside it (see [where the files go](#where-the-files-go)). With `SMB_PASSWORD_FILE` in it the installer stops and changes nothing, because that needs a volume of your own.
- **A `$` in your own password** is written `$$` in the Compose file. The installer says so if it finds a single one.
- **No private network found** (a public address only, or no default route): NFS stays off, and the installer says so. Switch it on with `--nfs-clients`.
- **An install of 0.11 or earlier** has no such settings, and its shares were open to everyone. Run the installer again to update: it sets a user and a password, says so, and the players need them from then on. To keep the share open, add `--smb-guest`, and `--nfs-clients '*'` for NFS.
- **If the container cannot start,** the installer shows its last messages and stops it, so that it does not restart for ever.

## Where the files go

Root runs sacdfs's files at every start, so the installer puts them where only root can change them, and checks that before it writes anything ([GHSA-wfjg-pqhm-4mm2](https://github.com/dsd-toolbox/sacdfs/security/advisories/GHSA-wfjg-pqhm-4mm2)):

| System | sacdfs's files (`--prefix`) | Folder to mount on (`--mount`) | Why there |
|---|---|---|---|
| QNAP | `/share/CACHEDEV1_DATA/.sacdfs` | `/share/CACHEDEV1_DATA/sacd` | The top of the data volume, next to QNAP's own `.qpkg`: kept across restarts and firmware updates, and not a shared folder. QNAP's system folders are a RAM disk. |
| Synology, ASUSTOR, UGREEN | `/volume1/sacdfs` | `/volume1/sacd` | The top of the data volume, kept across firmware updates; `/root` and `/etc/default` are small or not kept. |
| TerraMaster | `/usr/local/bin/sacdfs`, `/etc/default/sacdfs` (systemd) | `/Volume1/sacd` | As in its guide. |
| ReadyNAS | `/usr/local/bin/sacdfs`, `/etc/default/sacdfs` (systemd) | `/data/sacd` | As in its guide. |
| Other Linux | `/usr/local/bin`, `/etc/default` (systemd) or `/opt/sacdfs` | `/srv/sacd` | |

- **The check:** that folder, the folder to mount on, and every folder above them up to `/` (through symbolic links) must be owned by root and not writable by their group or by other users (a folder with the sticky bit, such as `/tmp`, is fine), and the folder to mount on must not be a link. A folder it would make must not go straight into a folder other users can write to, even one with the sticky bit (they could make it first). Otherwise it stops, changes nothing, and names the folder and the fix: a `chmod go-w` or `chown 0`, or another `--prefix` or `--mount`. There is no option to skip it. A shared folder you make for the DSF and WAV files may itself be writable: only the folders above it matter, since nobody but root can then replace it.
- **Saved copies of your settings:** the installer writes `compose.yaml`, `sacdfs.conf` (or `/etc/default/sacdfs`) again whenever a run changes them, and options you added to those files by hand are not in the new one. Before it replaces one of them it saves the old file beside it as `compose.yaml.saved-YYYYMMDD-HHMMSS` (or `sacdfs.conf.saved-...`, `/etc/default/sacdfs.saved-...`), readable by root only, because the Compose copy can hold the SMB password. The output names the copy and says that your own settings have to be carried over from it. A run that changes nothing saves nothing. `--uninstall` removes these copies with the files they belong to: copy out anything you want to keep first.
- **Folder names:** the images folder, `--mount` and `--prefix` may hold letters (any language), digits, spaces and `. _ - + , @ = & ( ) [ ]`. Anything else (`;`, `$`, quotes, `#`, `\`, ...) stops it before anything is written; rename the folder. The values are written in single quotes, and `sacdfs-ctl` reads its settings as data, never as shell code.
- **Upgrading from 0.6.3 or earlier:** run the installer again as you first did. Where the start-at-boot hook or the running sacdfs points to another folder (QNAP, and ASUSTOR with a `--prefix` in a shared folder), it installs into the new place, points the hook there, stops the old sacdfs without running anything from the old folder, starts the new one, and removes the old files. An old folder that is a symbolic link, or is reached through one, is left alone with a warning. On QNAP the DSF and WAV files then appear in `/share/CACHEDEV1_DATA/sacd`: share that folder and point players at it. `--uninstall` finds both places. If you give `--method compose` or `--method ctl` for the other route in that run, the old one does not stay beside it: a container started from the old folder is removed, or the old sacdfs is stopped and no longer started at boot. `--method compose` and `--uninstall` also remove a start at boot that names an old folder which is gone or empty (0.12.4 and earlier could leave one), or is reached through a link; nothing in that folder is touched. If no Docker or Podman answers, the old `compose.yaml` stays and a warning says that the container may still run. `--method systemd` leaves an old folder's install as it is and warns.
- **Checksums:** each release's `install.sh` carries the SHA-256 of that release's archives, and is itself attested (`gh attestation verify install.sh -R dsd-toolbox/sacdfs`). A download that does not match stops it. With `--version` for another release, it can only compare with the `.sha256` from the same server: it says so, and then needs `curl` (HTTPS only, TLS 1.2 or later) or GNU Wget, which check the server's certificate; BusyBox's `wget` does not, so there it stops. `--archive` with a release's own archive is checked against the built-in value too.
- **Release files next to `install.sh`:** run from an unpacked release archive, `install.sh` verifies release files beside it against built-in checksums: it copies `sacdfs`, `sacdfs-ctl`, `sacdfs.service` and `nas-compose.yaml` into its temporary folder, checks each copy against the SHA-256 the release workflow built into it, and uses only those copies. If one is missing or does not match, it says which, uses none of them and downloads the release as the one-liner does. Only a released `install.sh` has these checksums: a copy from the repository (`deploy/` in a clone, or main) always downloads. Without `--version` it stops and names the release's own `install.sh`, because it names no release. A local binary that does not start here (the x86-64-v3 build on an older CPU, say) is set aside with the other local files, and the release for this machine is downloaded instead of stopping.

## Read it before you run it

Download it, check it, and run it:

<!-- docs-run: setup="dnf -y -q install sudo tar iproute wget less && echo assumeyes=True >> /etc/dnf/dnf.conf && mkdir -p /volume1/music /etc/systemd/system" -->
```sh
curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh
curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh.sha256
sha256sum -c install.sh.sha256      # install.sh: OK
less install.sh
sudo sh install.sh --iso-dir /volume1/music --dry-run
```

Then run it:

<!-- docs-run: skip="installs sacdfs for real, which needs /dev/fuse and a mount; the docs-run container has neither" -->
```sh
sudo sh install.sh --iso-dir /volume1/music
```

`gh attestation verify install.sh -R dsd-toolbox/sacdfs` also shows that this repository's release workflow built it.

**Why not `wget | sh`:** if the download fails, `sh` gets an empty script and ends without an error, having done nothing. With `wget -O install.sh ... && sh install.sh`, a failed download stops with `wget`'s error before anything runs. BusyBox's own `wget`, on systems that have no other, may fail against GitHub with a TLS error (1.37 did), and it does not check the server's certificate: there this form stops with status 1. In that case download `install.sh`, the release archive for your CPU and its `.sha256` on another computer, copy all three to the NAS, and run <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sh install.sh --iso-dir /volume1/music --archive sacdfs-{version}-x86_64-linux.tar.gz`' -->`sh install.sh --iso-dir /volume1/music --archive sacdfs-0.12.4-x86_64-linux.tar.gz`<!-- /facts -->.

**A download cut short:** when the download piped into `sh` ends early, the installer stops with an error and changes nothing.

## A system sacdfs cannot run on

The installer stops before it downloads anything for a processor other than 64-bit x86-64 or aarch64 (also for the container route), a 64-bit kernel that runs 32-bit programs (Raspberry Pi OS 32-bit on a Pi 4 or 5 reports `aarch64`), a glibc older than 2.17 or musl instead of glibc (for the binary; the container brings its own), no `/dev/fuse` that `modprobe fuse` can load, or `--method compose` with no Docker or Podman that answers. It then prints a short block of system details and a link to the [unsupported system form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=unsupported-system.yml): paste the block there to ask for that system. After a download, it still tries the binary before installing it, and stops the same way if it does not start. A Mac or Windows PC gets the "Linux only" message, with no block. On 32-bit x86 (an `i686` kernel, or an x86-64 kernel with 32-bit programs) it stops the same way but prints no block or form: it names the release's `i686` archive, with its download link, to install by hand, and links [32-bit x86](binary.md#32-bit-x86).

**`--report`** prints the same block on any Linux system and changes nothing. It needs neither root nor `--iso-dir`:

<!-- docs-run: -->
```sh
curl -fsSL https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh | sh -s -- --report
```

The block holds the installer's version, the check that stopped it, the processor (`uname -m`, 32- or 64-bit programs, model, cores), memory, the OS and NAS firmware version, kernel, C library, `/dev/fuse`, systemd and the container engine. It holds no host name, address, serial number, user name or folder, and nothing is sent anywhere: it is only printed.

## Release files

The latest release is <!-- facts:release repo=dsd-toolbox/sacdfs fmt='{version}, published {date}' -->0.12.4, published 2026-12-25<!-- /facts -->. These are its files. Each archive and package also has a `.sha256` file and an `.intoto.jsonl` attestation bundle beside it.

| File | Platform |
|---|---|
<!-- facts:assets repo=dsd-toolbox/sacdfs match='\.(tar\.gz|zip|rpm|deb)$|^install\.sh$' fmt='| `{name}` | {platform} |' -->
| `install.sh` | any |
| `sacdfs-0.12.4-1.aarch64.rpm` | Linux aarch64 |
| `sacdfs-0.12.4-1.src.rpm` | Linux |
| `sacdfs-0.12.4-1.x86_64.rpm` | Linux x86-64 |
| `sacdfs-0.12.4-aarch64-linux.tar.gz` | Linux aarch64 |
| `sacdfs-0.12.4-aarch64-macos.tar.gz` | macOS aarch64 |
| `sacdfs-0.12.4-i686-linux.tar.gz` | Linux i686 |
| `sacdfs-0.12.4-x86_64-linux.tar.gz` | Linux x86-64 |
| `sacdfs-0.12.4-x86_64-macos.tar.gz` | macOS x86-64 |
| `sacdfs-0.12.4-x86_64-v3-linux.tar.gz` | Linux x86-64 |
| `sacdfs-0.12.4-x86_64-windows.zip` | Windows x86-64 |
| `sacdfs_0.12.4-1_amd64.deb` | Linux x86-64 |
| `sacdfs_0.12.4-1_arm64.deb` | Linux aarch64 |
<!-- /facts -->

## See also

- [Install guide](README.md)
- [Shared NAS steps](nas-binary.md)
- [Deployment reference](../deployment.md)
- [Install test records](../notes/install-tests.md#the-installer)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
