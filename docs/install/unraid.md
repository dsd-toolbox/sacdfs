[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Unraid: install sacdfs

# Unraid: install sacdfs

sacdfs shows your SACD images (`.iso` files) as folders of DSF and WAV files that clients read over SMB or NFS. On Unraid it runs as a Docker container, added from a template file. About 10 minutes.

**Tested:** 0.6.3, the template's container under rootless Podman on Fedora 45 (0.5.0 under rootful Podman before that), not on Unraid. Not tested: every step on an Unraid server, including loading the file in the Docker tab, whether Unraid lets the container use `/dev/fuse` and `SYS_ADMIN`, the Community Applications listing, and NFS from the template. [Record](../notes/install-tests.md#unraid).

## What you need

- An Unraid server with Docker turned on, and its web page.
- The share that holds your SACD images, for example `/mnt/user/music`.
- Ports 10445 and 12049 free (Unraid's own SMB and NFS use 445 and 2049, so sacdfs uses those two).

## Steps

1. **Open a terminal on the server.** In Unraid's web page, click the `>_` (Terminal) icon at the top right.
2. **Copy the template into Unraid.** A template is a ready-made set of container settings.

   <!-- docs-run: skip="runs in Unraid's own shell, on its flash drive" -->
   ```sh
   wget -O /boot/config/plugins/dockerMan/templates-user/sacdfs.xml \
     https://raw.githubusercontent.com/dsd-toolbox/sacdfs/main/deploy/unraid/sacdfs.xml
   ```

   *You should see* the download finish without an error.
3. **Add the container.** Docker, **Add Container**, and under **Template** pick `sacdfs` (in the "User templates" group).
<!-- docs-lint: ignore private-info -- an example address for the reader's own network, not a real one -->
4. **Fill in the form.** Set **SACD images** to your share (for example `/mnt/user/music`). Choose an **SMB password**; the user is `sacdfs` unless you change it. For a share without a password, on purpose, empty **SMB user**, set **Open SMB share** to `1`, and type anything as the password. Set **NFS clients** to your network (your server's address with the last number replaced by `0/24`), or `*` for every host on purpose: without it, NFS does not start. Leave the rest.
5. **Apply.** *You should see* a container named `sacdfs` that shows a health status after its start period (up to 5 minutes).
6. **Stop it with the container's Stop** (or `docker stop sacdfs`) when you need to: the template gives it 30 seconds to unmount. [Why not a forced kill](docker-podman.md#update).

## Check it worked

In the container's logs, *you should see* the number of image files, `mounted`, the SMB share and `NFS SERVER INITIALIZED`. Then mount the shares from a computer, naming the ports 10445 and 12049: [linux-client.md](linux-client.md#on-other-ports). Open a folder and play a DSF or WAV file.

## Update

Edit the container (Docker, `sacdfs`, Edit) and set the repository to the new image tag. Step 2 again fetches a template that names the newest tag. More on the template: [store-apps.md](store-apps.md#unraid-install-from-the-template-file).

## Remove

Docker, `sacdfs`, Remove Container. Delete the template with `rm /boot/config/plugins/dockerMan/templates-user/sacdfs.xml` if you do not want it offered again. Your images stay.

## If something goes wrong

- **You see:** the container stops at once, or the logs say `/dev/fuse` or `mount` is not permitted. **Do this:** the container needs the FUSE device and seven capabilities. The template passes them in **Extra Parameters**: `--device=/dev/fuse --cap-drop=ALL --cap-add=SYS_ADMIN --cap-add=DAC_OVERRIDE --cap-add=DAC_READ_SEARCH --cap-add=SETUID --cap-add=SETGID --cap-add=NET_BIND_SERVICE --cap-add=SETPCAP --security-opt no-new-privileges:true --security-opt apparmor=unconfined`. If you edited that field, put them back. Whether Unraid allows them is not known: please report it with the [NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml).
- **You see:** the share is empty. **Do this:** the **SACD images** path is wrong or holds no `.iso` files.
- **You see:** clients can't connect. **Do this:** name the ports 10445 and 12049 when you mount, and check **NFS clients** covers the client's address.

## Details

- **Compose plugin instead of the template:** [deploy/nas-compose.yaml](../../deploy/nas-compose.yaml) is the one Compose file for every NAS container manager ([docker-podman.md](docker-podman.md#compose)). In the Compose plugin, add a stack from the file and change the one marked line to the path of your images. It publishes ports 10445 and 12049 for the same reason.
- **Why not privileged:** the template passes only the device and the capabilities, not `--privileged`. Every setting is in the [deployment guide](../deployment.md).

Reports are welcome through the [NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml), with the system's version, how the container was started, and what worked.

## See also

- [Install guide](README.md)
- [App stores](store-apps.md)
- [Deployment reference](../deployment.md)
- [Beta testing](../beta-testing.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
