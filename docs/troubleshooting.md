[sacdfs](../README.md) › [Documentation](README.md) › Troubleshooting the container

# Troubleshooting the container

What to do when the sacdfs container, or sacdfs installed on a NAS, does not start, refuses
clients or gives errors. Each entry starts with the symptom, usually a line of the log, and ends
with the fix. For a mount you started yourself on a Linux computer, see the
[user guide's troubleshooting](user-guide.md#troubleshooting).

Start with the log: `docker logs sacdfs` or `podman logs sacdfs`, the logs view of the NAS's
app screen, or `journalctl -u sacdfs` where sacdfs runs as a systemd unit. For more detail set
`SACDFS_VERBOSE=2`, `SMB_LOG_LEVEL=3` or `NFS_LOG_LEVEL=DEBUG`
([Logging](deployment.md#logging)).

## The container does not start

- **`the container has no /dev/fuse: add --device /dev/fuse ...`**: pass the device, as the
  message says. If the host has no `/dev/fuse` either, load FUSE there first, as root:
  `modprobe fuse`.
- **`the container may not mount (it lacks CAP_SYS_ADMIN): add --cap-add SYS_ADMIN ...`**: add
  the capability.
- **`sacdfs exited before mounting ... The container runs under the AppArmor profile ...`**: the
  host's AppArmor profile forbids mounting. Add `--security-opt apparmor=unconfined`. This
  message has not been tried on an AppArmor host.
- **`port 445 (SMB) is already in use here`** (or `port 2049 (NFS)`): with host networking, the
  NAS's own file sharing holds the port. Use bridge networking and publish other ports
  (`-p 10445:445 -p 12049:2049`), or turn that server off with `SMB=0` or `NFS=0`. For a
  published port that is taken on the host, see the notes on addresses under
  [Docker or Podman](deployment.md#docker-or-podman) and
  [TrueNAS SCALE](deployment.md#truenas-scale).
- **`SACDFS_SOURCE /images does not exist`**: the images volume isn't mounted. Mount your
  images folder there, read-only.
- **`SMB: neither SMB_USER nor SMB_GUEST=1 is set ...`**: SMB refuses to start open to every
  client by default. Set `SMB_USER` and `SMB_PASSWORD` (or `SMB_PASSWORD_FILE`), or
  `SMB_GUEST=1` for guest access on purpose, or `SMB=0` to turn SMB off
  ([Who can reach the shares](deployment.md#who-can-reach-the-shares)).
- **`NFS: NFS_CLIENTS is not set ...`**: NFS refuses to start open to every host by default.
  Set `NFS_CLIENTS` to a comma-separated list of hosts or networks, or `NFS_CLIENTS=*` for
  every host on purpose, or `NFS=0` to turn NFS off
  ([Who can reach the shares](deployment.md#who-can-reach-the-shares)).
- **`sacdfs did not mount within 300 s`**: sacdfs lists every image before it mounts, and a
  large library on a slow disk can take longer than the container waits. Raise
  `SACDFS_MOUNT_TIMEOUT` (seconds, 1 to 86400, default 300) and the health check's start
  period with it, so that the runtime does not mark the container unhealthy while it waits.
  A value that is not a whole number of seconds stops the container at once with a message.
- **The unit logs `could not harden itself (step 3)`**: the unit's system-call filter blocks
  `capset` ([systemd unit](deployment.md#systemd-unit)).

A container from 0.5.0 or earlier says `sacdfs exited (needs --device /dev/fuse and
CAP_SYS_ADMIN)` for the first three, and `INTERNAL ERROR: Could not bind to any sockets` for a
port in use.

## Clients cannot connect, or find no files

- **Windows refuses the share as a guest**: set `SMB_USER` and `SMB_PASSWORD`
  ([Windows](deployment.md#windows)).
- **NFS clients get "permission denied" or I/O errors listing the share, and the log shows
  `vfs_open_by_handle ... Operation not permitted`**: `CAP_DAC_READ_SEARCH` is missing, or
  the container is rootless. The log also warns about the missing capability at start.
- **NFS clients cannot mount any more, and the container is `unhealthy`**: it says why in
  `docker inspect -f '{{json .State.Health}}' sacdfs`. `the mount does not answer` means that sacdfs
  hangs, often because the disk or network folder with the images does; `NFS accepts no NFSv4
  request, or does not answer it` alone means the NFS server. Save the log
  (`docker logs sacdfs`), then restart the container. Please report it with that log if the images'
  folder can be read on the NAS itself. In 0.12.4 and earlier the health
  check could stay green in the second case, and a client that closed a file after a minute or more of
  silence could cause it. A restart of the container helps until you update.
- **NFS clients get "stale file handle"**: an image's file changed, so its handles are new, or
  this is the first start after an upgrade from 0.4.1 or earlier. Remount
  ([NFS and restarts](deployment.md#nfs-and-restarts)).
- **A macOS client lost its SMB mount after a restart**: mount it again
  ([SMB and restarts](deployment.md#smb-and-restarts)).
- **A player on the same host gets `Transport endpoint is not connected`, or finds no files,
  after sacdfs restarted**: the player bound the mount point itself, or its parent without
  `rslave`. Bind the parent directory with `ro,rslave`. If the log warns that `/srv` is bound
  without shared propagation, fix that bind too
  ([Players on the same host](deployment.md#players-on-the-same-host-no-smb-hop)).
- **Roon logs `could not mount ...; tried SMB versions 3, 2.1, 2.0, 1.0`**: Roon's own
  container lacks the right to mount SMB ([Roon on the same NAS](deployment.md#roon-on-the-same-nas)).

## Errors while listing or playing

- **Clients get `Remote I/O error` while a listing runs**: the container is at its memory
  limit and refused new listings. Raise the limit
  ([Under a memory limit](deployment.md#under-a-memory-limit)).
- **A client gets I/O errors, and the log shows `... has waited 30.0 s (running on
  sacdfs-read-3 for 30.0 s): failing it with EIO after the 30 s request timeout`**: the
  images did not answer for 30 s (a disk in error recovery, a hung network share under
  `SACDFS_SOURCE`). sacdfs gives up on that request so that the client is not left waiting,
  and keeps serving the other images. The line says what was asked (the image, track and
  offset of a read, or the inode of a listing), and whether it was running or still queued.
  Once the images answer again, requests succeed again; nothing needs restarting. A client
  may wait a few times the timeout before it sees the error, because the kernel asks again
  for the same data. Raise `SACDFS_REQUEST_TIMEOUT` if the images are on disks that spin down
  and take longer than 30 s to wake.
- **The log shows `<image>: 4 reads still blocked after the 30 s request timeout: failing its
  new reads with EIO at once until they finish`**: clients kept retrying through a long hang
  of that image. Each failed read keeps its thread until the source answers, so after 4 of
  them sacdfs fails new reads of that image at once, to keep threads for the other images.
  `<image>: its blocked reads finish: reading it again` follows when the source answers. If
  many images hang at once (a whole share), every read thread can still be used up, and then
  reads of every image fail until the share answers.

## Warnings in the log that are not faults

- **`fuser [Not Implemented] statx(ino: ..., mask: StatxMask(TYPE | MODE | ... | BTIME))`** (a `WARN` line up to 0.12.3, an `INFO` line with a note after it), once near the
  start of a mount: some program asked for a file's creation time (`stat -c %w`, a file manager, a backup or
  scan tool). The FUSE library behind sacdfs does not offer that newer request, so the kernel falls back to
  the older one, and the program gets everything except the creation time, which an image does not have
  anyway. Nothing is lost and nothing needs doing.
- **`<file>: looks like an SACD image, but its name does not end in .iso: not listed`**, once per file, when sacdfs reads its folder for the first time (so for files that are there when it starts): sacdfs lists only files whose names end in `.iso` or `.ISO`. This one is big and holds an SACD's signature, so rename it to end in `.iso`; it appears after the next listing of its folder. Files that are not images are not mentioned. Each big file (64 MiB and more) is looked at once until a restart, and at most 1,000 of them, so a file that was still being copied, or one in a folder tree full of videos, can go unmentioned.
- **`seccomp deny-list not installed: Permission denied (os error 13) (needs CAP_SYS_ADMIN or no_new_privs)`**:
  when sacdfs runs as root (the container, the systemd unit, the NAS scripts) this is a warning, because the
  filter ([what it blocks](deployment.md#privileges)) is meant to be there: check that the container has the
  capabilities of its guide. When sacdfs runs as an ordinary user, for example `sacdfs ~/sacd ~/mnt`
  in a terminal, the line is only information (visible with `-v`) and the mount works the same: the filter
  cannot be installed there by design, because it would need `no_new_privs`, which would break the
  `fusermount3` helper that unmounts the mount.

## See also

- [Deployment reference](deployment.md)
- [Install guide](install/README.md)
- [User guide](user-guide.md#troubleshooting)
- [Options](options.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
