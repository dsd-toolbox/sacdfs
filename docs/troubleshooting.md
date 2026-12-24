[sacdfs](../README.md) › [Documentation](README.md) › Troubleshooting

# Troubleshooting

First make a log. Then find what you see in the lists below. If nothing fits,
[report a bug](#report-a-bug).

For the sacdfs drive on Windows, see the
[Windows guide](install/windows.md#if-something-goes-wrong). For a Mac, see the
[macOS guide](install/macos.md#if-something-goes-wrong).

## Make a log

If the installer set sacdfs up, its output named the way sacdfs runs in a line starting
`Route:`. [After the installer](install/README.md#after-the-installer) says where the
settings are for each way, and how to add `-v`.

| How sacdfs runs | Where the log is |
|---|---|
| Container | `docker logs sacdfs` or `sudo podman logs sacdfs`, or the Logs view of the NAS's app screen |
| systemd service | `journalctl -u sacdfs` |
| `sacdfs-ctl` on a NAS | `/var/log/sacdfs.log` |
| Started by hand | nowhere, once sacdfs is in the background. Add `--log-file /var/log/sacdfs.log`, or run it in the foreground as below |

To see a problem as it happens, run sacdfs in the foreground with more detail. Stop the
running sacdfs first, or use another empty folder. `/srv/images` stands for the folder of
your images, `/mnt/sacd` for an empty folder. Where the installer put sacdfs into its own
folder, type the full path of the program, for example `/volume1/sacdfs/sacdfs`:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sacdfs -f -v /srv/images /mnt/sacd
```

*You should see* the number of image files, then `mounted`. `-vv` in place of `-v` logs every
read. Stop it with Ctrl+C. If you only unpacked the release archive, type `./sacdfs` in its
folder.

Started as a normal user, sacdfs also logs
`WARN ... seccomp deny-list not installed: Permission denied`. That is harmless: an extra
safety filter that needs root was not switched on, and the mount works without it.

In the container, set `SACDFS_VERBOSE=2` for the same detail, and `SMB_LOG_LEVEL=3` or
`NFS_LOG_LEVEL=DEBUG` for the two servers.

## The mount

- **`fusermount3: command not found`, or `failed to open /dev/fuse`.** Install the package
  `fuse3`. On a NAS without it, load FUSE as root: `modprobe fuse`.
- **`option allow_other only allowed if 'user_allow_other' is set`.** You used
  `--allow-other` as a normal user. Remove the `#` before `user_allow_other` in
  `/etc/fuse.conf`.
- **`Transport endpoint is not connected`.** sacdfs stopped without unmounting. Start sacdfs
  again with the same folders: it clears the dead mount itself. Or unmount by hand:
  `fusermount3 -u /mnt/sacd`.
- **`... is mounted there and its server has exited`.** The same: unmount with
  `fusermount3 -u /mnt/sacd` and start again.
- **`... is still mounted there after 10 s`.** Another sacdfs still runs on that folder. Find
  it with `pgrep -a sacdfs` and stop it, or choose another folder.
- **`... is the mount point` or `is inside the mount point`.** The folder of the images and
  the mount folder must be two different folders, and neither inside the other. The same
  holds for `--index-cache` and `--tags`.
- **A warning that the mount folder is not empty.** sacdfs mounts over it. The files in it
  are hidden while sacdfs runs, not deleted.
- **`Illegal instruction`.** You have the build for newer CPUs (`x86_64-v3`) on a CPU without
  AVX2. Use the plain `x86_64` download.
- **A disc is missing.** Only files whose name ends in `.iso` or `.ISO` are looked at. A
  file with another ending (`.img`, `.zip`) is never looked at and is not in the log:
  rename it. A `.iso` file that is not an SACD image, or a damaged one, is not shown, and
  the log names it: `not an SACD image: not listed`. An image that is still being copied
  appears within seconds after the copy ends. On an installed sacdfs, read the log named in
  the table above; for more detail add `-v` to its options and restart
  ([after the installer](install/README.md#after-the-installer)).
- **A track is missing.** The log says why, with the image and the track.
- **`--pcm-cutoff wide needs --pcm-rate 176400 or 352800`.** Choose one of these rates, or
  another cutoff.
- **Seeks are slow when the images are on a network share.** Keep the index cache
  (`--index-cache`) on a local disk. In the container, keep the `/cache` volume.
- **A tagger or a scan is slow on WAV files.** Each read of a WAV file is a conversion. Show
  DSF only (`--format dsf`) to programs that scan.

## The container does not start

Each of these is a line in the container's log.

- **`the container has no /dev/fuse`.** Add `--device /dev/fuse`. If the host has no
  `/dev/fuse` either, run `modprobe fuse` there as root.
- **`the container may not mount (it lacks CAP_SYS_ADMIN)`.** Add `--cap-add SYS_ADMIN`
  ([privileges](deployment.md#privileges)).
- **`sacdfs exited before mounting`, with a note about AppArmor.** Add
  `--security-opt apparmor=unconfined`.
- **`/images: Permission denied`.** On Fedora and RHEL, add `--security-opt label=disable`
  ([SELinux](deployment.md#selinux)).
- **`port 445 (SMB) is already in use here`, or `address already in use`.** The computer's
  own file sharing holds the port. Publish other ports: `-p 10445:445 -p 12049:2049`.
- **`SACDFS_SOURCE /images does not exist`.** The folder of your images is not given to the
  container. Add `-v /path/to/images:/images:ro`.
- **`SMB: neither SMB_USER nor SMB_GUEST=1 is set`, or `NFS: NFS_CLIENTS is not set`.** Say
  [who can reach the shares](deployment.md#who-can-reach-the-shares).
- **`sacdfs did not mount within 300 s`.** A very large library on a slow disk needs longer.
  Raise `SACDFS_MOUNT_TIMEOUT`, and the start period of the health check with it.
- **The systemd service logs `could not harden itself`.** A changed unit blocks a system
  call sacdfs needs. Use the unit as shipped ([systemd unit](deployment.md#systemd-unit)).

## Shares and clients

- **Windows refuses the share, or asks for a password again and again.** Windows 11 does not
  open shares without a login. Set `SMB_USER` and `SMB_PASSWORD`.
- **`Permission denied` when mounting SMB on Linux.** The share has a user. Mount with
  [a password file](deployment.md#a-password-for-smb).
- **`Connection refused`, or the mount command waits.** The container is not running, or it
  uses [other ports](deployment.md#on-other-ports).
- **NFS clients get `Permission denied` or I/O errors, and the log shows
  `vfs_open_by_handle ... Operation not permitted`.** The container lacks
  `DAC_READ_SEARCH`, or it runs without root.
- **`Stale file handle` over NFS.** The image of that file changed. Open the file again; if
  that fails, mount again.
- **A Mac lost the share after a restart of the container.** Connect again
  ([SMB and restarts](deployment.md#smb-and-restarts)).
- **A player on the same computer finds no files after sacdfs restarted.** The player's
  container bound the mount itself, or without `rslave`
  ([players on the same host](deployment.md#players-on-the-same-host-no-smb-hop)).
- **Characters in file names look wrong over SMB.** See
  [file names over SMB](deployment.md#file-names-over-smb).
- **`mount error(111): could not connect to ::1`, and the mount then works.** Harmless: the
  client tries IPv6 first.
- **A player lists every track twice, or its scan is slow.** See
  [players](clients.md#what-applies-to-every-music-server).

## Slow or stuttering playback

- **The first seconds of a track stutter on a small NAS.** See
  [starting playback on a slow CPU](deployment.md#starting-playback-on-a-slow-cpu).
- **Multichannel WAV stutters, DSF does not.** The CPU converts 6 channels too slowly. Play
  the DSF files, or lower the rate with `--pcm-rate 88200`.
- **Playback stops while a music server scans.** Show DSF only to servers that scan
  ([players](clients.md#what-applies-to-every-music-server)).
- **Clients get `Remote I/O error` or "out of memory" while a listing runs.** The container
  is at its memory limit. Raise it
  ([under a memory limit](deployment.md#under-a-memory-limit)).
- **Clients get I/O errors, and the log says `failing it with EIO after the 30 s request
  timeout`.** The disk or share with your images did not answer for 30 seconds. sacdfs
  stops that read, so that the player does not freeze, and goes on with the other images. Nothing needs a restart. If your disks need longer to wake, raise
  `--request-timeout` (`SACDFS_REQUEST_TIMEOUT`).

## Tracing reads

`-vv` logs one line for each thing a player does with a file:

| Line | Meaning |
|---|---|
| `open`, `close` | a player opened or closed a file. `close` gives the totals |
| `read` | one read: where in the file, how much, and how long it took. `hit` means the audio was already decoded; `miss` means sacdfs had to decode it |
| `ahead`, `start-ahead` | sacdfs decoded audio before the player asked for it |

Only these lines, without the rest of the debug log:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
RUST_LOG=info,sacdfs::trace=debug sacdfs -f /srv/images /mnt/sacd
```

A trace shows file names. It holds no audio.

## Report a bug

Open an [issue](https://github.com/dsd-toolbox/sacdfs/issues) with the log of a run with
`-vv` (or `SACDFS_VERBOSE=2`), the sacdfs version (`sacdfs --version`, or the image's
version), and what you did. What else helps is in
[CONTRIBUTING.md](../CONTRIBUTING.md#reporting-a-bug).

## Warnings in the log that are not faults

- **`WARN fuser [Not Implemented] statx(ino: ..., mask: StatxMask(TYPE | MODE | ... | BTIME))`**, once near the
  start of a mount: some program asked for a file's creation time (`stat -c %w`, a file manager, a backup or
  scan tool). The FUSE library behind sacdfs does not offer that newer request, so the kernel falls back to
  the older one, and the program gets everything except the creation time, which an image does not have
  anyway. Nothing is lost and nothing needs doing.
- **`seccomp deny-list not installed: Permission denied (os error 13) (needs CAP_SYS_ADMIN or no_new_privs)`**:
  when sacdfs runs as root (the container, the systemd unit, the NAS scripts) this is a warning, because the
  filter ([what it blocks](deployment.md#privileges)) is meant to be there: check that the container has the
  capabilities of its guide. When sacdfs runs as an ordinary user, for example `sacdfs ~/sacd ~/mnt`
  in a terminal, the line is only information (visible with `-v`) and the mount works the same: the filter
  cannot be installed there by design, because it would need `no_new_privs`, which would break the
  `fusermount3` helper that unmounts the mount.

## See also

- [User guide](user-guide.md)
- [The container](deployment.md)
- [Players](clients.md)
- [Options](options.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
