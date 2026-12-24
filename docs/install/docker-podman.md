[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Docker or Podman: install sacdfs

# Docker or Podman: install sacdfs

This starts sacdfs in a container on a Linux computer. It shares your SACD discs over SMB and
NFS, so any player on your network can see them as DSF and WAV files. About 10 minutes.

**Tested:** 0.6.0, rootful Podman and Docker on Fedora 45 (steps 1 to 4); 0.6.1 and 0.7.2, rootless Podman (SMB only; steps 1 to 3 and the check). Not tested: rootful Podman, Docker and NFS since 0.6.0, rootless Podman with NFS, `podman-compose`, a macOS client re-mounting after a restart since the first checks (in VMs). [Record](../notes/install-tests.md#docker-or-podman).

## What you need

- A Linux computer with Podman or Docker, and a terminal on it.
- A folder with your SACD images (`.iso` files). The examples use `/srv/music`.
- Ports 445 (SMB) and 2049 (NFS) not used by anything else on that computer.

## Steps

1. **Check that the ports are free.** Type:

   <!-- docs-run: setup="dnf -y -q install sudo tar iproute wget less && echo assumeyes=True >> /etc/dnf/dnf.conf && mkdir -p /volume1/music /etc/systemd/system" -->
   ```sh
   sudo ss -ltn | grep -E ':(445|2049) ' || echo free
   ```

   *You should see* `free`. If you see lines instead, something already uses these ports (often the
   computer's own file sharing). Use [other ports](#other-ports) in step 2.

2. **Start the container.** Replace `/srv/music` with your folder. Use the block for the tool you
   have. Run it as root (`sudo`): sharing over NFS needs it.

   Podman:

   <!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='sudo podman run -d --name sacdfs --restart unless-stopped \\n  --device /dev/fuse --cap-drop ALL \\n  --cap-add SYS_ADMIN --cap-add DAC_OVERRIDE --cap-add DAC_READ_SEARCH \\n  --cap-add SETUID --cap-add SETGID --cap-add NET_BIND_SERVICE --cap-add SETPCAP \\n  --security-opt no-new-privileges:true \\n  --security-opt label=disable \\n  -p 445:445 -p 2049:2049 \\n  -e SMB_USER=music -e SMB_PASSWORD=choose-a-password \\n  -e NFS_CLIENTS=YOUR-NETWORK/24 \\n  -v /srv/music:/images:ro \\n  -v sacdfs-cache:/cache \\n  --health-cmd /usr/local/bin/healthcheck.sh --health-interval 30s \\n  --health-timeout 10s --health-start-period 300s --health-retries 3 \\n  ghcr.io/dsd-toolbox/sacdfs:{version}'
   sudo podman run -d --name sacdfs --restart unless-stopped \
     --device /dev/fuse --cap-drop ALL \
     --cap-add SYS_ADMIN --cap-add DAC_OVERRIDE --cap-add DAC_READ_SEARCH \
     --cap-add SETUID --cap-add SETGID --cap-add NET_BIND_SERVICE --cap-add SETPCAP \
     --security-opt no-new-privileges:true \
     --security-opt label=disable \
     -p 445:445 -p 2049:2049 \
     -e SMB_USER=music -e SMB_PASSWORD=choose-a-password \
     -e NFS_CLIENTS=YOUR-NETWORK/24 \
     -v /srv/music:/images:ro \
     -v sacdfs-cache:/cache \
     --health-cmd /usr/local/bin/healthcheck.sh --health-interval 30s \
     --health-timeout 10s --health-start-period 300s --health-retries 3 \
     ghcr.io/dsd-toolbox/sacdfs:0.12.0
   # /facts
   ```

   Docker:

   <!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='sudo docker run -d --name sacdfs --restart unless-stopped \\n  --device /dev/fuse --cap-drop ALL \\n  --cap-add SYS_ADMIN --cap-add DAC_OVERRIDE --cap-add DAC_READ_SEARCH \\n  --cap-add SETUID --cap-add SETGID --cap-add NET_BIND_SERVICE --cap-add SETPCAP \\n  --security-opt no-new-privileges:true \\n  --security-opt label=disable \\n  -p 445:445 -p 2049:2049 \\n  -e SMB_USER=music -e SMB_PASSWORD=choose-a-password \\n  -e NFS_CLIENTS=YOUR-NETWORK/24 \\n  -v /srv/music:/images:ro \\n  -v sacdfs-cache:/cache \\n  ghcr.io/dsd-toolbox/sacdfs:{version}'
   sudo docker run -d --name sacdfs --restart unless-stopped \
     --device /dev/fuse --cap-drop ALL \
     --cap-add SYS_ADMIN --cap-add DAC_OVERRIDE --cap-add DAC_READ_SEARCH \
     --cap-add SETUID --cap-add SETGID --cap-add NET_BIND_SERVICE --cap-add SETPCAP \
     --security-opt no-new-privileges:true \
     --security-opt label=disable \
     -p 445:445 -p 2049:2049 \
     -e SMB_USER=music -e SMB_PASSWORD=choose-a-password \
     -e NFS_CLIENTS=YOUR-NETWORK/24 \
     -v /srv/music:/images:ro \
     -v sacdfs-cache:/cache \
     ghcr.io/dsd-toolbox/sacdfs:0.12.0
   # /facts
   ```

   *You should see* a long hexadecimal ID. On Debian or Ubuntu, write `--security-opt apparmor=unconfined`
   in place of `--security-opt label=disable`. `:ro` keeps your discs read-only. The `--cap-*` lines
   give the container only the capabilities it needs, and nothing more
   ([why each one](../deployment.md#privileges)); keep them all.

3. **Wait for it to be healthy.** Type this every few seconds, until it says `healthy` (up to a minute;
   a big library on a slow disk takes longer):

   <!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
   ```sh
   sudo podman inspect -f '{{.State.Health.Status}}' sacdfs
   ```

   With Docker, write `docker` for `podman`. *You should see* `starting`, then `healthy`.

4. **Mount the share on the computer you listen at.** Follow [linux-client.md](linux-client.md)
   for Linux, or the [deployment guide](../deployment.md#mounting-the-shares-on-clients) for
   Windows and macOS. Use the server's name or address for `nas` there.

## Check it worked

Open the mounted share in your file manager or type `ls /mnt/sacd`. You should see one folder per
disc. Each holds `Stereo` and, on multichannel discs, `Multichannel`, with `.dsf` and `.wav` files.
Open one in your player.

To see the server's own view:

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
sudo podman logs sacdfs 2>&1 | grep -E 'image files|mounted|NFS SERVER INITIALIZED'
```

It shows how many image files it found, `mounted`, and the NFS server starting.

## A player on the same computer

For Jellyfin, Navidrome, Lyrion, MPD, Plex or Roon running on the same Linux computer as sacdfs. Do steps 1 to 3 above with two more options in step 2, `-e SACDFS_FORMATS=dsf -e SACDFS_FLATTEN=1`, then mount the share at `/srv/media/sacd`. The player guides start from here.

- `SACDFS_FORMATS=dsf` serves DSF files only. A player that scans with FFmpeg (Jellyfin, MPD) otherwise reads and converts part of every WAV file on its first scan (about 10 times as long with MPD) and lists every track twice.
- `SACDFS_FLATTEN=1` puts each disc's `Stereo` and `Multichannel` folders under the album.
- Leave `SACDFS_CACHE_MB` at its default. Every option: [options.md](../options.md).

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sudo mkdir -p /srv/media/sacd
sudo mount -t cifs //localhost/sacd /srv/media/sacd -o ro,guest,vers=3.1.1
ls /srv/media/sacd
```

*You should see* your artist or disc folders. If the server has an `SMB_USER` or uses other ports, see [linux-client.md](linux-client.md#a-password-for-smb).

When the player runs in a container, share the folder that holds the mount (`/srv/media`), not the mount point itself, read-only with `rslave`: `-v /srv/media:/media:ro,rslave`. Sharing the mount point itself leaves the container on a dead mount after sacdfs restarts. On SELinux hosts add `--security-opt label=disable` (with Docker, leave it out). The player's library is then `/media/sacd`.

## Update

Stop and remove the container (`sudo podman stop sacdfs`, then `sudo podman rm sacdfs`; the cache and your discs stay), then run step 2 with the new version tag. The image is `ghcr.io/dsd-toolbox/sacdfs` from 0.8.0; a container made from `ghcr.io/aclater/sacdfs`, which holds the releases up to 0.7.2, moves to the new name this way. For about 5 to 8 seconds SMB and NFS stop answering. Linux and Windows clients carry on by themselves. **A macOS client may drop the share and must mount it again** (Finder: Go, Connect to Server; or `mount_smbfs`); a read right after a restart may return no data once. [Why](../deployment.md#smb-and-restarts).

To stop and start it without upgrading, **never use `kill -9` or `docker kill`**: that leaves a dead mount behind. Use:

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
sudo podman stop sacdfs
sudo podman start sacdfs
```

With nothing open, stop and restart take under a second. `stop_grace_period` in the Compose file is 30 s: the entry point waits up to 10 s for the servers to let go of the mount, and sacdfs then exits within `SACDFS_STOP_GRACE` (10 s) even if a process on the same computer holds a file open. Raise the period if you raise the grace.

## Remove

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
sudo podman stop sacdfs
sudo podman rm sacdfs
sudo podman volume rm sacdfs-cache
```

Your discs stay. With Docker, write `docker` for `podman`. Unmount the share on the client first (`sudo umount /mnt/sacd`) and remove its line from `/etc/fstab` if you added one.

## If something goes wrong

- **You see** `cannot bind tcp port :445: address already in use` (Docker words it a little
  differently). **Do this:** something else uses that port. Remove the half-made container
  (`sudo podman rm sacdfs`) and use [other ports](#other-ports).
- **You see** `nil pointer evaluating *define.HealthCheckResults.Status` from `podman inspect`.
  **Do this:** the container was started without the five `--health-*` lines. Stop and remove it
  (`sudo podman stop sacdfs`, then `sudo podman rm sacdfs`) and run step 2 again with them. (Docker needs none.)
- **You see** `sacdfs: /images: Permission denied` in `sudo podman logs sacdfs`, or the container
  stops at once. **Do this:** the security setting in step 2 doesn't fit your system. Use
  `label=disable` on Fedora and RHEL, and `apparmor=unconfined` on Debian and Ubuntu. Remove the
  container and run step 2 again.

More: [Details](#more-problems).

## Details

### Other ports

If ports 445 and 2049 are taken, publish others, for example `-p 10445:445 -p 12049:2049` in step 2.
Clients then name the ports when they mount: see [linux-client.md](linux-client.md#on-other-ports).

### Options

- **`label=disable`** is for SELinux hosts (Fedora, RHEL): it leaves your folder's labels alone.
- **SMB and NFS settings in step 2:** the container does not start SMB without `SMB_USER` and
  `SMB_PASSWORD` (or `-e SMB_GUEST=1`, to say that guests are meant; Windows 11 refuses guest
  shares), and does not start NFS without `NFS_CLIENTS`. Change the user, the password and the
  network to yours.
- **A player on the same computer, or one that scans with FFmpeg (Jellyfin, MPD) or Roon:** add
  `-e SACDFS_FORMATS=dsf`; see [A player on the same computer](#a-player-on-the-same-computer).
<!-- docs-lint: ignore private-info -- an example address for the reader's own network, not a real one -->
- **Who may mount over NFS:** `-e NFS_CLIENTS=YOUR-NETWORK/24`; `-e NFS_CLIENTS=*` says every host is meant.
- **Who can reach the shares:** [the deployment guide](../deployment.md#who-can-reach-the-shares).
- **The `--health-*` lines:** the published image is in OCI format, which has no field for a health
  check, so Podman needs them. Docker reads the check from the image.
- **Rootless Podman** works for SMB only: add `-e NFS=0` and the `--health-*` options, and leave out
  `--cap-add DAC_READ_SEARCH` (NFS needs root, see [privileges](../deployment.md#privileges)).
- **Keep the SMB server's identity across a recreate:** add `--hostname sacdfs` ([SMB and restarts](../deployment.md#smb-and-restarts)).
- **Memory limit** (`--memory`): sacdfs sets its cache, decoder threads and listings from it. See
  [under a memory limit](../deployment.md#under-a-memory-limit).
- **Every setting and the reasons:** [deployment guide](../deployment.md).

### Compose

[deploy/nas-compose.yaml](../../deploy/nas-compose.yaml) is the same container as a Compose file, for any
host with Docker Compose or `podman compose`, and the file every NAS guide points to. It uses the published
image and publishes ports 10445 (SMB) and 12049 (NFS). Edit the two marked places, the path of your images and who may reach the shares; a
comment on each setting says what it is for. It carries the health check, so Podman needs no `--health-*`
options. On SELinux hosts, uncomment `label=disable`.

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
curl -fLO https://raw.githubusercontent.com/dsd-toolbox/sacdfs/main/deploy/nas-compose.yaml
# edit the marked places (the path of your images, and SMB_USER, SMB_PASSWORD, NFS_CLIENTS), then:
docker compose -f nas-compose.yaml up -d      # or: sudo podman compose -f nas-compose.yaml up -d
docker compose -f nas-compose.yaml ps         # healthy, within a minute
```

### More problems

- **`mount error(111): could not connect to ::1`** when mounting SMB on the server's own computer: harmless. The client tries IPv6 first, then connects.
- **`the container has no /dev/fuse`**: add the `--device` and `--cap-add` lines of step 2.
- **`port 445 (SMB) is already in use here`** (with host networking): publish other ports.

## See also

- [Deployment reference](../deployment.md)
- [Linux clients](linux-client.md)
- [Install guide](README.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
