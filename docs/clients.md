[sacdfs](../README.md) › [Documentation](README.md) › Clients: players and music servers

# Clients: players and music servers

Which music servers, players and file tools work with sacdfs, the settings to use with each, and the known problems. Find your player in the table and follow its link. Every result here comes from a test; what was not tested is listed as such.

Settings are given as sacdfs options (`--format dsf`); in the container each has a variable (`SACDFS_FORMATS=dsf`), listed in the [deployment guide](deployment.md), which also covers the shares. The options are explained in the [user guide](user-guide.md#options).

## Summary

| Client | Version tried | Result | What matters |
|---|---|---|---|
| [Roon](#roon) | 2.x (official Roon Server image); 2.74 build 1719 | Works | `--format dsf`; the container needs the rights to mount the SMB share |
| [Plex](#plex) | Plex Media Server 1.43.5 | Works with settings | Turn on "Prefer local metadata"; `--cache-mb 16` |
| [Jellyfin](#jellyfin) | 12.4.0 (official image) | Works with settings | `--format dsf`; leave LUFS normalisation off |
| [Navidrome](#navidrome) | 0.64.2 | Works | `--format dsf` (or `dsf,wav`), `--flatten` |
| [Lyrion / Logitech Media Server](#lyrion--logitech-media-server) | 9.1.1 | Works with settings | Needs a DSD-capable player; run LMS as root on a direct mount |
| [MPD](#mpd-moode-volumio) (moOde and Volumio use it; neither was run itself) | 0.24.19 | Works with settings | `--format dsf`: the first scan is about 10 times faster |
| [MinimServer](#minimserver) | 2.2, updates 275 and 279 | Works | `--format dsf`; no transcoding without MinimStreamer |
| [Windows Explorer, PowerShell, Robocopy](#windows-explorer-powershell-and-robocopy) | Windows 11 build 26200 | Works | Set `SMB_USER` and `SMB_PASSWORD`: guest access is refused |
| [foobar2000](#foobar2000) | 2.26.2 and 2.26.3 with foo_input_sacd 2.0.27 | Works | Plays DSF and WAV from SMB or from the WinFsp drive |
| [JRiver Media Center](#jriver-media-center) | 36.0.38 and 36.0.51 (trial) | Works (partly tested) | Seeking and multichannel were not checked on every run |
| [MPC-HC and MusicBee](#other-windows-players) | MPC-HC 2.8.5, MusicBee 3.7.0 | Works | On the WinFsp drive; DSF plays |
| [Emby](#other-servers-and-players) | 4.10.2 | Works, no album art | Same on a plain copy of the files |
| [Kodi](#other-servers-and-players) | 21.3 (Windows) | Works, 70 of 93 tracks | Merges repeated discs, also on a plain copy |
| [Asset UPnP](#other-servers-and-players) | R2026-11-10 (trial) | Works | Also does its own WAV conversion |
| [Linux NFS and SMB mounts](#linux-nfs-and-smb-mounts) | Fedora 44, RHEL 10.1 and 9.7, Debian 13 and 12, Ubuntu 26.04 and 24.04 kernels | Works | Ubuntu 24.04 cloud image needs `linux-modules-extra` for non-ASCII names over SMB |
| [macOS mounts](#macos) | macOS 27.2 in a VM | Works from the command line | Remount after a restart or upgrade |
| [FFmpeg, sox, mediainfo, ExifTool, mpv, VLC](#ffmpeg-sox-mediainfo-exiftool-mpv-and-vlc) | 7.1.5, 14.4.2, 25.04, 13.25, 0.40.0, VLC 3 | Works | sox and ExifTool do not read DSF; this VLC cannot decode DSD |

Not tested:
- Plex with the current release: see [its section](#plex) for what is known and what is open.
- On macOS: Plex (needs a plex.tv sign-in), Kodi (does not start in a VM without OpenGL), Music, Swinsian, foobar2000 for Mac, IINA, Vox, HQPlayer, Audirvana, Colibri and MinimServer (an account, a licence page or a GUI-only library scan stood in the way).
- On Windows: Plex, Universal Media Server, Serviio, Audirvana, Dopamine, AIMP, MediaMonkey, MPC-BE and HQPlayer Desktop. Nothing was tested on a physical Windows PC.
- Roon on Windows and macOS, Audirvana Studio on Linux, Sonos and other network players.
- `--pauses kept`, `--tags DIR` and `--request-timeout` were left at their defaults in every client test, so this page makes no recommendation about them.

The sacdfs release each client was last run with, and the numbers behind the advice below, are in the [client test record](notes/client-tests.md).

## Roon

Roon Server's official image runs as an app on the same NAS as sacdfs, with the share added as a network share over SMB. Roon imports folder art and `Artwork/` trees, a relative-path playlist with all of its entries, and shows each multichannel area as its own album. It picks up upgrades and new sidecars by itself, because folder times move when the files change, and playback continues through a sacdfs restart.

Setup:
- `SACDFS_FORMATS=dsf` (`--format dsf`): with both formats every track appears twice. Roon plays DSD and converts it itself.
- `SACDFS_FLATTEN=1` and the default `SACDFS_CACHE_MB` (32; 16 also works).
- Give sacdfs a fixed address on a Docker network of its own so that Roon can reach SMB on port 445, and give Roon's container `cap_add: [SYS_ADMIN, DAC_READ_SEARCH]` and `security_opt: [apparmor=unconfined]` so it may mount the share. The [Roon guide](install/roon.md) has the steps.
- Write playlist entries as paths relative to the share.
- Remove extracts of the same discs, or Roon may play either copy.

Known problems:
- Roon's audio analysis reads every track in full: expect a CPU burst after adding a large library, or lower the analysis speed in Roon.
- A sacdfs release that changes the files' output makes Roon see every track as modified once; see [restarts and rescans](#restarts-and-rescans).

Not tested: a restart during a scan, and Roon on a machine other than the NAS.

## Plex

Plex Media Server over SMB (a CIFS mount, read-only) found every track of a 35-image library (406 of 406), with the codec shown as DSD, and a sacdfs restart mid-test was recovered by Plex's CIFS mount by itself. A transcode to MP3 started in 0.03 to 0.73 s.

Setup:
- `--cache-mb 16`.
- Turn on **Prefer local metadata** (library settings, Advanced) or use the "Plex Personal Media" agent. Without it Plex's default agent gives both copies of a disc the online release's title and shows them as two albums with the same name; with it you get "Album" and "Album (Multichannel)". For an existing library, turn it on and run "Refresh All Metadata".
- For a Plex container on a host that mounts sacdfs, bind the mount's parent with `rslave`.
- Consider turning off the nightly deep analysis: it read every file once (55 GiB in 874 s) in one test. Keeping the 16 MiB cache also helps.

Known problems:
- Two findings of earlier hand runs are open. In one library 3 albums (26 tracks) show a blank album title in Plex although sacdfs serves one. In another, Plex did not see 20 of 291 images. Neither was repeated or explained since: Plex needs a plex.tv account, which the automatic player checks do not have. So it is not known whether they still happen with this release.
- Plex used the folder art for 24 of 42 albums, the same as on a plain copy of the files.

Not tested: playback through a Plex client on a current release, and Plex on Windows or macOS (the unclaimed server needs a plex.tv sign-in).

## Jellyfin

Jellyfin (official image) found every track with the codec, channels and durations set, listed the two kinds of multichannel area as their own "(Multichannel)" albums, used folder art for the albums that have a cover, and transcoded whole tracks to MP3, including a 5.1 DST track. A transcode started at 60 % of a track sent its first bytes in under 10 ms.

Setup:
- `--format dsf`: its ffprobe reads about 5 MB of each stereo WAV and 12 to 14 MB of each 5.1 WAV, which sacdfs must convert. In one first scan sacdfs served 17.9 MiB with `dsf` and 648.5 MiB with `dsf,wav`.
- Leave LUFS normalisation off (the default): with it on, Jellyfin opened every file twice and read 40.0 GiB from sacdfs for a library of 22.0 GiB.
- Bind the mount's parent directory with `rslave` if Jellyfin is in a container.

Known problems: Jellyfin fetches online art for some albums that have none locally, so art counts differ from what sacdfs shows.

## Navidrome

Navidrome (official image) found every track with `dsf` and with `dsf,wav`, used folder art for each album that has a cover, and showed multichannel areas as separate albums. Raw streams with ranges returned in tens of milliseconds, and an MP3 transcode of a 5.1 DST track worked. Renamed and removed images were followed within 5 s: the next full scan marked the removed disc's files missing.

Setup:
- `--format dsf` (or `dsf,wav` if you want both), `--flatten` and the default `--cache-mb`.
- Keep the default `(Multichannel)` album suffix if you want Stereo and Multichannel as separate albums.
- Bind the mount's parent directory with `rslave` if Navidrome is in a container.

Known problems: none seen. After sacdfs was stopped and started again under a running container with the parent bound, the files showed again and a full scan went through.

## Lyrion / Logitech Media Server

Lyrion Music Server (official image) found every track, used the folder art for albums that have a cover, and showed multichannel areas as separate albums. A rescan with nothing changed made 0 opens and 0 reads. Playback is native DSD: the stock `convert.conf` passes DSF through, so the player must decode DSD. squeezelite 2.0 with DSD support decoded a stereo DSF itself; a 5.1 DSF stopped at once because squeezelite is stereo-only.

Setup:
- `--format dsf` (or `dsf,wav`) and `--flatten`.
- A player without DSD gets nothing unless the third-party DSD Player plugin is added.
- On a direct (FUSE) mount in a rootless container: the official image runs LMS as an unprivileged user (uid 499), which cannot read a mount made without `allow_other`, and LMS refuses to run as root unless told to. Set `PUID=0`, `PGID=0` and `EXTRA_ARGS="--user root"` (root in a rootless container is the mount's owner).

- On a first start LMS has no music folder and scans nothing: set it in its settings.

Known problems: the DSF bitrate shows as 0. That is LMS's own behaviour (9.1.1, December 2026: 0 for all 455 test tracks, on the mount and on a plain copy alike); its DSF reader sets no bitrate. Reading the container's SMB or NFS share instead of a direct mount was not validated with LMS.

## MPD, moOde, Volumio

MPD plays DSF as DSD (`audio: dsd64:2` and `dsd64:6`; DoP or native DSD to a capable output, otherwise MPD converts), and a seek to 100 s in a 5.1 DST DSF worked at once. `mpc update` with nothing changed took 0.07 s and made 0 opens. moOde and Volumio use MPD, but neither was run itself.

Setup:
- `--format dsf`. MPD's first scan of 93 files took 0.34 s with `dsf` and 3.6 s for 186 files with `dsf,wav`, about 10 times as long, because FFmpeg probes 5,000,000 bytes of each WAV file and sacdfs converts it ([figures](notes/client-tests.md#mpd-moode-volumio)). If another client needs WAV, run a second mount with `dsf,wav` for it.
- `--flatten`, and bind the mount's parent with `rslave` if MPD is in a container.
- Folder art needs no renaming. MPD looks only for files named `cover.*` in the track's folder, so sacdfs also shows a folder's cover as `cover.jpg` (or `.png`, `.webp`) in each area, as the same file. With that, MPD found the cover in all 6 areas that have one.

Known problems: a cover in a different letter case, such as `Cover.PNG`, counts as a cover and is not aliased; untested with MPD.

## MinimServer

MinimServer (official image, starter licence) listed every file within a second, used the cover art for the albums that have a cover, and served items as `audio/x-dsf` with ranges: a 1 MiB range at mid-file answered in 4 to 8 ms, and a whole 5.1 DST DSF (447 MB) streamed in 6.4 to 9.3 s. A restart with its cache made 0 opens and 0 reads.

Setup: `--format dsf` and `--flatten`.

It leaves the disc number at the end of an album title out ("Box set, disc 2" is shown as "Box set") and so puts the discs of a set together. That is its own way of showing sets.

Known problems: DSD is served as is; a player that needs transcoding needs MinimStreamer, which was not tested. `dsf,wav` was not tried with MinimServer.

## Windows Explorer, PowerShell and Robocopy

Over SMB 3.1.1 to the container on the same host, a recursive listing of 213 entries took 0.1 s. The details pane reads WAV tags (artist, album, year, track, title, length); DSF shows only size, date and type, because Windows has no DSF property handler. Robocopy `/MIR` copied every file with no failures, the audio copies hash identically to the served files, and a second pass skipped them all in 0.1 s. WAV files over 4 GiB (RF64) read, seek and hash correctly. Writes (create, rename, delete, attribute changes) fail at once. For the native WinFsp drive, see the [Windows guide](install/windows.md).

Setup:
- Set `SMB_USER` and `SMB_PASSWORD`: Windows 11 24H2 and later refuse guest access. See [Windows](deployment.md#windows) and [file names over SMB](deployment.md#file-names-over-smb).
- Another SMB port works: `net use S: \\host\sacd /user:... /TCPPORT:18445` (one port per server name).

Known problems:
- A name with a colon or a question mark (14 of 186 in one library) lists and opens normally, but Windows shows a placeholder glyph in place of the character ([file names over SMB](deployment.md#file-names-over-smb)).
- WAV `LIST`/`INFO` text is in Windows-1252, so accented Latin text shows correctly in Explorer; a field with characters outside it (CJK, Cyrillic, Greek) is left out of INFO and Explorer shows no value. Programs that read the `id3 ` chunk show the full text. Windows reads `INFO` in the ANSI code page and the format has no field to name another, so this is the format's limit and not a fault to fix in sacdfs; a test with Japanese, Chinese, Korean, Cyrillic and Greek titles checks that the `id3 ` chunk keeps the full text and `INFO` has none of it. Not yet checked on Windows.
- A file open during a sacdfs restart fails; the mapped drive works again without remounting.
- In a Windows virtual machine with an emulated e1000e network card, Robocopy ran at one of two speeds, 3 to 4.5 times apart. The cause is the emulated card: use a virtio-net card with the NetKVM driver, or turn receive-side scaling off ([measurements](notes/client-tests.md#windows-explorer-powershell-and-robocopy)).

Not tested: a physical Windows PC.

## foobar2000

foobar2000 with foo_input_sacd 2.0.27 added the whole share (186 files) in 4 s with title, artist, album and length on every file, shows folder art, and recognises DSD64 and 24-bit 176.4 kHz PCM and the stereo, 5-channel and 6-channel layouts. Playback starts in 0.33 to 0.38 s, a seek to 60 % works, and a track played to its end and the next began. Over WinFsp, 93 of 93 tracks were found with tags and art. The audio at the sound device was byte-identical to a local copy for full tracks of stereo DSF, 5-channel DST DSF and stereo WAV, also while foobar2000 added the whole drive and large WAV files were read.

Setup: the tests used the foo_input_sacd component for DSD; sacdfs needs no particular option.

Not checked: audio quality and DST multichannel output. These were hand runs on Windows. The automatic player checks have no Windows machine, so foobar2000 was not tested again with the current release, and how it reads files (its [read trace](notes/trace-replay.md)) was not recorded.

## JRiver Media Center

JRiver Media Center (trial, no account needed) imported the share with default options (186 files in 14 s on the earlier run; 934 files and 54 albums in 28 s on the later one) with artist, album, title and track tags, and artist art for 3 of 5 artists. A DSF starts playing, converted to PCM. In a virtual machine the emulated sound device needed the output rate lowered: to 176.4 kHz (from 352.8 kHz) on the first run, and to 48 kHz in DSP Studio on the later one, which it needs for local files too.

Setup: sacdfs needs no particular option.

Not checked: seek, playing to the end, multichannel, and a quiet rescan.

## Other Windows players

On the WinFsp drive, MPC-HC 2.8.5 plays DSF with audio byte-identical to a local copy. MusicBee 3.7.0 imported 934 files and 54 albums with tags, DSD64 and channel counts and durations, and plays DSF. JRiver and MusicBee do not give byte-identical output from run to run even for a local file, and sacdfs adds no difference beyond that.

## Other servers and players

- **Emby 4.10.2:** every track found, tags and streams correct, but no album art and no album for a disc without text. This is Emby's own behaviour: it is the same on a plain copy of the files, so sacdfs has nothing to change. Works over FUSE, SMB, NFS, on macOS over local NFS, and on Windows over WinFsp and SMB.
- **Kodi 21.3:** 70 of 93 tracks, because Kodi merges repeated discs (the same disc in three sector formats). This is Kodi's own behaviour: it is the same on a plain copy of the files, so sacdfs has nothing to change. Works on Windows over WinFsp and SMB.
- **Asset UPnP R2026-11-10 (trial):** 93 of 93 tracks with art, DSF as it is, and its own WAV and L16 conversions. On macOS it worked when started from a shell; started from the Finder session it stayed at "Scanning Library..." and sent no request to sacdfs, and the cause was not found.
- **Windows Media Player library:** WAV files were added (93 of 93) with durations right; DSF is refused because Windows has no DSF support.
- **VLC (command line):** no DSD decoder, as on Linux. A stereo WAV decodes; a 6-channel WAV of 0.17 s gave no output, also on a plain copy.

## Linux NFS and SMB mounts

Each client mounted NFSv4.2 on the default port and SMB 3.1.1 on a custom port, in a VM with its own kernel, `nfs-utils` and `cifs-utils`, against the published container:

| Client | Kernel | Result |
|---|---|---|
| Fedora 44 | 6.19 | All checks pass |
| RHEL 10.1 | 6.12 | All checks pass |
| RHEL 9.7 | 5.14 | All checks pass |
| Debian 13 | 6.12 | All checks pass |
| Debian 12 | 6.1 | All checks pass |
| Ubuntu 26.04 | 7.0 | All checks pass |
| Ubuntu 24.04 | 6.8 | All pass except that non-ASCII names are shown in ISO-8859-1 over SMB (below) |

The checks, on each of NFS and SMB: `find` and `ls -lR` list every file with no error output; `stat` sizes and `df` are right; `getfattr -d` returns at once with no attributes; `touch`, `mkdir`, `rm`, `mv`, `truncate` and an append fail at once, none hangs; sample files, including a WAV over 4 GiB (RF64), hash like the server's read, and ranges across 4 GiB equal it; four readers of one file plus a tagger all finish.

- **Ubuntu 24.04 over SMB:** the cloud image has no `nls_utf8` module (it is in `linux-modules-extra-$(uname -r)`), so the kernel's CIFS client falls back to ISO-8859-1 and a name with a non-ASCII character does not match (`stat` fails for 4 of 206 files). With the package installed the files are found. This is the client's packaging, not sacdfs.
- **Read-ahead of the kernel SMB client:** by default the client reads 4 MiB at a time and reads ahead up to 8 MiB, so a library scan that wants each file's header and tags makes sacdfs read, decode and serve about 1.8 MB per file. `rsize=262144` on the mount brings that to 262 KB, with faster copies and unchanged player reads; `cache=none` brings it to 99 KB, with each player read one round trip. `rasize` cannot go below `rsize` (the kernel refuses the mount). Figures: [performance](notes/performance-measurements.md#client-settings-on-a-nas-062); advice: [deployment](deployment.md#linux).
- **Extended attributes:** `ls -lR` over NFS exits 0 with no errors and causes 1 `GETXATTR` and 238 `LISTXATTR` requests for 206 files; over SMB it causes none. There is no request storm.
- **Container restarts:** after a restart of the container, a Podman NFS mount needs a remount; see [NFS and restarts](deployment.md#nfs-and-restarts) and [SMB and restarts](deployment.md#smb-and-restarts).
- **fstab and systemd:** the documented fstab line for a local mount (with `mount.fuse` linked) mounted with `mount -a` and after a reboot; the documented `Type=notify` unit started, survived a reboot and stopped without a failed state. The NFS and SMB lines of [the Linux client guide](install/linux-client.md) mounted, were mounted after a reboot with the server up, and the SMB automount worked once the server was back.
- **RF64:** a real 6-channel WAV of 4.07 GiB (`--pcm-rate 352800`) hashes the same through FUSE, over NFS and over SMB, and ffprobe, FFmpeg, sox, MediaInfo, ExifTool, mpv and VLC handled it through the mount; Navidrome imported it. Jellyfin, Lyrion, MPD and MinimServer were not tried on it.

Cold-seek and read-latency figures for NFS and SMB are in [performance](notes/performance-measurements.md#client-side); the mount commands are in the [deployment guide](deployment.md#linux). For containers see [the Docker and Podman guide](install/docker-podman.md).

## macOS

Checked from the command line in a VM on Apple hardware, headless, with SMB (`mount_smbfs`) to the published container and, for servers, `sacdfs-nfs` over the Mac's own NFS client:
- The mount works, is read-only, and lists at once; `ls -lR` of a 12,434-file tree took 6 s. No `._` or `.DS_Store` files are served, and probes for them return "No such file".
- Quick Look makes thumbnails for DSF and WAV. Spotlight indexing is disabled on an SMB mount, though `mdls` and `mdimport` read both formats. `afinfo` reads the WAV and cannot open a DSF (no CoreAudio DSD support).
- `cp`, `mv`, `rm`, `mkdir`, `touch`, `chmod`, `ln`, `truncate` and `xattr` all fail cleanly with "Read-only file system". A DSF and a WAV copied with `cp` hash like the mount's, and `rsync` of a 6.9 GB album copied 19 files identically, then 0 on a second run.
- A 7.4 GB six-channel 352.8 kHz WAV (needs `SACDFS_PCM_RATE=352800`) reads as RF64, and seeks across 4 GiB return in about 0.1 to 0.2 s.
- Navidrome, Jellyfin, Emby and Asset UPnP behave as on Linux over `sacdfs-nfs`.

Known problems:
- After a restart or an upgrade of the container the Mac drops the SMB mount within seconds, and `ls` fails or is empty until a remount, which works at once ([SMB and restarts](deployment.md#smb-and-restarts)).
- sacdfs and Samba serve names precomposed (NFC) and macOS lists them decomposed (NFD). Of 357 non-ASCII file names, 111 spell differently in the two forms, and once macOS has cached a folder's listing a precomposed lookup of those fails; a decomposed one always works. The client setting `dir_cache_off=yes` in `nsmb.conf` made all 357 names open by both spellings.
- Not tested on macOS: Finder views, DSD player apps, sound or playback.

## FFmpeg, sox, mediainfo, ExifTool, mpv and VLC

Tested through the mount on Debian 13 packages, one track from each album area in both formats (14 files), against the duration in the DSF header. Nothing here is specific to sacdfs: every result is the same as for a plain copy of the file.

| Tool | DSF | WAV |
|---|---|---|
| ffprobe | Duration within 0.5 s of the header, title, artist, album and track tags, codec `dsd_lsbf_planar` | Same duration (within 0.6 s), tags present |
| ffmpeg | Seek to 60 % and decode 5 s: no errors on all 7 | Same, 7 of 7 |
| MediaInfo | Duration and tags, 7 of 7 | 7 of 7 |
| mpv | Seek to 60 % and play 3 s: 7 of 7 | 7 of 7 |
| sox | Not supported (`no handler for file extension dsf`) | `soxi` duration, tags and `trim` seek, 7 of 7 |
| ExifTool | "Unknown file type": it has no DSF reader, and gives the same on a plain copy | Tags and duration, 7 of 7 |
| VLC | This build cannot decode DSD (the same on a plain copy of a file) | Plays 3 s from 60 %: 7 of 7 |

Not checked: Windows and macOS builds of these tools.

## General recommendations

- **Run sacdfs on the NAS, next to the images.** The clients then see ordinary files over SMB or NFS. A cold seek costs about 5 to 6 ms over SMB on a gigabit LAN ([deployment](deployment.md)).
- **The default cache suits a NAS.** The default `--cache-mb` is 32 (16 under a memory limit below 256 MiB). With it, a library scan like Plex's or an import like Roon's peaks at about 46 MiB of memory. 16 still works; 32 keeps several fast readers of one image at full speed. A larger cache does not make a scan faster: MPD's first scan took the same time with 256 as with 16. See [Memory](deployment.md#memory).
- **Containers on a host that mounts sacdfs:** bind the mount's *parent* directory with `rslave` (`-v /srv/sacd:/media:ro,rslave`), not the mount point. A container that bound the mount point, or the parent without `rslave`, failed every read ("Socket not connected") after sacdfs was killed and started again; after a clean stop the old process kept running to serve it, so it never saw the new one. The container with the `rslave` parent bind lost the mount while sacdfs was down and saw the new one as soon as it was up ([deployment](deployment.md#media-servers-in-containers-on-a-client-host)). On an SELinux host the bind needs no relabelling option (`:z` cannot relabel a FUSE mount); the servers' own data volumes do need one.
- **Choose formats for the client.** `dsf` alone for servers that probe with FFmpeg (MPD, Jellyfin) and for Roon; `dsf,wav` only where a client needs WAV. Use `--flatten` so that each disc's `Stereo` and `Multichannel` folders sit under the album.
- **Folder art:** sacdfs places a copy of the cover beside the image inside each area folder (`Stereo`, `Multichannel`). Jellyfin, Navidrome, LMS and MinimServer used it for every album area with a cover, and Roon used it. MPD uses only files named `cover.*`, so sacdfs also shows the cover under that name. For Plex see [its section](#plex).
- **Multichannel copies:** sacdfs adds ` (Multichannel)` to the album tag by default. With it, Jellyfin, Navidrome, LMS, MPD and MinimServer showed the multichannel areas as their own albums; Plex needs "Prefer local metadata". `--no-multichannel-album-suffix` turns it off; it was not tried with any client.
- <a id="restarts-and-rescans"></a>**Restarts and rescans.** Scanners that skip unchanged folders (Roon) decide from folder modification times. A new sidecar, a tag change or a sacdfs release that changes the files moves the times of the disc's folders and every folder above it, and new sidecars and images show up within a few seconds without a restart (tested with Roon). How folder times are set is in the [user guide](user-guide.md#times-sizes-and-free-space). Server rescans with nothing changed read nothing: 0 opens for MPD, MinimServer and LMS, and 0 reads for Navidrome. A renamed or removed image is also freed in sacdfs, and Navidrome followed both.
- **Several players starting at once on one hard disk.** Once playing, no read took over 0.5 ms in the hard-disk test. When four players start at the same moment, their first seeks queue on the disk and the slowest read took 116 to 156 ms (39 to 62 ms when they start 2 s apart). The disk sets this limit, and no sacdfs setting changes it ([performance](notes/performance-measurements.md#client-side-where-the-slow-reads-come-from-71)).

## Reported by users

Results from users on their own hardware. We did not run these ourselves, so they are not in the summary table. The sacdfs version is given where the report gives it.

- **Netgear ReadyNAS Pro Pioneer**, ReadyNAS OS 6.10.10, Intel Pentium Dual E2160 (2 cores, 1.8 GHz), sacdfs built from source, files shared through the NAS's own Samba ([#287](https://github.com/dsd-toolbox/sacdfs/issues/287)). Playback was reported as perfect for:
  - **Eversolo DMP-A6ME** (firmware 1.6.15): stereo and multichannel DSF and WAV.
  - **HEOS** on a Marantz AV10 and NR1200: stereo DSF and WAV.
  - **JRiver Media Center 36**: stereo and multichannel WAV, and stereo and multichannel DSF sent to the Eversolo.
  - **USB Audio Player Pro 7.1.3.1** on a Pixel 8 Pro (Android 17), into several DACs: stereo DSF and WAV.

  The NAS has 4 GB of memory, with about 660 MB in use by programs on the whole NAS. With 1,891 ISO files, the user reported the library loaded in under 3 seconds. Not reported: sacdfs's own memory use, client scan times and the sacdfs options.

## What was tested

The test library was small except where noted: 5 images (plain DSD, DST, hybrid, DST stereo-only, raw), 93 tracks, so 186 files with `--format dsf,wav` (20 tracks of each format are multichannel). No file in it was over 4 GiB; RF64 WAV was tested separately on larger real files. Emby, Kodi and Asset UPnP, and the Windows and macOS rounds, used a CC0 test corpus of 33 discs. Windows tests ran in virtual machines, not on physical hardware, and nothing was played to a physical sound device. The per-release logs, the library of each run and the not-tested lists are in the [client test record](notes/client-tests.md); what is run for each release is in the [test plan](test-plan.md).

## Reporting a client

Open an issue with the label `documentation` that links [the client-test issue](https://github.com/dsd-toolbox/sacdfs/issues/82), and title it "Client: NAME VERSION". Include:

- the client and its version, and the sacdfs version (image tag or `sacdfs --version`);
- how it was connected: SMB, NFS, a direct bind, or a bind with `rslave`;
- the sacdfs options (`--format`, `--flatten`, `--cache-mb`, `--pauses`, `--tags`) and library size (images, tracks);
- scan time and tracks found against the files expected, re-scan time, sacdfs memory and CPU;
- tags, duration, art, multichannel naming, seeking and playback, each as seen or not checked;
- errors and warnings from the client and the sacdfs log (`-v` for more).

Leave out names of albums, artists, paths, hostnames and addresses. Say "untested" or "partial" for anything not checked.

## See also

- [Client test record](notes/client-tests.md)
- [Deployment reference](deployment.md)
- [Install guides for players](install/README.md#which-player-or-music-server)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
