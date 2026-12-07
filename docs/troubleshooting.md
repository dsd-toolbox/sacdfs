[sacdfs](../README.md) › [Documentation](README.md) › Troubleshooting the container

# Troubleshooting the container

What to do when the sacdfs container (or the unit that runs sacdfs on a NAS) stops, refuses clients or
reports an error. Each entry starts with the symptom, as it appears in the log (`docker logs sacdfs`),
and ends with the fix. For a mount on your own computer, see the
[user guide's troubleshooting](user-guide.md#troubleshooting).

- **`sacdfs exited (needs --device /dev/fuse and CAP_SYS_ADMIN)`** (0.5.0 and earlier): the
  device or the capability is missing, or (on AppArmor hosts) `apparmor=unconfined` is. From
  0.6.0 the entry point checks before it starts and says which, in one line: `the container has
  no /dev/fuse: add --device /dev/fuse ...`, `the container may not mount (it lacks
  CAP_SYS_ADMIN): add --cap-add SYS_ADMIN ...`, or, when the mount fails under an AppArmor
  profile, `... add --security-opt apparmor=unconfined` (see the note at the end). It also warns when NFS is on without
  `CAP_DAC_READ_SEARCH`, and when `/srv` is bound without shared propagation (see
  [Players on the same host](deployment.md#players-on-the-same-host-no-smb-hop)).
- **`port 445 (SMB) is already in use here`** (or 2049, NFS; from 0.6.0): with host networking,
  the NAS's own file sharing holds the port. Use bridge networking and publish other ports
  (`-p 10445:445 -p 12049:2049`), or turn that server off with `SMB=0` or `NFS=0`. Before 0.6.0,
  smbd stopped with `INTERNAL ERROR: Could not bind to any sockets`.
- **NFS clients get "permission denied" or I/O errors listing the share, and the log shows
  `vfs_open_by_handle ... Operation not permitted`**: `CAP_DAC_READ_SEARCH` is missing, or
  the container is rootless.
- **`SACDFS_SOURCE /images does not exist`**: the images volume isn't mounted.
- **A port is already in use**: see the notes on addresses under [Docker or Podman](deployment.md#docker-or-podman) and [TrueNAS SCALE](deployment.md#truenas-scale).
- **A client gets I/O errors, and the log shows `... has waited 30.0 s (running on
  sacdfs-read-3 for 30.0 s): failing it with EIO after the 30 s request timeout`**: the
  images did not answer for 30 s (a disk in error recovery, a hung network share under
  `SACDFS_SOURCE`). sacdfs gives up on that request so that the client is not left waiting
  (an SMB client would otherwise wait for hours), and keeps serving the other images. The
  line says what was asked (the image, track and offset of a read, or the inode of a
  listing), and whether it was running or still queued. Once the images answer again,
  requests succeed again; nothing needs restarting. A client may see a few times the timeout
  before its error, because the kernel asks again for the same data. Raise
  `SACDFS_REQUEST_TIMEOUT` if the images are on disks that spin down and take longer than
  30 s to wake.
  **If clients keep retrying through a long hang,** a failed read keeps its thread until the
  source answers. Once 4 reads of one image are blocked past the timeout, the log says
  `<image>: 4 reads still blocked after the 30 s request timeout: failing its new reads with
  EIO at once until they finish`, and new reads of that image fail at once, without a thread,
  so that the other images keep their threads
  ([#241](https://github.com/dsd-toolbox/sacdfs/issues/241)). `<image>: its blocked reads finish:
  reading it again` follows when the source answers. A hang of many images at once (a whole
  share) can still use every read thread, and then reads of every image fail until it answers.
- **`sacdfs did not mount within 300 s`**: sacdfs lists every image before it mounts, and a
  large library on a slow disk can take longer than the container waits. Raise
  `SACDFS_MOUNT_TIMEOUT` (seconds, 1 to 86400, default 300) and the health check's start
  period with it, so that the runtime does not mark the container unhealthy while it waits.
  A value that is not a whole number of seconds stops the container at once with a message.
- **A player on the same host gets `Transport endpoint is not connected`, or finds no files, after sacdfs restarted**: the player bound the mount point itself, or its parent without `rslave`. Bind the parent directory with `ro,rslave` ([Players on the same host](deployment.md#players-on-the-same-host-no-smb-hop)).
- **NFS clients get "stale file handle"**: an image's file changed (its handles are new), or this is the first start after moving from 0.4.1 or earlier. Remount ([NFS and restarts](deployment.md#nfs-and-restarts)).
- **A macOS client lost its SMB mount after a restart**: mount it again ([SMB and restarts](deployment.md#smb-and-restarts)).
- **Windows refuses the share as a guest**: set `SMB_USER` and `SMB_PASSWORD` ([Windows](deployment.md#windows)).
- **Clients get `Remote I/O error` while a listing runs**: the container is at its memory limit and refused new listings with `ENOMEM`; raise the limit ([Under a memory limit](deployment.md#under-a-memory-limit)).
- **Roon logs `could not mount ...; tried SMB versions 3, 2.1, 2.0, 1.0`**: Roon's own container lacks the right to mount SMB ([Roon on the same NAS](deployment.md#roon-on-the-same-nas)).
- **The unit logs `could not harden itself (step 3)`**: the unit's call filter blocks `capset` ([systemd unit](deployment.md#systemd-unit)).
- More detail: `SACDFS_VERBOSE=2`, `SMB_LOG_LEVEL=3`, `NFS_LOG_LEVEL=DEBUG` ([Logging](deployment.md#logging)).

Not tested: the AppArmor message above was not run on an AppArmor host.

## See also

- [Deployment reference](deployment.md)
- [Install guide](install/README.md)
- [User guide](user-guide.md#troubleshooting)
- [Options](options.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
