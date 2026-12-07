[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Jellyfin: play your SACD images through sacdfs

# Jellyfin: play your SACD images through sacdfs

Jellyfin is a free media server. This guide lets it play your SACD images through sacdfs. About 15 minutes.

**Tested:** 0.6.0, with Jellyfin 12.4.0 (official image) in rootless Podman on Fedora Linux, with the library set up through Jellyfin's web API. Not tested: the clicks of step 4 in a browser, Jellyfin reading the share on a NAS from another machine. [Record](../notes/install-tests.md#jellyfin).

## What you need

- sacdfs running and mounted at `/srv/media/sacd` on the Linux machine where Jellyfin will run, as in [A player on the same computer](docker-podman.md#a-player-on-the-same-computer) (two extra options for the sacdfs container and one mount command).
- Podman or Docker on that machine.
- A web browser.

## Steps

1. **Check the mount.**

   <!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
   ```sh
   ls /srv/media/sacd
   ```

   *You should see:* your artist or disc folders.

2. **Start Jellyfin.** The folder that holds the mount (`/srv/media`) is shared into the container, with `ro,rslave`, so that it still sees the discs after sacdfs restarts ([why](docker-podman.md#a-player-on-the-same-computer)).

   <!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
   ```sh
   podman run -d --name jellyfin --security-opt label=disable -p 8096:8096 \
     -v jellyfin-config:/config -v jellyfin-cache:/cache \
     -v /srv/media:/media:ro,rslave \
     docker.io/jellyfin/jellyfin:latest
   ```

   *You should see:* `podman ps` lists `jellyfin` as `Up`, `healthy` after about a minute. With Docker, write `docker` for `podman` and drop `--security-opt label=disable`.

3. **Open Jellyfin** at `http://localhost:8096` and finish its first-run wizard (language, an admin user and password).

<!-- docs-lint: ignore spelling -- the exact label in the Jellyfin interface -->
4. **Add the library.** Dashboard, Libraries, **Add Media Library**. Content type **Music**, then **Folders**, **+**, and type `/media/sacd`. Under the library's settings leave **LUFS audio normalization** off. Click **OK**.
   *You should see:* a scan starts and the albums appear.

## Check it worked

Open **Music** on the home page. Each disc is an album; a disc with a multichannel area also shows "Album (Multichannel)". Click a track to play it.

## Update

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
podman pull docker.io/jellyfin/jellyfin:latest
podman rm -f jellyfin
```

Then run step 2 again. Jellyfin's settings and library stay in the `jellyfin-config` volume.

## Remove

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
podman rm -f jellyfin
podman volume rm jellyfin-config jellyfin-cache
```

## If something goes wrong

- **You see:** no albums after the scan. **Do this:** run `podman exec jellyfin ls /media/sacd`. If it lists nothing, the mount is missing on the host (step 1) or `/srv/media` was shared without `rslave`. Fix the mount, then run Dashboard, Libraries, **Scan All Libraries**.
- **You see:** every track twice, or a very slow first scan. **Do this:** sacdfs is serving WAV too. Start it with `SACDFS_FORMATS=dsf` ([how](docker-podman.md#a-player-on-the-same-computer)). Jellyfin's ffprobe reads about 7 MB of each WAV file, which sacdfs must convert.
- **You see:** a SELinux "Permission denied" in Jellyfin's log. **Do this:** keep `--security-opt label=disable` in step 2.
- **You see:** 0 albums right after Jellyfin's first start. **Do this:** the library was added while Jellyfin's own startup scan ran. Wait until Dashboard shows no running tasks, then scan again.

## Details

- **LUFS normalisation off.** With it on, Jellyfin read the library about twice over (40.0 GiB from a 22.0 GiB library), and sacdfs had to decode all of it.
- **Direct mount.** Run Jellyfin as the same user that made the mount if you mount sacdfs directly (without Docker or Podman for sacdfs): see [user-guide.md](../user-guide.md).
- **Numbers from earlier checks:** [clients.md](../clients.md#jellyfin).

## See also

- [Install guide: which player](README.md#which-player-or-music-server)
- [Clients](../clients.md)
- [Deployment reference](../deployment.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
