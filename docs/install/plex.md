[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Plex: play your SACD images through sacdfs

# Plex: play your SACD images through sacdfs

Plex Media Server is a media server with its own library. This guide lets it read your SACD images through sacdfs. About 20 minutes.

**Tested:** 0.4.1-rc.1, with Plex Media Server 1.43.5 as an app on a NAS over SMB (5,132 tracks in 466 albums found; earlier 0.1.1 and 0.2.0-rc.4). Not tested: any later release, playback through a Plex client, the steps below as written (Plex in a container on the same Linux machine). [Record](../notes/install-tests.md#plex).

## What you need

- sacdfs running and mounted at `/srv/media/sacd` on the Linux machine where Plex will run, as in [A player on the same computer](docker-podman.md#a-player-on-the-same-computer), but with only `-e SACDFS_FLATTEN=1` added to the sacdfs container (leave `SACDFS_FORMATS` at its default). For Plex as an app on a TrueNAS that also runs sacdfs, see [Details](#details).
- Podman or Docker on that machine, and a Plex account.

## Steps

1. **Check the mount.**

   <!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
   ```sh
   ls /srv/media/sacd
   ```

   *You should see:* your artist or disc folders.

2. **Start Plex.** The folder that holds the mount (`/srv/media`) is shared into the container, with `ro,rslave`, so that it still sees the discs after sacdfs restarts ([why](docker-podman.md#a-player-on-the-same-computer)).

   <!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
   ```sh
   podman run -d --name plex --security-opt label=disable --network host \
     -v plex-config:/config -v /srv/media:/data:ro,rslave \
     docker.io/plexinc/pms-docker:latest
   ```

   With Docker, write `docker` for `podman` and drop `--security-opt label=disable`.

3. **Open Plex** at `http://localhost:32400/web`, sign in and finish its setup.

4. **Add the library.** **Add Library**, type **Music**, folder `/data/sacd`. Before you finish, open **Advanced** and turn on **Prefer local metadata**. Click **Add Library**.
   *You should see:* the scan starts and albums appear.

## Check it worked

Each multichannel disc is listed twice, as "Album" and "Album (Multichannel)", and tracks play.

## Update

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
podman pull docker.io/plexinc/pms-docker:latest
podman rm -f plex
```

Then run step 2 again. Plex's settings and library stay in the `plex-config` volume.

## Remove

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
podman rm -f plex
podman volume rm plex-config
```

## If something goes wrong

- **You see:** two albums with the same name for a multichannel disc. **Do this:** turn on **Prefer local metadata** (library settings, Advanced), then run **Refresh All Metadata**. Without it Plex names both copies after the release it matches online; the "Plex Personal Media" agent also works.
- **You see:** no albums. **Do this:** run `podman exec plex ls /data/sacd`. If it lists nothing, the mount is missing on the host (step 1) or `/srv/media` was shared without `rslave`.
- **You see:** the NAS or host busy every night. **Do this:** that is Plex's nightly deep analysis reading every file once (55 GiB in 874 s in one test); turn it off in Plex's scheduled tasks if CPU is short.

## Details

- **Cache.** The default `SACDFS_CACHE_MB` suits Plex: a Plex-like scan peaked at 48 MiB.
- **Art.** Plex does not use sacdfs's folder art; it fetches art online.
- **Plex as an app on the same TrueNAS.** Let TrueNAS share sacdfs's files on port 445 ([truenas-scale.md](truenas-scale.md#share-through-truenass-own-smb-port-445)). In the Plex app's storage add an SMB share entry, read-only: server = the NAS's own address, path `sacd`, the TrueNAS user and password. Mount it at, say, `/data/sacd`; the library folder is then `/data/sacd/sacd`. Do step 4 onward. Not a Host Path entry: the Plex form binds it so that Plex loses the folder when sacdfs restarts.
- **Known gaps.** In one scan of a 291-image tree, 20 images were not seen (cause not found). Three albums (26 tracks) showed a blank album title in Plex on 0.4.1-rc.1 although sacdfs serves one (cause not found). Numbers: [clients.md](../clients.md#plex).

## See also

- [Install guide: which player](README.md#which-player-or-music-server)
- [Clients](../clients.md)
- [Deployment reference](../deployment.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
