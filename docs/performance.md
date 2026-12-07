[sacdfs](../README.md) › [Documentation](README.md) › Performance

# Performance

What speed to expect from sacdfs on which kind of machine, the targets it is held to, the settings that matter, and how to measure your own. The figures behind this page, by release, are in [the measurement record](notes/performance-measurements.md).

## What to expect

Nothing is decoded until a file's audio is read, so mounting and listing cost almost nothing, and what you feel is the first read of a track and how fast a track can be read after that. Plain DSD needs no decoding; DST needs decoding, and WAV adds a conversion on top. The figures come from measurements of 0.1.0 and later releases on the machines named (the record says which release each is from); they are a guide to the class of machine, not a promise.

| Machine | What it did |
|---|---|
| A 16-core desktop (Zen 5) with the images on NVMe | A cold seek in a DSF file takes about 1.5 to 2 ms (plain DSD, DST stereo), in a WAV file about 3 ms. Whole-area reads ran at about 490 MB/s of DSF for DST stereo and 2.1 GB/s for plain DSD. |
| The same machine, sacdfs in a container, a client over SMB on an emulated gigabit LAN | A cold seek takes 5 to 6 ms: sacdfs's own few milliseconds plus one round trip. |
| A NAS with hard disks, sacdfs in a container on it | 15 to 22 ms for a cold seek over NFS and SMB when the NAS has that part of the image cached, 31 to 61 ms (worst 92 ms) when it must read it from its disks. |
| A Linux client reading images from a share on a NAS with hard disks | A cold seek takes about 22 ms for plain DSD and 37 ms for DST over NFS the first time, and about 2 ms once the seek index knows that part of the disc. Once a player plays, its reads are fast; what the disks slow down is starting playback. |
| Two cores of an AMD Ryzen AI Max+ 395, one decoding thread, WAV at 176.4 kHz, default `precise` filter (0.9.0; indicative, on a busy desktop) | Plain DSD stereo converts at about 214 times real time, DST stereo at about 54, 5.1 DST at about 18. |
| A 2-core 32-bit Atom NAS, or a limit of about half a core | 6-channel DST decodes at only about 2 times real time (DSF) and 1.05 to 1.4 times (WAV); starting a track can stutter for a few seconds, and 6-channel WAV can only be served at the CPU's own speed. See [Starting playback on a slow CPU](deployment.md#starting-playback-on-a-slow-cpu). |

Memory stays bounded by `--cache-mb` plus a fixed amount: about 13 MiB, a little more for each image listed and each frame decoded at once. With the default cache of 32 MiB a scan that reads only the ends of files stays under 50 MiB on a small library. The sizing rule for a NAS is in [Small NAS: sizing](deployment.md#small-nas-sizing).

## The targets

These are the targets sacdfs is measured against ([#6](https://github.com/dsd-toolbox/sacdfs/issues/6)). They were met in the first measured round (0.1.0), except where noted.

| What | Target | Result |
|---|---|---|
| Straight read of an area's DSF files, against scarletbook's own decoder at the same thread count | within 1.5x | 1.36x (DST stereo), 1.37x (plain DSD), 1.50x (DST 6 channels) |
| Straight read of an area's WAV files, against its DSF files | within 1.5x | 1.07x to 1.23x |
| Cold seek from a local disk, DSF or WAV | under 20 ms | 1.5 to 2.7 ms |
| Cold seek with sacdfs on the NAS, over SMB | under 25 ms | 4.8 to 6.1 ms (worst 6.6) on an emulated gigabit LAN; not met from a NAS's hard disks (31 to 61 ms) |
| Cold seek with the images on a share (client-side) | under 50 ms over NFS, 80 ms over SMB | NFS: 22 ms plain DSD, 37 ms DST on average, the worst DST seek over; SMB: 4 to 6 ms on an SSD |
| DSD-to-PCM conversion, stereo, 176.4 kHz, one core | at least 100 times real time | met at every rate and filter (298 times with the 40 kHz filter on 0.5.3) |
| `ls -l`, `stat`, reading tags | no decoding or conversion | met for WAV; a DSF file's header read decodes the track's first frames |
| Memory | bounded by `--cache-mb` | met |
| Four players and a tagger walking the library | no read over 50 ms | met locally (worst 36 ms); over NFS from hard disks met while playing, not while starting |

## Settings that matter

- **`--cache-mb`** (default 32, 16 under a memory limit below 256 MiB). 32 MiB is the smallest size within 5 % of 256 MiB on every workload; below it WAV straight reads slow down several times. A larger cache (64 or 128) helps a slow CPU decode ahead a full 8 s of a 6-channel track.
- **`--threads`** sets how many frames decode at once: on a NAS that also serves other things fewer threads keep decoding from crowding them out; on a 2-core Atom with Hyper-Threading, 4 is right.
- **`--pcm-filter fast`** on a CPU that cannot keep a stream at real time with the default `precise` filter (about 1.8 times the converter's CPU time). On DST discs `precise` costs 11 to 13 % of the throughput; on plain DSD it reads at 0.61 times the speed of `fast`. See [PCM quality](pcm-quality.md#precise-and-fast).
- **`--pcm-rate 88200`** cut the time to read a 6-channel WAV by about 12 % on a slow CPU; **`--format dsf`** avoids the conversion altogether, and is the setting for a library that MPD or Jellyfin scans on a slow NAS ([Players that scan the library](deployment.md#players-that-scan-the-library-mpd-moode-volumio-jellyfin-plex)).
- **`--start-burst`** and **`--start-burst-secs`** control how much of a track sacdfs decodes ahead when playback starts ([options](options.md)).
- **The index cache** (`--index-cache`, on by default) keeps the seek index between mounts: a seek it knows reads the image once instead of 3 to 5 times, which matters most over a network share. Leave it on.
- **The build.** The x86-64-v3 release archive, for CPUs with AVX2 (most Intel and AMD CPUs since about 2015), reads DST areas 10 to 18 % faster than the generic one ([binary install](install/binary.md)).
- **Where sacdfs runs.** On the NAS that holds the images, sacdfs's own reads of the image do not cross the network, so a seek costs one round trip instead of several. See [Deploying sacdfs on a NAS](deployment.md).

## Measuring your own

The commands below build from a source checkout. `IMAGE` is an SACD disc image; the first compares a straight read of an area with scarletbook's own decoder, the second times a straight read through the mount, the third counts calls, bytes and time per seek without FUSE.

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
# straight read of an area, against scarletbook's own decoder
bench decode IMAGE --area 2ch --threads 0 --sink raw /dev/shm/out
sacdfs -f --index-cache off IMAGE /mnt/x &
time cat /mnt/x/*/Stereo/*.dsf > /dev/null      # or *.wav
fusermount3 -u /mnt/x
# calls, bytes and time per seek without FUSE, cold and with a warm seek index
cargo run --release --example seek_latency -- --seeks 200 --cache /tmp/idx IMAGE...
# the converter alone (criterion); CI runs every case once (-- --test)
RUSTFLAGS="-C target-cpu=x86-64" cargo bench --bench pcm
```

A seek is one `pread` of 128 KiB on a fresh mount (with `--index-cache off` for cold seeks). Take means of several runs, with nothing else running on the machine, and with the images in the page cache unless you are measuring a disk. To compare two builds, `scripts/bench_compare.py` alternates them and reports medians and their ratio; CI runs it on pull requests as an informational check, and a stall check (`scripts/stall-gate.py`) fails a pull request that makes a player wait longer to start a track on a slow CPU. Both are described, with how to run them by hand, in [the measurement record](notes/performance-measurements.md#the-ci-benchmark).

## See also

- [Design](design.md)
- [PCM quality](pcm-quality.md)
- [Deployment: small NAS sizing](deployment.md#small-nas-sizing)
- [The measurement record](notes/performance-measurements.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
