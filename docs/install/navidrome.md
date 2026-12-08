[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Navidrome: play your SACD images through sacdfs

# Navidrome: play your SACD images through sacdfs

Navidrome is a small music server for your own library. This guide lets it play your SACD images through sacdfs. About 10 minutes.

**Tested:** 0.6.0, with Navidrome 0.64.2 (official image) in rootless Podman on Fedora Linux; the scan and album list through Navidrome's API. Not tested: the web page in a browser, Navidrome reading the share on a NAS from another machine. [Record](../notes/install-tests.md#navidrome).

## What you need

- sacdfs running and mounted at `/srv/media/sacd` on the Linux machine where Navidrome will run, as in [A player on the same computer](docker-podman.md#a-player-on-the-same-computer) (two extra options for the sacdfs container and one mount command).
- Podman or Docker on that machine.
- A web browser.

## Steps

1. **Check the mount.**

   <!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
   ```sh
   ls /srv/media/sacd
   ```

   *You should see:* your artist or disc folders.

2. **Start Navidrome.** The folder that holds the mount (`/srv/media`) is shared into the container, with `ro,rslave`, so that it still sees the discs after sacdfs restarts ([why](docker-podman.md#a-player-on-the-same-computer)). `ND_MUSICFOLDER` points Navidrome at the music folder (its default is `/music`).

   <!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
   ```sh
   podman run -d --name navidrome --security-opt label=disable -p 4533:4533 \
     -v navidrome-data:/data -v /srv/media:/media:ro,rslave \
     -e ND_MUSICFOLDER=/media/sacd \
     docker.io/deluan/navidrome:latest
   ```

   *You should see:* `podman ps` lists `navidrome` as `Up`. With Docker, write `docker` for `podman` and drop `--security-opt label=disable`.

3. **Open Navidrome** at `http://localhost:4533` and create the admin user when it asks. It scans the folder by itself.
   *You should see:* albums within a few seconds.

## Check it worked

Open **Albums**. Each disc is an album; a multichannel area is its own album, "Album (Multichannel)". Click a track to play it. A second scan with nothing changed reads nothing from sacdfs.

## Update

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
podman pull docker.io/deluan/navidrome:latest
podman rm -f navidrome
```

Then run step 2 again. Navidrome's database stays in the `navidrome-data` volume.

## Remove

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
podman rm -f navidrome
podman volume rm navidrome-data
```

## If something goes wrong

- **You see:** no albums. **Do this:** run `podman exec navidrome ls /media/sacd`. If it lists nothing, the mount is missing on the host (step 1) or `/srv/media` was shared without `rslave`. Fix it, then start a full scan from Navidrome's Activity panel or wait for its hourly scan.
- **You see:** the page asks to create a user again after a restart. **Do this:** keep the `-v navidrome-data:/data` line from step 2; without it the database is lost with the container.
- **You see:** a SELinux "Permission denied" in `podman logs navidrome`. **Do this:** keep `--security-opt label=disable` in step 2.

## Details

- **Formats.** `SACDFS_FORMATS=dsf` alone is smaller and faster; `dsf,wav` also worked.
- **Album suffix.** Keep the default "(Multichannel)" album suffix if you want Stereo and Multichannel as separate albums.
- **Navidrome on another Linux machine, through a kernel SMB mount:** add `rsize=262144` to that mount's options (`cache=none` also cuts the reads, but every player read then waits one network round trip). By default the client reads ahead up to 8 MiB around each header and tag read, and sacdfs decodes all of it; with `rsize=262144` a tag scan cost sacdfs about a seventh of the CPU and player reads were unchanged ([performance](../notes/performance-measurements.md#client-settings-on-a-nas-062)). Navidrome itself was not run for these figures.
- **Direct mount.** With a direct sacdfs mount (no Docker or Podman for sacdfs), run Navidrome in rootless Podman as the user who made the mount: see [user-guide.md](../user-guide.md).
- **Numbers from earlier checks:** [clients.md](../clients.md#navidrome).

## See also

- [Install guide: which player](README.md#which-player-or-music-server)
- [Clients](../clients.md)
- [Deployment reference](../deployment.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
