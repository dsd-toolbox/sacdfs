[sacdfs](../../README.md) › [Documentation](../README.md) › [Notes](README.md) › Design history

# Design history

Record of the investigations, measurements and earlier states behind the decisions in [design.md](../design.md). It is kept for the reasoning, not as a description of the current design.

### From: Engine (first bullet, the pin history)

- **The pin is scarletbook 1.1.1, from crates.io (`=1.1.1`)**, on main for 0.9.1 (1.0.2 for 0.8.0 and 0.9.0); the 0.7.x releases ship 0.6.1 (0.1.0 shipped with v0.5.0, the latest release when its release
  preparation started, #45). *Why:* a release ships against the newest scarletbook, taken
  while it passes the correctness gates, and then frozen so that the performance round
  measures the code that ships; each move of the pin is a change of its own, gated like a
  release (DSF 93/93, the real-disc and corpus comparisons with scarletbook's exact seek
  index). 0.5.2 was taken for 0.2.0 for its seeking (#28); 0.5.3 for its DSD-to-PCM converter,
  `scarletbook-pcm` from the same release, which sacdfs used until 0.8.0 (#84,
  [PCM conversion](../design.md#pcm-conversion)). 0.5.6 (#128) for the plain-DSD speed it restored
  (scarletbook-rs#216) and its run-time DST dispatch, with unchanged bytes; *why not stay:* it
  removes the known plain-DSD WAV slowdown for free, and every gate passed; *trade-off:* none
  measured (no read got slower). 0.5.7 (#155) came from crates.io, pinned exactly: *why:* the
  registry is the only source a published crate may use and cargo's checksum pins the bytes; the
  tag is no longer needed; bytes unchanged, gated as above. 0.5.8 (#206): a seek-index
  fix (`AreaIndex::from_bytes` refuses a form of saved index the library never writes) and no
  speed change; *why:* the pin follows the newest release that passes the gates; bytes unchanged,
  gated as above. 0.5.9 (after 0.4.1): faster DST decoding and a rewrite of the DSF partial-row code; *why:* same rule; bytes unchanged, gated as above; *trade-off:* a DSF read on damaged media can now fail because of a bad neighbouring position (library notes).
  0.6.0: the interface release before scarletbook 1.0 (non-exhaustive types, renamed entry points,
  `Cutoff::Standard`), ported by its migration guide; *why:* same rule; bytes unchanged on the
  corpus, gated as above. Its TOC text keeps control characters, which sacdfs filters itself
  ([DSF files](../design.md#dsf-files), "Control characters"). One output change: a tag scarletbook
  builds may now be up to `MAX_TAG_BYTES` long, where 0.5.9 refused the last 10 bytes before it
  (no footer, no padding, as sacdfs writes it); a tags file whose tag lands there is applied
  instead of left out, and those files move by their tag stamp, not by an output version.
  0.6.1: a 32-bit arithmetic decoder for DST on 32-bit targets (scarletbook-rs#369), no API
  change; *why:* same rule, and it nearly halves i686 DST decoding time; bytes unchanged, gated
  as above, with 64-bit decoding measured unchanged.
  0.7.0 (with 0.6.2's change: single DST frames of 5 and 6 channels back near 0.5.x speed,
  scarletbook-rs#378): removes the items 0.6.0 deprecated, none of which sacdfs used; *why:*
  same rule; bytes unchanged, gated as above.
  1.0.1: 0.7.0's code under the 1.0 version (1.0.0), released again so that `scarletbook-ffi`
  reaches crates.io; no API change, so only the version moves; *why:* same rule, and from 1.0
  the API follows Semantic Versioning, so later pins are less likely to need a port; bytes
  unchanged, gated as above.
  1.0.2: documentation and comments only, no code, API or ABI change; *why:* same rule; bytes
  unchanged, gated as above.
  1.1.1 (from 1.0.2; 1.1.0 only deprecated C functions sacdfs does not use): two fixes to provisional
  seeking that change which sectors a reading reads, never the frames it returns; *why:* a track's head
  from a saved seek index no longer re-reads the previous track's tail (#437). Gated as above, and bytes
  compared with 1.0.2: every DSF and WAV file the mount serves, on the 136-image corpus (910 files) and
  on six real images, hashes the same; the image bytes read with the index loaded fall (see the
  CHANGELOG for the measured numbers). `scarletbook-pcm` stayed at `=0.7.0` through 0.8.0: it was outside the 1.0 freeze
  and did not depend on `scarletbook`; 0.9.0 replaced it with dsd2pcm ([why](../design.md#why-dsd2pcm)).

### From: Engine (Not goals and Seeking bullet, issue numbers removed from running prose)

Original wording of the issue references (kept text has them removed): "FLAC output (deferred, #10)"; "#22 then added native front ends: Windows (WinFsp) and macOS (local NFS, `sacdfs-nfs`, #420)"; "Seeking is scarletbook's** (since 0.2.0, #28)"; "(`CancelToken`) ... FUSE `INTERRUPT` (#45)".

### From: Memory (#73) (opening measurement and table)

Measured with `scripts/import-replay.py`, a replay of a library import's reads (Roon: 768 KiB
at each DSF file's start, 36 KiB at its middle, 33 KiB at its end) over 60 images (five discs,
twelve times; 1 116 files) on a 32-thread host; peak resident memory (`VmHWM`) at the end:

| | `--cache-mb 0` | `--cache-mb 16` | `--cache-mb 256` | straight reads, 256 |
|---|---|---|---|---|
| before | 83 MiB | 125 MiB | 473 MiB | 965 to 1 066 MiB |
| after | 32 MiB | 58 MiB | 271 MiB | 327 MiB |

("Straight reads": three areas' DSF files and one area's WAV files read through, on one mount.)
So `--cache-mb C` now costs about C + 15 to 40 MiB under this pattern, against C + 220 MiB
before. Two changes, each needed:

### From: Memory (#73), one malloc arena bullet (measurements)

*Trade-off:* ... DST straight reads took 4 % longer (DSF 11.11 → 11.55 s, WAV
13.52 → 13.98 s for a 6-channel area; plain DSD 1.69 → 1.59 s), inside the 5 % allowed.
*Alternatives measured:* eight arenas, 2 % slower and 287 MiB at 256 (C + 31); two and four
arenas held more than one without the cache's change below.
Start-up walk: "(#175) ... (as in 0.4.1-rc.1) ... *Alternatives measured for that walk:* `malloc_trim` after it freed nothing (95 MiB); two arenas, 79 to 85 MiB." (the numbers 95 and 79 to 85 MiB stay in the kept text).

### From: Memory (#73), slabs bullet (measurements)

"... but a full-library replay (271 images, on 4 CPUs) still ended with 7 MiB free in the heap
at `--cache-mb 256` and 12 MiB at 16. With slabs, the cache's memory is its cap: `--cache-mb
16` went from 73 to 62 MiB (66 to 53 MiB on 4 CPUs), and `--cache-mb 256` from 304 to
300 MiB (292 MiB either way on 4 CPUs), about what `--cache-mb 0` holds plus the cap."
"... read no faster (stereo plain DSD, medians of 6: 1.92 and 1.98 s against 1.95 s)."

### From: Memory (#73), What is left above the cap (original list)

- **What is left above the cap** (#73 item 3), measured with a heap walk (glibc's chunks and
  `/proc/PID/pagemap`) after the 271-image replay: about 45 to 50 MiB on a 32-thread host,
  none of it the cache's:
  - about 7 MiB for the program at mount;
  - about 16 MiB for the images and their files once listed (the tree and each image's TOC, its text and track lists; one copy since #136, was
    two: scarletbook's and one `Disc` kept), about 60 KB per image before, about half now. Raw-sector images (2 054 or 2 064 bytes per sector) also keep an 80 KiB
    read buffer in scarletbook (the replay's library had 54 of them: 9 MiB);
  - about 18 MiB more during the replay: each decoder thread's DST tables and buffers (roughly
    300 to 350 KB per thread that decoded DST; 17 threads here), the seek indexes' pending readings
    (80 bytes per seek, at most 256 per area) and seek hints, and smaller objects;
  - the FUSE threads' 16 MiB receive buffers are allocated but almost never touched (under
    1 MiB resident in all).

### From: Memory: a budget for listings (#237)

Issue references removed from running prose: "measured with dhat-rs and glibc's own accounting at 395, 1,600 and 5,000 images (`examples/listing_mem.rs`)"; "the first proposal on #237"; "(#232)"; "**The memory watch.** Item 3 of the issue."; "The maintainer's direction was for ...".

**A race found on CI.** A number looked for along its path could be made and dropped again before it was
taken, which a client would see as "no such file". A lookup now asks again, up to 16 times, if the image
is still there: 3 failures in 400 runs of the racing test without that, none in 400 with it.

### From: Memory: the defaults from the limit

**The defaults from the limit** (#231, #230). Cache 16 up to 512 MiB (below 256 MiB since #271, below). *Decision:* the maintainers
set the rule after #230's fix: with the fix, 8 no longer buys a player's safety, so the default is 16 if
16 holds the player (real time, under 1 s behind) and a scan alone stays within 5 % of 32, otherwise 32
everywhere. Measured on P-cores of a mobile Core i9, a fresh container per run, 3 runs each, a 6-channel
WAV player beside whole-file WAV scanners (speed relative to real time, most behind) and a scan alone:

| | 2 cores, 256 MiB: cache 16 / 32 | 4 cores, 512 MiB: cache 16 / 32 |
|---|---|---|
| 1 whole-file scanner | 1.00×, 0.36 s / 1.00×, 0.23 s | 1.00×, 0.01 s / 1.00×, 0.01 s |
| 4 whole-file scanners | 1.00×, 0.50 s / 1.00×, 0.93 s | 1.00×, 0.09 s / 1.00×, 0.27 s |
| Whole-file WAV scan alone, MB/s | 44.5 / 44.7 | 81.4 / 81.2 |
| Peak anonymous memory, scan alone, MiB | 38 / 54 | 42 / 58 |


 (3 runs each,
the player harness of #357)

### From: Memory: the default cache and the fixed overhead (#150)

so on a
  32-bit Atom every start decoded them again (3.5 to 4 s of CPU while the track started).

### From: Track sizes

not overlap, and list exactly as before: the corpus lists the same files, with the same
hashes, but for two images with overlapping tracks (`track-starts-overlap`,
`track-duration-max`, recorded in `tests/common/mod.rs`) and, with pauses kept, two whose ranges
with pause overlapped another track or ran past the image's data (`track-starts-reversed`;
`area-playtime-max`, whose last track was a 16 GB WAV file and no DSF file, and is now
served without its pause in both). pysacd-extract 0.5.0 writes those overlapping tracks in
full, as sacdfs 0.6.3 listed them.

- *Cost (Ryzen AI Max+ 395, `performance` profile, warm cache, 30 runs):* the whole corpus lists in
  5.7 ms before and after. A 4 GiB image on btrfs with zstd compression (128 KiB extents)
  takes 0.8 ms to list against 0.1 ms, nearly all of it the one `SEEK_HOLE` call walking
  the extents; a 400 MB image with written zeros, which is sampled, 0.2 ms against 0.1 ms.

### From: Sidecar files (#79, #75)

Measured on a mount with four readers and a writer replacing a cover
  every 10 ms for 25 s, 0.8.0 gave 400 to 1,000 `EIO` per mode, also for a replace by rename,
  and none with the generation fixed. *Cost:*

### From: Directory times (#123)

- *Why:* Roon (and other scanners that keep a directory's mtime from the last scan) skip a
  directory whose mtime did not change, and everything below it. Found testing 0.2.0-rc.1 with
  Roon (#123): an upgrade moved every DSF file's mtime and a new playlist sat next to an image,
  yet Roon reported nothing, because the directories above them kept their source's mtime. The
  the maintainers decided to fix it and ship the fix in 0.2.0 (as rc.2).

not after the refresh interval: in rc.2 the sweep could move a folder's mtime while its
  re-read was still throttled, and an SMB client, which keeps a listing until the folder's mtime
  moves, then kept the old listing under the new mtime for good (a new playlist never listed).


In rc.3 a folder not listed since
  the mount was listed from the scan unchecked, so a sidecar added after the mount never
  showed in it (the Roon-after-restart case). 

### From: File identity and NFS export (restarts and mount safety)

- sacdfs serves the session with `Session::spawn` and never drops fuser's mount object, so
  the session's end unmounts nothing. *Why:* `Session::run` unmounts by path when the session
  ends, and the check meant to skip that when the mount is already gone always passes in
  fuser 0.18.0 (`is_mounted` reads `POLLERR` the wrong way round; fixed in fuser's main branch,
  not released). Every sacdfs unmounted from outside therefore unmounted the path again on
  its way out, removing a sacdfs mounted there in the meantime. Measured, 200 restarts each,
  as a user and as root: the new mount was lost in 200 of 200 when the old one was detached
  from outside (`fusermount3 -u -z`, a file open) and exited after the new one mounted, and in
  200 of 200 when the old one, unmounted, was held stopped until the new one had mounted.
  With the fix, 2 of about 5,000 fixed-binary restarts still lost the new mount; that was the
  device-number reuse of the next rule (#54). This was the failure seen in #51.

  unmount from outside, a new mount on the same path usually has the old one's number (178 of
  200 restarts on Linux 7.2). An old sacdfs that got its signal only then (held stopped,
  busy, or simply late: a service manager sends SIGTERM and then SIGCONT) saw "its" number on
  top and unmounted the new mount: 28 of 50 restarts as a user and 13 of 20 as root, every
  one with the number reused. The kernel aborts a mount's FUSE connection when its superblock
  goes, before the number is freed, so a connection still up means the number read just
  before is this mount's. Both checks ask the file system nothing, so they cannot wait on a
  stopping session. With it: 0 lost in 200 such restarts, and 0 in a 14,000-iteration
  restart loop (user and root, 10 stop scenarios, 2,800 of them late-signal).

  The #53 note that "neither sacdfs logged an unmount" came from runs at the default log
  level, where "signal N: unmounting" (info) is not shown.

  over the old mount, the new one sat inside it. As root, the old one's unmount then removed
  the new mount instead (189 of 200 restarts started up to 20 ms before the old one was
  stopped failed); as a user, `fusermount3` refuses to mount over another user mount
  (`Permission denied`), so the restart failed (183 of 200; 171 of 200 with a file open), and
  when it raced the old one's detach the new mount went into the detached tree and vanished
  (seen once). The wait costs one read of
  the mount table when the mount point is free.

Measured on `main`, SIGTERMs 0 to 30 ms after the
  start left a dead mount in 7 of 100 starts; with the fix, 0 of 100 (and 0 of 60 in the
  test). 

 until killed
  (3 of 200 loaded runs of the mount test, each 60 starts and stops). Blocked

2000 times: without the block
  about 2 % were lost, with it none.

### From: Mount safety (the mount's name)

Tested with SOURCE paths holding `,`, `\`, a space,
  `,ro`, `,allow_other` and `\,rw`, as a directory and as the image file, as a user and as
  root.

### From: DSF files

Since 0.2.0 scarletbook writes the DSF files (`output::Layout`, specification 8, 8.2; #28):

sacdfs's own DSF header, block layout, bit reversal and ID3 writer were removed (`dsf.rs` went
from 539 lines to 144, all of it the options below).

- **What changed against 0.1** (all 93 real-disc files compared, header and tag): 53 are
  byte-identical; the other 40 differ only in TCOP, which the library writes as ID3v2.4 asks:
  the date's year, a space, then the copyright (a stored "Label 2007" becomes "2007 Label
  2007"); their tag and size grow by 5 bytes. The audio is the same (DSF gate 93/93). The DSF
  output version moved to 2, so those files' NFS generations and mtimes moved as #64 intends.
  *Decision (maintainer, #28):* adopt the library's writer, accept the conformant TCOP; preserving
  Roon play history and avoiding a one-time re-scan are not requirements. *Trade-off:* players and taggers that keyed on the old
  bytes or mtime see the files as changed once.

### From: WAV files

(from the Tags bullet)
- the WAV output version moved to 5 (ASCII fields keep their bytes)
- "The WAV output version moved to 2 with the DSF one (#28): the same 40 files' `id3 ` chunk changed."
- "(measured: 1.1 MB of image reads per file for the first 200 bytes, against 0 with padding)"

### From: Reading a range of a DSF file

*Why frames are decoded in groups, in long batches (#210):* scarletbook's
`DstDecoder::decode_many` decodes `dst::lanes` frames together on one thread, which is most of
the difference between a one-thread read through the mount and the library's own: 41 minutes of
stereo took 45.1 s frame by frame against 33.4 s for the library, and 34.3 s in groups. A batch
ends with its slowest job, though, and a group takes longer than a frame, so with many threads
and short batches grouping made reads slower (4.15 to 4.65 s for 50 minutes of stereo, with
batches of 75 frames on 32 threads). So a batch is grouped only with at least 6 frames per
thread (`GROUPS_FROM`; 8 until #493). This replaces 0.4.0's one frame per job, chosen when
grouping made no measurable difference to all-thread reads with the shorter window.

*Why 6 frames per thread, not 8 (#493):* 6-channel DSF reads come in batches of about 150
frames. On a 20-thread CPU (i9-13900H) that is 7 per thread, so with 8 they were decoded one by
one, and scarletbook 0.6.0 decodes a lone 6-channel frame about 11 % slower than 0.5.x (a group
about as fast). On one thread, groups decode 6 channels 36 % faster than single frames on a
P-core of that CPU, 27 % on an E-core and 21 % on a Ryzen 9 3950X; a real disc's multichannel
area now reads 10 % faster on all 20 threads. On the 3950X's 32 threads a batch is 4 or 5
frames per thread and stays ungrouped, which is faster there: grouped it took 13 % longer,
because the batch ends with its slowest group and two SMT threads per core leave a group little
to gain. *Alternatives:* 4 or 2 (as fast on the 20-thread CPU, 13 % slower on the 32-thread
one); choosing by measuring both ways at run time. *Trade-off:* the threshold comes from two
CPUs and today's batch sizes. In 0.7.0, WAV reads of 6 channels came in batches of about 100
frames, 4 to 5 per thread on 20 threads, and stayed ungrouped. On main since the decode-ahead
changes after 0.7.0 they reach the threshold on 20 threads and are grouped: re-measured on the
i9-13900H (#493), two real discs' multichannel areas read about 3 % faster than 0.6.5 as WAV and
1 to 2 % faster as DSF, and forcing single frames makes WAV 8 % slower. So no run-time choice is
needed for the regression. What stays slower is a lone 6-channel frame on a P-core (scarletbook
0.6.1: 12 % behind 0.5.9 on one thread, scarletbook-rs #378; 0.6.2 and 0.7.0: 7 % behind on the
i9-13900H P-core and 1 % ahead on its E-core, scarletbook-rs #383), which sacdfs now only
decodes in short batches.

### From: Seeking: scarletbook's (#28)

started a fresh reading at a sector found by frame numbers. On the image `tests/library_index.rs`
makes for it (a copy of a corpus image with its stereo area's last 32 audio sectors written again
near its start), sacdfs 0.1's locator differed from the exact reading at 2 of the ranges it reads,
and the library's provisional readings differ at 2 and are refuted; sacdfs 0.2 gives the exact
reading at every one, because the library's search sees the frame numbers decrease, marks the
reading suspect, and sacdfs reads suspect readings exactly. So the switch is a correctness gain

Measured (details: [performance.md](performance-measurements.md#seeking-through-scarletbook-020-28)), (a)
the locator, (b) scarletbook, both on scarletbook 0.5.2:

| | (a) | (b) |
|---|---|---|
| cold seek, calls / KiB per seek, real discs | 4.44 / 137 | 3.06 / 132 |
| warm seek after a remount, calls / KiB | 1.06 / 110 | 1.00 / 84 |
| cold / warm seek in process, ms | 0.64 / 0.83 | 0.65 / 0.86 |
| cold seek through the mount, local, ms (plain DSD / DST, page cache) | 0.49 / 1.38 | 0.54 / 1.36 |
| the same, image evicted | 1.03 / 1.65 | 1.02 / 1.78 |
| warm seek through the mount, local, evicted | 0.65 / 1.31 | 0.73 / 1.45 |
| NFS cold seek, first touch, median ms (plain DSD / DST) | 34.4 / 41.0 | 26.3 / 29.6 |
| NFS cold seek, NAS cache warm (plain DSD / DST) | 2.2 / 3.2 | 2.4 / 2.8 |

### From: Reading a range of a WAV file

overlapping them took a straight read of
   a plain DSD stereo area from 3.28 s to 2.90 s.

### From: Read-ahead

(whole original block; a shortened version stays in design.md)

- **Window of a fast DSF reader (#210):** for a DSF reader that has read at least 4 MiB at more
  than 4 times the file's byte rate, 32 frames per decoder thread, at most 1200 and its share of
  a quarter of the cache, at least 150. Fast readers share that quarter equally: those that read in
  the last second and haven't closed. *Why:* the decoder threads wait for each batch's slowest frame,
  and that wait's share of the time is about the threads over the window. On 32 threads, 50
  minutes of stereo took 4.14 s at 150 frames and 3.54 s at 890. *Why a quarter of the cache:*
  frames evicted before they are read are decoded again. A window of 1024 six-channel frames
  (29 MiB, in a cache that holds 28) made the read take 32 s against 12. *Why shared:* a quarter for each reader let four readers on
  32 threads fill the cache between them. Counted on a build with counters, over gvfs: of 225,000
  frames decoded by 0.4.0, none was decoded twice; with a quarter each, 128,000 were decoded again,
  and four readers took 6.5 s against 3.8 s. Shared, 178 were (3.7 s), and one reader keeps its
  whole quarter. *Alternatives:* an eighth of the cache for everyone cured that too, but lost
  most of a single reader's gain (DST stereo 3.2 → 4.1 s, six channels 11.4 → 13.8 s); a larger
  cache also cures it, at the memory cost. *Trade-off:* a reader's window shrinks at once when
  another fast reader starts, and it takes up to a second to grow back after one pauses. A WAV reader's
  window is measured in PCM bytes and isn't shared. *Trade-off of the window itself:* a fast
  reader that stops early has decoded up to that window for nothing; a player and a scanner's
  head (the rules below) are not fast readers. *Why 4 MiB, not 16:* over a whole area the first
  16 MiB of each file went at the short window, and 4 MiB is still four times the head a
  scanner reads.

(whole original block; a shortened version stays in design.md)

- **A player goes first (#230).** A reader that, since it last jumped, has read 4 MiB at more
  than 1.5 times the file's byte rate reads for *throughput*; any other that has been reading
  for 0.5 s is a *player* (behind a network client, see the next point). While a player is
  active, readers for throughput give up the
  frames they have passed (they go first from the cache, the oldest first, all but the last
  1 MiB), share a quarter of the cache whatever that leaves them (at least 16 frames), and
  read ahead in slices of 8 frames per decoder thread, waiting up to 50 ms before each for
  players' decoding to finish. With no player they do none of it. *Why:* the cache is least
  recently used, and a player's 2 s of read-ahead waits there for 1 to 2 s, while a scanner
  at 30 MB/s replaces 32 MiB in a second. The player's frames were evicted before it read
  them; it converted them again, 4 frames at a time, each behind a scanner's whole window on
  the decoder threads, and fell 14 s behind in 30 s on 2 cores. A cache of 8 MiB helped,
  oddly, because no read-ahead survived for anyone, so all readers' work came in small
  pieces. *Why 0.5 s before a player counts:* every reader looks like a player for its first
  4 MiB, so a scanner opening its next file made the others wait; on 32 threads, a scan alone
  was 6 to 16 % slower. *Why a margin:* the kernel's requests arrive slightly out of order,
  and a frame given up too soon is decoded twice and its stream located anew. *Why bounded
  waits:* a player may be waiting for a stalled image. *Alternatives:* a cache of 8 MiB
  (scans 55 to 65 % slower; [deployment](../deployment.md)); giving up passed frames alone (in a
  first run on a loaded machine it fixed one scanner on 2 cores, not four); a per-file decode queue with
  priorities and a pace cap on scanners (not tried: the first is larger, the second slows a
  scan with no player). *Trade-off:* beside a player a scanner runs 5 to 13 % slower, and a
  player's first 0.5 s is not protected.

(whole original block; a shortened version stays in design.md)

- **A reader is judged a player on evidence (#362).** A reader that reads no faster than a
  player counts as one only once it has read 4 MiB, or has read for as long as 4 MiB takes at
  1.5 times the file's byte rate (0.9 s for a 6-channel WAV file, 2.6 s for a stereo one, 4 s
  for a stereo DSF file); until then it is not yet judged, as in its first 0.5 s. The time
  counts from its first read of audio, so a player that seeks is judged again at once. *Why:*
  with the small window of the previous point, copies starting beside a player on a busy server
  read about as fast as the player in their first half second (1.1 to 2.1 times playing time,
  the player 1.3 with its client's read-ahead; NFS, four 6-channel copies on 2 slow cores). Each
  then counted as a player with a 2 s window until it reached 4 MiB, a fraction of a second
  later, and the player beside four of them waited up to 0.4 s, 0.6 to 0.8 s after they
  started, in every run. *Alternatives:* judging them players with the small window until they
  have shown their pace (measured the same within the spread); no small window for readers not
  yet judged (the stall stayed). *Trade-off:* a player that starts while another plays reads
  ahead 16 frames for up to 4 s instead of 0.5 s, unless its client reads 4 MiB sooner (the
  kernel SMB client fetches its first 4 to 8 MiB at once), and it lets no copy wait for it until
  then.

(whole original block; a shortened version stays in design.md)

- **The pace behind a network client (#271).** A jump, for the pace, is a read more than
  64 MiB from the furthest byte read so far, and the pace counts the bytes read since, but no
  further than the reader got. A reader one of whose reads has landed more than 2 MiB behind
  the furthest byte read is behind a network client, and so is one whose file a network file
  server's process opened (#362: Samba's `smbd`, `ganesha.nfsd`, the kernel's `nfsd` or `ksmbd`,
  told by the name of the request's thread group; NFS-Ganesha's reads can arrive in order, and a
  local program with one of those names counts too). The name is looked up once the reader has
  read 4 MiB, the first time it matters: looked up at every open, its two reads of `/proc` cost about 25
  microseconds per open and made a scan of short files 10 % slower (#403). Such a reader reads for throughput once
  it is also 32 MiB ahead of playing time. Until then it is *unsure*: it plays if no player has
  been reading since before it, and otherwise reads for throughput, letting that player go
  first. *Why 64 MiB:* Samba serves the Linux kernel client's 4 MiB reads concurrently, so a
  straight copy over SMB reaches sacdfs up to 56 MiB out of order (measured). With the
  sequential gaps below as the test, such a copy kept starting its pace again, counted as a
  player more than half the time, lost its long read-ahead window and was 8 to 11 % slower than
  in 0.4.1. *Why counting bytes, no further than it got:* a player that seeks forward less than
  64 MiB has not read what it skipped, and a client that reads a range twice has not got
  further. *Why 32 MiB ahead:* the client reads ahead of the application. The kernel SMB client
  fetches a player's first 4 to 8 MiB at once and keeps it 8 to 16 MiB ahead, so measured from
  its start such a player read faster than 1.5 times its rate for its first 3 to 7 s. With only
  64 MiB jumps (#323, withdrawn), it counted as reading for throughput all that time, and four
  copies starting 1 s after it stalled it for 0.15 to 1.5 s in 7 of 22 runs. A copy is 32 MiB
  ahead after 1 to 4 s on four cores, 8 to 13 s on two. *Why an earlier player goes first:* in
  their first seconds a copy and a player whose client read ahead look the same. Counted as
  players, the four starting copies still stalled the player beside them in 3 of 16 runs, so a
  reader that is unsure lets a player that was there before it go first. *Why only behind a
  client:* through the kernel's FUSE read-ahead a local reader's reads land at most 0.5 MiB
  behind, and a scanner reading short files locally would be unsure for most of each one.
  *Trade-off:* behind a network client, a player is not protected until one of its reads
  lands out of order (about 1.2 s with the kernel SMB client, as in 0.6.0), and one that starts
  while unsure copies are reading waits for them to get 32 MiB ahead; copies that start
  together let the first of them play until it is 32 MiB ahead. A local reader that seeks back
  less than 64 MiB counts as behind a network client from then on, which can only make it more
  of a player.

(whole original block; a shortened version stays in design.md)

- **On a server too slow for all its readers (#357).** Behind a network client, a reader that
  reads no faster than a player still reads for throughput while a player has been reading since
  before it, until its client *pauses*: a read arrives after none of its reads was in progress
  for 0.5 s. A read is in progress from its arrival, before it waits for a thread, until its
  reply. A player also counts while it waits for a read, and, for who goes first, for 5 s after
  it was last heard from (the #230 rules lapse after 1 s, as before). *Why:* on a server that cannot decode the copies and a player at
  real time (four 6-channel copies on 2 slow cores), every reader reads at about the rate the
  server allows, so pace can't tell a copy from a player. From their first seconds, or from their
  start, the copies counted as players: the player had no precedence, and five readers each read
  ahead a player's 2 s window, which a 16 MiB cache could not hold. Frames evicted before they
  were read were converted again, 62 % of all conversions, and the player's worst read was 3
  times 0.6.1's. *Why a pause tells them apart:* the kernel SMB client fetches a player's audio
  in bursts about a second apart, answered in milliseconds when the server keeps up, while a
  copy's client always has reads outstanding (instrumented runs: no copy paused, the player
  paused about once every 3 s). *Why a player counts while it waits, and for 5 s:* a player
  stalled for more than a second dropped off the list, so the copies counted as players again
  and stalled it longer; its requests can also wait in the client or the SMB server, with none
  at sacdfs. *Why not 5 s for the #230 rules too:* a player served in time is heard from only
  in bursts about a second apart, and with the rules held between them one copy beside a
  player on 4 cores was 15 to 20 % slower than on 0.6.2. *Trade-off:* a second player that starts while another plays, on a server too slow
  for both, reads behind the first until its client pauses; a reader whose client pauses once
  counts as a player until it jumps; and a copy that starts within 5 s of a player pausing
  without closing its file lets that player go first if it comes back. Copies served by an NFS
  server whose reads reach sacdfs in order were not seen as behind a network client until #362,
  which tells them by the server's process. A server in a PID namespace that sacdfs can't see
  still isn't: see [the file server's process](../design.md#the-file-servers-process).

(whole original block; a shortened version stays in design.md)

- **Not on the first read of audio.** The first read of an open file that covers audio starts
  no read-ahead; the next one does. *Why:* a tagger walking a WAV file's chunks reads the
  header, then the data chunk's header 256 KiB later, which touches the first frame and looks
  like a continuing read; with read-ahead there, every tagged file converted seconds of audio
  (388 MB of image reads and 28 s of CPU for 186 files, against 0.16 s). A player or `cp`
  sends its next read at once.

(whole original block; a shortened version stays in design.md)

- **Not within a scanner's read of the head** (#78): nor does a read that ends within 1 MiB
  of where the first read of audio started (`HEAD_WINDOW`, which holds the 256 KiB above). A
  player's reads go past 1 MiB and start read-ahead there. *Why:* Roon's import reads each
  file's first 768 KiB, 36 KiB at its middle and the tag, then the next file. Read-ahead
  after that head decoded 150 frames (2 s) nobody read and held the decoder threads while
  the scan moved on. With 12 decoder threads, per 6-channel DST file: sacdfs CPU 141–177 →
  42–44 ms, the head's reads 15.5–19.2 → 7.1–7.9 ms, the whole file 17.4–21.6 → 10.3–11.1 ms
  (stereo DST CPU 60–84 → 46–50 ms; plain DSD 2.1–2.5 → 1.2 ms). *Why 1 MiB:* 768 KiB with
  room for scanners that read a little more. *Trade-off:* a player's first 1 MiB (6 to 8
  reads) is decoded on demand rather than ahead, as its first 256 KiB already was; a
  128 KiB read of 6-channel DST decodes about 5 frames, a few ms. *Alternatives:* stopping
  the read-ahead when the file is closed (it is one batch that starts at once, so most of
  it would already be decoded); decoding only part of the head (the head is decoded once,
  and it is the reads' own frames).

(whole original block; a shortened version stays in design.md)

  Three rules keep the heads from costing sequential reads (#456). A kept frame is copied into a
  slab of the pool that holds heads only. *Why:* a slab is unmapped only when empty, and kept
  heads, evicted last, held a slot in most slabs; a frame of another length (stereo against
  6-channel, DSD against PCM) then found no slab to map and evicted the read-ahead of the file
  being read, so `sha256sum` of every file of two real discs read 1.76 times the image data and
  took twice as long (4.76 GB in 39.7 s against 2.71 GB in 19.5 s). The copy waits until the
  pool maps more than half the cache (or an idle release keeps the heads): before that no slab
  is short, and a mount that reads a few small files, such as a scanner's, never pays the copy
  (#589). It moves 16 frames at a time under the cache's lock. And a reader that began at
  the file's start and read on past its head (a copy, a checksum) puts that file's head back
  among the other frames, as the first to be evicted, and keeps no tail. *Why:* every file such a
  reader read kept its head, so half the cache held heads no one would re-read, and three such
  readers at once evicted each other's read-ahead (five discs, DSF and WAV: 19.5 GB against
  12.7 GB). The #456 player opens its track past the start, so its heads stay. And while any
  reader past a file's head reads for throughput (a copy or a checksum, by its pace), and for 10 s
  after, the heads go back among the other frames and none are kept. A probe of a head is read as
  fast as a copy, so it does not count: the heads the warmer decodes after it must stay. *Why:* after a scan of five discs' heads, the heads of files no one
  was reading held half the cache, and three checksums read 19.6 GB against 12.9 GB without
  heads (14.2 GB with a quarter of the room left to heads, 13.1 GB with none). *Trade-off:* a
  player that plays from byte 0 does not keep its own track's head, and a player starting while
  a copy runs finds the album's heads only if the copy has not evicted them yet.

(whole original block; a shortened version stays in design.md)

- **The start of a track is decoded ahead in slices (#481).** A reader whose first read of audio
  was within the decode-ahead's frames below, and whose reads go on in order past the head
  window above, starts a *start-of-track decode-ahead*: one job that decodes the next frames into the cache, a
  slice at a time (two frames per decoder thread, doubling to 8 per thread), up to 8 s of audio,
  within a quarter of the cache. It goes at most 32 frames (a slice with fewer than 4 threads)
  past the furthest read; a read of frames it has not reached yet has it go on to its end and
  waits for its slice, up to 2 s, instead of decoding its own few frames. It ends at its end, when
  the reader jumps or closes, when no read comes for 0.5 s once it is ahead, or on an error;
  the read-ahead then goes on from where it got, and its first window goes in slices too; while
  that window is planned or runs no other is planned, and the next goes in slices too while the
  reader is within a slice of what is decoded and reads at less than 4 times real time (#456). At
  most two run at once per mount, and none starts while another reader plays (#363) or without a
  cache that holds its lead and a slice. *Why:* a player starting a track from stopped reads its
  first seconds as fast as it can, to fill its buffer. Before, its first 1 MiB was decoded read by
  read, and then a 2 s window in one batch, which the reads behind it waited for: on two slow cores
  decoding 6-channel DST at twice real time, a read waited a second, about half a second after
  playback began, and the first second of reads brought half a second of audio. Playback over SMB
  glitched for 5 to 7 s from a cold start on a 32-bit Atom NAS, though it held once running and
  after a pause (#456). Measured: [deployment](../deployment.md#starting-playback-on-a-slow-cpu).
  *Why not only from frame 0 (#456):* a player opens a file several times before it plays it,
  reading its head (1.5 MiB) and sometimes its tag, and closes it; that head stays in the
  kernel's page cache (sacdfs keeps the cache across opens), so the reads that reach sacdfs when
  it plays begin where those probes stopped, 1.5 MiB in, and the decode-ahead never started. A
  reader whose first read of audio is past the start is past the head only once it has read
  more than the kernel's first window (256 KiB) and the file's first 1 MiB of audio: a scanner
  whose head is partly cached still reads within it. A first read past the decode-ahead's end
  (a seek, or a replay whose first seconds the page cache still holds) starts none.
  *Why one window in slices at a time after it (#456):* on a 4-thread Atom converting 6-channel
  DST to WAV at about 1.07 times real time, the player was still right behind the decode-ahead
  when it ended at a quarter of the cache (5.3 s of audio with 64 MiB). A read halfway through
  the window in slices planned the next window as usual, decoded in one batch beside it; that
  batch took the decoder threads and the demultiplexer, and two reads waited about 1 s each for
  it. *Why the pace:* a copy on a fast CPU is always that close too, and in slices it read a
  whole 6-channel file 9 % slower; a player filling its buffer on a slow CPU reads no faster than
  it decodes. *Alternatives:* slicing only for readers not reading for throughput (a player
  filling its buffer at 1.5 times real time counts as one, and its wait came back on DSF);
  slicing for a fixed 8 s more (the wait moved to where that ended); letting the decode-ahead go
  on past its end while the reader is close (it would hold more of the cache than its bound
  says).
  *Why a look at the tag is not a jump (#456):* a player may read a DSF file's tag, after the
  last frame, between its head and the rest. Counted, it moved the reader's place to the end, so
  no later read was in order: neither the decode-ahead nor any read-ahead ran for that open file.
  A read of the last frame that jumps there now leaves the reader's place and any running
  decode-ahead as they were, and is not its first read of audio. *Why a probe's close still stops
  it:* a player reading the heads of a whole album to show it opens a dozen files as it starts a
  track; letting their decode-aheads run on would decode up to 8 s of each. What a probe decoded
  stays in the cache, and the playing open reads it from there (in the trace, its reads of the
  frames a probe had decoded half a second before were all hits). *Why the tail is not decoded
  ahead of a tag look:* in the trace, 24 of 237 opens of DSF files read the tail (4 KiB about 400
  bytes from the end: the last frame, 20 ms each, median) and 61 read the head; decoding the last
  frame at each head read would have decoded it 37 times for nothing to save 20 ms of a probe.
  A WAV file's tags follow its audio, so a look at them decodes nothing (0.1 ms).
  *Why from the reads, not the open:* SMB and NFS servers open files they then only stat, and a
  scanner opens thousands; the first read comes milliseconds after a player's open. *Why past
  the head window, not at the first reads:* starting after 256 KiB made a library import (768 KiB
  heads) cost 1.35 times the CPU with a 16-frame lead, and 4.6 times with a lead of two slices on
  12 threads; past the head it costs nothing there. *Why slices:* a read waits for its slice, not
  for a window, and slices of 8 frames per thread still decode at the batch's speed. *Why the
  lead is lifted while reads wait for it:* bounded by the furthest read, each slice was one read's
  few frames, and decoding fell to 1.4 times real time. *Why a jump or a close stops it, but not a
  reader judged to read for throughput:* a local player filling its buffer reads 4 MiB faster
  than 1.5 times real time and counts as one (`cp` reads its first 8 s in slices, then its long
  window). *Why the job takes its place when it starts:* a plan can be dropped unrun (`sacdfs
  verify` reads without read-ahead, and a read the watchdog answered first spawns nothing);
  reads wait only for a job that runs, and a plan not started within 0.5 s is made again. *Why
  reads take the demultiplexer first:* its lock is not fair, so a job of slices took it again
  after each one and a read behind it waited for the whole window; before each slice a job now
  waits, up to 50 ms, while a read of the file waits for it. *Trade-off:* a scanner that reads
  more than its head in order decodes up to 32 frames
  it may not read; a second player starting beside one that plays is not helped; a reader that
  stops reading without closing holds a request thread for 0.5 s.

(whole original block; a shortened version stays in design.md)

- **Players' start-up bursts on slow CPUs (#504, #503).** The decision: sacdfs recognises the
  situation and responds in general, rather than waiting for one player's log. It measures its
  own decoding speed, per kind of frame (DST for DSF files, DST and conversion for WAV) and
  channel count, from real decodes: the wall time of every batch of 4 frames or more, as a
  moving average (a quarter per batch). A WAV file's speed not yet measured is taken as its DST
  frames'. Where that speed is below `--start-burst` (3.5 times real time by default, mpv's rate
  while it fills its buffer), the machine is *slow* for that file, and:
  - the start-of-track decode-ahead decodes to its end (`--start-burst-secs`, 8 s by default,
    within a quarter of the cache) at once, instead of a slice past the furthest read: from its
    start for a reader that began past the start (a player's handle after its probe, #456), and
    once past the file's first 2 MiB of audio (`HEAD_SCAN`) for a reader from the start. It stops
    at a close or a jump as before, or when no read comes for 2 s. It does so only while no other
    reader has read a file's head in the last second (#512), and drops back to a slice past the
    furthest read when one does: a player that re-reads the album's heads as it starts a track and
    takes turns (its track's next read only after a re-read's reply) gets its track no faster
    than those re-reads, and on the Atom the run to the end made them 2 to 5 times slower.
  The heads themselves stay decoded on every machine since #508 (kept heads, above).

  On such a slow machine, a folder's heads are also decoded before the first start (#510,
  `src/warm.rs`): once the audio reads since the mount was last quiet were all of one file, from
  its start, past the kernel's read-ahead of a first read (256 KiB) and within its head (2 MiB),
  and the mount then has no read for 2 s, the other files of the same area in the same format have
  their first frames decoded as far as that probe read, one decoder batch (a frame per thread) at
  a time, and kept as heads, the probed file's last so that it is the most recent. Any read stops
  it after the batch in progress, and it does not start again until another probe. It stays within
  the heads an idle release keeps (`FrameCache::heads_budget`), and does nothing while the mount
  is short of memory. *Why:* the #456 player probes the track it shows as it lists the album, and
  the user starts playback minutes later; that first start then re-read every other head, all
  misses, about 4.5 s of the Atom's CPU before the track's handle opened. *Why only after quiet,
  and stop at once:* decoding heads beside a track starting made the player's stalls 0.7 to 1.3 s
  worse on Atom-speed cores (measurements for #510), so a start within 2 s of the probe is
  left as it was. *Why one file and past 256 KiB:* library scanners read every file of a folder in
  turn, and taggers (ffprobe, TagLib, Audio::Scan, MPD's scan) read less than the kernel's first
  read-ahead; Roon's import also reads the middle of the file, past the head. *Why as far as the
  probe read:* that is what the same player re-reads of the other files. *Trade-off:* about 3 s of
  an Atom-speed CPU per album probed and not played, and the heads stay in memory as before.

  A listing of a folder of track files warms it the same way, with no probe (#456, 0.7.2): once it
  has been the last such folder listed for 1 s and the mount has had no read for 2 s (or none
  since the mount), every file of the first listed file's area and format has its first 1.5 MiB
  of audio decoded, in order, within the same budget. A listing of another folder of track files stops it and moves it there;
  a listing of the same folder again warms it again, which costs nothing for heads still kept.
  *Cool-down (#593):* a client that keeps switching folders would otherwise keep the CPU on heads
  while the mount is idle. Each listing that arms the warming again (another folder, or the same
  one after it was warmed) within 30 s of the last such listing counts as a repeat. From the
  third arming in a run the folder must stay the last listed for the 1 s settle plus 2 s,
  doubling at each further repeat up to 32 s; a listing more than 30 s after the last arming
  starts the count over. So browsing a few albums costs nothing extra, while a client that
  cycles through folders gets at most one warming per 33 s. *Why no setting:* the figures only
  bound background work on an idle mount, and no client has needed another.
  Any read stops it as above. On a machine whose decode speed is not measured yet (no decode
  since the mount) the first batch is four frames, enough to measure it, and warming stops there
  on a machine at or above the start burst. *Why:* in the reporter's `-vv` log of a start right
  after opening the album, the player listed the folder (22 s and again 3 s before play) and probed
  nothing, so the probe rule never fired. On play it read the head and tail of every file, one
  file at a time, taking turns with its track; each of the 128 KiB re-reads decoded (99 to 193 ms
  on average per second of the start, up to 600 ms), and for 7.4 s the track got 0.56 to 0.93 s
  of audio a second, the stutter heard. Waiting a minute in the folder gave a clean start. *Why
  1.5 MiB:* that player re-reads 12 reads of 128 KiB of each file (1572772 bytes of audio); 12
  heads of a 6-channel album take about 18 MiB of the heads' budget. *Why settle 1 s:* that
  player lists the folder's parent and siblings around the folder it shows, within a second, and
  ends with the one it shows. *Trade-off:* a client that only lists folders, on a slow machine,
  costs about 1 s of CPU per 6-channel head for the last folder it listed and then stays idle;
  a library walk warms only the folder it listed last, when it pauses. A start sooner than about
  the warming time after the listing still gets the heads warmed so far, in the order the player
  re-reads them. With `--format both` only the format of the folder's first file is warmed.
  *Measured (stall gate, i686 build on two Atom-family Gracemont cores at 41 to 43 % quota, 3
  rounds, `zidoo-start-dsf`):* listed 20 s before the start, stalls in the first 15 s went from
  2.5 to 2.8 s to none, re-reads from 77 to 79 ms to 18 to 21 ms, and the track opened after
  0.2 s instead of 3.0 to 3.2 s. Started at once after the listing, it is unchanged. Listed 3 s
  before (about 1 s of warming, one or two heads), the track opened 1.6 s sooner and stalled
  0.4 to 0.7 s more of the 15 s after it opened, within the gate's margins.

  On any machine, a reader whose reads all end within the file's first 2 MiB gets no read-ahead
  while another file's decode-ahead runs or another reader plays, and a reader from the start of
  a file does not start its decode-ahead within that head while another file's runs; it may once
  the other's ends, or once past the head. A reader from the start of a file also gets neither
  within its head while another file's head was read in the last 2 s, by a reader open or
  closed since; and a read whose frames are all in the cache does not wait for the file's
  decode-ahead.
  *Why the other heads (#456, round 5):* from its second start on, the user's player re-read the
  heads one file at a time, each closed before the next opened, and opened its track only after
  five to seven of them, so no file was starting while most were read. Each re-read past the
  first 1 MiB started its own decode-ahead and waited for it, about 250 ms per file on the Atom
  though the kept heads held every frame it read, and each of those decoded 24 frames past the
  head after its file closed. The track opened 1.5 to 1.9 s after the probe, and once its own read
  of a kept head waited 2 s behind two such decode-aheads. *Why closed readers count:* the next
  file is opened 20 to 100 ms after the last one closes. *Why 2 s, not the 1 s of #512:* with the
  heads not decoded, a file's head took up to 1.4 s on cores held to the Atom's speed, and with
  1 s the next file's reader started its decode-ahead anyway, early enough to escape the rule
  for a file starting. A look at a file's tag counts as a read of its head.
  *Why:* in the user's traces from a 32-bit Atom NAS (#456), the player re-read the heads of an
  album's 24 files (1.6 MB of each DSF, 0.6 MB of each WAV, and the tag) whenever it started a
  track. Each head of a file not yet playing started a decode-ahead (decoding up to 3 s of that
  file's audio until the close) or, beside a playing track, read-ahead of 16 to 150 frames (up to
  1.5 s of CPU): the 20 refusals marked "another reader plays" in the first trace were all such
  heads of other files while a track played, correctly refused under #363, and none was the start
  of a track played. A rescan decoded 11 to 26 MB again (3 to 7 s of the whole CPU) while the
  track starting needed it (#508 keeps those heads; a mount's first start still decodes each
  once). *Why measured and not a setting:* the same build runs on
  desktops that decode 6-channel DST many times faster than it plays and on the Atom at 1.8 times
  (1.07 for 6-channel WAV); a machine fast enough changes nothing but the head rule, and a
  measured rate follows the load it is under. *Why 3.5:* the fastest sustained start the player research
  traced (mpv, 30 s at 3.5 times real time); FFmpeg's `-re` bursts 0.5 s. It is an option because
  other players' bursts are not measured yet. *Why the decode-ahead goes to its end at once on a
  slow machine:* a player that fills its buffer faster than the machine decodes waits for every
  frame not decoded ahead, and in the traces a player busy with its rescan read its track slowly at
  first and asked for more later, when the decode-ahead had stopped a slice ahead. Measured, it is
  neutral: replays of the traces and players reading at 3.5 times real time did as well with
  `--start-burst 0`, since a CPU slower than the player can only serve it at its own speed; the
  head rule is what saved CPU (16 to 27 % in the replays with re-reads). It stays, bounded, as the
  place for the burst sizes still being measured on real players. *Why not
  within the head of a reader from the start:* that is how the rescans and the probes read, and
  they close a moment later.
  *Alternatives:* decoding the first seconds of a file at its probe (the probe of the file about
  to play reads exactly like the rescans of the 23 others; in the traces of an album's start it
  came 1.7 s and two files before the play handle, and at the next track the play handle came 0.08
  to 0.4 s after the probe's close, so keeping the probe's decode-ahead going through that gap
  gains at most that, against up to 8 s of decoding for every head); requiring the longer head
  before a reader from the start begins its decode-ahead on a slow machine (measured: worse for a
  DSF probe followed by its play handle, whose first reads the probe's decode-ahead had decoded;
  audio held after 2 s fell from 3.2 to 2.7 s); keeping decoded heads in a file on disk, so that
  a mount's first start finds them too (not done: [deployment](../deployment.md#starting-playback-on-a-slow-cpu));
  rules per player.
  *Trade-off:* a second player starting beside one that plays reads its first 2 MiB without
  read-ahead; on a slow machine a reader that reads past 2 MiB and stops without closing has up to 8 s decoded for nothing
  (it stops after 2 s without reads); the speed is only known after the first decodes, so a
  mount's first start is served as on a fast machine.

### From: Kernel caching

*Measured* with the kernel's `fuse:fuse_request_send` tracepoint through the container's Samba 4.24.7
and the Linux kernel client, 95 images, 2,412 entries: a first `ls -lR` 6,897 requests on 0.4.1 and
1,765 after, a repeat 30 s later 6,469 and 1,555 ([deployment](../deployment.md#what-a-listing-costs-over-smb)).

### From: Kernel caching

*Measured* with fuser's request log through the container's Samba 4.24.7 (the Linux kernel client in a
VM, 93 images with their art, 357 folders, 2,484 entries): an `ls -lR` repeated 30 s later costs 2,776
requests on 0.5.0 and 2,010 now, a stat-only rescan 2,345 and 1,582, with the same names, sizes, times and
bytes ([deployment](../deployment.md#what-a-listing-costs-over-smb)).

### From: Kernel caching

Measured with fuser's request log on a 24-track area: three `stat`s of
  each of four missing names sent 3 `LOOKUP`s each before, 1 after.

### From: Kernel caching

about 4 µs each (10 runs of `ls -lR` over the corpus's 1245 entries: 27 ms against
  22 ms, debug build).

### From: Kernel caching

A Roon
    force rescan through the container's Samba, counted with fuser's request log, sent
    21,767 `GETXATTR` on rc.4 (19,483 for `security.capability`, about 3.4 per file, and
    1,142 each for `system.posix_acl_access` and `system.posix_acl_default`), 35,892
    requests in all, against 0 `GETXATTR` and 14,970 in all on rc.3; an hour with no scan
    still sent 1,314. `LISTXATTR` stayed at 0 on both. On the corpus, `getfattr -n` on every
    file sends one `GETXATTR` per call with `ENODATA` (914 for `security.capability`, 1245
    for `user.x` each pass) and 1 in all with `ENOSYS`. A local `smbclient` listing and read
    did not show this: it does not take those paths.

### From: Kernel caching

*Measured* with fuser's request log on the corpus (914 files, 331 folders): a `stat` and
    `open` of every file, twice, sends no xattr request; `ls -lR` and `getfattr -R -d` send
    1245 `LISTXATTR` each and no `GETXATTR`. 

### From: The NFS front end (#420)

Through
  0.7.2 the archives held binaries signed ad hoc by the linker (which Apple Silicon needs to
  run them) and nothing more. The options

### From: The NFS front end (#420)

The release job would import the
    certificate into a temporary keychain, sign with the hardened runtime and a timestamp, and
    send each archive to `notarytool` with an App Store Connect API key, all three kept as
    secrets.

### From: Concurrency

on a 20-thread hybrid CPU, 6-channel DST reads retired about 3.3T instructions for
  about 1.8T of decoding, and

### From: A stalled source (#63, #72)

Measured on the bench images (186 files, a desktop test machine, under the bench
  lock, two runs each): a cold walk of the whole mount, every lookup, listing and TOC load,
  took 11.4 and 12.6 ms before, 14.0 and 12.2 ms after; a warm `stat` 0.91 and 1.29 µs
  before, 1.28 and 1.29 µs after. Both within the noise.

### From: A stalled source (#63, #72)

A soak found it: 1 read of 320,656 on a healthy disc
  failed with `EIO`, in the same second as a stall.

### From: A stalled source (#63, #72)

Up to 0.4.1, on 2 decoder threads with clients looping
  `read()` on the stalled image: 8 WAV clients at the default 30 s timeout reached 64 threads in
  362 s, 8 clients at a 2 s timeout in 23 to 26 s in either format, and 1 WAV client at 2 s in
  142 s; healthy reads then failed. Now each

### From: A stalled source (#63, #72)

This audit noted that the PCM path demultiplexed inside the pool, holding a decoder thread on a stalled source, and missed that a thread waiting in the pool can take up such a job on top of another read; the PCM path now demultiplexes on the request thread, so

### From: Open images

4 % of the corpus plain-DSD row of the by-mount
  benchmark and nothing a real track shows (#589).

### From: Deployment on a NAS (the container)

Since 0.6.4 (#386) the container drops

### From: Start-up on a NAS

Most people who start sacdfs by hand run it on a NAS over SSH, and are not Linux users. The
first problems they meet used to end in messages that pointed the wrong way: without FUSE
loaded (Synology DSM before `modprobe fuse`) sacdfs said `cannot mount on /volume1/sacd: No such
file or directory`, twice, blaming a folder that exists; the "still mounted" hint suggested
`fusermount3 -u`, which ADM, DSM and QuTScloud don't have; and a root mount without
`--allow-other` worked for root while every share and app got "Permission denied", with nothing
in sacdfs's log.

A mount that fails in the background was printed twice: by the waiting parent, which the
daemon tells, and by the daemon itself, whose standard error is still the terminal then. The
daemon now stays quiet once it has told the parent.

### From: Release binaries and image

  Measured on the benchmark host (real discs, stereo area read straight through a fresh mount,
  `--index-cache off`, image warm in the page cache, 6 alternating rounds, medians, ratio to the
  glibc 2.28 build of the same commit; peak = the sacdfs process's VmHWM). The served bytes were
  identical across all builds:

  | | DST, DSF | DST, WAV | plain DSD, WAV | plain DSD, DSF | peak MiB |
  |---|---|---|---|---|---|
  | glibc 2.28 build | 8.52 s | 9.38 s | 7.74 s | 2.54 s | 43-59 |
  | **glibc 2.17 build (zig)** | 0.99x | 1.00x | 1.03x | 0.91x | 43-59 |
  | static musl, musl's malloc | 1.29x | 1.25x | 1.31x | 2.58x | 40-55 |
  | static musl + mimalloc | 1.00x | 1.00x | 0.95x | 0.93x | 161-273 |
  | static musl + jemalloc (1 arena, decay 0) | 1.05x | 1.05x | 1.34x | 1.92x | 45-70 |

 (an earlier round, on UBI 10 and UBI 8 builds, gave 1.3 to 1.65)

 and the first version (0.4.0) is published by hand

### From: Discs without text

 `golden_dsf_corpus` hashes paths and header sizes, so
  its value moved without a version bump, this once; the audio was compared with 0.4.0's on the
  pull request.

### From: Looking tags up

  least). *Measured:* on 60 real discs with their text hidden, of 100 media whose titles agreed with
  the disc, 72 were within the first limits chosen (6 s, 3 s) and 90 within these; the worst track
  was 10 to 20 s off on 15 and over 30 s on 4, and many were off by a similar 2 to 5 s on every track,
  which is what a different split of pauses between tracks would give (the cause wasn't checked). Releases with other tracks were over 60 s off. Going from 6 s and 3 s to
  15 s and 5 s took discs with at least one matched area from 35 to 44 of 60, every one right by hand; by
  name, on 30 discs, 4 s and 2 s to 6 s and 3 s took them from 11 to 15, and wider gained none. *Not
  measured:* the limits for durations alone, since the run ended before that step, on the service's
  503s. *Trade-off:* a wrong release with the same number, the same track count and tracks within
  15 s would pass; none was seen. Real discs still refused: 16 of 60, 8 with no release found, 5 on ISRCs
  that disagree and 3 on durations.

 (it was cut to 60 s, which asked early)

### From: Looking tags up in the background


  The maintainer delegated the split.

### From: Testing

- **Fuzzing (#161).** `fuzz/` has cargo-fuzz targets for what sacdfs adds on top of the
  library: tags files, sidecar paths, names, disc text, the tag and header writers, the tree, the
  `verify` readers and reports, MusicBrainz responses, the NFS server's decoding (`nfs_rpc`), and the audio read path (`read_path`, #390); fuzz/README.md lists them.

- **The corpus.** Integration tests run against the synthetic CC0 conformance corpus of
  [sacd-spec](https://github.com/dsd-toolbox/sacd-spec) (copied into `tests/corpus/` with its
  licence). `tests/corpus.rs` reads every case through the tree and readers without
  mounting, twice: with the default seeking, and with every read that does not continue its
  cursor starting a new one, provisionally wherever the library allows (`Tuning::exhaustive`),
  and no frame cache, so that seeking is exercised on the small corpus images too (hostile
  timelines included), and reads every frame of every file alone from a fresh reader. `tests/mount.rs` mounts the corpus with the binary, reads every file through
  the kernel and compares per-channel hashes with the corpus manifest, then remounts and
  compares scattered reads on fresh opens; it also checks background mode, read-only refusal
  and unmounting by SIGTERM and SIGINT.

- **Persistent seek index:** unit tests of the file format (round trip; another size, mtime,
  path or area shape misses; every single damaged byte and every truncation is rejected; an
  area over its bound is not written; proptest of random and damaged files, with the checksum
  recomputed after the damage so that the parser itself is fuzzed), of the directory (private
  mode, LRU trimming, symbolic links and oversized files not read). `tests/index_cache.rs`
  saves the seek hints of a straight read and seeks into every corpus case, then reads every
  frame alone and random ranges with them loaded, each frame also from a fresh tree so that
  only the loaded index is known, and requires the bytes of a straight read; the same with
  damaged entries (proptest of the saved indexes' bytes changed at random) and with a stale one
  (audio sectors moved under an entry with the image's path, size and mtime), which must cost
  only speed; and a changed size or mtime misses. `tests/mount_index.rs` mounts, seeks,
  unmounts, remounts and seeks again through the kernel: the same bytes, with no more calls to
  the image and no more bytes read (on the small corpus image a cold seek is already one call).

- **Against scarletbook's exact reading:** `tests/library_index.rs`: every frame and random
  ranges of every corpus case read through sacdfs equal reads through a complete library index
  and a straight library read; provisional library readings on an image made for it (late audio
  sectors written again near an area's start) differ from the exact ones and are all refuted;
  an ignored test, `real_discs`, does the same on local real discs (`scripts/real-discs.sh DIR`).

- **Open images:** unit tests of the handle cache (reuse, the bound, idle closing, a new
  handle after a change of size, of modification time or of the file, and none within the
  check interval). `tests/handles.rs` walks the whole corpus with at most 3 images open,
  reading every file whole and then pieces of all files interleaved (so that handles are
  closed and opened again mid-file), and requires the bytes of a walk with every image open
  and never more than 3 image descriptors in `/proc/self/fd`; and mounts the corpus with
  `--max-open-images 2`, reads the start, middle and end of every file through the kernel,
  and checks sacdfs's own descriptors.
- **Concurrent reads:** `tests/concurrent.rs` reads every file of every corpus disc on 4
  threads per disc at once (each with its own readers, in another order and piece size), all
  discs together, every read searching, no frame cache and at most 2 images open, and
  requires the bytes of a straight read.

- **WAV files:** `tests/wav.rs`, every check written against the converter's API only, so that
  it holds for any converter whose output for a frame depends only on that frame and its two
  neighbours. At every rate, every WAV file of every corpus case parses (RIFF, fmt, data,
  INFO, ID3), has the exact size, channel mask and sample count, carries the DSF file's tag,
  reads the same in odd chunk sizes, and holds exactly its positions of a reference stream of
  the whole area (scanned from the area's first sector and converted frame by frame with a
  fresh converter); the area's files concatenated equal the same positions of that stream
  (gapless). Random ranges (proptest) and every frame on its own, with the exhaustive search
  and no cache, equal the straight read. Listing and reading the header and tags of every file
  reads no audio sector and fills no cache; a sequential read makes about as many calls to the
  image as the DSF file's. `tests/mount.rs` reads every WAV file through the kernel and
  compares it with the library, and checks `--format` and `--pcm-*`. An ignored test,
  `real_discs`, runs the stream check on local real discs (`scripts/real-discs.sh DIR`).

- **File identity:** unit tests (`src/ident.rs`, `src/tree.rs`): the bit layout; a pinned key;
  forced collisions, which fall back the same way whatever the walk order; the same numbers on
  every tree, listed in any order; the same numbers for images, areas and files with and
  without `--flatten`; every number found from a fresh tree that knows only the number,
  opening only the images on its way, and numbers that name nothing not found; PCM options
  change the WAV files' generations only; a changed mtime changes every file's generation.
  `tests/export.rs` mounts through the kernel: the whole corpus has distinct numbers, the same
  after a remount, and with `--flatten` the same for what is still shown; directory handles
  (`name_to_handle_at`) kept across a restart of sacdfs open again (`open_by_handle_at`, which
  sends `.` and `..`) and list the same entries; file handles kept across a restart read on
  where they were, and a changed image's go stale. Opening file handles needs
  `CAP_DAC_READ_SEARCH` in the initial user namespace, so CI's `nfs` workflow runs these tests
  as root; directory handles also open in a container (`--cap-add DAC_READ_SEARCH`).

- **NFS export:** `tests/nfs-loopback.sh` (CI, in a privileged Fedora container with the
  runner's nfsd) exports a mount with the kernel NFS server, mounts it over loopback NFSv3,
  reads half of each of several files through open descriptors with `O_DIRECT` (so no read
  is answered from the client's cache), restarts sacdfs, and reads the rest through the same
  descriptors; then changes an image and requires `ESTALE` from its open file.
- **Container:** the `container` workflow builds the image, serves the corpus, mounts it over
  SMB and NFS with the kernel clients from a client container, and checks every track's
  per-channel hashes and every WAV header (`deploy/check-share.py`); a second run checks user
  access (guests refused), `--format dsf` and `--flatten`; in between, a client reads half of
  a file over each protocol, the container restarts, and it reads the rest through the same
  open file.
- **Real discs** (locally, not in CI; the discs can't be published). The same per-channel
  SHA-256 check over the `Stereo` and `Multichannel` directories of five real discs, against
  reference hashes made from `pysacd-extract` output: 93 of 93 tracks in 7 areas identical,
  with no warnings logged. Their WAV files: all 93 equal their positions of a reference
  stream of the whole area (`real_discs` in `tests/wav.rs`); FFmpeg (`ffprobe`) and Python's
  `wave` read all 93 at every rate, with the expected duration, rate, channels, layout
  (stereo, 5.0, 5.1), `pcm_s24le` and tags; libsndfile reads every WAV file of the corpus,
  its samples equal to the raw bytes; a sparse 4.76 GB six-channel RF64 file reads in FFmpeg
  and libsndfile.

### From: Leaks

the maintainer asked that CI not take too long. The test
    takes about 14 s on the CI runners, and the `tests` job grew from 2 min 23 s to
    2 min 51 s on main to 3 min 12 s on the PR's first run. That is under the 1-minute budget
    the maintainer set.

- **Found: every WAV file's header was kept whole in memory**, 256 KiB per listed WAV file,
  almost all of it the `JUNK` padding's zeros. massif put 522 MiB of a 40-minute soak's 635 MiB
  heap at `wav::header`. The fix landed through #150 at the same time, so this PR has none. On
  the five gate discs (93 WAV files), the resident memory after listing everything fell from
  32.3 MB to 8.8 MB, which is about 5 GB less for a 1,000-disc library after a full scan.
- **Found, filed and fixed separately: #153.** Nodes, and with them discs, of removed or
  renamed images stayed in the tree for good. With every added album under a new name, the
  soak grew from 135 to 394 MiB in 19 minutes. *Why not fixed here:* it needed a design
  change in the tree, in another branch; #163 fixed it. The soak's default churn (a new name
  for every added album) covers it from then on. `--churn-slots K` (names reused) checks
  everything else in isolation.

### From: Oldest distributions


- mount with `-f` and in the background, then with `--allow-other` in both modes (first
  refused without `user_allow_other` in `/etc/fuse.conf`, with fusermount3's message, then
  set);
- the listing (24 files: names and sizes) and SHA-256 of a stereo DSF file, its WAV file
  and a multichannel DSF file, equal to the same files read on a current system from the
  same image; through `--allow-other` mounts, read as root; a private mount refuses root;
- SIGTERM while a file is open (4 MiB read through it): the mount is detached at once,
  sacdfs serves the open file until it is closed, then exits; with the file kept open past `--stop-grace`, it exits after the grace, the file then fails, and the mount point is a plain directory (`mount::a_held_open_file_does_not_keep_sacdfs_after_sigterm`);
- `fusermount3 -u`: sacdfs exits;
- the INIT negotiation from fuser's debug log (`RUST_LOG=fuser::session=debug`).

| Distribution | Kernel | `fusermount3` | glibc | INIT: enabled | Result |
|---|---|---|---|---|---|
| RHEL 8.10 | 4.18.0-553.el8_10 | 3.3.0 | 2.28 | `ASYNC_READ`, `EXPORT_SUPPORT`, `BIG_WRITES`, `MAX_PAGES` | 21/21 |
| Fedora 29 | 4.18.16-300.fc29 | 3.6.2 | 2.28 | `ASYNC_READ`, `EXPORT_SUPPORT`, `BIG_WRITES` | 21/21 |
| Debian 10 | 4.19.0-27-cloud | 3.4.1 | 2.28 | `ASYNC_READ`, `EXPORT_SUPPORT`, `BIG_WRITES` | 21/21 |
| Ubuntu 20.04.6 | 5.4.0-216 | 3.9.0 | 2.31 | `ASYNC_READ`, `EXPORT_SUPPORT`, `BIG_WRITES`, `MAX_PAGES` | 21/21 |

### From: Looking tags up in the background (the order of the AcoustID work)

(whole original block; a shortened version stays in design.md)

- **Why now, before the AcoustID phase.** The plan put the in-process worker after phase 3's soak
  numbers; its MusicBrainz part was scheduled first. *Why:* that soak bounds
  fingerprinting, which decodes audio for seconds of CPU per track. The MusicBrainz worker decodes
  nothing: it reads TOCs and makes at most 1 request per second. *Alternative:* wait for phase 3.
  *Trade-off:* the in-process AcoustID switch still waits for its soak, and the worker will gain it
  only then.
- **The in-process AcoustID switch (`--musicbrainz=acoustid`, step 2).** The worker takes
  an optional `acoustid::Session` and calls the same `fetch_one` as `tags fetch --acoustid`, so
  the bounds are that command's: one disc and one `fpcalc` at a time, 120 s of PCM per track, the
  daily budget and its state in the tags directory (shared with the command), the request pace
  and retries. Added for the mount: before each track it waits until no client has read audio
  for 10 s (`Reader::read_traced` notes each read: one monotonic clock read and at most one
  relaxed store per 100 ms), and a disc the budget leaves out is kept as `deferred` in the
  worker's state and looked at again after a day rather than 30. *Why per track, not per second
  of audio:* a track's decode is bounded (120 s of audio, seconds of CPU at nice 19 and idle I/O)
  and stopping it midway would throw its fingerprint away. *Basis:* the project accepted the mock
  soak (`scripts/soak.py --acoustid-every`) as step 1's soak for the pipeline; the real service,
  an application key and real discs remain unmeasured and are written as such in the user guide
  and the changelog. *Undo:* drop `acoustid` from `parse_musicbrainz`; nothing else is reached.
- **AcoustID fingerprinting is a separate piece of work, not part of 0.6.0.** *Why:* it needs two things that are not code: an AcoustID API key
  (an external account), and a Chromaprint source. The choices are the C library (a new native
  dependency, against the glibc-2.17 baseline), `fpcalc` as a run-time program, or a Rust port. Each
  needs a decision of its own, and a soak that proves the project's CPU, memory and thread bounds
  before the in-process switch. The other lookups already match the discs in the real-disc sample that
  carry no text (19 of 21, by number), so the fingerprint is a last resort for a small group.
  *Alternatives:* ship `tags fetch --acoustid` now with `fpcalc` required on `PATH` (rejected: nobody
  can use it without a key, and the dependency choice would be made by default); keep the lookup work open
  (rejected: it would hold a milestone for the last 5% of discs). *Trade-off:* a disc with no number,
  no usable name and no matching durations keeps its generated names (`Track NN`, folder-derived
  album) until fingerprinting ships; hand tags (`tags import`, beets-pysacd) still work for it.

### From: PCM conversion (why scarletbook-pcm, 0.2.0 to 0.8.0)

(whole original block; a shortened version stays in design.md)

**Why scarletbook-pcm.** The decision was to keep scarletbook-rs's clean converter, measure it against sacdfs's own, and switch when it is within the 15 % offload leeway and meets the targets above.
- **0.5.2 did not:**
  - it was 33 to 46 % slower with the default filter;
  - its wide filter folded 88.2-96 kHz back below Nyquist at 176.4 kHz;
  - its 30 kHz filter stopped from 38 kHz;
  - DSD silence did not convert to exact zero.
- **0.5.3 fixed all four** (scarletbook-rs#170 to #173), so sacdfs's own converter, about 1 600 lines, was deleted.
- *Alternative:* keep sacdfs's converter (ported from pysacd's), which has a flatter pass band (±0.00003 against ±0.004 dB) and a 4 dB lower noise floor. Both differences are far inside the targets (a measurement, not a listening test), and the code would be maintained twice, which the project wants to avoid.
- *Trade-off:* the WAV files' samples changed (by less than -72 dB against the signal in the audio band), so their output version moved to 3 ([identity](../design.md#file-identity-and-nfs-export)): new mtimes and generations, so copies and library scanners pick up the new bytes.

### From: Memory: the defaults from the limit (the first decision, 16 MiB up to 512 MiB, and its revision)

(whole original block; a shortened version stays in design.md)

**The defaults from the limit.** Cache 16 up to 512 MiB (below 256 MiB, see the revision below). *Decision:* the project's
rule after the fix for scans: with the fix, 8 no longer buys a player's safety, so the default is 16 if
16 holds the player (real time, under 1 s behind) and a scan alone stays within 5 % of 32, otherwise 32
everywhere. Measured with a 6-channel WAV player beside whole-file WAV scanners and a scan alone, at
2 cores with 256 MiB and at 4 cores with 512 MiB (table in [notes/design-history.md](#from-memory-the-defaults-from-the-limit)):
the player held real time at 16 in every case, and a scan alone ran as fast as at 32.

Both conditions held, so 16. *Alternatives:* 32 everywhere (no faster alone, about 16 MiB more); 8, the
earlier default (scans 18 to 28 % slower than 32 with the fix, 2.4 to 2.6 times slower before it, which
it needed then: without the fix, a player held real time at 8 and fell to 0.34 to 0.96 at 16).
*Trade-off:* beside a player, four scanners on 4 cores read 12 % less between them at 16 than at 32
(71.5 against 81.3 MB/s). Limits above 512 MiB keep 32; they weren't measured. Threads at one per 64 MiB, at least 2: each costs about 3.7 MiB. With no limit, these
defaults don't change.

**Revised: 16 only below 256 MiB**. The scans above were local. Through Samba and the Linux
kernel SMB client, whose concurrent reads arrive out of order, the same rule fails at both limits:
a whole-file WAV copy alone was 15 % slower at 16 than at 32, and four copies beside a player 18 %;
on 2 slow cores at 256 MiB beside four copies, the player's worst read was 3.4 s at 16 against
1.0 s at 32, with 23 % more CPU, because frames were evicted before they were read. So, by the rule, 32 from 256 MiB up. *Trade-off:* about 16 MiB more
resident (45 against 62 MiB peak in the 256 MiB runs), which the memory watch gives back above
85 % of the limit. *Not measured:* limits below 256 MiB, which keep 16, and large libraries at
256 MiB with the larger cache.

## See also

- [Design](../design.md)
- [Performance measurements](performance-measurements.md)
- [Engineering notes](README.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).

### From: Read-ahead (DSF header read and what the kernel sends; options as first written)

**What a DSF header read still costs, and why it stays.** The 256 KiB the kernel reads hold
the track's first frames (about 28 in stereo), and the first page itself holds 4004 bytes of
the first frame, so a DSF tag walk reads audio sectors: 3.7 calls to the image per file on
average, all at the track's start. The options were measured:

- *Answer the header from a cache of track-start audio:* the kernel never asks for the header
  alone. With `max_readahead` at 4, 16 or 64 KiB or the default 128 KiB, it still asked for
  128 + 128 KiB on a 4 KiB read at offset 0; only 0 changed it (4 KiB requests, 11 times as
  many for the walk), which would also take read-ahead from every player and `cp`. A cache
  would therefore need about 28 decoded frames per track, about 256 KiB: some 3 GB for a
  thousand discs, against the seek index's 32 MiB, and it would not help the first walk of a
  library anyway.
- *Detect header-only reads and serve the audio part lazily:* the request is the same 128 KiB
  whether a tagger asked for 4 KiB or a player for 128 KiB, so there is nothing to detect; and
  a page must be answered whole, since a short reply tells the kernel the file ends there.
  `direct_io` would pass the reader's own size, but turns off the page cache and the kernel's
  read-ahead for every reader.
- *Accept the rest:* chosen. The WAV files hold no audio in their first 256 KiB (the `JUNK`
  chunk), so their header and tags still read nothing.

**What the kernel sends.** sacdfs asks for 1 MiB of read-ahead (`MAX_READ`), and the kernel
grants the 128 KiB it offered, so reads through the page cache arrive 128 KiB at a time whatever
the reader asks for. Only
root can raise it, by the mount's `/sys/class/bdi/*/read_ahead_kb`; that is untested, so nothing
here recommends it. Other options, measured on a trivial pass-through file system of the same
bytes, or ruled out:

- *`direct_io`:* passes the reader's own size, and reads to `/dev/null` took 0.40 s at 1 MiB against
  0.58 to 0.61 s through the page cache at 128 KiB or 1 MiB. But `cp` to a real file gained
  nothing (0.74 against 0.67 s to NVMe), and it turns off the page cache for every reader, a
  player's re-reads and NFS and SMB servers on top included. Not taken.
- *FUSE passthrough:* maps a FUSE file onto a backing file byte for byte, and DSF bytes are not
  the image's. It also needs root. Sidecar files could use it, but they aren't what's slow.
- *Splice:* fuser 0.18 replies by `writev` and has no way to reply from a pipe, and the kernel would
  copy into the page cache anyway. Not measured.

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
