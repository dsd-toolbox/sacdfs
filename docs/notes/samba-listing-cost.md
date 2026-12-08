[sacdfs](../../README.md) › [Documentation](../README.md) › [Notes](README.md) › What a listing costs over SMB: the Samba study

# What a listing costs over SMB: the Samba study

Record of the request counts and timings behind the container's Samba settings (listing cost and directory leases), measured on sacdfs 0.4.1 to 0.6.3 with Samba 4.24.7. The settings and what to do are in [Deployment](../deployment.md#what-a-listing-costs-over-smb).

Samba serves the share from the FUSE mount, so every SMB request becomes one or more requests to
sacdfs. Up to 0.4.1 a listing cost about three of them per file or folder, most of them the same
question asked again (#205). Counted with the kernel's `fuse:fuse_request_send` tracepoint, on 95 images
(284 folders, 2,412 entries), the container's Samba 4.24.7, and the Linux kernel client (SMB 3.1.1,
Fedora 45, kernel 7.2) over loopback:

| Listing | 0.4.1 | 0.5.0 |
|---|---|---|
| `ls -lR`, first | 6,897 (2.86 per entry) | 1,765 (0.73) |
| `ls -lR`, again after 30 s | 6,469 (2.68) | 1,555 (0.64) |
| `find` | 2,515 (1.04) | 1,425 (0.59) |
| `smbclient`, `recurse ON; ls` | 3,330 (1.38) | 1,542 (0.64) |
| `stat -f` (free space), 200 times | 200 | 0 |

- **Access checks:** gone (2,713 per `ls -lR`). Samba changes directory for nearly every request, and each
  one was an `ACCESS` request. The kernel now checks the modes itself.
- **A name per file:** gone (2,412). Each entry's attributes come with the folder's listing, and a
  track's name is kept for a day instead of 2 s, so a listing repeated later doesn't ask again.
- **Free space:** the container's Samba asks sacdfs at most once a minute (`dfree cache time = 60`).
- **Time:** on an idle machine, a local `ls -lR` of the same mount (the kernel, no Samba; 7 alternating
  rounds, median) took 0.32 s instead of 0.40 s the first time, and 0.07 s instead of 0.12 s when repeated
  after 3 s. Times through Samba were taken on a loaded machine only, so none is given here.
- **The client's own requests don't change:** 3.5 SMB2 requests per entry for `ls -l` on the kernel client,
  on either version. What the client asks is up to the client.

**After 0.5.0 (#205).** What was left was per folder: an open and a release, two reads of the listing, a
`STATFS`, and a name lookup for a folder that is checked for changes. The reads and the `STATFS` are
gone, and the container no longer offers directory leases:

- **Listings come from the kernel's cache** until a folder changes: sacdfs checks a re-read folder (an
  area with art, a folder of the source) when it is opened, and lets the kernel keep its copy of the listing
  if it is the same. Up to 0.5.0 that was done for folders that are never re-read only, which since #95
  leaves out nearly every area.
- **No `STATFS` per folder:** the container's share sets `vfs_default:VFS_OPEN_HOW_RESOLVE_NO_XDEV = no`.
  Samba otherwise checks every folder it reopens for an automount point, and there are none in the share.
- **No directory leases:** the container sets `smb3 directory leases = no`. With leases, the Linux kernel
  client keeps a folder's listing for as long as it keeps using that folder, and Samba can't tell it that
  the folder changed: Samba breaks a directory lease only for a change made through Samba itself, and
  images and art change behind its back (why no setting fixes that: "Why leases can't be fresh" below,
  #325). A new image didn't show in the
  share's top folder while that folder was listed every few seconds, still not after 70 s, and showed after
  45 s without a listing. Without leases it showed 3 s after it was added, as it did through `smbclient`.
  The cost: about 2 % more SMB2 requests from the kernel client for a repeated `ls -lR` (9,024 against
  8,819) and 5 % for `find`, and the same requests to sacdfs. Windows pays more: see
  "Windows and `smb3 directory leases = no`" below.

Counted with fuser's request log (`RUST_LOG=fuser::request=debug`), on another tree than the table above:
93 images in 357 folders with their art (2,484 entries), through the container's Samba 4.24.7. The kernel client (Fedora 44, kernel 6.19,
SMB 3.1.1) ran in a VM on the same machine, over the VM's user-mode network. "Scan" is a script that does
what a library scan does: it walks the share and stats every entry, then reads each DSF and WAV file's
first 64 KiB and its tags (the ID3 chunk, or the last 64 KiB) and each picture in full ("first import"), or
only walks and stats ("rescan"):

| Requests to sacdfs | 0.5.0 | sacdfs now, 0.5.0's Samba settings | sacdfs and Samba settings now |
|---|---|---|---|
| `ls -lR`, first | 3,028 | 3,037 | 2,648 |
| `ls -lR`, again after 30 s | 2,776 (1.12 per entry) | 2,319 | 2,010 (0.81) |
| `find` | 2,335 | 1,859 | 1,587 |
| `smbclient`, `recurse ON; ls` (after the above) | 2,375 | 1,942 | 1,585 |
| Scan, first import | 19,585 | 18,980 | 18,747 |
| Scan, rescan | 2,345 | 1,857 | 1,582 |

The names, sizes and times every scan saw, and the bytes the import read, were the same on all three
(one hash over all of them). What's left per folder is the open and release (`OPENDIR`, `RELEASEDIR`) and
the name lookup of a folder that is checked for changes (2 s), and per art file in an area a `LOOKUP` and a
`GETATTR`, which are asked each time on purpose (#235).
For a scan, the cost is the files it reads: about 7 requests per file read (`OPEN`, `READ`s, `FLUSH`,
`RELEASE`), which no cache setting changes.

Time, on the same tree (an idle machine under a benchmark lock, the container on six cores and the VM on
four, 7 rounds alternating the versions, median in seconds; source images on a network share with a warm
cache):

| | 0.5.0 | now |
|---|---|---|
| `smbclient` listing, first | 0.153 | 0.151 |
| `smbclient` listing, repeated | 0.117 | 0.107 |
| Kernel client, `ls -lR` | 0.514 | 0.513 |
| Kernel client, rescan | 0.161 | 0.150 |

The kernel client's `ls -lR` is bound by its own 9,000 SMB2 requests, not by sacdfs. No case got slower.

**Windows and `smb3 directory leases = no` (#312).** The "same requests to sacdfs" above was measured with the
Linux kernel client. Windows keeps a folder open (under a directory lease) while it works in it; without the
lease it opens and closes the folder for each file it asks about, and each of those is an `OPENDIR` and a
`RELEASEDIR` to sacdfs. Checked on Windows 11 in a VM (SMB 3.1.1, virtio-net, not on the vendor's hardware),
Explorer's thumbnail call on every file of the 196-file test share, in a fresh container each time:

| Requests to sacdfs, 196 files | 0.4.1 | 0.5.0 | 0.6.0 | 0.6.0 with leases |
|---|---|---|---|---|
| Listing only | 327 | 108 | 107 to 108 | 107 |
| Thumbnail pass (`OPENDIR`) | 921 to 941 (19 to 20) | 508 to 514 (19) | 2,104 to 2,166 (801 to 818) | 496 to 497 (19) |

Listing is the same in all three. The thumbnail pass sends about four folder opens per file on 0.6.0 and none
extra with leases. The change to how sacdfs answers `opendir` (#205) isn't the cause: with leases on, 0.6.0
sends 19 `OPENDIR` for the pass, as 0.5.0 does. On a larger tree (5,040 files in 640 folders, no request
log, the container on six cores, the same pass) it took 121 to 126 s on 0.6.0, 80 to 86 s with leases and
81 to 82 s on 0.5.0 (a first round on a loaded machine, 224 s and 143 s on 0.6.0, is left out), with 58,820 requests on 0.6.0 against 17,560 with leases and 18,876 on 0.5.0 (one run each,
counted with the request log on). Nothing is wrong with the answers; the extra time is the folder opens and closes.

If new images are rare and you can live with them showing late, turn the leases back on for Windows:
`SMB_EXTRA_GLOBAL=smb3 directory leases = yes` (it comes after the container's own line, so it wins;
checked). The trade-off is not only the Linux kernel client's: with leases, **Windows doesn't show a new
image either** while it keeps the folder (measured below), and the Linux kernel client doesn't show a new
image or changed art in a folder it keeps using. A Linux kernel client can opt out on its own side: mount
with `nohandlecache` and it shows a new image at its next listing, leases or not. macOS was not measured.

**Why leases can't be fresh (#325).** The goal was leases on and a new image shown within seconds. Neither
sacdfs nor a Samba setting can do it:

- *Samba breaks a directory lease only for a change made through Samba* (a create, delete, rename or
  set-info over SMB). Its kernel change notification (`kernel change notify`, inotify) only answers the
  change-notify requests clients make; it never breaks a lease (Samba 4.24.7, `source3/smbd/notify.c`:
  `contend_dirleases` is called from `notify_fname`, which only Samba's own file operations call). This
  holds for any folder Samba shares, not only sacdfs.
- *A FUSE file system can't raise a kernel change notification* for an entry it adds: the kernel's FUSE
  notifications (`notify_inval_entry`, `notify_inval_inode` and the others) drop the kernel's caches and
  raise none (Linux 7.2, `fs/fuse/notify.c`). And sacdfs notices a new image when its folder is read,
  which a client serving the folder from its lease doesn't do.

So no FUSE invalidation in sacdfs was built. It would need Samba to break directory leases on kernel
change notification, and even then sacdfs couldn't raise one.

Measured on 0.6.0, the container's Samba 4.24.7, 8 images (196 files) in a fresh container each time. A
new album folder was added to the source, in the share's top folder and in an artist folder, while the
client listed both every second; the time is from the addition to the first listing that showed it. Linux:
the kernel client of Fedora 45 (kernel 7.2.15, SMB 3.1.1), with `smbclient` listing the top folder
alongside. Windows: Windows 11 in a VM (not on the vendor's hardware), `Get-ChildItem` on the mapped drive.

| New image shows after | Linux kernel client | `smbclient` | Windows 11 |
|---|---|---|---|
| 0.6.0 default (leases off) | 0.4 to 1.7 s | 0.4 to 1.7 s | 5.1 s |
| Leases on | not within 155 s | 1.5 s | not within 155 s |
| Leases on, `kernel change notify = yes` | not within 155 s | 1.5 s | not run |
| Leases on, client mounts with `nohandlecache` | 1.6 s | 1.6 s | n/a |
| Leases on, `kernel change notify = yes`, a plain folder (not sacdfs) | not within 155 s | 0.4 s | not run |

The last row is the control: the same Samba sharing an ordinary folder. There Samba did see the change (a
change-notify request on that folder reported the new folder at once, and none did on the sacdfs share),
and the Linux client still kept its old listing.
Listed only every 30 s instead, Windows with leases showed the new image at the second listing after it
was added, 58 s later (the Linux default and leases-on rows twice, the rest once).

The cost of leases off, from #312, re-counted for #325 in the same Windows VM (thumbnail pass over the
196 files, requests to sacdfs, two runs each): 2,082 and 2,103 with leases off, 495 and 481 with leases
on.

**Re-checked on main (2026-11-15).** The same Samba 4.24.7 (0.6.3 ships it too), on a larger tree: 40 images with
their art (1,640 files in 145 folders), the container on two cores. Linux: the kernel client of Fedora 44
(kernel 7.2.15) on the same host. Windows: Windows 11 Pro 25H2 in a VM on the same host (not on the
vendor's hardware). A new album folder was added to an artist folder; "every second" lists that folder
each second for up to 150 s, "once after 60 s" lists it once, 60 s after the addition, having left it alone:

| New image shows (main) | Linux kernel client, every second | Linux, once after 60 s | Windows 11, every second | Windows, once after 60 s |
|---|---|---|---|---|
| Leases off (default) | 2.0 s | yes | 8.1 s | yes |
| Leases on | not within 150 s | yes | not within 150 s | no |
| Leases on, a plain folder (not sacdfs), `kernel change notify = no` | not within 150 s | yes | not within 150 s | no |
| Leases on, a plain folder, `kernel change notify = yes` | not within 150 s | yes | not within 150 s | no |

So nothing changed since 0.6.0: with leases, a client that keeps using a folder keeps its old listing, for
an ordinary folder as much as for sacdfs. The Linux client drops an unused folder's lease after about 30 s
and then lists it afresh; Windows didn't.

What leases off costs now is much less than on 0.6.0: Windows no longer reopened the folder for each file
(whether that is the newer Windows build or the larger tree wasn't determined). Explorer's thumbnail call on all 1,640 files,
requests to sacdfs counted with the request log on:

| Windows 11, requests to sacdfs | 0.6.3, leases off | main, leases off | main, leases on |
|---|---|---|---|
| Listing (`Get-ChildItem -Recurse`, 1,784 entries) | 957 | 956 | 811 |
| Thumbnail pass | 4,889 | 4,984 | 4,414 |

Timed without the request log (under a benchmark lock, main, four pairs of runs: two on the tree before its
art was added, 1,488 files, and two on 1,640), the thumbnail pass took 25.8, 28.4, 26.7 and 27.0 s with leases
off and 25.4, 25.5, 26.9 and 26.9 s with leases on. Leases off
costs about 13 % more requests and 0 to 10 % in time, and leases on costs new images for as long as a
client keeps the folder. The container keeps leases off.

**If you run your own Samba** on a sacdfs mount instead of the container, put the container's settings in
`smb.conf`. In `[global]`:

```ini
ea support = no
store dos attributes = no
map archive = no
kernel change notify = no
dfree cache time = 60
smb3 directory leases = no
```

and in the share's own section (it applies to that share only, so no other share loses its automount
check):

```ini
vfs_default:VFS_OPEN_HOW_RESOLVE_NO_XDEV = no
```

Measured on the same tree with sacdfs 0.5.0-rc.1: without the first five, `ls -lR` costs 7,195 requests
(2.98 per entry) instead of 1,765, mostly two `LISTXATTR` per entry, and `stat -f` reaches sacdfs every
time. They were measured as a group, not one by one. Adding `vfs objects = streams_xattr` with them changed
nothing (1,743). The last two were measured in the container only (Samba 4.24.7), one by one, as above;
`vfs_default:VFS_OPEN_HOW_RESOLVE_NO_XDEV` is a Samba option meant for testing, and a Samba that no longer
knows it ignores it. Measured on Linux clients only: the macOS client that showed the highest counts in
#205, Windows, and Roon's and Plex's own scans have not been run with these changes; the scan above is a
script.

## See also

- [Deployment: what a listing costs over SMB](../deployment.md#what-a-listing-costs-over-smb)
- [Clients](../clients.md)
- [Performance measurements](performance-measurements.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
