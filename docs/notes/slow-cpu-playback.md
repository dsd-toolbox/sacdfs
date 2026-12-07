[sacdfs](../../README.md) › [Documentation](../README.md) › [Notes](README.md) › Starting playback on a slow CPU: the measurements

# Starting playback on a slow CPU: the measurements

Record of the measurements behind the slow-CPU start-up changes of sacdfs 0.6.x to 0.7.x, kept for maintainers. The advice that follows from them is in [Deployment](../deployment.md#starting-playback-on-a-slow-cpu).

On a CPU that decodes multichannel DST only about twice as fast as it plays (a 32-bit Atom NAS,
[#456](https://github.com/dsd-toolbox/sacdfs/issues/456)), playback holds once it runs, but starting
a track from stopped used to glitch for a few seconds: the player asks for its first seconds as
fast as it can, to fill its buffer, and sacdfs decoded them a read at a time and then in one 2 s
batch that held the player's next read for about a second. Pausing and resuming did not glitch,
because the buffer was full by then.

Since #481 sacdfs decodes the start of a track ahead ([design](../design.md#read-ahead)): once a
player that began at the start of a file reads on past its first 1 MiB, the next frames, up to 8 s
of audio, are decoded in slices on all decoder threads, and each read waits only for its slice.
A library scan or a tagger, which reads a file's head and leaves, starts none.

Measured on 2 Gracemont E-cores (Core i9-13900H) limited to 0.45 of a CPU, which decodes 6-channel
DST at about 2 times real time as the Atom does, `--threads 4`, default cache, a 6-channel DST
DSF track, read locally through the mount by a player that reads in order at 8 times real time
until it holds 4 s of audio (8 s for the last row), then at real time; playback starts at 0.5 s of
audio, and a stall is when it has caught up with the reads. Medians of 5, main against #481:

| Reads of | Audio by 1 s | Audio by 2 s | Worst read | Stalled |
|---|---|---|---|---|
| 64 KiB | 0.62 → 1.30 s | 3.03 → 3.41 s | 0.94 → 0.69 s | 0.38 → 0 s |
| 256 KiB | 0.62 → 1.24 s | 2.97 → 3.34 s | 0.91 → 0.62 s | 0.26 → 0 s |
| 1 MiB | 0.50 → 0.99 s | 2.48 → 2.97 s | 1.05 → 0.79 s | 0 → 0 s (playback starts at 1.46 → 0.93 s) |
| 256 KiB, 8 s burst | 0.62 → 1.24 s | 2.72 → 2.97 s | 0.96 → 0.74 s | 0.34 → 0 s |

The first read takes as long as before (28 to 36 ms for 64 KiB, about 100 ms for 256 KiB, about
0.42 s for 1 MiB, which is 37 frames to decode). Through Samba (the 0.6.3 container image with the
binary under test, the same cores at 0.5 of a CPU, a client reading one request at a time over
loopback SMB, the 8 s burst profile, medians of 3): audio by 1 s 0.62 → 1.36 s with 256 KiB reads
and 0.50 → 0.99 s with 1 MiB reads; worst read 0.85 → 0.33 s and 0.93 → 0.71 s; stalled 0.13 → 0 s
with 256 KiB reads, and not at all with 1 MiB reads either way. Neither a real player nor an Atom
was measured.

**Tuning.** The decode-ahead stays within a quarter of the cache: at the default 32 MiB that is
about 4 s of 6-channel DSF and the full 8 s of stereo. A larger cache (`--cache-mb 128`,
`SACDFS_CACHE_MB=128`) lets 6-channel files have all 8 s: with it, the worst reads of the table
were 0.23 to 0.75 s, against 0.89 to 1.13 s on main with the same cache. With a cache too small for
a slice and 32 frames (under about 7 MiB for 6 channels at 4 threads), it is off.
`--threads` sets how many frames decode at once: on a 2-core Atom with Hyper-Threading, 4 is
right. It does not start while another reader is playing, so a second player starting beside a
first one is not helped; at most two run at once.

What else was checked, main against #481 (medians of 3 unless said): on 4 P-cores with no limit,
the same player had the same audio over time, worst read 24 to 37 → 3 to 28 ms; straight reads of
a whole 6-channel DST track as DSF and WAV took 8.07 → 8.10 s and 10.10 → 10.15 s, and its first
128 MiB on the slow cores 33.5 → 32.2 s; a library import's reads (768 KiB heads) of 94 files on
12 threads, one at a time and 8 at once, and on the slow cores, took the same CPU (4.14 → 4.13 s,
4.33 → 4.34 s, 13.5 → 13.5 s); 32 readers at once of each file's first 2 MiB took 18.5 → 19.2 s of
CPU (within the spread) and peaked at 100 → 96 MiB; under a 128 MiB limit on the slow cores they
ran without a kill (peak 68 → 68 MiB), and under 256 MiB the player gained as in the table.
The bytes served are unchanged: 910 corpus files and 94 files of 3 real discs, DSF and WAV, hash the
same as on main.

**A player that probes first (#456).** A read trace from the Atom NAS (a network player over SMB,
`-vv`) showed why it still glitched: before it plays a track, the player opens it a few times
and reads its first 1.5 MiB, and those pages stay in the kernel's page cache, so the playing
open's reads reached sacdfs only from 1.5 MiB on, and the decode-ahead, which wanted a first read
at the start, never ran. Since #456 it starts for a first read within its frames once that open
has read past 256 KiB and the file's first 1 MiB of audio. Replayed with
`scripts/trace-replay.py` (the trace's opens, reads and closes, the probes of the album's other
tracks with them, each request sent as long after the last reply as in the trace), on the same
slow cores with `--threads 4` and `--cache-mb 64` as the NAS ran, medians of 3, main against #456;
a player is assumed to hold what the probes read, start at 0.5 s of audio and stall when it has
played all it got:

| Start of | Worst read | Audio by 1 s | Audio by 2 s | Stalled |
|---|---|---|---|---|
| DSF, after a probe that read its head | 1.07 → 0.10 s | 1.30 → 2.23 s | 2.72 → 3.59 s | 0.03 → 0 s |
| DSF, its head read 40 s before | 1.10 → 0.24 s | 1.36 → 1.80 s | 2.35 → 3.28 s | 0.31 → 0 s |
| WAV, beside the probes of 11 other tracks | 1.57 → 0.34 s | 0.13 → 0.13 s | 0.26 → 0.22 s | 10.3 → 9.8 s |
| WAV, the same, another album | 1.76 → 0.44 s | 0.17 → 0.17 s | 0.42 → 0.42 s | 8.3 → 8.4 s |
| WAV, beside probes that read the tag after the head | 0.71 → 0.14 s | 0.13 → 0.13 s | 0.88 → 1.21 s | 4.8 → 4.8 s |

The trace's own numbers on the NAS were close to main's here: a worst read of 1.0 and 1.2 s for
the DSF starts, 1.7 s for the WAV starts, and 7.5 and 5.7 s stalled for the WAV ones. The 6-channel
DSF starts lose their one-second wait. The 6-channel WAV starts keep stalling, with a shorter worst
read: these cores make 6-channel 176.4 kHz WAV at 1.4 times real time (21 s of audio read straight
in 15.1 s; 13.3 s at `--pcm-rate 88200`, and 10.6 s for the DSF file), and the player went on
reading the heads of the album's other tracks, DSF and WAV, for 15 s after it started, which the
same cores decoded too. On the NAS each second of that WAV took 0.9 to 1 s to make while it did.
In the replay, only the DSF starts played without a stall. In the last row the probes read each
file's head, then its tag, then more of the head: on main the tag read ended their decode-ahead
before it began, now five of them start one and stop at their close, and sacdfs's CPU over the
replay was the same (5.4 → 5.2 s).

What else was checked, main against #456, medians of 3: on the slow cores, the first 128 MiB of
the 6-channel DST track as DSF took 33.3 → 31.0 s, a library import's reads of 94 files the same
CPU (13.8 → 13.8 s), and 32 readers of each file's first 2 MiB under a 128 MiB limit ran without a
kill (55.1 → 53.7 s of CPU, peak 69 → 71 MiB). On 4 and 12 cores of a Ryzen 9 3950X: straight
reads of the whole track as DSF and WAV took 6.56 → 5.76 s and 7.75 → 6.98 s (the read-ahead
decisions in the trace were the same line for line; the difference is in the builds), the import's
reads one file at a time and 8 at once took the same CPU (3.48 → 3.49 s, 3.21 → 3.21 s), and 32 at
once 14.1 → 13.5 s, peak 99 → 99 MiB. Against 0.6.5 on those 4 cores (release builds, a fresh
mount each, medians of 6), every corpus DSF file read whole took 0.185 s on 0.6.5, 0.187 s on main
and 0.191 s with #456 (0.183 to 0.219 s over all runs), and the 6-channel and stereo DST tracks as
WAV 7.29, 7.03 and 7.05 s and 1.98, 1.90 and 1.95 s. The bytes served are unchanged: 910 corpus files and 94 files
of 3 real discs, DSF and WAV, hash the same as on main.

**Right behind the decode-ahead (#456).** A second trace from the NAS, with #489, had four
6-channel WAV starts and no DSF one. The decode-ahead started on all four; the NAS made that WAV at
1.06 to 1.09 times real time and 6-channel DSF at 1.8 to 1.9, so the player read right behind it
for its first 5 s, each second read waiting 0.15 to 0.35 s. When it ended, at a quarter of the
64 MiB cache (5.3 s of audio), the next window went in slices, but a read halfway through it
planned another, decoded in one batch beside it, and two reads waited about 1 s. Three of the
starts came while the player re-read the heads of all 24 files of the album (11 to 26 MB of
audio to decode); during those the player read its playing file slowly itself. Since #502 one
window in slices runs at a time there, and the windows stay in slices while the player is that
close and reads at less than 4 times real time. On the same E-cores at 0.45 of a CPU (6-channel
WAV at 1.05 times real time) and 0.52 (DSF at 1.7), `--threads 4`, `--cache-mb 64`, a reader
taking each 128 KiB as soon as the last arrived, from the start of a 6-channel track, for 15 s of
audio, 3 runs each, main against #502: WAV worst read 1.02 to 1.23 → 0.39 to 0.42 s (main's always
at 6.1 s of audio, then 2 to 5 more over 0.5 s; none over 0.5 s with #502), 15 s of audio in 14.1
→ 14.5 s (median); DSF worst read 0.72 to 0.76 → 0.21 to 0.23 s (main's at 9.2 s). A whole
6-channel track read as WAV and DSF on 4 P-cores took 18.2 to 18.3 s on both. The 6-channel WAV
starts on such a CPU still read at the speed it decodes: that is the CPU's limit, not the
read-ahead's.

**A player that re-reads the album's heads (#456).** A third trace (with #502) had three starts of a
6-channel track, each with the player re-reading the heads and tails of the album's other 22
files: 13 to 15 MB in the first 10 s, about 3.5 to 4 s of the Atom's decoding, since the playing
track's read-ahead had evicted them. The playing file's own reads were answered in about 1 ms
from its second second, yet the player asked for half real time until about 9 s (2.3 s of audio
after 8 s): it waits for those head reads, which were slow while the CPU was busy. A copy of the
album as plain DSF files plays without glitches there because a head read from disk needs no
CPU. Since #456 the frames a read takes from a file's first 2 MiB of audio or its last frame
stay in the cache within half of it. Measured with a client that plays track 1 of a 6-channel
album over one connection, taking turns with re-reads of the heads (DSF and WAV, as in the
trace) of tracks 2 to 12, on the same E-cores (0.45 and 0.54 of a CPU: 6-channel WAV at 1.05 and
1.3 times real time, DSF at 1.4 and 1.85), `--threads 4`, `--cache-mb 64`: a first start with the
heads already read, 150 MB more of the track, then the measured start, 2 runs each, main against
#456, seconds of playback stalled in its first 25 s: DSF 5.6 to 14.9 → 0.2 to 0.9 (0.45) and 7.4
to 8.6 → 0.1 to 0.3 (0.54); WAV 14.3 to 16.1 → 3.6 to 9.5 and 5.8 to 7.3 → 0.5 to 2.3. With no
re-reads beside it, the same client stalled 0 s for DSF and at most 0.4 s for WAV on main. The
first start after a mount still decodes the heads once.

**Head readers and the measured decoding speed (#504, #503).** sacdfs now measures how fast it
decodes each format and channel count. A reader of a file's first 2 MiB gets no read-ahead while
another file starts or plays, and a reader from the start does not begin its decode-ahead within
that head while another file's runs; that is what the album re-reads above had cost. Where the
measured speed is below `--start-burst` (3.5 times real time), a starting track's decode-ahead
goes to its end at once. Replays of the three anonymised traces (`scripts/trace-replay.py`, the
playing file and every file opened from 3 s before it to 20 s after), on the same E-cores at
0.45 of a CPU, `--threads 4`, `--cache-mb 64`, medians of 3, main with #508 against #504, for the
first 15 s of the playing file:

| Start of | Worst read | Stalled | sacdfs CPU over the replay |
|---|---|---|---|
| WAV, folder re-read beside it (first trace) | 0.74 → 0.67 s | 6.8 → 6.2 s | 13.8 → 11.6 s |
| DSF, after its probe (first trace) | 0.26 → 0.14 s | 0.13 → 0 s | 8.8 → 8.8 s |
| WAV, album start with re-reads (second trace) | 0.47 → 0.39 s | 6.9 → 6.9 s | 15.0 → 11.8 s |
| WAV, the next start (second trace) | 0.40 → 0.34 s | 4.8 → 4.8 s | 8.7 → 7.3 s |
| WAV, first start (third trace) | 0.46 → 0.46 s | 7.4 → 6.8 s | 13.3 → 11.3 s |
| WAV, second start (third trace) | 0.61 → 0.54 s | 7.2 → 7.1 s | 15.5 → 11.3 s |

The stalls are mostly the traced player's own pace, which the replay keeps: it asked for its
track slowly while it re-read the heads. sacdfs spends 16 to 27 % less CPU where the player re-read
heads, and reads over 1 s, which main had in a few runs of other rounds (1.3 to 2.0 s), did not
occur. A second round on
2 cores of a Ryzen 9 3950X limited to 0.16 and 0.21 of a CPU (6-channel WAV at 1.04 times real time,
DSF at 1.78) gave the same picture. With `--start-burst 0` (the head rule alone) the replays were
within the runs' spread of the default: the decode-ahead to its end at once neither helped nor hurt
measurably here. Nor did it for players reading at 3.5 times real time from the start of a track
(an mpv-like reader, and FFmpeg's probe followed by a play handle from where the probe stopped):
on that CPU 6-channel WAV held 15.2 to 15.6 s of audio after 15 s and DSF 27.4 to 28.6 s, main and
#504 alike. A CPU that decodes slower than a player asks can only serve it at its own speed;
what sacdfs can do there is spend nothing else.

**A player that takes turns with its re-reads (#512).** A fourth trace (with #509, `--format dsf`)
showed a few seconds of silence at each start of a 6-channel DSF track. The player sends its
track's next read only after a re-read of another file's head is answered (75 to 99 % of its track
reads came within 20 ms of such a reply), so it gets its track no faster than the re-reads. The
run to the end above decoded 7 s of the track at once just then, and the re-reads took 250 to
610 ms instead of 60 to 130; the track came at about 0.3 times real time for 5 s. The run to the
end now waits while another file's head was read in the last second, and the decode-ahead stays
paced. Replayed on two E-cores of an i9-13900H at 0.45 of a CPU (6-channel DSF at about 1.7 times
real time), `--threads 4 --cache-mb 64 --format dsf`, a fresh mount each, the player's profile from
that trace with its turns (`tests/fixtures/players/zidoo-turns-dsf.json`), 5 runs each, medians,
main against #512: re-reads in its first 6 s 104 → 79 ms, audio it held after 2 s 1.49 → 2.17 s
and after 5 s 2.72 → 4.21 s (0.74 s of it from the probe), stalled in the first 15 s 2.34 → 2.42 s.
On the stall gate's synthetic disc at 0.39 of a CPU: 119 → 86 ms
for this player, 147 → 105 ms for the WAV one. A whole 6-channel track read as WAV and DSF on 4
P-cores took the same time (15.06 → 15.08 s, medians of 5). Bytes are unchanged: 910 corpus files
and 94 files of 3 real discs, i686 and x86_64.
**Heads kept through the idle release (#510).** The kept heads went with the rest of the cache
when a mount had been idle for a minute (#150). The #456 player re-reads the album's heads at each
track start, and people take longer than a minute between albums or before picking a track
again: in the user's round-4 log every start found them gone, and decoded them again while the
track started. The idle release now keeps the most recently read heads, up to half the cache and
at most 32 MiB; memory pressure still drops them. Replayed on two E-cores of an i9-13900H at 0.45 of
a CPU, `--threads 4 --cache-mb 64 --format dsf`, i686 builds, the turn-taking player's profile
(`zidoo-turns-dsf`) on a fresh mount, then again after 90 s idle, 5 runs each over two builds of
this change, main against #510. The start after the idle release: stalled in its first 15 s
5.7 to 6.6 → 0 s, audio held after 5 s 2.8 to 3.4 → 6.2 to 6.6 s, its re-reads 112 to 132 → 23
to 32 ms. The first start after the mount is unchanged (stalled 5.8 to 6.7 s on both): its heads
are not decoded yet. An idle mount holds the kept heads: after that start, at `--cache-mb 64`,
the process held 72 MiB once idle on main and 107 MiB with #510 (the bound is half the cache and
32 MiB; at the default 32 MiB cache, 16). Bytes are unchanged: 910 corpus files and 94 files of 3
real discs, i686 and x86_64.

**Starts after the idle release (#518).** With the heads kept, the user's next log still showed about 2 s of
silence at each later start, though every head the player re-read was in the cache. From its second start on, the
player re-reads the other files' heads one file at a time, each closed before the next opens, and opens its track
only after five to seven of them. Each re-read past the first MiB started a decode-ahead of that file and then
waited for it, about 250 ms per file on the Atom (3.6 to 3.7 s per start in all), and each decode-ahead decoded on
past the kept head after its file closed. The track opened 1.5 to 1.9 s after the probe; in one start, two plain
read-aheads of re-read files ran on after they closed and the track's own read of a kept head waited 2 s. Now a
reader of a file's head from its start does not start a decode-ahead or read ahead within its first 2 MiB while
another file's head was read in the last 2 s, and a read of cached frames never waits for a decode-ahead.
Replayed on two E-cores of an i9-13900H at 0.45 of a CPU, `--threads 4 --cache-mb 64 --format dsf`, i686 builds,
the real 6-channel disc, 4 rounds of the stall gate, medians, main → this change: the player's profile opening its
track after five heads (`zidoo-turns-warm-dsf`), started again 80 s after a first start on the same mount, opened
its track 2.32 → 0.28 s after the probe, with re-reads of 25 → 14 ms and no stall either way; the first start on
the mount reached its track's first read 8.0 to 8.4 → 5.0 s after the probe. The first-start profile with a fixed
open (`zidoo-turns-dsf`): stalled in its first 15 s 6.25 → 4.62 s, audio held after 5 s 3.34 → 3.62 s, re-reads
115 → 101 ms. ffprobe-then-ffmpeg and mpv: unchanged. A window of 1 s (as for #512) was not enough: cold heads took
up to 1.4 s each there, and the first-start profile got slightly worse (stalled 6.03 → 6.58 s). Bytes are unchanged:
910 corpus files and 94 files of 3 real discs, i686 and x86_64.

**The first start after a mount (#510).** The #456 player probes the track it shows when it lists the album, and the
user starts playback later; that first start re-read every other file's head, all misses, before the track opened.
Now, once one file's head was probed and the mount has had no read for 2 s, the folder's other heads are decoded in
the background as far as the probe read, until the next read. Replayed on two E-cores of an i9-13900H at 0.45 of a
CPU, `--threads 4 --cache-mb 64 --format dsf`, i686 builds, the real 6-channel disc, 4 rounds of the stall gate,
medians, main → this change, the player's probe at the listing and its start (`zidoo-turns-warm-dsf@probe:D`) D s
later on the same mount: D = 30 s: track opened 4.27 → 0.44 s after its probe, stalled in its first 15 s
2.54 → 0 s, audio held after 5 s 3.83 → 7.64 s, re-reads 80 → 15 ms; D = 120 s (past the idle release): 4.09 →
0.26 s, 4.04 → 0 s, 2.04 → 6.31 s, 103 → 17 ms; D = 4 s (warming stopped by the start after 2 of 13 files): opened
4.17 → 2.16 s, stall 2.66 → 2.55 s; D = 1 s and the first-start profile with a fixed open (`zidoo-turns-dsf`):
unchanged, no warming. The start after the idle release, ffprobe-then-ffmpeg and mpv: unchanged. sacdfs CPU per run
9.3 → 12.2 s at D = 30 s (the heads of the album's 13 other files, about 3 s). Library scans (ffprobe, TagLib,
Audio::Scan and MPD patterns, and one reading 1.6 MiB of every file) over three real discs: no warming, CPU
unchanged. Paced scans with 3 s between files: ffprobe and Audio::Scan patterns did not warm; the 1.6 MiB-per-file
one did, and took less CPU (18.8 to 19.1 → 16.8 to 17.0 s), since what it warmed was what it read next. On 4
P-cores without a quota nothing warms and nothing changed. Bytes are unchanged: 910 corpus files and 94 files of 3
real discs, i686 and x86_64.

Machines that decode fast are unchanged: on 4 cores of the Ryzen with no limit, a whole
6-channel track read as WAV and DSF took 12.71 s (main before #508), 12.76 s (#508) and 12.68 s
(#504), medians of 5; on all 32 threads 3.80, 3.82 and 3.82 s. The CPU of library scans of the 3
real discs was the same (Jellyfin-style probes 8.08 s, MPD 7.88, the player's re-reads 5.08,
tag readers 0.51 and 0.21 s), and on the limited cores too (16.3, 15.9, 9.5, 0.96, 0.45 s, against
16.3, 16.0, 9.5, 0.98, 0.46 s). The bytes served are unchanged: 910 corpus files and 94 files of 3
real discs, DSF and WAV, i686 and x86_64, hash the same as on main.

Keeping decoded heads in a file on disk, so that the first start after a mount finds them too,
was not built: the re-reads at that start cost what #508's first start costs (about 3.5 to 4 s
of the Atom's CPU for a 12-track 6-channel album), and a file of decoded audio is a new on-disk
format to bound, check and keep safe for a gain on one start per mount.

## See also

- [Deployment: starting playback on a slow CPU](../deployment.md#starting-playback-on-a-slow-cpu)
- [Design: read-ahead](../design.md#read-ahead)
- [Performance measurements](performance-measurements.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
