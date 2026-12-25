[sacdfs](../README.md) › [Documentation](README.md) › sacdfs user guide

# sacdfs user guide

How to use sacdfs once it is installed: mounting your images, what appears, playing from the
mount, the options you will use, and what to do when something goes wrong.

Other pages cover what this one leaves out: installing is in the
[install guides](install/README.md), running the container on a NAS in
[deployment.md](deployment.md), your own tags and MusicBrainz lookup in [tags.md](tags.md), and
checking extracts before you delete them in [verify.md](verify.md).

## Quick start

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
mkdir -p ~/sacd
sacdfs ~/music/sacd-images ~/sacd       # returns once mounted
ls ~/sacd/"Some Disc"/Stereo
mpv ~/sacd/"Some Disc"/Stereo/"01 - First Track.wav"
fusermount3 -u ~/sacd
```

`~/music/sacd-images` is one `.iso` image or a directory searched recursively for them.

*You should see* each track of the disc twice, as `NN - Title.dsf` and `NN - Title.wav`
([what the mount shows](layout.md)).

Add `-f` to stay in the foreground and see the log, `--flatten` to drop the folders that hold
nothing but one image, and `--format dsf` if a library scanner should see only the DSF files.

## Playing

Any player that reads DSF or WAV files can play from the mount: open the track files in
`Stereo` or `Multichannel`. Music servers and network players read the mount through your
file sharing (SMB or NFS) or run on the same machine. [clients.md](clients.md) has the
settings for each player and music server. Point a program that reads every file of a library
(a scanner, a loudness analysis) at a mount with `--format dsf`
([library scanners](#library-scanners)): it would otherwise convert every WAV file.

## Options

```text
sacdfs [OPTIONS] SOURCE MOUNTPOINT
```

`SOURCE` is one image file, or a directory that is searched recursively for `*.iso` files
(any case); symbolic links to files are followed, links to directories are not.
`MOUNTPOINT` is an existing directory. [options.md](options.md) lists every option in a table;
this section says what they do in use. `sacdfs --help` leaves out the
[tuning options](options.md#tuning), whose defaults size themselves.

**Where it can mount.** sacdfs reads the images through their paths, so none of them may be
inside its own mount: reading one would send sacdfs a request it waits for itself, and the
mount would hang beyond what even `kill -9` can stop. So sacdfs refuses, before mounting:
- a `SOURCE` that is `MOUNTPOINT` or inside it (`sacdfs X X`, `sacdfs X/sub X`), symbolic
  links resolved;
- a `MOUNTPOINT` inside `SOURCE` that holds images (an empty one is fine:
  `sacdfs ~/Music ~/Music/sacd`);
- an `--index-cache` directory inside `MOUNTPOINT`. If the default cache directory is inside
  it (a mount point at your home directory), sacdfs mounts without the cache and warns.

An image that is a symbolic link resolving into `MOUNTPOINT` is skipped during the scan, with
a warning that names it.

A `MOUNTPOINT` that is not empty is allowed, as FUSE 3 allows it, with a warning: its files are
hidden while sacdfs is mounted.

The mount is listed as `sacdfs` (in `df`, `mount` and `/proc/mounts`), not under the source
path: any character in the path, a comma included, is then safe. `-v` logs the source.

**Running.**
- Without `-f` (`--foreground`), sacdfs returns once the filesystem is mounted and keeps
  running in the background, logging nowhere unless `--log-file FILE` is given (or under
  systemd, where standard error is the journal and is kept); with it, it stays in the
  foreground and logs to standard error.
- `-v` logs what sacdfs found (image counts, images and tracks not shown and why, areas
  without a defined speaker layout, and at exit how many reads of the images it made); `-vv`
  logs debug detail. `RUST_LOG` (for example `RUST_LOG=sacdfs=debug`) overrides both.
- `--allow-other` lets users other than the one who mounted read the files, which a media
  server running as its own user, or an NFS or SMB server sharing the mount, needs. It is the
  default when sacdfs runs as root (the mount is read-only; the reasons are in
  [design.md](design.md#other-users-on-by-default-as-root)), and `--allow-other=no` turns it
  off. For other users it stays off unless asked for, and FUSE allows it only with
  `user_allow_other` in `/etc/fuse.conf`.

**Speed and memory.**
- `--threads N` sets how many threads decode DST frames and convert frames to PCM; `0` (the
  default) is one per CPU. On a machine that has other work to do, fewer threads keep sacdfs
  from crowding it out while a file is read quickly (`cp`); a player reading in real time
  needs a small part of one core.
- `--cache-mb N` (default 32, or 16 under a memory limit below 256 MiB) bounds the cache of
  decoded DSD frames and converted PCM frames, which DSF and WAV reads share. It is sacdfs's
  main use of memory, whatever the number of open files. With the default and a small library,
  sacdfs uses about 45 to 70 MiB in all during scans and straight reads, and about 11 MiB once
  it has been idle for 60 s, when the cache is given back. A larger library needs more, about
  53 KiB for each image, which is not given back
  ([Small NAS: sizing](deployment.md#small-nas-sizing)). Below 32, several fast readers or WAV
  copies slow down. Above it, a larger cache helps only when the same parts of files are read
  again and the kernel's page cache has dropped them.
- `--max-open-images N` (default 64, 1 to 1024): an image stays open after its directory is
  listed and between reads, so that a seek does not have to open it again (a round trip or two
  on a network share). The least recently used image is closed when the limit is reached, and
  any image unused for 5 minutes is closed.
- Open files in all: at start sacdfs raises its limit on open files to the hard limit
  (`ulimit -Hn`) and warns in the log if that is below 4096; `-v` logs the limit and how it is
  shared out. Open images are held to half of the limit less 128, and open sidecar files (cover
  art, a booklet) to what is left, between 8 and 4096, so sidecars never take the files the images
  need. An open past the bound fails with "too many open files" and a rate-limited warning. An
  image that fails to open for a passing reason (too many open files, short of memory, an I/O
  error) is left out of its folder for a while, and is tried again after waits that double up to a
  minute. One that fails with an I/O error three times in a row (a failing disk, say) is left out
  like a damaged one, until its file changes or sacdfs restarts.
- `--request-timeout SECS` (default 30, `0` for none): a request (a read, a lookup, a
  listing) that has waited this long for the source, because a share or disk stopped
  answering, fails with an I/O error and a warning in the log, instead of hanging the program
  that asked. Requests for other images go on meanwhile. Raise it for disks that spin down
  and take longer to wake.

**What is shown.**
- `--format dsf`, `wav` or `dsf,wav` (the default) chooses which files appear.
- `--pauses kept` serves every track with its pause: the file runs from the end of the previous
  track's range (track 1 from the start of the area) to the start of the next track, which
  is what extractors that keep pauses write. Use it to get those exact files back; `sacdfs verify`
  then reports IDENTICAL, not IDENTICAL-PAUSE, against such extracts. It applies to DSF and WAV
  files. The default, `--pauses dropped`, serves each track's own range; the container's
  `SACDFS_PAUSES` is the same setting. File sizes and durations change only in `kept` mode.
- `--pcm-rate`, `--pcm-cutoff`, `--pcm-filter` and `--pcm-gain` choose how the WAV files are made
  ([WAV files](#wav-files)). `--pcm-filter fast` saves converter CPU time on a NAS that is
  short of it: the default, `precise`, takes about 1.8 times as much. `--pcm-cutoff wide` needs
  `--pcm-rate 176400` or `352800`; with `88200` sacdfs refuses to start, since 88.2 kHz cannot
  hold an 80 kHz band.
- `--flatten` collapses folders that hold nothing but one image (see
  [layout](layout.md#layout)).
- `--sidecars LIST` chooses which other files of `SOURCE` (folder art, scans, playlists) are
  passed through next to the images ([Sidecar files](#sidecar-files-art-scans-playlists)).

**The seek index cache** (`--index-cache DIR`, `--index-cache off`). As it reads, sacdfs (through
scarletbook) records where frames are in each image, and keeps those seek hints in
`$XDG_CACHE_HOME/sacdfs` (else `~/.cache/sacdfs`), so that a seek after a remount or a reboot
near a place read before needs one read of the image instead of three or four. That matters
most when the images are on a network share, where each read is a round trip.
- One small file per image (a few KB per area), named by a hash of the image's path, never the
  path itself; 32 MiB in all, the least recently used files removed first. Written every 30
  seconds if something changed, and at unmount. It never leaves the machine.
- An image whose size or modification time changes misses its entry. A loaded entry is
  checked as it is used, so a stale or damaged cache can only make a seek slower, never wrong.
  Deleting the directory is always safe.
- `--index-cache off` starts every mount with an empty index.

**Unmounting.** `umount MOUNTPOINT` as root; as another user `fusermount3 -u MOUNTPOINT`
(`fusermount -u` with FUSE 2); or SIGINT (Ctrl-C), SIGTERM or SIGHUP to sacdfs. If files are still open, or an NFS server still exports the mount, the mount is detached
instead, as `umount -l` would: it disappears at once, the open files still read, and sacdfs
stops when the last one is closed, or when `--stop-grace` seconds (10 by default) have passed.
Unmounted from outside, sacdfs exits with status 0 too.

### Stopping with files open

A client that keeps a file open (a stuck share, a paused player, a hung program) does not keep
sacdfs running for good. After the signal sacdfs waits `--stop-grace` seconds (10 by default),
then saves its state and exits with status 0 if the mount is gone from the mount table; the
clients' open files then fail with I/O errors. It never
exits while its mount is still there (that would leave `Transport endpoint is not connected`): if
the detach itself fails it logs an error and keeps serving, and the mount needs `umount -l`.
`--stop-grace 0` waits for the last file to close. Whatever stops sacdfs must wait longer than the
grace: the shipped systemd unit (`TimeoutStopSec=30`), `sacdfs-ctl` (30 s, longer when `SACDFS_OPTIONS`
holds a larger `--stop-grace`) and the container (`stop_grace_period: 30s`, with `SACDFS_STOP_GRACE`) do.
Raise their timeouts with the grace. Only the mount table of sacdfs's own mount namespace is
checked: a copy bind-mounted into another namespace is not.

**Signals.** SIGINT, SIGTERM and SIGHUP all unmount and stop sacdfs; SIGHUP does not reload
anything (there is nothing to reload). A foreground sacdfs whose terminal closes gets SIGHUP and
unmounts; a background one runs in its own session, which a closing terminal doesn't reach.
A signal that arrives while sacdfs is starting is handled too: before it mounts, it stops
without mounting; once it is mounting, it unmounts as soon as the mount exists. SIGKILL can't
be handled, and leaves a dead mount (below).

**Restarting on the same mount point.** A sacdfs started while the previous one is still on
the mount point (it is stopping) waits up to 10 s for that mount to go, instead of mounting
over it, then fails with "still mounted there after 10 s". A stopping sacdfs only ever unmounts
its own mount, never one started on the same path since.
- If the previous sacdfs was killed or crashed, its mount is dead ("Transport endpoint is not
  connected"). A new sacdfs of the same user detaches a dead sacdfs mount at once and mounts,
  so a service manager's restart works.
- A dead mount of another file system, or any FUSE mount of another user, is left alone:
  sacdfs fails at once and says what is there.

**CPU code paths.** The WAV converter (dsd2pcm) picks its code when it starts: AVX2 and
FMA where the CPU has them, SSE2 on 32-bit x86, portable code otherwise, with the same output bit for bit.

### Slow CPUs and players starting a track

Many players read a track faster than real time while they start it, to fill their buffer: mpv
about 3.5 times for its first 30 s, and FFmpeg-based players (Kodi, Jellyfin, Plex, VLC, many
network players) after a probe of the file's head. Some also re-read the heads of every file in
the folder at that moment. On a CPU that decodes a format more slowly than `--start-burst`
allows (3.5 times real time by default, as with multichannel DST on a 32-bit Atom NAS), sacdfs
decodes the first seconds of a starting track ahead of the player's reads, and, once the mount
has been idle for 2 s, decodes the heads of the album's other files in the background, so the
first start finds them ready. A faster machine is not affected. `--start-burst 0` turns this
off, and the [read trace](#tracing-reads) shows where it applies. More:
[starting playback on a slow CPU](deployment.md#starting-playback-on-a-slow-cpu).

## Formats

### DSF files

Standard DSF files: DSD64 (2.8224 MHz), 1 bit, 4096-byte blocks per channel, with an
ID3v2.4 tag at the end.
- The audio is the track's frames as the disc's table of contents gives them, byte-identical
  to what the reference extractors (pysacd's `pysacd-extract`, scarletbook's `bench decode`)
  write. The pauses between tracks are not included.
- The channel type follows the disc's speaker layout: stereo, 5 channels (3/2) or 5.1.
- A frame missing from a damaged image is filled with DSD silence (0x69), an invalid DST
  frame with 0x55, as the reference extractors do, with a warning in the log.

### WAV files

The same tracks converted to 24-bit PCM:
- **Rate:** `--pcm-rate` 176 400 Hz (the default; DSD64 divided by exactly 16), 88 200 or
  352 800 Hz. Always 24-bit, so no dither is needed and every read of a file gives the same
  bytes. The bytes can change between sacdfs releases when the conversion improves (0.9.0
  did: [what changed](pcm-quality.md#what-changed-in-090)); the DSF files' bytes do not.
- **Decimation filter:** `--pcm-filter precise` (the default, except in the 32-bit x86 build,
  where it is `fast`) or `fast`, the filter of 0.8.x and earlier. `precise` measures better
  ([figures for both](pcm-quality.md#precise-and-fast)) and the converter takes about 1.8
  times the CPU time with it: on an i9-13900H a whole-track WAV read was 12 % slower on DST
  discs and 38 % slower on plain DSD than 0.8.0, which had only `fast`
  ([measurements](notes/performance-measurements.md#wav-throughput-by-filter)). sacdfs does not
  choose between them by itself: pick `fast` where the CPU cannot keep up with `precise`.
- **Band limit:** band-limited to 40 kHz by default, following Daniel Weiss's practice, which
  keeps DSD's ultrasonic noise out of the playback chain; 30 kHz with `--pcm-cutoff 30`; or
  about 80 kHz with `--pcm-cutoff wide`, which lets more of the ultrasonic band, and of DSD's
  noise, through. Measured quality: [pcm-quality.md](pcm-quality.md).
- **Level:** 0 dB by default, where 100 % DSD modulation is PCM full scale, so the default
  never clips. `--pcm-gain` from -60 to +24 dB; samples that would clip are clamped, and the
  log says once per file how many.
- **Gapless:** each track's first and last frames are converted together with the
  neighbouring tracks' audio, so the WAV files of an area played one after the other are one
  continuous stream.
- **Container:** RIFF/WAVE with `WAVE_FORMAT_EXTENSIBLE`. A file over 4 GiB (stereo at
  176.4 kHz after about 67 minutes, six channels after about 22) is RF64 instead, which
  FFmpeg, sox, libsndfile and most current software read, but not everything (Python's
  `wave`, for one).
- **Channels:** the order and mask come from the disc's speaker layout: stereo FL FR,
  5-channel (3/2) FL FR FC BL BR (5.0) and 5.1 FL FR FC LFE BL BR. An area with another
  combination of channel count and configuration (rare: not defined by the format) gets the
  layout of its channel count (1 FC; 3 FL FR FC; 4 FL FR BL BR; 5 and 6 as above), and sacdfs
  logs this once per disc at `-v`.
- The audio starts after 256 KiB of padding (a `JUNK` chunk) and ends on a 4 KiB boundary,
  so that reading the header or the tags never converts anything.

## Tags

Both files of a track carry the same **ID3v2.4 tag**, made from the disc's text by scarletbook,
as far as the disc has it: title (TIT2), performer (TPE1), album artist (TPE2), album (TALB),
track n/N (TRCK), disc n/N for multi-disc sets (TPOS), songwriter (TEXT), composer (TCOM),
arranger (TIPL), messages (COMM), date (TDRC), ISRC (TSRC), genres (TCON), publisher (TPUB)
and copyright (TCOP, the year first, as ID3v2.4 asks). Album fields fall back to the disc's
text. The WAV files hold it in an `id3 ` chunk (read by FFmpeg, TagLib, mutagen, foobar2000 and
mp3tag), plus a `LIST`/`INFO` chunk (title, artist, album, track number, date, genre) for
software that reads only that, such as Windows Explorer and Windows Media Player. INFO text is
Windows-1252, the code page Windows reads it in, so accented Latin text shows correctly; a field
with characters outside it (Japanese, Chinese, Korean, Cyrillic, Greek ...) is left out of INFO
and is only in the `id3 ` chunk. Both come after the audio.

### One area of each disc: `--areas`

**Doubled albums.** If you only want one of the two copies, mount with `--areas stereo` (or `--areas multichannel`): the other area is left out everywhere, so the player shows each disc once. A disc that has only the other area still shows that one; `-v` names these discs. Without the option both areas show, as below.

**Multichannel copies have their own album name.** The album tag of the files in a disc's
`Multichannel` folder (DSF and WAV) ends in ` (Multichannel)`, so "Album" is the stereo copy
and "Album (Multichannel)" the multichannel one. *Why:* Navidrome, LMS, MPD
and MinimServer all showed a disc's two copies as one album, either merged (each track up to
four times) or as two albums with the same name. Stereo files are unchanged. Only tags change: the audio is the same, and `sacdfs verify`
compares audio only, so extracts of multichannel tracks still verify. `--no-multichannel-album-suffix`
(`SACDFS_MC_ALBUM_SUFFIX=0` in the container) leaves the album as the disc has it. Switching
it does not change the files' modification times, so restart the mount and have your player
rescan. A disc's [tags file](tags.md#your-own-tags---tags) that names the album wins, and gets no
suffix. Plex shows the suffix only with "Prefer local metadata" on in the library's settings; by
default it uses the matched release's title for both copies
([Plex](clients.md#plex)).

**Discs without text.** Some discs carry little or no text. sacdfs then fills the gaps, always,
with no network and nothing stored:

- A track without a title is tagged `Track NN` and named `NN - Track NN.dsf`.
- A disc without album or artist text takes them from where its image is:

  | The image | Album | Artist |
  |---|---|---|
  | `Artist - 2001 - Album [SACD].iso` | `Album` | `Artist` |
  | `Artist - 2001 - Album [SACD]/disc.iso` | `Album` | `Artist` |
  | `Artist/2001 - Album [SACD]/Artist - Album.iso` | `Album` | `Artist` |
  | `Artist/2001 - Album [SACD]/Artist.2001.Album.iso` | `Album` | `Artist` |
  | `Genre/2001 - Album [SACD]/Artist - Album.iso` | `Album` | `Artist` |
  | `Artist/2001 - Album [SACD]/disc.iso` | `Album` | none |
  | `Artist/Album/Artist - Album.iso` | `Artist - Album` | none |
  | `Artist/Album/disc.iso` | `disc` | none |

  The rule is narrow on purpose, since a wrong artist is worse than none: a year is 1900 to 2099,
  the separator is ` - ` with its spaces, and trailing `[...]` groups leave the album. Only the
  table's shapes count. The year isn't used as a date. Disc text always comes first: a disc with
  an album and no artist keeps its album. A disc that names any performer gets no artist.
- Your own [tags file](tags.md#your-own-tags---tags) wins over all of this, an empty value included.
  It changes the tags, not the file names: a track you give a title there stays
  `NN - Track NN.dsf`.
- To look a disc's real names up, run [`sacdfs tags fetch`](tags.md#looking-tags-up-sacdfs-tags-fetch), which writes
  them to its tags file. Nothing is looked up, or sent anywhere, unless you ask.
- Moving the image to another folder can change the names it gets this way; to keep a name
  for good, put it in a tags file. The audio is unaffected.

### What reading tags costs

- `ls -l`, `stat` and directory listings never read audio: sizes are exact and known from
  the table of contents.
- A WAV file's header and tags read no audio at all. A tagger that walks every chunk header
  (mutagen, TagLib) also reads the data chunk's header, right before the audio, and converts
  the track's first frame or two: a few milliseconds.
- A DSF file's audio starts at byte 92, and the kernel reads at least 128 KiB from the start
  of a file whatever was asked for, so reading a DSF file's header decodes the track's first
  quarter second or so (about 220 KB of the image). Reading its tag decodes almost nothing.
- Neither starts read-ahead: sacdfs decodes ahead only once a reader reads on into the audio.

### Library scanners

A program that reads every audio file of a library (fingerprinting, loudness or ReplayGain
scans, waveform previews) converts every WAV file it reads, which costs CPU and time for no
new information. Point such programs at a mount with `--format dsf`, or mount twice: one mount
for them, one with WAV files for players.

- **MPD (and moOde and Volumio, which run it) and Jellyfin** probe every WAV file through
  FFmpeg on a first scan or a database rebuild: about 5 MB of each stereo file, and in Jellyfin
  12 to 14 MB of each 5.1 file. MPD's first scan takes about 10 times as long with WAV files
  shown as without. Use `--format dsf` for any mount they scan. MPD's incremental `mpc update`
  reads nothing.
- **Jellyfin's LUFS normalisation and Plex's nightly deep analysis** read every file in full.
  Turn them off, or use `--cache-mb 16`.

The figures and the other servers are in [clients.md](clients.md).

### Your own tags (`--tags`)

The filesystem is read-only, so tags cannot be edited in place. A mount with `--tags DIR`
serves your own tags instead, from one TOML file per disc, in the DSF and WAV files. You write
the files by hand, or `sacdfs tags import` copies the tags of extracts you already have. All of
it is in [Tags and MusicBrainz lookup](tags.md).

### Looking tags up

For discs with little or no text, `sacdfs tags fetch` looks the names up on MusicBrainz and
writes them to the disc's tags file, and a mount with `--musicbrainz` does the same in the
background ([Looking tags up](tags.md#looking-tags-up-sacdfs-tags-fetch)). A disc that nothing
else identifies can be looked up by audio fingerprint on AcoustID, which needs an application
key of your own in `ACOUSTID_API_KEY`
([how to get one](tags.md#by-audio-fingerprint---acoustid)).

## Listening in DSD128, DSD256 and DSD512 (`--upsample`)

For a DAC or a listener who prefers DSD128, DSD256 or DSD512 to DSD64, sacdfs can also show each
disc's stereo area as DSD128, DSD256 and DSD512 files. It is off unless you ask for it: give
`--upsample dsd128,dsd256,dsd512` (as a mount option, `-o upsample=dsd128+dsd256+dsd512`), or in a
container set `SACDFS_UPSAMPLE=dsd128,dsd256,dsd512`. Name only the rates you play.

Each disc then has `Stereo [DSD128]`, `Stereo [DSD256]` and `Stereo [DSD512]` beside `Stereo`, with the same file
names ([layout](layout.md#the-upsampled-view---upsample)). The files are made from the disc's
DSD64 by the [dsd-upsample](https://github.com/dsd-toolbox/dsd-upsample-rs) converter, and hold
the same bytes as its command line makes from the DSD64 DSF file that sacdfs shows.

**Where it works.** Linux x86-64 (0.10.0 and later), Linux aarch64 (0.11.0 and later) and macOS (`sacdfs-nfs`, Apple Silicon and
Intel, 0.10.2 and later; the release's automated check lists the view, reads one file whole and compares it with the engine's own conversion on both) and Windows x86-64 (`sacdfs-win.exe`, 0.11.0 and later; the cache folder is made with an access list for its owner only, and the same automated check runs on GitHub's Windows machine), with the same options. Stereo areas and DSF files
only: no multichannel, no WAV. On Windows and macOS the view is checked on GitHub's machines; it has not been walked by hand.

**When a file is made.** A listing, a `stat`, or a read of a file's header or tag makes
nothing, so a library scan that only reads tags converts nothing. A file is made when a client
first reads its audio, by a background conversion into a cache folder (`--upsample-cache`, by
default next to the seek index). A read of the beginning waits for the first part to be made;
the player then plays while the rest is made.

- **A reader that leaves.** If a client reads a little of a file's audio and goes away (a
  scanner), its conversion is given up after 30 seconds without a read, or after 5 seconds
  when another client is waiting for its turn. Nothing partial is kept.
- **A reader that has to wait.** A conversion that was read from in the last 5 seconds is not
  given up for another client's. That client's read waits for its turn, as does a read of a
  part that is not made yet, for at most `--upsample-wait` seconds (120 by default). Then it
  fails with an I/O error and a line in the log.

**Speed depends on your CPU.** A conversion keeps a core busy; `--upsample-renders` sets how
many run at once (default 1). Play one album before you rely on it, and watch the log for
waits. DSD512 needs the most: the converter's own measurements (a Ryzen 9 5950X) are about 5.3
times real time for stereo DSD512 with all threads and 2.1 times on one thread, so a CPU much
slower than that one may not keep up with a player, and the same start-burst and slow-CPU rules
as for the other rates apply ([performance](performance.md#the-upsampled-view)). A DSD512 file is
eight times the size of its DSD64 file, so the cache (`--upsample-cache-gb`, 10 GiB by default)
holds fewer of them.

**DSD1024 is not offered.** sacdfs converts while the player reads, and the converter's noise
shaping has to run sample by sample within each channel, which caps it at about 2.4 times real
time per channel on that CPU. DSD1024 stereo measured 2.7 times real time with all threads, too
little margin for a NAS CPU. DSD1024 stays a feature of
[dsd-upsample](https://github.com/dsd-toolbox/dsd-upsample-rs), whose command line converts files
ahead of time.

**Measured memory and speed.** On Windows 11 (an 8-thread virtual machine, `sacdfs-win.exe`
with `--upsample dsd128`), reading the corpus's three largest DSD128 files whole (0.2 to 0.4 MiB
each; the corpus's discs are short test signals) took 34 to 236 ms for the first read, which
makes the file, and 3 to 4 ms for a second read from the cache. The server's working set was 23 MiB
after the reads and its peak 33 MiB (peak commit 25 MiB). These files are far shorter than an
album track, so they show the base cost, not the cost of a long render, which the Linux test
keeps flat (the live heap does not grow from one conversion to the next). On macOS (the lab's Apple
silicon virtual machine, macOS 27.2, release build, the same corpus) the server's highest resident size
while it read was about 11.5 MiB (11824 KiB, sampled) and the converter alone used about 7 MB; each of
the first and second read took under one second (the script counts whole seconds, so no finer figure
exists). The same limit holds: these are short files, not an hour of music. Intel Macs are checked
only on GitHub's machines.
`winfsp\ci\upsample-measure.ps1` and `tests/macos-upsample.sh` print the figures on your own machine.

**The level.** The upsampled files play 6 dB lower than the DSD64 ones: the converter leaves
6 dB of headroom so that it does not limit a legal DSD signal
([dsd-upsample options](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/options.md)).
sacdfs has no option to change this; make it up with the player's replay gain or the DAC's
volume.

**The cache.** Finished files are kept in the cache folder, up to `--upsample-cache-gb`
(default 10 GiB; the least recently used go first), and the cache leaves
`--upsample-keep-free-gb` (default 1 GiB) free on its disk. They survive a restart: each is
checked against a digest stored with it before it is first served, and one that fails the
check is made again. The folder is made with mode 0700 and must belong to the user sacdfs
runs as. sacdfs refuses to start, and says why, if it does not, if it is inside or above the
source or inside the mount point, or if there is not the room. sacdfs follows no links in the
folder and touches nothing there that is not its own.

**With `--tags`,** a change of a tags file shows in the upsampled files after a remount, not
at once.

## Sidecar files: art, scans, playlists

A folder that holds images often holds what goes with them: `folder.jpg` or `cover.jpg`,
scans of the booklet in an `Artwork/` or `Scans/` folder, playlists. sacdfs shows these
**sidecar files** where they are in `SOURCE`, read-only and byte for byte: the mount shows the
source file's size, modification, access and change times, and reads its bytes as they are.
sacdfs never parses them. So Roon, Plex, foobar2000 and file managers find the folder art
next to the albums, and a playlist can sit next to its images (Roon imports a playlist only
from inside the same storage location). It is one of the things that let you delete the
DSF files you extracted and keep only the images.

**Which files.** `--sidecars LIST`, read from left to right:
- an extension (`jpg` or `.jpg`): files with it, in any case (`Cover.JPG`);
- a folder name ending in `/` (`Artwork/`): a folder of that name, any case, is shown with
  everything in it, any file type and subfolders, so a booklet scan as PDF or TIFF passes too;
- `default`: `jpg,jpeg,png,webp,m3u,m3u8,Artwork/,Scans/` (the default of the option);
- `-item` removes an item, `none` empties the list. So `--sidecars default,cue,Covers/` adds to
  the default, `--sidecars default,-webp` removes from it, `--sidecars jpg,png` replaces it,
  and `--sidecars none` shows only the audio.

`.iso` cannot be an item: images are shown as their audio. Audio files (DSF, DFF, FLAC) are
not in the default on purpose: extracted copies next to the images would show up twice in a
player, once as the extract and once as sacdfs's file.

**Where they appear.**
- Next to the image's folder: `SOURCE/Artist/Album/folder.jpg` is
  `MOUNTPOINT/Artist/Album/folder.jpg`, beside `MOUNTPOINT/Artist/Album/disc/`.
- **Folder art is also inside each area folder:** the images among the sidecars
  (`jpg`, `jpeg`, `png`, `webp`; not playlists, scans folders or other files) also show in
  `Stereo/` and `Multichannel/` of every image in the folder, after the tracks, so that
  Lyrion Music Server, MPD, MinimServer and Plex, which look for folder art only in the
  audio file's own folder, find it. When the art has no file named `cover.*`, one of the images
  is also listed as `cover.jpg` (or `cover.png`, `cover.webp`; `folder.*` is preferred, then
  `front.*`, then the first by name), because MPD looks only for that name. It is the
  same file with a second name: the same inode
  number, so a server that walks both sees one image. While a cover is replaced (a new file
  moved over the old one, one written in place, or one added and another removed), the art in
  the areas, `cover.jpg` included, goes on answering and shows the new file as soon as it is
  there: the art is compared with its source file on each lookup, and the kernel is not
  allowed to remember it, so there is no second in which the name is missing. No audio file
  changes, only the art is added to the listing. It follows `--sidecars`: an extension you remove (`default,-webp`)
  is not shown in either place, and `none` shows no art at all. A name that a track file
  already has gets ` (2)`.
- With `--flatten`, the sidecar files of every folder of a collapsed chain show in the folder
  that is kept, next to `Stereo` and `Multichannel`, outermost folder first. A name that is
  already taken (two `folder.jpg` in the chain, or a file named `Stereo`) gets ` (2)`, as
  repeated track names do.
- Only folders that hold images (directly or below) show sidecar files, plus the sidecar
  folders inside them; a folder of art with no image anywhere below is not shown. Hidden
  files and folders (a name starting with `.`, such as macOS's `._folder.jpg`) never are, nor
  an empty sidecar folder, nor anything inside the mount point when it is inside `SOURCE`.
- In a listing, the sidecar files come after the images.

**Playlists** are passed as they are, never rewritten: write their entries as relative paths
that resolve inside the mount, as sacdfs names its files (`Album/disc/Stereo/01 - Title.dsf`
for a playlist in `Artist/`). `--flatten` and `--format` change those paths, so a playlist is
written for one layout.

**Symbolic links.** A sidecar that is a symbolic link is shown as the file it points to, if
that is a regular file inside `SOURCE`, the link resolved by name (relative, or absolute
under `SOURCE`), and not inside the mount point. A link that points outside `SOURCE`, or
into the mount, is left out with a warning in the log; a link to another link, a link
through a linked folder, and folder links are not followed at all. Every sidecar is opened one
folder at a time without following links, so nothing changed in `SOURCE` after the mount can
lead sacdfs outside it.

**Changes.** New and removed sidecar files appear without a remount. When a folder is
listed or looked into, and its folder in `SOURCE` has a different modification time than at the
last reading (checked at most every 2 seconds), sacdfs reads that folder again: new images,
sidecar files and sidecar folders show, removed ones go. Entries that did not change keep
their inode numbers. A file removed while a program has it open still reads for that program;
new opens fail with "no such file". A sidecar file that was replaced shows its new size and
time under the same inode number. While a sidecar is open for the first time after being
replaced but before its folder was read again, the open fails with "stale file handle"
(its size, already shown, would not match its bytes), and works once the folder is read
again. Programs that cache listings see a change after the 2 seconds.

**Cost.** Mounting reads only names. The first listing of a folder looks at its
sidecar files (one `stat` each, in parallel, as images are opened); nothing else reads them
until they are opened. A folder without sidecar files costs nothing more.

### The whole library: `--sidecars all`

A library that mixes SACD images with FLAC, MP3 or extracted DSF needs two places in a player
by default: the mount for the SACDs and the share itself for the rest. With `--sidecars all`
(or `sidecars=all` in fstab) one mount can be the whole library:

- Every folder of `SOURCE` is shown, also a folder with no image anywhere below it and an
  empty one.
- Every file that is not an image is shown where it is, read-only and byte for byte, with its
  own size and times, as sidecar files are, and never parsed. An image still shows only as its
  audio, never as the raw file; an `.iso` that is not an SACD image (a DVD-Video image) is
  left out as always. Hidden files and folders (a name starting with `.`) are not shown.
- It stays read-only on every front end (the kernel mount, NFS, SMB and Windows): creating,
  writing, truncating, renaming, deleting and changing the mode of any of it is refused with
  an error. Nothing is accepted and then dropped.
- `all` can be combined (`default,all` is the same as `all`; `all,-all` is off again). The
  other items of the list make no difference while `all` is on.
- **Duplicates.** Extracted DSF or DFF files next to their image show twice: once as the
  extract and once as sacdfs's audio. With `-v` the log names each folder that holds an image
  and audio files. `--flatten` also collapses chains of folders in this mode; a folder of
  other files beside the image's folder is then shown inside the collapsed folder.
- New and removed files and folders appear within seconds, as with the other sidecars, also an
  image written into a folder that had none.
- **Cost.** Mounting still reads names only, but all of `SOURCE` is walked and kept in memory
 , and a folder's first listing looks at each of its files once
  (one `stat`). A mount without `all` does neither, and is unchanged.

## Sharing the mount over NFS

The kernel NFS server can export a sacdfs mount, so that NFS clients see the files. (On a NAS,
the [container](deployment.md) does this for you, with SMB as well.) Inode numbers come from
what each entry is (its source path, or the image, area, track and format), not from the order
sacdfs finds things, so they are the same on every mount, and clients keep working, open files
included, after sacdfs restarts. `/etc/exports` needs an `fsid` (a FUSE mount has no device
number of its own), and sacdfs `--allow-other`, even when sacdfs runs as root (the
default as root):

```text
/srv/sacd  192.0.2.0/24(ro,fsid=4242,no_subtree_check)
```

Without `--allow-other` an NFS client cannot read the mount: listing it fails with "Permission
denied", also when both sacdfs and the client run as root, because the export squashes root by
default.

- To restart sacdfs under an export, stop the NFS server first, then start it again after
  the new mount is up (`systemctl stop nfs-server`, restart sacdfs, `systemctl start
  nfs-server`). Its clients wait, as for a server reboot. While the server runs, its open
  files keep the old mount busy, and with the export gone a client could be told "stale file
  handle".
- NFSv3 clients carry on reading as if nothing happened. NFSv4 clients also reclaim their
  open state after a server restart, within the server's grace period.
- A file whose image changed (size or modification time) is refused with "stale file
  handle" instead of showing other audio, as is a WAV file after a change of `--pcm-rate`,
  `--pcm-cutoff`, `--pcm-filter` or `--pcm-gain`. Directories stay valid.
- With `--flatten` turned on or off, images, areas and files keep their numbers (a collapsed
  folder is the image's folder); only the folders that disappear or reappear change.
- A sidecar file (folder art, a playlist) is numbered by its path in `SOURCE`, with or
  without `--flatten`, and its handle works across restarts while the file stays the same;
  once its size or modification time changes, its handle is stale.
- Adding or removing images does not change the numbers of the others. The design is in
  [design.md](design.md#file-identity-and-nfs-export).

## Times, sizes and free space

- **Sidecar files** show their source file's size and times as they are.
- **Modification times.** A DSF or WAV file shows its image's modification time, moved
  forward whenever its bytes would differ: a WAV file with a non-default `--pcm-cutoff`,
  `--pcm-filter` or `--pcm-gain` shows a later time (by up to 14 hours, a different time for every filter, cutoff and
  0.01 dB of gain), and a sacdfs release that changes the bytes of a format moves that
  format's times forward again; one that changes only some files' tags moves only those
  ([discs without text](#tags)). rsync, Plex, Roon and other tools that compare size and time
  therefore see a change of options or of output as a change of the file, and copy or
  re-analyse it. The same options always show the same times, across remounts and restarts.
  `--pcm-rate` changes the files' size instead. With the default options, the times are the
  images' own.
  With non-default options, a file whose image changed in the last few hours can show a
  time slightly in the future (up to 14 hours ahead with `fast` or another non-default option); tools such as `tar` may warn about it.
- **Folder times and library scanners.** A folder shows the newest time of anything shown
  below it, at any depth (a folder with a disc below it shows a time 7 hours later than that, so it
  can be up to 7 hours ahead of a file you just added): a new or changed playlist, scan or image, or a sacdfs release that
  moves the files' times, moves every folder above it up to the mount's root. Roon and other
  scanners that skip folders whose time did not change therefore find the change with a plain
  rescan; no Force Rescan is needed. A change made while mounted shows within about 2 seconds of
  the next look at the mount's root. Only the times move: folders keep their inode numbers, so
  NFS clients keep working. The same source always shows the same folder times, across
  remounts.
- **`df` and free space.** The mount reports the total size of the images found at mount, all of
  it used: `df` shows that size with 0 available, as for a read-only medium. Images added later
  count from the next mount. With no images it reports the size of the filesystem holding
  SOURCE instead, so it's never a 0-byte filesystem.
- **Extended attributes.** There are none: `getfattr -d` and `listxattr` give an empty list,
  locally and over NFS. Asking for one by name (`getfattr -n user.x`) says "Operation not
  supported" locally (the kernel answers this itself after the first request). Over NFS
  that shows as "Unknown error 524": a known limit, kept because the alternative made Samba
  ask sacdfs for attributes on every file opened. `ls -l` over NFS shows no error.

## Before you delete extracts

`sacdfs verify` tells you, file by file, whether the DSF or DFF files you extracted from your
images are safe to delete, since sacdfs serves every track from the image on demand. It never
deletes, moves or changes a file. The statuses and the report are in
[Before you delete extracts: sacdfs verify](verify.md).


## Images that change, and damaged images

- **New or removed images and sidecar files** appear or disappear within a few seconds, with
  no remount: a folder is read again when its modification time in `SOURCE` changes
  ([Sidecar files](#sidecar-files-art-scans-playlists)). A subfolder that held no image
  when its parent was last read is watched too, so an album copied in file by file shows
  once its image is there. Not covered: a folder collapsed by `--flatten` that gains a
  second image (it stays one image's folder until a remount).
- **An image file that changes while mounted** (another size, modification time or file) is
  opened again, at most a second after the change, and its disc layout read again. The same
  disc, as after an `rsync` or a sync tool copies the image over itself, reads on without a
  break. Another disc, another size or a file that is no longer a disc gives errors on the files
  open on the old one. The new disc shows by itself within about 2 seconds, with its own names,
  sizes and times, whether it was renamed into place or copied over the old file. An NFS client,
  of the container's share or of `sacdfs-nfs` (and so a Mac), can take up to a minute, because it keeps
  folders in a cache; with thousands of images on a slow network share it can take longer. While a copy
  over the old file is in progress, the disc can be missing or show fewer folders; it is complete
  within about 2 seconds of the end of the copy. To avoid the gap, copy the new image under a name
  that does not end in `.iso`, then rename it. A single image as `SOURCE` is
  looked at in the same way.
- **A damaged image** shows up as missing directories or files, filled audio (missing frames
  as 0x69, invalid DST frames as 0x55, with a warning in the log) or an I/O error on one
  file. It never stops the mount: every image is treated as untrusted input.
- **A damaged master table of contents.** A disc holds three copies of its master table of
  contents (at sectors 510, 520 and 530). When the first cannot be used (its signature is gone,
  or its sectors are zeroed or garbage), sacdfs lists and serves the disc from the next usable
  copy, and the files are the same as those of the undamaged image. The log has one warning per
  image that names the copy used, for example
  `disc.iso: the master table of contents at sector 510 cannot be used (damaged or not readable); the disc is served from the copy at sector 520`.
  A disc with no usable copy is not shown, as before. Not covered: a first copy that has its
  signature but wrong area pointers or an unsupported version is refused, as the specification asks.
  A read error (an unreachable network share, a loose drive) is not damage: the image is looked at
  again at the next listing.
- **A damaged table of contents of one area.** Each area (stereo, multichannel) has its own table
  of contents, with a second copy. When the first copy of a table has lost its signature, the area is
  read from the second copy and its files are the same; the log has one warning per image and area,
  `disc.iso: the table of contents of the stereo area cannot be used (damaged or not readable); the area is served from its second copy`.
  Not repaired: a first copy that has its signature and is damaged behind it. If neither copy of a
  table can be used, the disc is shown without that area, with one warning that names it, as soon as the
  file is listed (a file that is too short for the table is such a case). *With a read error* in the
  table (a drive with a bad spot, a share that is away) the disc is not shown at first: it is tried
  again after 1 s and then 2 s, so a short failure never shows half a disc. If the error is still
  there at the third try, the disc is shown with the area that can be read, and one warning names the
  other, for example
  `disc.iso: the table of contents of the multichannel area still cannot be read: Input/output error (os error 5): the disc is shown incomplete, without that area, until it can be read`.
  While the mount is in use, sacdfs looks at it again in the background, after 4 s at first and later
  once a minute, or less often on a drive that takes long to fail. Once the area can be read, the
  whole disc shows without a remount, and files that are open play on. If no area can be read, the
  disc is not shown, and after three tries it stays out until its file changes or the mount restarts. The
  same holds when all three copies of the master table of contents fail to read. An error that does not
  pass (a stale handle on a share, a refused access) keeps the disc out at once until its file changes.
  See [limits](limits.md).

## Mounting at boot: fstab and systemd

**fstab.** `mount -t fuse.sacdfs` runs `mount.fuse3`, which runs `sacdfs SOURCE MOUNTPOINT -o OPTIONS`.
Put `sacdfs` where root finds it (`/usr/local/bin` or `/usr/bin`) and `fuse3` installed. `mount`
looks for a helper named `mount.fuse.sacdfs` or `mount.fuse`; Fedora's `fuse3` package has only
`mount.fuse3`, so without a `mount.fuse` (package `fuse`, or a link:
`ln -s /usr/sbin/mount.fuse3 /usr/sbin/mount.fuse`) the mount fails with "fuse: Unknown
parameter 'cache_mb'". (`fuse3.sacdfs` as the type does not work: `mount.fuse3` takes it for a
command name.)

```text
# /etc/fstab
/srv/sacd  /mnt/sacd  fuse.sacdfs  ro,allow_other,cache_mb=64,format=dsf,_netdev,nofail  0 0
```

`-o` takes each of sacdfs's own options as `name` or `name=value` with the dashes written as
underscores (`allow_other`, `cache_mb=64`, `pcm_rate=88200`, `flatten`, `tags=/etc/sacdfs/tags`,
`index_cache=/var/cache/sacdfs`, `log_file=/var/log/sacdfs.log`, `verbose=2`). A comma separates `-o` options, so a list value
uses `+`: `format=dsf+wav`, `sidecars=default+cue`. The options of `mount(8)` and fstab (`ro`,
`rw`, `noauto`, `nofail`, `_netdev`, `nosuid`, `nodev`, `x-systemd.*` and similar) are accepted
and ignored by sacdfs itself; sacdfs is always read-only. Any other option is an error, so a
typo does not pass silently. `allow_other` needs `user_allow_other` in `/etc/fuse.conf` for
non-root users. Without `-f`, sacdfs goes to the background once mounted, which `mount` expects.

**On a NAS,** the shipped unit and the `sacdfs-ctl` script ([start at boot and stop safely](install/nas-binary.md#start-at-boot-and-stop-safely)) do this with one settings file.

**systemd unit.** sacdfs sends `READY=1` when `NOTIFY_SOCKET` is set, so `Type=notify` works.
Run it in the foreground (`-f`) so that the service's main process is the one that serves the
mount; its log goes to the journal.

```ini
# /etc/systemd/system/sacdfs.service
[Unit]
Description=SACD images as DSF and WAV files
After=network-online.target
Wants=network-online.target

[Service]
Type=notify
CacheDirectory=sacdfs
ExecStart=/usr/local/bin/sacdfs -f --cache-mb 64 --format dsf --index-cache %C/sacdfs /srv/sacd /mnt/sacd
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

sacdfs unmounts on SIGTERM, which is how systemd stops it, so the unit has no `ExecStop`
(`fusermount3` there fails under SELinux on Fedora and leaves the unit "failed" after every
stop). `CacheDirectory=sacdfs` gives the service `/var/cache/sacdfs` for the seek index cache
(a service has no `HOME`, so sacdfs would otherwise run without one).

The unit in the release archive ([deploy/systemd/sacdfs.service](../deploy/systemd/sacdfs.service))
adds options that limit what sacdfs may do and still keep the mount visible; they suit this
recipe too ([deployment guide, systemd unit](deployment.md#systemd-unit)).

`systemctl enable --now sacdfs`, `journalctl -u sacdfs` for the log. Services that read the
mount should say `After=sacdfs.service` and `Requires=sacdfs.service`. A container that
bind-mounts the mount point must bind its parent directory instead
([deployment guide](deployment.md#media-servers-in-containers-on-a-client-host)). A service that runs as root lets other users read the mount
(`--allow-other=no` keeps it to root). A service that runs as a user needs `--allow-other` and
`user_allow_other` in `/etc/fuse.conf` when other users read it.

## Troubleshooting

This section is for a mount you started yourself or from fstab or systemd. For the container,
and for sacdfs installed on a NAS, see [Troubleshooting the container](troubleshooting.md).

Run in the foreground with logging to see what sacdfs does: `sacdfs -f -v SOURCE MOUNTPOINT`
(`-vv` for debug detail).

A background mount (the default) logs nowhere, so its read errors and damaged-image warnings
are invisible. Start it with `--log-file /var/log/sacdfs.log` to keep the log (it records
the `mounted` line and warnings; add `-v` for more), or run it under systemd, where the log
goes to the journal: `journalctl -u sacdfs`.

- **`fusermount3: command not found`, or `failed to open /dev/fuse`:** install FUSE 3
  (package `fuse3`). In a container, pass `--device /dev/fuse --cap-add SYS_ADMIN`. Root mounts
  without a helper. Where only FUSE 2 is installed (package `fuse`; Synology DSM, for one), sacdfs
  mounts and unmounts through its `fusermount` instead.
- **`fusermount3: option allow_other only allowed if 'user_allow_other' is set in
  /etc/fuse.conf`** (or "--allow-other, for a user other than root, needs the line
  `user_allow_other` in /etc/fuse.conf"): add that line to `/etc/fuse.conf`, or drop
  `--allow-other`.
- **`Transport endpoint is not connected`:** sacdfs was killed (or crashed) without
  unmounting. Starting sacdfs again on the same mount point, as the same user, clears it; or
  `fusermount3 -u MOUNTPOINT` (`umount -l MOUNTPOINT` as root).
- **"... is mounted there and its server has exited":** a dead mount that isn't sacdfs's, or
  another user's. Unmount it as the message says, then start sacdfs again.
- **"... is still mounted there after 10 s":** a live mount is on the mount point, usually a
  sacdfs still running (`pgrep -a sacdfs`). Stop it, or mount somewhere else.
- **"SOURCE ... is the mount point", "... is inside the mount point", "... holds images",
  "... choose another --index-cache":** see [Where it can mount](#options); choose another
  mount point.
- **"... is not empty: its files are hidden while sacdfs is mounted":** only a warning; use an
  empty directory to avoid it.
- **`Illegal instruction` at start:** the x86-64-v3 build on a CPU without AVX2. Use the
  generic build; it converts with AVX2 where the CPU has it anyway.
- **A directory or disc is missing:** files that are not SACD images (a DVD-Video or
  Blu-ray `.iso`, say), and folders with no SACD image below them, sidecars included, are left
  out; a damaged image may be too. `-v` logs why. Images added after mounting appear without a
  remount. A file that is not an SACD image yet (a download still filling a file made at full
  size, or a copy in progress) appears within about 2 seconds of the write that makes it one
  (the refresh interval).
- **A track is missing:** a track the disc cannot play (empty, or running past the end of the
  image) is left out; `-v` logs the reason.
- **`--pcm-cutoff wide needs --pcm-rate 176400 or 352800`:** 88.2 kHz cannot hold the wide
  filter's band; choose a higher rate or another cutoff.
- **"Stale file handle" over NFS:** the image changed, or the WAV options did; reopen the file.
  After restarting sacdfs under an export, restart the NFS server too (above).
- **A tagger or scanner is slow on WAV files:** it is reading the audio, which is converted on
  demand. Use `--format dsf` for it ([Library scanners](#library-scanners)).
- **Seeks are slow with images on a network share:** each read of an image is a round trip.
  Keep the seek index cache on (the default), and consider running sacdfs on the server
  instead ([deployment.md](deployment.md)).
- **Characters in file names look wrong over SMB:** see
  [File names over SMB](deployment.md#file-names-over-smb).

Bugs are reported as in [CONTRIBUTING.md](../CONTRIBUTING.md#reporting-a-bug), with the
`-f -vv` log.

### Tracing reads

When playback stutters, the read trace shows what the player asked for and what each read
waited for. `-vv` turns it on with the rest of the debug log; `RUST_LOG=info,sacdfs::trace=debug`
turns on only the trace. Off, it costs one comparison per request. Each line starts with the
milliseconds since the mount started; times in a line are milliseconds too.

```text
[... DEBUG sacdfs::trace] 100.3 open fh=1 r=0 pid=3925367 size=750993795 "Example.iso #1 6ch .dsf"
[... DEBUG sacdfs::trace] 114.2 read fh=1 off=0 len=131072 miss q=0.0 sw=0.0 dec=16.2
[... DEBUG sacdfs::trace] 320.2 start-ahead r=0 start: frames 42-297
[... DEBUG sacdfs::trace] 279.5 read fh=1 off=1048576 len=131072 miss q=8.7 sw=0.0 dec=32.1 ahead=start 42-74
[... DEBUG sacdfs::trace] 328.3 read fh=1 off=1310720 len=131072 miss q=0.0 sw=92.6 dec=0.1
[... DEBUG sacdfs::trace] 421.2 read fh=1 off=1572864 len=131072 hit q=0.0 sw=0.0 dec=7.1
[... DEBUG sacdfs::trace] 1250.0 start-ahead r=0 stop: end at 297
[... DEBUG sacdfs::trace] 2001.2 ahead r=0 frames 297-429 took=751.0
[... DEBUG sacdfs::trace] 12202.8 close fh=1 r=0
```

- `open`, `close`: a file opened or closed; `r` numbers the open file in the `start-ahead` and
  `ahead` lines, `pid` is the process that opened it (Samba's, say).
- `read`: timed at its arrival, written at its reply. `hit` if its audio was decoded already;
  `q` the wait for a free request thread, `sw` the wait for the start-of-track decode-ahead,
  `dec` the rest (decoding, or waiting for frames another read is decoding); `got` when it
  returned less than asked (the end of the file), `failed` when it failed; `ahead` the frames
  (75 per second) it had decoded ahead.
- `start-ahead`: the start-of-track decode-ahead ([deployment.md](deployment.md#starting-playback-on-a-slow-cpu))
  starting, not starting and why, and stopping and why. `ahead`: a later window of read-ahead
  and how long it took.

Ten minutes of 6-channel DSF read in 128 KiB requests log about 10,000 trace lines (1.2 MB);
`-vv` adds about as many lines from the FUSE library, one per request.
To replay a recorded trace against another mount, see
[trace replay](notes/trace-replay.md).


## What has been tested

- **fstab and systemd:** run in a Fedora VM: mounted from fstab and from the unit, after a
  reboot, with `log_file` and the journal.
- **NFS export:** NFSv3 clients against a TOS 7.0 VM, with and without `--allow-other`.
- **Beets migration from 0.4.0:** a simulated mount only, not a real one.
- **Upsampled view on Windows:** checked by the automated test on GitHub's hosted Windows machine: the view lists, one file read whole has the same SHA-256 as the converter's own bytes. Not run by hand, and not run with a player.
- **Upsampled view on macOS:** checked by the automated test on GitHub's hosted Macs (Apple silicon on macOS 26, and Intel on macOS 15): the view over the Mac's NFS client lists, one file read whole has the same SHA-256 as the engine's conversion of the plain DSF, and a stop signal unmounts. Not run by hand, and not run with a player.

Per-client results are in [clients.md](clients.md).

## See also

- [Options](options.md)
- [What the mount shows](layout.md)
- [Tags and MusicBrainz lookup](tags.md)
- [Before you delete extracts](verify.md)
- [Troubleshooting the container](troubleshooting.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).