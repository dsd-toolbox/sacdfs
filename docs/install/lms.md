[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Lyrion Music Server (Logitech Media Server): play your SACD images through sacdfs

# Lyrion Music Server (Logitech Media Server): play your SACD images through sacdfs

Lyrion Music Server (LMS) streams your music to Squeezebox-type players. This guide lets it play your SACD images through sacdfs. About 15 minutes.

**Tested:** 0.6.0, with Lyrion 9.1.1 (the `lmscommunity/lyrionmusicserver` image) in rootless Podman on Fedora Linux; the setting was saved by posting the settings page's own form and the scan started through LMS's JSON-RPC interface. Not tested: the clicks of step 3 in a browser, playback on a connected player on 0.6.0 (squeezelite with DSD was checked on 0.4.1), a DSD plugin for players without DSD, Lyrion reading the share on a NAS from another machine. [Record](../notes/install-tests.md#lyrion-logitech-media-server).

## What you need

- sacdfs running and mounted at `/srv/media/sacd` on the Linux machine where Lyrion will run, as in [A player on the same computer](docker-podman.md#a-player-on-the-same-computer) (two extra options for the sacdfs container and one mount command).
- Podman or Docker on that machine.
- A player that can play DSD (see Details). A web browser.

## Steps

1. **Check the mount.**

   <!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
   ```sh
   ls /srv/media/sacd
   ```

   *You should see:* your artist or disc folders.

2. **Start Lyrion.** The folder that holds the mount (`/srv/media`) is shared into the container, with `ro,rslave`, so that it still sees the discs after sacdfs restarts ([why](docker-podman.md#a-player-on-the-same-computer)).

   <!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
   ```sh
   podman run -d --name lyrion --security-opt label=disable -p 9000:9000 \
     -v lyrion-config:/config -v /srv/media:/media:ro,rslave \
     docker.io/lmscommunity/lyrionmusicserver:latest
   ```

   *You should see:* `podman ps` lists `lyrion` as `Up`. With Docker, write `docker` for `podman` and drop `--security-opt label=disable`.

3. **Set the music folder.** Open `http://localhost:9000`, then Settings (the gear), **Basic Settings**, **Media Folders**. Replace `/music` with `/media/sacd` and click **Apply**.
   *You should see:* the page shows the new folder.

4. **Scan.** On the same page, in the list next to the **Rescan** button choose **Clear library and rescan everything**, then click **Rescan**.
   *You should see:* the scan ends within a minute or so.

## Check it worked

Open **My Music**, **Albums**. Each disc is an album; a multichannel area is its own album, "Album (Multichannel)". Pick a player (top right) and play a track.

## Update

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
podman pull docker.io/lmscommunity/lyrionmusicserver:latest
podman rm -f lyrion
```

Then run step 2 again. Lyrion's settings stay in the `lyrion-config` volume.

## Remove

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
podman rm -f lyrion
podman volume rm lyrion-config
```

## If something goes wrong

- **You see:** no albums after the scan. **Do this:** run `podman exec lyrion ls /media/sacd`. If it lists nothing, the mount is missing on the host (step 1) or `/srv/media` was shared without `rslave`. Check that Media Folders (step 3) says `/media/sacd`, then rescan.
- **You see:** a track starts and stops at once, or nothing plays. **Do this:** DSF files are passed to the player as DSD, so the player must play DSD. A stereo-only player (squeezelite) stops on 5.1 files. See Details.
- **You see:** "Permission denied" for `/media/sacd` in `podman logs lyrion`. **Do this:** you probably mounted sacdfs directly instead of with Docker or Podman; see Details for the root setting.
- **You see:** `podman stop lyrion` waits the full timeout and then kills it. **Do this:** that is Lyrion's container, not sacdfs; add `-t 30` to `podman stop` or accept it.

## Details

- **Players.** The stock `convert.conf` passes DSF through unchanged, so the player must play DSD. A player without DSD gets nothing unless a DSD plugin converts it (not tested). squeezelite is stereo only, so it stopped on 5.1 files.
- **Formats.** `SACDFS_FORMATS=dsf` and `dsf,wav` both worked.
- **A direct mount instead of Docker or Podman.** The image's own user (uid 499) cannot read a FUSE mount made without `allow_other`. For a rootless container reading such a mount, add `-e PUID=0 -e PGID=0 -e EXTRA_ARGS="--user root"` to step 2 (root in a rootless container is the mount's owner). Both `PUID=0` and `EXTRA_ARGS` are needed: with `PUID=0` alone LMS falls back to `nobody` and cannot write its `/config`. With the SMB mount of the Docker or Podman guide the default user works.
- **Numbers from earlier checks:** [clients.md](../clients.md#lyrion--logitech-media-server).

## See also

- [Install guide: which player](README.md#which-player-or-music-server)
- [Clients](../clients.md)
- [Deployment reference](../deployment.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
