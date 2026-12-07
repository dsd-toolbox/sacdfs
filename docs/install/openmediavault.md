[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › OpenMediaVault: install sacdfs

# OpenMediaVault: install sacdfs

sacdfs shows your SACD images (`.iso` files) as folders of DSF and WAV files that clients read over SMB or NFS. On OpenMediaVault (OMV) it runs as a container, started from OMV's Compose plugin. About 20 minutes.

**Tested:** 0.4.0, a build of `main`, on OMV 8.6 (Debian 13) in a VM with the omv-extras Compose plugin 8.2 and Docker 29, through the same calls the web interface makes; and the 0.6.5 image with `deploy/nas-compose.yaml` on Debian 12 with OMV 7's kernel 6.1, under Docker 20.10 and Podman 4.3 (not on OMV 7). Not tested: the current Compose file through OMV's Compose plugin, running beside OMV's own SMB or NFS services on those ports, any release between 0.4.0 and 0.6.5 on OMV. [Record](../notes/install-tests.md#openmediavault).

## What you need

- OpenMediaVault 8 (Debian 13) and a login to its web page.
- A shared folder that holds your SACD images (here called `music`).
- A second shared folder for Compose's own files (here called `compose`).
- Ports 10445 and 12049 free (OMV's own SMB and NFS use 445 and 2049; sacdfs uses these two, and clients name them when they mount).

## Steps

1. **Install omv-extras, if it isn't there.** In System, Plugins, look for `openmediavault-omvextrasorg`. If it is missing, install omv-extras with its [install script](https://github.com/OpenMediaVault-Plugin-Developers/installScript).
2. **Install the Compose plugin.** System, Plugins: install `openmediavault-compose`.
3. **Make the shared folders.** Storage, Shared Folders: make `compose` and `music` if you don't have them.
4. **Set up Docker.** Services, Compose, Settings: choose the `compose` shared folder, Save, then **Reinstall Docker**.
5. **Add the file.** Services, Compose, Files, Add: name it `sacdfs` and paste the contents of [deploy/nas-compose.yaml](../../deploy/nas-compose.yaml). Change the one marked line to the absolute path of your images' shared folder (Storage, Shared Folders shows it; it looked like `/srv/music` in the test). For a password on the SMB share, uncomment the `SMB_USER` and `SMB_PASSWORD` lines. For Roon or MPD, set `SACDFS_FORMATS: dsf` in the file ([what the options do](docker-podman.md#a-player-on-the-same-computer)).
6. **Start it.** Save, select the file and press **Up**. *You should see* the file listed as running.
7. **Stop it** when you need to: select the file and press **Down** (or `sudo docker compose stop` in a shell). [Why not a forced kill](docker-podman.md#update).

## Check it worked

In a shell on the NAS, `sudo docker ps` should show the `sacdfs` container `(healthy)` within a minute. Its log shows the number of image files, `mounted`, the SMB share and `NFS SERVER INITIALIZED`. From a computer, mount the shares on ports 10445 and 12049: [linux-client.md](linux-client.md#on-other-ports). Open a folder and play a file.

## Update

In Services, Compose, Files, edit the `sacdfs` file, change the image tag to the new release, save it, and press **Up** again.

## Remove

Select the `sacdfs` file and press **Down**, then delete the file. Your images stay.

## If something goes wrong

- **You see:** the container isn't healthy, or `Up` fails. **Do this:** read its log (the Logs button of the Compose file, or `sudo docker logs sacdfs`). A wrong images path in step 5 is the usual cause.
- **You see:** the share is empty. **Do this:** the path in step 5 isn't the folder that holds the `.iso` files; use the absolute path from Storage, Shared Folders.
- **You see:** `Reinstall Docker` fails or the Compose menu is missing. **Do this:** check steps 1 to 4 in order: omv-extras, then the plugin, then the `compose` folder chosen in Settings.
- **You see:** on OMV 7 (Debian 12, kernel 6.1), every NFS listing fails with "Unknown error 524". **Do this:** use sacdfs 0.6.5 or later; older images serve SMB there but not NFS ([#439](https://github.com/dsd-toolbox/sacdfs/issues/439)).

## Details

- **Reference:** [deployment guide](../deployment.md); the general container route is [docker-podman.md](docker-podman.md).

## See also

- [Install guide](README.md)
- [Docker or Podman](docker-podman.md)
- [Deployment reference](../deployment.md)
- [Beta testing](../beta-testing.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
