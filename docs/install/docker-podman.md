[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Docker or Podman: install sacdfs

# Docker or Podman: install sacdfs

This starts sacdfs in a container on a Linux computer. The container shares your discs over
SMB and NFS, so every player on your network sees them as DSF and WAV files. About 10 minutes.

The [installer](README.md) does the same in one line. Use this page to do it by hand.

## What you need

- A Linux computer with Docker or Podman, and a terminal on it.
- The folder that holds your SACD images (`.iso` files). The examples use `/srv/music`.
- Your network's range, for NFS: the address of the computer with the last number replaced
  by `0/24`. The examples use `192.0.2.0/24`.

## Steps

1. **Check that the ports are free.**

   <!-- docs-run: setup="dnf -y -q install sudo tar iproute wget less && echo assumeyes=True >> /etc/dnf/dnf.conf && mkdir -p /volume1/music /etc/systemd/system" -->
   ```sh
   sudo ss -ltn | grep -E ':(445|2049) ' || echo free
   ```

   *You should see* `free`. If you see lines, the computer's own file sharing uses these
   ports. Then write `-p 10445:445 -p 12049:2049` in step 2.

2. **Start the container.** Change the folder, the password and the network to yours. Run it
   as root: sharing over NFS needs that.

   With Podman:

   <!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
   ```sh
   sudo podman run -d --name sacdfs --restart unless-stopped \
     --device /dev/fuse --cap-drop ALL \
     --cap-add SYS_ADMIN --cap-add DAC_OVERRIDE --cap-add DAC_READ_SEARCH \
     --cap-add SETUID --cap-add SETGID --cap-add NET_BIND_SERVICE --cap-add SETPCAP \
     --security-opt no-new-privileges:true \
     --security-opt label=disable \
     -p 445:445 -p 2049:2049 \
     -e SMB_USER=music -e SMB_PASSWORD=choose-a-password \
     -e NFS_CLIENTS=192.0.2.0/24 \
     -v /srv/music:/images:ro \
     -v sacdfs-cache:/cache \
     --health-cmd /usr/local/bin/healthcheck.sh --health-interval 30s \
     --health-timeout 10s --health-start-period 300s --health-retries 3 \
     ghcr.io/dsd-toolbox/sacdfs:latest
   ```

   With Docker, write `docker` for `podman` and leave out the two `--health` lines.

   *You should see* a long line of letters and digits, the container's ID.

   - On Debian or Ubuntu, write `--security-opt apparmor=unconfined` in place of
     `--security-opt label=disable`.
   - `:ro` keeps your images read-only.
   - Keep all `--cap` lines. They give the container the rights it needs and no others
     ([why each one](../deployment.md#privileges)).
   - `:latest` is the newest release. To stay on one release, write its number in place of
     `latest`.

3. **Wait until it is healthy.** Type this every few seconds:

   <!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
   ```sh
   sudo podman inspect -f '{{.State.Health.Status}}' sacdfs
   ```

   *You should see* `starting`, then `healthy`, within a minute. A large library on a slow
   disk takes longer.

4. **Connect the computer you listen at.** See
   [mounting the shares on clients](../deployment.md#mounting-the-shares-on-clients). The user
   is `music`, with the password of step 2.

## Check it worked

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
sudo podman logs sacdfs 2>&1 | grep -E 'image files|mounted|NFS SERVER INITIALIZED'
```

*You should see* how many image files sacdfs found, `mounted`, and the NFS server's start.
On the client, the share holds one folder per disc.

## A player on the same computer

For a music server that runs on the same computer as the container:

- Add `-e SACDFS_FORMATS=dsf -e SACDFS_FLATTEN=1` in step 2. A music server that scans a
  library reads part of every WAV file, which sacdfs must convert, and it lists every track
  twice. `SACDFS_FLATTEN=1` puts `Stereo` and `Multichannel` directly under each album.
- Give the player the tracks without SMB in between:
  [players on the same host](../deployment.md#players-on-the-same-host-no-smb-hop).

The settings for each player are on the [players](../clients.md) page.

## Compose

[deploy/nas-compose.yaml](../../deploy/nas-compose.yaml) is the same container as a Compose
file. It publishes ports 10445 (SMB) and 12049 (NFS), because a NAS's own file sharing
usually holds 445 and 2049, and it carries the health check.

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
curl -fLO https://raw.githubusercontent.com/dsd-toolbox/sacdfs/main/deploy/nas-compose.yaml
```

Open the file and change the two marked places: the path of your images, and who may reach
the shares (`SMB_USER`, `SMB_PASSWORD`, `NFS_CLIENTS`). On Fedora and RHEL, also remove the
`#` before `label=disable`. Then:

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
sudo docker compose -f nas-compose.yaml up -d
sudo docker compose -f nas-compose.yaml ps
```

*You should see* `healthy` in the last column within a minute. With Podman, write
`podman compose`.

## Unraid

On Unraid, add the container from a template file. You need Docker turned on, the share that
holds your images (for example `/mnt/user/music`), and your network's range for NFS: the
server's address with the last number replaced by `0/24`.

**Tested:** 0.7.0 is the last release whose app-store entries were checked by us: the Unraid template's container was run with Podman on Fedora (0.6.3), never on an Unraid server. We do not know whether Unraid lets the container use `/dev/fuse` and the capabilities it needs.

If you run it on Unraid, please tell us how it went with the
[NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml).
The template is not listed in Community Applications.

1. **Open a terminal on the server:** the `>_` icon at the top right of Unraid's web page.
2. **Copy the template into Unraid.**

   <!-- docs-run: skip="runs in Unraid's own shell, on its flash drive" -->
   ```sh
   wget -O /boot/config/plugins/dockerMan/templates-user/sacdfs.xml \
     https://raw.githubusercontent.com/dsd-toolbox/sacdfs/main/deploy/unraid/sacdfs.xml
   ```

   *You should see* the download finish without an error.
3. **Add the container.** Docker, Add Container, and under Template pick `sacdfs` in the group
   "User templates".
4. **Fill in the form.**
   - **SACD images:** your share.
   - **SMB password:** choose one. The user is `sacdfs`.
   - **NFS clients:** your network's range. Without it, NFS does not start.
   - **Formats:** `dsf` if a music server scans the library ([players](../clients.md)).
5. **Apply.** *You should see* a container named `sacdfs`. It shows a health status after its
   start period, which can take up to 5 minutes.

The shares are on ports 10445 (SMB) and 12049 (NFS), because Unraid's own file sharing holds
445 and 2049.

In the container's log, *you should see* the number of image files, `mounted`, and
`NFS SERVER INITIALIZED`.

The template does not make the container privileged. It passes the FUSE device and seven
capabilities in the field **Extra Parameters**, with a stop timeout of 30 seconds and the
health check. If you edit that field, keep them:

```text
--device=/dev/fuse --cap-drop=ALL --cap-add=SYS_ADMIN --cap-add=DAC_OVERRIDE --cap-add=DAC_READ_SEARCH --cap-add=SETUID --cap-add=SETGID --cap-add=NET_BIND_SERVICE --cap-add=SETPCAP --security-opt no-new-privileges:true --security-opt apparmor=unconfined
```

What each one is for: [privileges](../deployment.md#privileges). With the Compose plugin, you
can use [the Compose file](#compose) instead of the template.

To update: Docker, `sacdfs`, Edit, and set the repository to the new image version. To
remove: Docker, `sacdfs`, Remove Container, then
`rm /boot/config/plugins/dockerMan/templates-user/sacdfs.xml`. If the container stops at
once, or the log says `/dev/fuse` or `mount` is not permitted, check that **Extra
Parameters** holds the line above.

## Update

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
sudo podman pull ghcr.io/dsd-toolbox/sacdfs:latest
sudo podman stop sacdfs
sudo podman rm sacdfs
```

Then run step 2 again. The cache and your images stay. SMB and NFS stop answering for about
8 seconds. Linux and Windows clients carry on by themselves; a Mac must connect to an SMB
share again ([SMB and restarts](../deployment.md#smb-and-restarts)).

Stop the container with `stop`, never with `kill`: a kill leaves a dead mount behind.

## Remove

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
sudo podman stop sacdfs
sudo podman rm sacdfs
sudo podman volume rm sacdfs-cache
```

Your images stay.

## If something goes wrong

- **You see** `address already in use` for port 445 or 2049. **Do this:** remove the
  half-made container (`sudo podman rm sacdfs`) and use the other ports of step 1.
- **You see** `SMB: neither SMB_USER nor SMB_GUEST=1 is set` or
  `NFS: NFS_CLIENTS is not set` in the log, and the container stops. **Do this:** add the
  `-e` lines of step 2 ([who can reach the shares](../deployment.md#who-can-reach-the-shares)).
- **You see** `/images: Permission denied` in the log. **Do this:** the `--security-opt` line
  does not fit your system. Use `label=disable` on Fedora and RHEL, `apparmor=unconfined` on
  Debian and Ubuntu.
- **You see** `nil pointer evaluating` from `podman inspect`. **Do this:** the container was
  started without the `--health` lines. Remove it and run step 2 again.
- **Podman without root:** SMB works, NFS does not. Add `-e NFS=0` and leave out
  `--cap-add DAC_READ_SEARCH`.
- **Anything else:** [troubleshooting](../troubleshooting.md).

## See also

- [The container](../deployment.md): every setting
- [Players](../clients.md)
- [Install guide](README.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
