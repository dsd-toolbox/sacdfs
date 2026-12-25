[sacdfs](../../README.md) › [Documentation](../README.md) › [Notes](README.md) › Deployment measurements

# Deployment measurements

Record of the memory, sizing, same-host and client-mount measurements behind the figures on the [deployment page](../deployment.md), kept for maintainers. Sizing figures are from 0.4.1 release candidates unless a section names another release; the conclusions are on the deployment page. Rig A is the E-cores of a mobile Intel Core i9 at about 2.7 GHz under load, rig B the E-cores of a 15 W Intel Core i5 in a NAS.

## Memory by workload (0.4.0 and 0.4.1-rc.1)

Peak resident memory by workload on the six synthetic bench discs (103 files per format, default
cache, a fresh mount, one run each, a 32-thread host), 0.4.0 against 0.4.1-rc.1 (#211):

| Workload | 0.4.0 | 0.4.1-rc.1 |
|---|---|---|
| Plex-like scan, WAV (first and last 128 KiB of each file) | 30 MiB | 32 MiB |
| Import replay, DSF | 47 MiB | 49 MiB |
| Import replay, WAV | 49 MiB | 49 MiB |
| Full read of the 14 stereo files of one DST disc as WAV (2.97 GiB), one reader | 64 MiB | 66 MiB |
| the same, 4 readers | 76 MiB | 85 MiB |
| Full read of the same files as DSF (1.98 GiB), 4 readers | 50 MiB | 54 MiB |

The longer read-ahead and grouped decoding after 0.4.1 (#210) add 6 to 10 MiB to whole-file reads:
on a real stereo DST disc of 14 files, DSF 45 → 55 MiB with one reader and 49 → 59 MiB with four,
WAV 66 → 72 and 76 → 84 MiB. The planning figure below still holds.

So on this small library a scan that only reads the ends of files stays under 50 MiB, but a scan that reads whole files,
which a media server does when it re-analyses or upgrades its library, does not: more readers at
once hold more frames, and WAV holds more than DSF. Real servers on a NAS showed more: 160 MB for
a Plex upgrade scan that read 18.25 GiB over 801 opened files, 85 MB for a Roon import after an
upgrade and 72 MB after 2.4 days of Roon running. These are for a small library: with the
default cache, one scanning server peaks near 100 MiB on a library of about 400 images, four
scanners at once add about 30 MiB (so about 130 MiB), and every image beyond about 400 adds about
53 KiB (see [Small NAS: sizing](../deployment.md#small-nas-sizing)). The rise from 0.4.0 here is 0 to 9 MiB
(single runs, within their noise), so it is not new in 0.4.1. On the 32-thread host of these
runs the process keeps 70 threads after a listing in both versions (the extra walker threads of
#175 are not among them); the count depends on the host: 23 to 27 on 2 to 4 CPUs
(0.4.1-rc.1, container limits). After 60 s without reads the cache and the decoders are given
back, and on these small libraries memory falls to 9 to 20 MiB.

## Memory under a limit

**What was measured, sacdfs mounted directly.** sacdfs under a memory limit, with its client in the
same limit, listing and stating every file while a paced reader played a 6-channel WAV. Synthetic
libraries of links to real discs, about 25 files per image; single runs on busy machines, so the
times only show scale. Peak is sacdfs's anonymous memory. The 0.4.0 and 0.4.1-rc.2 columns were
measured on another machine than the other two.

| Limit | Images | 0.4.0 | 0.4.1-rc.2 | 0.4.1-rc.3 | With the budget |
|---:|---:|---|---|---|---|
| 256 MiB | 1,600 | 128 MiB | 125 MiB | 110 MiB | 93 MiB |
| 256 MiB | 5,000 | killed after about 91,000 of 123,974 files | killed after about 90,000 | killed | 119 MiB |
| 256 MiB | 20,000 | killed after about 83,000 of 495,874 files | killed after about 80,000 | killed after about 84,000 | 171 MiB |
| 512 MiB | 5,000 | 310 MiB | 314 MiB | 316 MiB | 203 MiB |

The player had no late read in the runs with the budget, and nothing was refused. Starting again and
listing 5,000 images at 256 MiB with the seek index kept between runs worked 3 times out of 3, and
was killed 4 times out of 4 on 0.4.1-rc.2.

Over a library past its budget, a second pass reads TOCs again, so it takes longer: at 5,000 images
and 512 MiB, 3.0 s against 2.8 s on 0.4.1-rc.3. Those TOCs were in the page cache. On a slow disk with
nothing cached a second pass could take about as long as the first; that hasn't been measured. A
library that fits its budget isn't affected: at 1,600 images and 256 MiB, second passes took 0.2 s,
and 0.4 s on 0.4.1-rc.3.

**The container, 256 MiB, default settings.** With a client in user space over SMB and a paced
6-channel WAV reader over SMB, NFS on but not in use, on a busy machine:

| Images | Files listed | Errors | Peak of the whole limit | Time | Player's worst read |
|---:|---:|---:|---:|---:|---:|
| 5,000 | 123,974 | 0 | 146 MiB | about 3 min | 141 ms |
| 20,000 | 495,874 | 0 | 195 MiB | about 11 min | 56 ms |

With the same client, the 0.4.1-rc.3 image at 5,000 images was killed after about 61,000 files.

**Fast readers.** 16 or 64 unpaced readers of 6-channel WAVs during a listing, with the readers' own
memory outside the limit, sacdfs mounted directly at 256 MiB, 3 rounds each. Peak of the whole limit:

| Images | 16 readers | 64 readers |
|---:|---:|---:|
| 5,000 | 146 to 148 MiB | 159 to 162 MiB |
| 20,000 | 193 to 197 MiB | 193 to 197 MiB |

No errors and no kills. Reading a WAV on its request thread (0.4.1-rc.3) made no difference beyond the
spread here, measured at a cache of 16 MiB. The 20,000-image runs passed 75% once, and listings shrank. With the readers' own memory
inside the limit, which took about 150 MiB, new listings failed with `ENOMEM` for a while, and nothing
was killed.

**`--tags`.** With a text tags file for each of 382 discs and 5,000 images at 256 MiB, the tree, numbers,
sizes and times, and a file's bytes read after its image was dropped, were the same as with no bound. With
a 400 KiB cover in every disc's tags as well, listing worked with no errors, at a peak of 218 MiB, but took about 68 s
a pass against about 3 s without tags, on a busy machine: dropped images read their covers again and copy
them into each file's tag. Every file holds a copy of its cover, so an image of 25 files holds about 10 MiB
more, and few images stay listed. Under a limit with `--tags`, sacdfs keeps blocks from 128 KiB up
in mappings of their own, since the heap otherwise kept over 100 MiB of freed covers.

**After a kill.** With `--restart=always` and a client listing without a pause, killing sacdfs in a container at 256 MiB
with 5,000 images restarted it once. It served again about 2 s later, and stayed up through about 70 s more of the same
listing, with no restart loop. The kill was a `kill -9` for the test, not one for lack of memory: at 40 MiB, with the startup warning
saying it could be killed, 18 passes of a client listing the library (no reads) got no kill to test with.

**Lower limits.** With 5,000 images, listing worked at 128 and 96 MiB. At 64 MiB, of three runs one worked,
one stopped short with `ENOMEM` for its listings, and one was killed, as the startup warning says can
happen at that size. Pressure from something else in the limit also works as described: with
another process holding 205 MiB of a 256 MiB limit, new listings failed with `ENOMEM`, sacdfs and the
player carried on, and once that process ended every file listed again.

**Real SMB and NFS clients at once.** Linux kernel clients, SMB 3.1.1 and NFS 4.2 mounted on the container's host, each
listing and stating the whole library at the same time at 256 MiB, with a paced 6-channel WAV reader over NFS. The libraries
were links to 5 discs, about 37 files per image; single runs on a busy machine.

| Images | Files per client | Errors | Peak of the whole limit | sacdfs / NFS-Ganesha / Samba | Player's worst read |
|---:|---:|---:|---:|---|---:|
| 5,000 (2 passes) | 186,000 | 0 | 180 MiB | 122 / 51 / 13 MiB | 63 ms |
| 20,000 | 744,000 | 0 | 193 MiB | 135 / 51 / 13 MiB | 63 ms |

Nothing was killed, the player had no late read, and a file read the same on both clients after its image had been dropped,
through a new open and through an NFS handle kept open.

**What a client sees when a request is refused.** `ENOMEM` reaches a local client as is. Samba and NFS-Ganesha pass it on as a
server error, and the Linux clients report `Remote I/O error` (`EREMOTEIO`), at once and with no retry. With something else holding
the limit above 93%, a listing of an image not yet listed failed that way on both clients, as did a new open over SMB. A new open over NFS still
worked, as NFS-Ganesha kept the file open already. In the run where the servers stayed up, a read of a file open before the shortage went on working
on both clients, and every request worked again once the memory was back. Other clients weren't tested.

**Many fast readers on real clients: a known limit.** Unpaced readers of 6-channel WAVs, half over each kernel client, at
256 MiB, 90 s, 3 rounds. 4 readers peaked at 120 MiB and 8 at 166 MiB, with no errors. With 16, the kernel killed Samba's process for
the client in every round: Samba held over 100 MiB of reads, which sacdfs can't free. Readers got errors, and the container stayed
up. The 0.4.1-rc.3 image at the same 16 readers stopped within seconds, 2 runs of 2. For that many fast readers, raise the limit. Many fast
SMB readers in a user-space client, up to 16, didn't show this.

## Small NAS sizing: the rigs and the whole-file scan runs

**Playback.** Two rigs were measured, both on E-cores (Gracemont), and they differ by a constant
factor. Rig A is the E-cores of a mobile Intel Core i9 at about 2.7 GHz under load, with the
container on the same host and SMB over loopback (0.4.1-rc.1, and rc.3 for the scan cells below).
Rig B is the E-cores of a 15 W Intel Core i5 in a NAS, with a client on another host over wired SMB
(0.4.1-rc.2 and rc.3). Neither is an N100; the figures above were first described as N100-class,
which was wrong. Between rc.1 and rc.2 nothing changed on the read or decode path, and the headroom
on rig B is 0.77 to 0.78 times that of rig A in each of the four cells compared (2 and 4 cores, DSF and
WAV), so the difference is the CPU, not the release.

- **Late reads.** On 2 E-cores and 256 MiB, stereo and 6-channel DST, DSF and WAV, with one or two
  players and no other load, had no late reads with a 0.25 s buffer (rig A, rc.1). The second
  player of a pair re-read a position the first test had read, so for that case only the second
  player's reads are a first read.
- **Headroom** (one player reading as fast as it can, default cache, no other load; page cache does
  not change it, because a reader of that speed passes through far more data than the cache
  holds):

  | 6-channel | 2 cores, 256 MiB, rig A | 4 cores, 512 MiB, rig A | 4 cores, 512 MiB, rig B | 2 cores, 256 MiB, rig B |
  |---|---|---|---|---|
  | DSF | 11.8 times real time | 22.0 | 17.1 | 9.1 |
  | WAV | 9.7 | 18.3 | 14.1 | 7.5 |

  Rig A: rc.1, single runs. Rig B: rc.2, single runs.

**Whole-file scans, 0.4.1-rc.3 and earlier (#230).** On a fresh cache, whole-file WAV scans starved a 6-channel WAV player; the section after this one has the fix. "Scan" means
a client that reads whole files, such as a library import that copies or fingerprints them; a scan
that reads only the start, middle and end of each file does not (the player stayed within 0.2 s).
It happens on 2 cores and on 4 cores, with the default cache of 32 MiB
([#230](https://github.com/dsd-toolbox/sacdfs/issues/230)). Speed relative to real time is the figure to
read; "seconds behind" is capped by the 30 s test length. rc.3, a fresh container per condition, the
scanners never reading the player's track, one 30 s read of a position not read before, medians
and ranges of 3 rounds:

| 6-channel WAV player | Cache | 2 cores, 256 MiB, rig A | 4 cores, 512 MiB, rig A | 4 cores, 512 MiB, rig B |
|---|---|---|---|---|
| 1 whole-file scanner | 32 (default) | 0.47 times real time (range 0.46 to 0.48) | 1.00 (0.96 to 1.00), 3.4 s behind | 0.66 (0.65 to 0.93) |
| | 16 | 0.46 (0.46 to 0.52) | 0.99 (0.95 to 1.00), 2.8 s behind | 0.66 (0.65 to 0.66) |
| | 8 | 1.00 (1.00 to 1.00) | 1.00, 0.0 s behind | 1.00 |
| 4 whole-file scanners | 32 (default) | 0.28 (0.26 to 0.31) | 0.43 (0.39 to 0.45) | 0.38 (0.29 to 0.39) |
| | 16 | 0.36 (0.29 to 0.80) | 0.94 (0.77 to 1.00) | 0.58 (0.56 to 0.59) |
| | 8 | 0.97 (0.95 to 0.98), 1.3 s behind | 1.00, 0.1 s behind | 1.00, 0.1 s behind |

A stereo DSF player with 4 whole-file scanners on 4 cores stayed at 1.01 times real time and at
most 0.3 s behind at every cache size, on both rigs. Rig B's runs had a heavily loaded client
(load average 40 to 135 on the client host), so the default-cache cells there carry more spread;
the cache-8 cells at 1.00 do not depend on it. Out-of-memory kills: none. Rig B on 2 cores was not run on rc.3; on rc.2 at the default cache it
was 0.45 times real time with one scanner and 0.28 with four, and other caches were not tried.

On those versions, a smaller cache removed the starvation in these runs: `SACDFS_CACHE_MB=8` (`--cache-mb 8`) kept the
player at real time with 1 and with 4 scanners on 2 and on 4 cores, on both rigs. `16` is not
enough on rig B or on 2 cores. It costs speed for everyone else. Measured on rc.3 on rig A, 3 rounds each, fresh container, medians
(range within 2 for scans and 0.4 for headroom): with 4 cores, whole-file WAV scans run at 61 MB/s
at cache 32 and 16 and 23 MB/s at cache 8, and a 6-channel WAV reader reading as fast as it can
reaches 18.9 times real time at 32, 18.8 at 16 and 7.0 at 8. With 2 cores: scans 34, 33 and 14 MB/s;
headroom 9.9, 9.9 and 4.3 times real time. Cache 16 therefore costs nothing measurable, but
starvation is only partly cured by it (table above). On rc.1 the same figures were about 61 and 22
MB/s and 18 and 7 times real time.
The earlier version of
this section gave 0.31 s behind with one scanner and 11.2 s with four on 4 cores at the default
cache; both were taken with a player re-reading a position it had read before, and the 0.31 s was
wrong (see the table).

Not re-run on rc.3: the no-load headroom table above (rc.1 and rc.2 figures), rig B's cost of cache 8, and the 128 MiB and 96 MiB memory floors.

**Whole-file scans beside a player, fixed (#230).** sacdfs now lets the player go first. Measured on
another rig than A and B above, so compare within this table: 6-channel WAV player, whole-file WAV
scanners, a fresh container each time, a track the scanners never read; 3 runs each, medians, on E-cores
of a mobile Core i9, the images on a NAS's hard disks over NFS. Player speed relative to real time, and
the most it fell behind in 30 s:

| Scanners | Cores, memory | 0.4.1, cache 32 MiB | This version, cache 32 MiB | This version, cache 8 MiB |
|---|---|---|---|---|
| 1 | 2, 256 MiB | 0.52×, 14.3 s | 1.00×, 0.48 s | 1.00×, 0.07 s |
| 4 | 2, 256 MiB | 0.31×, 20.9 s | 1.00×, 0.29 s | 1.00×, 0.19 s |
| 1 | 4, 512 MiB | 1.00×, 0.13 s | 1.00×, 0.02 s | 1.00×, 0.00 s |
| 4 | 4, 512 MiB | 0.42×, 17.5 s | 1.00×, 0.45 s | 1.00×, 0.02 s |
| Scan alone, 2 / 4 cores | | 33.3 / 61.1 MB/s | 39.5 / 67.8 MB/s | 28.5 / 55.6 MB/s |
| Scan beside the player, 1 scanner, 2 / 4 cores | | 30.7 / 56.8 MB/s | 34.6 / 60.3 MB/s | 25.8 / 49.9 MB/s |

The 0.4.1 container passes `--cache-mb 32` unless `SACDFS_CACHE_MB` is set, so it used 32 MiB under
these limits. At 8 MiB the player holds real time too, but scans run 18 to 28 % slower than at 32 (on
0.4.1-rc.3 they ran at 15.2 and 23.9 MB/s).

**From 0.5.0 to 0.6.4 the default under a memory limit up to 512 MiB was 16 MiB**, and since then it
is 16 MiB only below 256 MiB ([design](../design.md#memory-a-budget-for-listings);
over SMB, 16 made copies 12 to 31 % slower and a player beside them stall longer). Locally it held the player as 32 does, and a
scan alone ran as fast, in about 16 MiB less. Measured on the same machine's P-cores (2 cores: one
physical core with its SMT sibling; 4 cores: two), client on other cores, same method, 3 runs each:

| Scanners | Cores, memory | Cache 16 MiB | Cache 32 MiB |
|---|---|---|---|
| 1 | 2, 256 MiB | 1.00×, 0.36 s | 1.00×, 0.23 s |
| 4 | 2, 256 MiB | 1.00×, 0.50 s | 1.00×, 0.93 s |
| 1 | 4, 512 MiB | 1.00×, 0.01 s | 1.00×, 0.01 s |
| 4 | 4, 512 MiB | 1.00×, 0.09 s | 1.00×, 0.27 s |
| Scan alone, 2 / 4 cores | | 44.5 / 81.4 MB/s | 44.7 / 81.2 MB/s |
| Peak anonymous memory of the container (sacdfs and Samba), scan alone, 2 / 4 cores | | 38 / 42 MiB | 54 / 58 MiB |

Beside a player, four scanners on 4 cores read 71.5 MB/s between them at 16 against 81.3 at 32; with
one scanner, 71.2 against 72.7. With four scanners on 2 cores, 2 of about 2,100 player reads were more
than 0.5 s late at 16, and 47 at 32; none more than 1 s.

Stereo DSF with four scanners held real time on every version and cache here. At 32 MiB, a reader
counts as a player only after 0.5 s: with four scanners on 2 cores the player fell up to 0.72 s behind
and up to 15 of about 700 reads were more than 0.5 s late, so a player with a buffer under 1 s may
still hear a gap; at 8 and 16 MiB almost none were (above). Memory at the floors is [#231](https://github.com/dsd-toolbox/sacdfs/issues/231).

**On a NAS's own CPU, client on another host (0.5.0).** The published 0.5.0 and 0.4.1 images as an app on a
NAS with a Core i5-1235U, pinned to 2 or 4 of its E-cores at 256 or 512 MiB and the default cache,
images on its hard disks, the client on another machine over the LAN, over SMB and NFSv4 (a user-space client). The NAS
also ran its usual apps (load average 2 to 7), so the figures are from a shared machine. Same
method as above, 3 to 7 runs per cell, medians (range); speed relative to real time and the most behind:

| 6-channel WAV player | 0.4.1 (cache 32) | 0.5.0 (cache 16) |
|---|---|---|
| Alone, 2 cores | 1.00×, 0.15 s | 1.00×, 0.14 s |
| 1 whole-file scanner, 2 cores, SMB | 0.39×, 18.4 s | **1.00×, 0.48 s** (at most 0.60 s) |
| 1 whole-file scanner, 2 cores, NFS | 0.36×, 19.2 s | 1.00×, 0.66 s |
| 4 whole-file scanners, 2 cores, SMB | 0.35×, 19.8 s | 1.00×, 0.75 s; 1 run of 7 0.88×, 3.6 s |
| 4 whole-file scanners, 2 cores, NFS | | 1.00×, 0.59 s (at most 1.00 s) |
| 1 whole-file scanner, 4 cores, SMB | 0.65×, 10.6 s | 1.00×, 0.28 s |
| 4 whole-file scanners, 4 cores, SMB | 0.35×, 19.5 s | 1.00×, 0.10 s |
| 4 whole-file scanners, 4 cores, NFS | 0.38×, 18.6 s | 1.00×, 0.23 s |
| Scan alone, 2 / 4 cores (MB/s) | 25.9 / 49.4 | 29.1 / 52.3 |
| 6-channel WAV read flat out, 2 / 4 cores | 7.5× / 14.3× | 8.2× / 14.4× |

In most 0.5.0 runs the player's worst moment was its first half second, before it counts as a
player. The one slow run, with four scanners on 2 cores, came while the NAS's other apps were busy.
That is a case beyond what a 1 s buffer is promised for. **Players that buffer ahead** (8, 32 or 64 MiB
read at once, then at real time) count as scanners until their pace settles and are not hurt by it: with
one scanner on 2 cores they never ran short (0.5.0: at most 0.61 s behind a playout started at their
first read; 0.4.1: 14.8 s with 8 MiB). A second, ordinary player beside a buffering player and a scanner
held real time on 0.5.0 (1.00×, 0.56 s) and fell to 0.34× on 0.4.1. Not tested: Roon, Plex or other
real players doing the same.

**Idle.** sacdfs used 0.007 % of a CPU and woke 1.5 times a second, and 5 minutes of `strace`
showed no image reads and no metadata calls, so sacdfs itself does not keep a disk awake. Not
tested: a connected client that polls listings, and `--tags`. The cache and decoder memory is
given back after 60 to 75 s of idle; the memory of the listing is not, beyond its budget under a
limit (39 MiB idle at 10 minutes on a 395-image library).

**Mount time.** On an emulated single disk (one request at a time, 15 ms per seek, 120 MB/s)
with nothing cached, mounting a library of 122,676 files took 194 s. That is a model, not a real
disk, but it is longer than the 60 s the container used to wait. The container now waits for
`SACDFS_MOUNT_TIMEOUT` seconds (default 300; [#232](https://github.com/dsd-toolbox/sacdfs/issues/232)).


## Same-host players: test records

### The workaround where propagation is not shared

  Run on ASUSTOR ADM 5.1.4 in a VM, with ADM's own BusyBox `mount`; there is no Docker in that VM, so
  each side was played by a plain mount namespace, not by a container: sacdfs (the 0.4.1 release
  binary, as root) in a namespace of its own, with the host directory bound at another path and made
  `rshared` there, as the container's `/srv` is; and a player in a second namespace made with
  `unshare -m --propagation slave`, with the host directory bound in it. Without the workaround,
  neither the host directory nor the player ever showed the mount (0 entries for 40 s). With it, the
  host directory showed the mount's two disc folders, and so did the player, from 2 s after sacdfs
  started; after sacdfs was stopped with SIGTERM and started again, the host directory went empty
  and then showed the tree again, the player read the tree throughout, and a DSF file read through
  the player had the same SHA-256 as through the host directory. Not run: Docker or Podman on such a
  host, and the workaround at boot.

### Compose start_interval and the TrueNAS test

Without `start_interval`, the player waits for sacdfs's first regular health check, up to 30 s (the
interval) after the mount: that follows from Docker's health check rules and was not timed. With Docker
Engine 25 or later and a Compose that accepts it, uncomment `start_interval`:
the check then runs every 2 s while sacdfs starts, so the player starts a few seconds after the mount.
It is commented out because an older Compose refuses the whole file: Compose 2.17.3 and 2.19.1 (from
the Docker 20.10 and 24.0 CLI images) stop with "services.sacdfs.healthcheck Additional property
start_interval is not allowed", and 2.29.1 (Docker 25.0 CLI image) accepts it; NAS systems often lag
behind Docker's releases. With the line commented out, `docker compose config` accepts the file on all
three, and so does the older `docker-compose` 1.27.4 and 1.29.2. This file, with `start_interval`, and a small test library
(8 images, 230 DSF files), was installed on TrueNAS SCALE
25.10.7 as one custom app (the API call behind "Install via YAML") with the 0.4.1 image: sacdfs
mounted, Navidrome was ready 4 s later, and its first scan found all 230 files. After the app was
stopped and started, its first scan found all 230 again. On TrueNAS, changing sacdfs's image in that app recreated both containers.

### Direct mount or SMB on the same NAS

**Direct mount or SMB on the same NAS: what it costs.** The direct mount imports faster, and the
NAS does far less work for it. Navidrome 0.64.2 imported a library and a reader read whole files, once
through the direct mount and once through sacdfs's own SMB share, mounted by the Linux kernel client
(`ro,guest,vers=3.1.1`, defaults otherwise) in a container on the same NAS. NAS: TrueNAS SCALE
25.10.7, 10 cores, hard-disk pool. Image: 0.4.1, `SACDFS_FLATTEN=1`, DSF and WAV. Medians of 3 rounds,
alternating direct and SMB, with the range in brackets.

| Library, 416 images (9,822 DSF and WAV files, 442 albums) | Direct mount | SMB |
|---|---|---|
| Full import (Navidrome scan of an empty database) | **45.1 s** (44.3 to 45.1) | 61.8 s (61.6 to 62.8) |
| Data sacdfs served for it | **5.4 MB** | 5,802 MB (5,415 to 5,802) |
| Read by sacdfs from the images for it | **5.6 MB** | 3,917 MB |
| CPU time: sacdfs / Samba / Navidrome | **3.2 / 0 / 83 s** | 223 / 27 / 95 s |
| First byte of a stereo DSF track (open and first 64 KiB; DSD and DST discs) | **1.6 ms** (0.7 to 2.0) | 25.7 ms (24.8 to 27.8) |
| Whole stereo DSF track | **85 MB/s** (80 to 91) | 54 MB/s (53 to 56) |
| First byte of a 6-channel WAV track | **0.5 ms** (0.3 to 0.5) | 12.1 ms (8.0 to 15.9) |
| Whole 6-channel WAV track | **126 MB/s** (121 to 128) | 102 MB/s (96 to 103) |
| sacdfs CPU time per GB read (the WAV's decoding dominates) | **84 s** | 103 s, and Samba 1.4 s |

| Test set, 18 images (460 files, 20 albums) | Direct mount | SMB |
|---|---|---|
| Full import | **2.29 s** (2.29 to 2.29) | 3.32 s (3.31 to 3.57) |
| Data sacdfs served for it / CPU time of sacdfs and Samba | **0.2 MB / 0.15 s** | 271 MB / 11.0 s and 1.3 s |
| First byte, stereo DSF from a plain DSD disc / 6-channel WAV from a DST disc | **1.3 / 0.8 ms** | 12.6 / 7.5 ms |
| Whole file, the same | **241 / 119 MB/s** | 200 / 98 MB/s |

- **Why SMB costs so much more on import.** A player reads only a file's header and tags to import
  it, a few hundred bytes. Through the direct mount sacdfs serves just that. The kernel SMB client
  reads ahead in large blocks, so for each file sacdfs reads and serves about 600 KB, and decodes it
  for the WAV and DST files: 1,000 times the data and 70 times sacdfs's CPU time for the import.
  Smaller SMB read sizes may lower that; not tested.
- **Playback.** Both routes read faster than any track plays: a stereo DSF track at 64 fs plays at
  about 0.7 MB/s, a 6-channel WAV (24-bit, 176.4 kHz, the default) at about 3.2 MB/s. Through the direct mount a
  file opens and starts 10 to 25 times sooner, which shows as a quicker start and seek in players.
- **How it was measured.** Every run used a new app: a new sacdfs container with an empty index
  cache, a new Navidrome with an empty database, and (SMB) a new kernel mount, so no page cache of
  sacdfs's files carried over. On the library, measurements began once sacdfs was idle after
  mounting (it works in the background for up to about 75 s after mounting a large library); on the
  test set, 10 s after. Each run read different tracks, never
  read before in the test. The NAS's ZFS cache was not dropped: a warm-up import before the rounds put
  the images' headers in it for every run alike, and the tracks read came from the disks. CPU time and
  bytes are from `/proc` of the sacdfs, smbd and Navidrome processes; the kernel SMB client's own CPU
  time is not counted. The NAS ran its other apps, idle (Roon and Plex read nothing during the runs). Load
  before each library run was 1.3 to 2.6, with 90 s between runs; the test set's runs ran back to
  back (load up to 5.6, mostly from the run before).
- **Not measured:** Plex, Roon and Jellyfin this way; playback through a player's own streaming (the
  reads here are file reads); 0.5.0's change to SMB listings (#205), which these 0.4.1 numbers
  predate. Over SMB from another machine the LAN adds its own round trip on top of the SMB figures.

## Client mounts: measurements

### rsize on an SMB mount

**Add `rsize=262144` to an SMB mount that a player scans or that copies files** (#266). The
kernel client's reads are then 256 KiB at most and its read-ahead 512 KiB (by default 4 and 8 MiB),
so it fetches far less audio around a tag reader's reads. On a
NAS, a header-and-tags scan then made sacdfs serve 262 KB per file instead of 1,835 KB and used
about a seventh of the CPU, copies of WAV files ran at 101 to 109 MB/s instead of 51 to 81, and a
player's reads were unchanged. `cache=none` cuts a scan further (99 KB per file), but then every
read waits a round trip. If every client is Linux, the share can do it for all of them instead:
`SMB_EXTRA_GLOBAL=smb2 max read = 262144` (same scan figures). Measured on 0.6.2 with a Linux 6.19 client
([performance](performance-measurements.md#client-settings-on-a-nas-062)), and again on 0.6.3 and main with a Linux
7.2 client, with the same result. An importer that reads 1 MiB at a time itself (beets) gains less from
`rsize=262144`: about half the bytes and CPU instead of a seventh. Windows needs no setting: its shell reads about 261 KB of each WAV file
for tags, and the share setting only made its copies a little slower, so the container leaves it off
([performance](performance-measurements.md#client-read-ahead-by-client-and-release-063-main)). macOS was not measured.

### macOS SMB beside copies

- **A player beside copies over SMB can wait for seconds; mount over NFS for that (#378).** The
  macOS SMB client reads ahead in growing windows (8, 16, 32 MiB and more) and keeps about 32
  reads of 1 MiB in flight on the one connection. When copies run beside a player, it sends the
  copies' reads first and the read the player waits for last, and sometimes asks again for data
  it had already read ahead. The server answers each read in the order it arrives, so the player
  waits behind everything already asked for. The wait grows as the server's or network's
  throughput falls. No Samba setting tried helped: fewer SMB credits made it worse. Measured on
  macOS 27.2 in a VM on Apple hardware, against the Samba and NFS-Ganesha of the 0.6.3 image
  sharing plain 1.3 GB WAV files without sacdfs (sacdfs's test discs are too short for this), with
  a reader at the 6-channel 176.4 kHz rate (64 KiB reads) beside four `cat` copies of other
  files, 3 to 5 runs per cell:

  | Server and client | Copies, wall | Reads over 100 ms per run | Worst read |
  |---|---|---|---|
  | SMB, full speed (about 230 MB/s) | 23 s | 3 to 9 | 0.67 to 0.88 s |
  | SMB, limited to 600 Mbit/s | 79 s | 7 to 12 | 2.3 to 2.9 s |
  | NFS 4.0, full speed | 23 s | 0 | 9 to 10 ms |
  | NFS 4.0, limited to 600 Mbit/s | 78 s | 0 | 31 to 55 ms |
  | Linux 7.2 SMB client on the server's host, limited to 600 Mbit/s | 78 s | 1 | 0.61 to 0.62 s |

  Use the NFS mount above for a player on a Mac that also copies from the share; copies take
  the same time over both. Over NFS and over SMB, all 914 WAV and DSF files of the test corpus
  read from sacdfs byte for byte as the server reads them. Not run: macOS 15, a physical Mac,
  Finder copies, player apps.

### MPD and Jellyfin scans, and slow NAS CPUs

Run the container with `SACDFS_FORMATS=dsf` (`--format dsf`) for a library that MPD scans. MPD
plays DSF natively, as DoP or native DSD depending on the output. MPD's first database scan
(and any rebuild with a cold cache) opens every file through FFmpeg, which probes about 5 MB
of each WAV file. Each WAV file must then be converted from the SACD image for those 5 MB,
although its tags and duration are in the first bytes. In a test of 93 tracks on 0.3.0-rc.1
the first scan took 5.6 s with `dsf,wav` and 0.55 s with `dsf`, about 10 times as long, and
sacdfs used 19 CPU-seconds against 1.6. Incremental updates are unaffected (0 opens). If some other client needs WAV files, run
a second container (or mount) with `dsf,wav` for it.

Jellyfin behaves the same way: in its first scan on 0.3.0-rc.1 sacdfs served 17.9 MiB for 93
DSF files and 648.5 MiB with `dsf,wav`, because its ffprobe reads about 7 MB of each WAV file
(sacdfs used 1 CPU-second against 24 to 26). Use `dsf` unless it needs WAV files. Jellyfin's
LUFS normalisation reads every file about twice (39.8 GiB for 22.0 GiB of DSF files in the
same test), and Plex's nightly deep analysis reads every file once (on 0.1.1): turn them off,
or use a 16 MiB `--cache-mb` as on a NAS ([clients](../clients.md#jellyfin)).

**On a slow NAS, use `dsf` (#505).** On a 32-bit Atom NAS, or any CPU that converts 6-channel
DST to WAV at about real time, every WAV file a scan probes costs seconds of the whole CPU, and the
scan competes with playback. Neither keeping decoded heads nor reading ahead less changes that:
the scanners read 5 to 9 MB of each WAV file, far more than the kept heads (0.6 MB), and a build
with no read-ahead at all used as much CPU (MPD 8.6 against 8.4 s, Jellyfin 15.8 against 13.5 s).
The cost is the audio the scanner asks for. Navidrome reads only about 0.2 MB of each WAV file and
needs no change. First scans of three real discs (47 WAV tracks, stereo and 5.1 DST), sacdfs on a
Ryzen AI Max+ 395 held to 0.12 of a CPU (6-channel WAV at 1.09 to 1.18 times real time, DSF at
1.53), servers in Fedora containers, medians of 2 rounds:

| Server | Format | CPU per disc, as Atom seconds | Scan of the 3 discs |
|---|---|---|---|
| MPD 0.24.19 | `dsf` | under 1 s | 1 s |
| | `wav` / `dsf,wav` | 23 / 25 s | 70 / 75 s |
| Jellyfin 12.4 | `dsf` | about 1 s | 38 s |
| | `wav` / `dsf,wav` | 38 / 39 s | 139 / 154 s |
| Navidrome 0.64.2 | any | about 1 s | 4 to 6 s |

"Atom seconds" is sacdfs's CPU time divided by its 0.12 CPU share. Rescans were not measured
here; the earlier tests above found MPD's incremental update reads nothing.

## SMB restarts: macOS (0.7.2 and 0.8.0)

What [#624](https://github.com/dsd-toolbox/sacdfs/issues/624) added, from macOS 27.2 and 15.7.7 in VMs on
Apple hardware with `mount_smbfs` against 0.8.0 and 0.7.2 (the drop is therefore not new in 0.8.0):

- **The remedy is the one above: mount the share again** (Finder: Go, Connect to Server; or `mount_smbfs`).
  Whether `mount_smbfs` options change the drop was not tested.
- **A read right after a restart can return no data once.** In one earlier run on the same setup the share
  stayed mounted, and the first read of one DSF file after the restart returned nothing and was correct
  3 s later. Why the client dropped the mount in one run and kept it in the other is not known: the likely
  difference is when the client notices the lost connection, which was not shown.
- **sacdfs can't prevent it:** the container's SMB service is gone for a few seconds during a restart.
- **Not explained:** the same macOS 27.2 mount also disappeared twice without any restart ("Socket is not
  connected": once after about 5 minutes of Spotlight activity on 0.8.0, once during a read on 0.7.2). It may be
  how the SMB server container or the macOS client handles an idle connection; a monitored re-run is needed
  to tell, and none has been done.

## Moved from the deployment page

Test records and investigation detail that stood on the [deployment page](../deployment.md) until it was cut to what an operator needs. The text is as it stood there; links are as seen from this folder. The page keeps each conclusion.

### The base image: package upgrade at build

- **The runtime stage upgrades the base's packages at build time** (`dnf upgrade`), as it
  installs Samba and the rest: the pin fixes the starting point, not the package versions, so an
  image gets Fedora 44's updates when it is built. A scan of the 0.6.3 image, built without the
  upgrade, found 39 known vulnerabilities with fixes in Fedora 44's updates (16 High, 23 Medium),
  none in Samba, NFS-Ganesha or fuse3. An image built with the upgrade had none (grype, database of
  2026-11-14). It is about 35 MB larger uncompressed, because the upgraded files are stored again on
  top of the pinned base layer.

### Privileges: the capability drop, the unmount helper and the deny-list in full

The sacdfs process, which parses the disc images, runs as root. `SYS_ADMIN` is needed only to mount,
and since 0.9.1 sacdfs **drops it once the mount exists and the unmount helper is armed** (below), in every
thread, with every other capability but `DAC_OVERRIDE` (or `DAC_READ_SEARCH`, only where `DAC_OVERRIDE` is not held: with both it would only add `open_by_handle_at`, which sacdfs never uses):
its permitted, effective and inheritable sets, its bounding set (an `execve` gets nothing back), and the
securebits `NOROOT` and `NOROOT_LOCKED` (a program run as uid 0 gains nothing), and `no_new_privs` (a setuid program gains nothing either; sacdfs runs none after the mount on this path). That includes
`CAP_SYS_PTRACE`, which a bare `sudo sacdfs` starts with: the daemon cannot `ptrace` its helper or write its
`/proc/PID/mem` (the helper is not dumpable). The log says `dropped CAP_SYS_ADMIN ... in N threads`; every
thread's sets can be read in `/proc/PID/task/*/status`. `DAC_OVERRIDE` is there to read images whatever
their owner and to write the index cache and the tags folder; the plan is to stop needing it by running the
process as a user of its own that owns those two folders, with the images readable by its group.
Running under Landlock is being investigated ([SECURITY.md](../../SECURITY.md#privileges-of-the-mount-process)).

sacdfs **keeps** `SYS_ADMIN` (and says why in the log, `keeping CAP_SYS_ADMIN: ...`) where there is no armed
unmount helper to unmount for it (a kernel before 4.11, a helper that could not start or arm), on ARM (built and tested on GitHub's arm64 runners, but
not yet run on ARM hardware of our own, as in the 0.9.0 notes),
and when `SACDFS_KEEP_SYS_ADMIN=1` is set (an escape hatch for this release only: if the drop breaks
something on your system, set it and tell us). With the capability gone, sacdfs cannot unmount by itself: a
stop goes through the helper. If the helper is gone (the daemon's own user can kill or stop it) the log says
so, in a line `the unmount helper ended without being asked to`, and then `cannot unmount ... from here`
at the stop: the mount is left for the container's trap, the service's `ExecStopPost` or `umount -l`.
A service manager's final kill takes sacdfs and its helper down together, which leaves a dead mount, as
it does for a crash without a helper. The entry point and the shipped unit add `SETPCAP` to sacdfs's
bounding set for this (the helper's bounding set is cut with it); without `SETPCAP` the sets are cut and
the log says the bounding set and securebits were not.

When sacdfs runs with `SYS_ADMIN`, it starts a small unmount helper before any thread exists: a
second process that keeps `SYS_ADMIN`, can unmount only the one mount point it was started for, and
runs under its own seccomp filter that allows eight system calls (`umount2` and `openat` among them,
with fixed flags). It checks by itself, once the mount exists, that the mount is FUSE (from the
mount table), and records the mount's identity (its unique mount ID on Linux 6.8 and later; on older
kernels the mount ID and device number, which the kernel reuses, so a replacement mount of the same
type can then not always be told apart: the log says which proof is in use). On a stop it detaches the mount
(`MNT_DETACH`) on the daemon's word, and refuses, with both identities logged, if the path is no longer
that mount. Nothing it does on a stop asks the daemon, so a daemon that is stuck or dead does not stop
it from unmounting. (One exception: an audit rule for system calls that was loaded after the mount was made, with a
daemon that is stuck: the unmount then waits until that daemon ends.) If the daemon dies, it detaches the mount, so a crash does not leave a
"Transport endpoint is not connected" mount. This is what lets sacdfs drop `SYS_ADMIN` itself (above). The helper's own bounding set
is cut to `SYS_ADMIN` only where `SETPCAP` is available (the log says when it is not). Before Linux 4.11
(no `statx`) the helper does not start, and sacdfs unmounts by itself as before.

Once the mount exists, sacdfs also installs a **seccomp deny-list** on all its threads (`src/deny_list.rs`):
the system calls that a compromised sacdfs would use to get out of a container or to widen its rights,
and that sacdfs itself never makes after it has mounted, fail with `EPERM`. They are `open_by_handle_at`
and `name_to_handle_at` (the "shocker" escape, which needs `DAC_READ_SEARCH`, a capability the NFS server
keeps), `mount` and the new mount API (`fsopen`, `fsconfig`, `fsmount`, `fspick`, `move_mount`,
`open_tree`, `mount_setattr`), `ptrace`, `bpf`, `keyctl`, `kexec_load`, `kexec_file_load`, `init_module`,
`finit_module`, `pivot_root`, `setns`, `unshare`, `process_vm_readv` and `process_vm_writev`, `perf_event_open`,
`userfaultfd`, `add_key` and `request_key`, `io_uring_setup`, `io_uring_enter` and `io_uring_register`, `chroot`, `swapon` and
`swapoff`, `reboot`, `delete_module` and (x86) `iopl` and `ioperm`; `clone` with a namespace flag (`CLONE_NEWUSER` and the
other `CLONE_NEW*`, also `EPERM`; a thread or a fork is not touched) and `clone3` (`ENOSYS`, so that the C library falls back to
`clone`, whose flags a filter can read), since both can make a user namespace without `unshare`; and `umount2`, but only after the capability drop above
(the helper then does every unmount, nothing else here can, and the log says so: `umount2 included`; it is
defence in depth there, since a process without `CAP_SYS_ADMIN` cannot unmount anyway). A process that
calls another system call ABI than its own (32-bit `int 0x80` on x86_64, the x32 ABI), which would walk
around the list, is killed. Everything else is allowed: it is a deny-list, so that the container
runtime's own profile underneath stays what limits the rest. The filter is inherited by the
processes sacdfs starts, which after the mount are none. (A program of another system call ABI than sacdfs's own would be killed
by it: the 32-bit build on a 64-bit kernel cannot start a 64-bit program. It starts none.) It needs `CAP_SYS_ADMIN` or `no_new_privs` (the capability drop sets it); where the install fails,
sacdfs logs a warning and goes on without it. A filter that
cannot be taken off stays for the life of the process, and the container runtime's seccomp profile
and this one both apply. Tested on
x86_64, 32-bit x86 (musl) and aarch64 (`tests/deny_list.rs`; the cases are listed in its header). On aarch64 the
test passed on ARM hardware of our own as an ordinary user; a mount made by root has not yet been run there with the filter.

At its start, the entry point also drops from itself every capability that none of these
need, so a container started with the runtime's default set (an older Compose file, for
example) holds no more than these either. With `NFS=0` nothing keeps `DAC_READ_SEARCH`, and with
`SMB=0` nothing keeps `SETUID`, `SETGID` or `NET_BIND_SERVICE`. Without `SETPCAP` the
container still runs, each program with the container's whole set, and the log says so in a
warning.

How the set was found: the share tests ran with each of the seven left out in turn, and every
one is needed by the case named above (without `SETUID` or `SETGID` smbd refuses every
connection or doesn't start; without `DAC_OVERRIDE`, `SMB_USER` fails; without
`NET_BIND_SERVICE`, smbd can't bind port 445 on the host network). NFS-Ganesha and smbd were
also checked to refuse writes (creating a file and a folder over NFS, a file over SMB) with
their reduced sets.

**Where this was checked** (0.6.4): the CI share test on GitHub's Ubuntu runners (Docker and
rootful Podman, AppArmor; x86_64 and arm64), and Fedora 44 in a VM with SELinux enforcing (Docker 29
and rootful Podman 6, `docker compose` and `podman-compose`, rootless Podman for SMB): SMB as guest
and as a user, NFS, every DSF and WAV file of the corpus against its manifest, writes refused, a
restart and a stop with files held open, the health check, and the Compose file brought up and
stopped eight times.

### Same-host players: restarts, and what players did

**When sacdfs restarts.** What a player bound with `ro,rslave` saw, on TrueNAS SCALE 25.10.7
(Docker, the 0.4.1 image, and 0.4.0 for the downgrade) and on Fedora 45 (rootful Podman 6.1, this
release's entry point):

| What happened to sacdfs | What the player saw | Without the tree | Player restart |
|---|---|---|---|
| Restart, recreate, or a new image (`podman restart`; TrueNAS redeploy, image change 0.4.1 to 0.4.0 and back) | an empty `sacd` folder, then the tree | 0.3 s (Podman); 2.2 to 2.5 s (TrueNAS) | not needed |
| Stopped, then started (TrueNAS app stop and start) | an empty folder while stopped | while stopped (7 s) | not needed |
| Killed (`SIGKILL` to sacdfs; the restart policy started the container again) | `Transport endpoint is not connected`, then the tree; sacdfs detached the dead mount at start | 0.4 to 2 s (Podman, 3 rounds); 2.7 s (TrueNAS) | not needed |
| Restart while a file is open (a stream playing) | the open file reads on until the runtime's stop timeout (10 s) kills sacdfs, then fails with an I/O error; the folder is empty meanwhile | 10.3 s (Podman); 12.2 s (TrueNAS) | not needed, but the track stops and must be started again |

So the tree comes back by itself every time, but an open file doesn't survive a restart: over the
direct mount, an update while something plays cuts that track, where the
[Linux SMB and NFS clients](../deployment.md#smb-and-restarts) read on. A Navidrome stream (raw DSF) was cut that way,
and a stream started after the restart was byte-identical to one from before. If the container is
removed by a kill and not started again, a dead mount stays in the host directory until sacdfs
starts there again, or `umount -l` removes it.

**What players did while sacdfs was away:**

- **Navidrome 0.64.2** (TrueNAS): a scan while the folder was empty removed every track and album
  from its lists. The next scan with sacdfs back brought all 230 back with the same ids, and a star
  and a play count set before were kept. A scan while the mount was dead failed (`transport endpoint is
  not connected`) and left the library as it was. Keep periodic scans off, or rare, and start
  Navidrome after sacdfs.
- **Jellyfin 12.4** (rootful Podman, as uid 1000): a library scan while the folder was empty kept
  all 93 tracks and 7 albums, and so did scans after a restart. Jellyfin refuses to add a library
  folder that doesn't exist (`400 Bad Request`); started before sacdfs's first start, it needs `sacd`
  made in the host directory first. Started first with an empty `sacd`, it found all 93 tracks once
  sacdfs ran and the library was scanned again.

### macOS over SMB: accented names

- **Accented names over SMB:** the share serves names precomposed (NFC), and macOS lists them
  decomposed (NFD). Opening a name by the listed spelling always works. Opening it by its
  precomposed spelling (a player's database, a playlist, a typed path) fails for a name with
  accents while the macOS client has that folder's listing cached, and works otherwise. The
  server is not asked, so no sacdfs or Samba setting changes it. In `~/Library/Preferences/nsmb.conf`,
  `[default]` with `dir_cache_off=yes` turned the client's folder cache off, and every name
  then opened by both spellings (357 of 357, on macOS 27.2 in a VM on Apple hardware, not on a physical Mac or
  other macOS versions). Walking 13,547 entries took the same time (17 s); a second walk is no
  longer served from the cache (5 s with it). Not run: Finder, NFS, other macOS releases.

### Scans by MPD, Jellyfin and Plex (0.3.0-rc.1, 0.1.1)

Run the container with `SACDFS_FORMATS=dsf` (`--format dsf`) for a library that MPD scans. MPD
plays DSF natively, as DoP or native DSD depending on the output. MPD's first database scan
(and any rebuild with a cold cache) opens every file through FFmpeg, which probes about 5 MB
of each WAV file. Each WAV file must then be converted from the SACD image for those 5 MB,
although its tags and duration are in the first bytes. In a test of 93 tracks on 0.3.0-rc.1
the first scan took 5.6 s with `dsf,wav` and 0.55 s with `dsf`, about 10 times as long, and
sacdfs used 19 CPU-seconds against 1.6. Incremental updates are unaffected (0 opens). If some other client needs WAV files, run
a second container (or mount) with `dsf,wav` for it.

Jellyfin behaves the same way: in its first scan on 0.3.0-rc.1 sacdfs served 17.9 MiB for 93
DSF files and 648.5 MiB with `dsf,wav`, because its ffprobe reads about 7 MB of each WAV file
(sacdfs used 1 CPU-second against 24 to 26). Use `dsf` unless it needs WAV files. Jellyfin's
LUFS normalisation reads every file about twice (39.8 GiB for 22.0 GiB of DSF files in the
same test), and Plex's nightly deep analysis reads every file once (on 0.1.1): turn them off,
or use a 16 MiB `--cache-mb` as on a NAS ([clients](../clients.md#jellyfin)).

### Read-only and free space: what clients are told

The share can't be written. What clients are told about it, measured on the Linux kernel
client and gvfs 1.62 with `smbclient` and Samba 4.24:

| What | Over SMB | Over NFS |
|---|---|---|
| A file or folder | the read-only attribute (`R`), from its mode: `-r-xr-xr-x` on the kernel client, `access::can-write` FALSE for files in gvfs | no write bits, `-r--r--r--` |
| The volume | `FILE_READ_ONLY_VOLUME`, because the FUSE mount is read-only | read-only export |
| Size, used, free | size and used are the total of the image files found at mount, rounded to a block size; 0 free | the same |

Limits of the clients, which the server can't change:

- gvfs's `filesystem::readonly` stays FALSE: libsmbclient never sets the flag it comes from. gvfs reports
  `access::can-write` for regular files only, so a file manager may still offer to paste into a folder;
  the write is refused.
- `df -i` over SMB shows 0 inodes: the kernel client reports 0 for SMB, with any server.
- `df` shows 100 % used, as for an ISO or any read-only medium: there is no space to write to.

A file copied from the kernel client with plain `cp` keeps the missing write bit (`chmod u+w` it to
edit the copy). **Untested** on Windows and macOS, including how each shows the attribute and whether
copies keep it, and with Roon and Plex, whichever platform they run on. To go back to no
attribute: `SMB_EXTRA_GLOBAL=map readonly = no`.

### Listings over SMB: what changed in 0.5.0, and your own Samba

Samba serves the share from the FUSE mount, so every SMB request becomes one or more requests to
sacdfs. Up to 0.4.1 a listing cost about three of them per file or folder, most of them the same
question asked again. Counted with the kernel's `fuse:fuse_request_send` tracepoint on 95 images (284
folders, 2,412 entries), `ls -lR` took 6,897 requests to sacdfs on 0.4.1 (2.86 per entry) and 1,765 on
0.5.0 (0.73 per entry). Since 0.5.0:

- **Access checks and a name per file:** gone. The kernel checks the modes itself, each entry's
  attributes come with the folder's listing, and a track's name is kept for a day instead of 2 s.
- **Free space:** the container's Samba asks sacdfs at most once a minute (`dfree cache time = 60`).
- **Listings come from the kernel's cache** until a folder changes: sacdfs checks a re-read folder when
  it is opened, and lets the kernel keep its copy of the listing if it is the same.
- **No `STATFS` per folder:** the container's share sets `vfs_default:VFS_OPEN_HOW_RESOLVE_NO_XDEV = no`,
  because Samba otherwise checks every folder it reopens for an automount point, and there are none.
- **No directory leases:** the container sets `smb3 directory leases = no`. With leases, the Linux
  kernel client and Windows keep a folder's listing for as long as they keep using that folder, and Samba
  can't tell them it changed, because it breaks a directory lease only for a change made through Samba
  itself, and images and art change behind its back. A new image showed 3 s after it was added without
  leases (Linux 0.4 to 1.7 s, Windows 5 to 8 s), and not within 150 s with them, for a client that
  listed the folder every second. No sacdfs or Samba setting can fix that: a FUSE file system can't raise
  a kernel change notification, and Samba's `kernel change notify` never breaks a lease.
- **What leases off costs:** the same requests to sacdfs for the Linux kernel client (about 2 % more SMB2
  requests for a repeated `ls -lR`). Windows opens and closes a folder for each file it asks about:
  Explorer's thumbnail pass over 1,640 files took about 13 % more requests and 0 to 10 % more time (on
  0.6.0, with a smaller tree, it took four times the requests). The container keeps leases off.

Measured with sacdfs 0.5.0-rc.1: without the first five, `ls -lR` costs 7,195 requests (2.98 per entry)
instead of 1,765, mostly two `LISTXATTR` per entry, and `stat -f` reaches sacdfs every time. They were
measured as a group, not one by one. Adding `vfs objects = streams_xattr` with them changed nothing (1,743). The last two were measured in the container only (Samba 4.24.7), one by one, as above;
`vfs_default:VFS_OPEN_HOW_RESOLVE_NO_XDEV` is a Samba option meant for testing, and a Samba that no longer
knows it ignores it. Measured on Linux clients only: the macOS client that showed the highest counts,
Windows, and Roon's and Plex's own scans have not been run with these changes; the scan above is a
script.

### SMB and restarts: what was tried on the server

What clients did when the container restarted (about 8 s):

| Client | What happened | Run on |
|---|---|---|
| Linux kernel client, SMB 3.1.1 | an open file reads on, `stat` and `ls` work, without a remount | 0.4.1-rc.1, by `restart` and by recreating the container |
| Linux gvfs 1.62 | the next listing works, without a remount | same |
| Windows 11 build 26200 | a handle open during the restart fails; the mapped drive then works, with sizes and times unchanged | 0.4.1-rc.1, by restart |
| Plex on a kernel CIFS mount | recovered by itself | 0.1.1, a restart mid-test ([clients](../clients.md#plex)) |
| macOS, `mount_smbfs`, in VMs on Apple hardware | **the mount drops and doesn't come back**, with no hang. Mounting it again works | macOS 15.7 and 27.2 on 0.4.0 to 0.4.1-rc.1, again on 0.7.2 and 0.8.0, restart of about 8 s |

**After an upgrade (a new image, or a restart), a macOS client has to mount the share again** (Finder:
Go, Connect to Server; or `mount_smbfs`). That is the documented answer, not a bug that a setting is known
to fix: the cause is in the macOS client's own reconnect, and no server setting tried here changes it.
Whether `mount_smbfs` options change the drop was not tested. A read right after a restart can return no
data once, and was correct 3 s later. sacdfs can't prevent it: the container's SMB service is gone for a
few seconds during a restart. The same mount also disappeared twice without any restart ("Socket is not
connected"), which is not explained ([record](deployment-measurements.md#smb-restarts-macos-072-and-080)).
What's known about the shipped Samba configuration:

- **Durable handles can't survive a restart, under any setting here.** Samba grants them (they're on by
  default), and a raw SMB2 client reconnected one after dropping its connection. After a restart it gets
  "not found", because Samba empties its table of open files when it starts afresh, even with the file
  kept on disk. The server's log then shows `smb2srv_open_recreate_fn: ... NT_STATUS_NOT_FOUND`: this is
  expected. `durable handles = no` and `kernel oplocks = yes` only stop them being granted, and
  `posix locking = no` changes nothing. The Linux kernel client recovered the same way with
  `durable handles = no` or `smb2 leases = no`.
- **The server's identity can change.** Samba's SMB server GUID is made from its NetBIOS name, which is
  the container's host name by default. It stays the same on a restart and changes when the
  container is recreated (which is what an image upgrade does: a new container with a new random
  host name). Linux clients don't mind either way. To keep it the same, give the container a fixed
  host name (`--hostname sacdfs` for `docker run` and `podman run`; `hostname: sacdfs` in a Compose
  file, left commented in the shipped files) or set `SMB_EXTRA_GLOBAL=netbios name = sacdfs`. Checked
  on `main` (the 0.6.0 line) with rootless Podman (a raw SMB2 NEGOTIATE reads the GUID): the
  GUID was the container's random id before, and stayed `sacdfs` across a recreate with either
  setting. The GNOME gvfs client (`gio list smb://...`) listed the share again after a recreate and
  after a restart with either setting. The Linux kernel client with these two settings was not run
  again for this change (it needs root). Don't give two containers on one network the same name.
- **Why it isn't the default.** The fixed name is only known to help clients that compare the GUID,
  and no client here does: macOS keeps dropping the mount on a restart, where the GUID doesn't
  change anyway. A shipped default that no result supports would also give two sacdfs containers the
  same identity.

None of these settings has been run on macOS, so none is recommended for it.

### NFS and restarts: why handles went stale before, and where it was tested

Tested on the Linux kernel client with NFS 4.0, 4.1 and 4.2 under rootful Podman 6.1, and 4.2 under
Docker 29, for `restart`, for stop and start, and for removing and recreating the container (Podman) with
the same image volume. The same runs in CI on every pull request ([container tests](../development.md#container-tests-in-ci)).

*Why it depended on the runtime before:* each handle from NFS-Ganesha holds its own id for
the backing filesystem. A FUSE mount has none, so Ganesha took the mount's device number, which is
the lowest number free when the mount is made. Under Podman the number changed on most restarts here
(157 to 159, say), and every handle went stale. Under Docker it stayed the same, which was luck:
when the test took the number away on purpose, Docker's clients went stale as well. `Filesystem_Id` doesn't help: it's only what clients see as the filesystem id.

### The systemd unit: where it was checked

**Where it was checked.** Release 0.6.3's binary ran on the corpus under the old unit and the new one, on:

| System | systemd |
|---|---|
| Fedora 44 | 259 |
| RHEL 10.1 | 257 |
| TerraMaster TOS 7.0 | 249 |
| Debian 12 with UGREEN's kernel | 252 |
| ReadyNAS OS 6.10 | 230 |

Each was in a VM, not on the vendor's hardware. On each system, these passed under both units:

- the unit started;
- the mount was visible on the host;
- another user outside the service read it: on Fedora and RHEL from another systemd service, on the NAS systems from a shell;
- every file was byte-identical: 457 tracks against the corpus manifest on Fedora and RHEL, and all 914 files against a reference on the NAS systems;
- a restart worked;
- a stop removed the mount;
- the index cache was written;
- after sacdfs was killed (`SIGKILL`), systemd restarted it and the dead mount was cleared.

Also checked:

- **Process limits**, read from `/proc`: sacdfs's bounding set held only those two capabilities on every system, while the helper lines kept the full set.
- **MusicBrainz:** a `sacdfs tags fetch` lookup under the same options reached MusicBrainz (DNS and HTTPS), on RHEL 10.

The CI job that installs with the unit (`installer`, `host-systemd`) and `systemd-analyze verify` (`ci`) run on every pull request.

## See also

- [Deployment: memory](../deployment.md#memory)
- [Deployment: small NAS sizing](../deployment.md#small-nas-sizing)
- [Performance measurements](performance-measurements.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
