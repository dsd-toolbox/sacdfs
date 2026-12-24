[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Unraid: install sacdfs

# Unraid: install sacdfs

On Unraid, sacdfs runs as a Docker container that you add from a template file. It shows your
SACD images (`.iso` files) as DSF and WAV tracks and shares them over SMB and NFS. About 10
minutes.

**Tested:** 0.7.0 is the last release whose app-store entries were checked by us: the Unraid template's container was run with Podman on Fedora (0.6.3), never on an Unraid server. We do not know whether Unraid lets the container use `/dev/fuse` and the capabilities it needs.

If you run it on Unraid, please tell us how it went with the
[NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml).
The template is not listed in Community Applications.

## What you need

- An Unraid server with Docker turned on, and its web page.
- The share that holds your images, for example `/mnt/user/music`.
- Your network's range, for NFS: the server's address with the last number replaced by `0/24`.

## Steps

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

## Check it worked

In the container's log, *you should see* the number of image files, `mounted`, and
`NFS SERVER INITIALIZED`. Then connect from a computer, with the two ports:
[mounting the shares on clients](../deployment.md#mounting-the-shares-on-clients).

## What the template sets

The template does not make the container privileged. It passes the FUSE device and seven
capabilities in the field **Extra Parameters**, with a stop timeout of 30 seconds and the
health check. If you edit that field, keep them:

```text
--device=/dev/fuse --cap-drop=ALL --cap-add=SYS_ADMIN --cap-add=DAC_OVERRIDE --cap-add=DAC_READ_SEARCH --cap-add=SETUID --cap-add=SETGID --cap-add=NET_BIND_SERVICE --cap-add=SETPCAP --security-opt no-new-privileges:true --security-opt apparmor=unconfined
```

What each one is for: [privileges](../deployment.md#privileges). With the Compose plugin, you
can use [the Compose file](docker-podman.md#compose) instead of the template.

## Update

Docker, `sacdfs`, Edit, and set the repository to the new image version. Step 2 again fetches
a template that names the newest version.

## Remove

Docker, `sacdfs`, Remove Container. To remove the template too:
`rm /boot/config/plugins/dockerMan/templates-user/sacdfs.xml`. Your images stay.

## If something goes wrong

- **The container stops at once, or the log says `/dev/fuse` or `mount` is not permitted.**
  Check that **Extra Parameters** holds the line above.
- **The share is empty.** The path in **SACD images** is wrong or holds no `.iso` files.
- **Clients cannot connect.** Name the ports 10445 and 12049 when you mount, and check that
  **NFS clients** covers the client's address.
- **Anything else:** [troubleshooting](../troubleshooting.md).

## See also

- [The container](../deployment.md)
- [TrueNAS SCALE](truenas-scale.md)
- [Install guide](README.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
