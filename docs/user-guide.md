[sacdfs](../README.md) › [Documentation](README.md) › User guide

# User guide

How to use sacdfs once it is installed: what the mount shows, the two formats, the options
you are likely to change, how other devices reach the tracks, and how to start sacdfs at boot.
To install it, see the [install guide](install/README.md). Every option is in
[options.md](options.md).

To mount means to make the tracks appear in a folder. That folder is the mount folder, and
"the mount" is what it shows while sacdfs runs.

## Mount and unmount

If the installer or a package set sacdfs up, it is mounted already and you can skip this
section; [after the installer](install/README.md#after-the-installer) says how to stop it
and change its options. To mount by hand on Linux (if you only unpacked the release archive,
type `./sacdfs` in its folder):

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
mkdir -p ~/sacd
sacdfs ~/music/sacd-images ~/sacd
ls ~/sacd
fusermount3 -u ~/sacd
```

The first argument is one `.iso` file, or a folder that sacdfs searches for `.iso` files,
subfolders included. The second is an existing folder, best an empty one. `sacdfs` returns
when the mount is ready and keeps running in the background. The last line unmounts; as root
use `umount ~/sacd`.

*You should see* one folder per disc after `ls`.

Things to know:

- Add `-f` to keep sacdfs in the foreground and see its log. Add `-v` for more detail.
- A background mount writes no log unless you give `--log-file FILE`, or run it under systemd.
- The images must not be inside the mount folder. sacdfs refuses such a mount and says why.
- If a file is still open when you unmount, sacdfs stops when it is closed, or after
  10 seconds (`--stop-grace`).
- Other users of the computer can read the mount when sacdfs runs as root. As a normal user,
  add `--allow-other`, which needs the line `user_allow_other` in `/etc/fuse.conf`. A music
  server that runs under its own user needs this.

On Windows and macOS the commands differ: see [Windows](install/windows.md) and
[macOS](install/macos.md). Everything below applies to all systems.

## What the mount shows

```text
MOUNTPOINT/
  Artist/Album/disc/            the folders of your images, then the image's name without .iso
    Stereo/
      01 - Title.dsf
      01 - Title.wav
      02 - Title.dsf
      02 - Title.wav
    Multichannel/
      01 - Title.dsf
      01 - Title.wav
    folder.jpg                  cover art that lies next to the image
```

- Each track is there as a DSF and a WAV file. `--format dsf` or `--format wav` shows one kind.
- `Stereo` and `Multichannel` appear for the areas the disc has.
- File names come from the track titles. A track without a title is `NN - Track NN`.
- A file that is not an SACD image, for example a DVD image, is left out. So is a track that
  the disc itself cannot play. `-v` logs each one with the reason.
- File sizes are exact from the start. Listing a folder, or reading a file's tags, decodes
  no audio.
- The mount is read-only. Nothing in it can be written, renamed or deleted.
- New and removed images appear and disappear within a few seconds, without a remount.

**Shorter paths: `--flatten`.** If a folder holds nothing but one image, also through a chain
of such folders, `--flatten` puts `Stereo` and `Multichannel` directly into the outermost of
them. `Artist/2001 - Album/rip/disc/Stereo` becomes `Artist/2001 - Album/Stereo`. The folders
directly in the source (usually the artists) always stay.

## Play from other devices

sacdfs makes the tracks appear on the computer it runs on. Other devices reach them through
file sharing.

- **On a NAS, with sacdfs as a program:** share the mount folder (for example `/volume1/sacd`)
  with the NAS's own SMB or NFS service, as you share any folder. Read-only is enough.
- **With the container:** it shares the tracks itself, over SMB on port 10445 and NFS on port
  12049 ([the container](deployment.md)). To mount these on a client, see
  [mounting the shares on clients](deployment.md#mounting-the-shares-on-clients).
- **On a Linux computer, over NFS:** export the mount with the kernel NFS server. The export
  needs an `fsid`, because a FUSE mount has no device number:

  ```text
  /srv/sacd  192.0.2.0/24(ro,fsid=4242,no_subtree_check)
  ```

  sacdfs must allow other users (`--allow-other`, the default as root). To restart sacdfs,
  stop the NFS server first and start it again afterwards; clients wait meanwhile.

Files keep their identity across restarts of sacdfs, so NFS clients carry on. If an image or
a WAV option changes, the old file handle becomes "stale"; the player must open the file
again.

## Start at boot

The installer and the packages set this up for you: skip this section. By hand, there are two
ways.

**systemd.** Save this as `/etc/systemd/system/sacdfs.service`, with your own folders:

```ini
[Unit]
Description=SACD images as DSF and WAV files
After=network-online.target
Wants=network-online.target

[Service]
Type=notify
CacheDirectory=sacdfs
ExecStart=/usr/local/bin/sacdfs -f --index-cache %C/sacdfs /srv/sacd-images /srv/sacd
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

Then run `systemctl enable --now sacdfs`. The log is in `journalctl -u sacdfs`. systemd stops
sacdfs with a signal and sacdfs unmounts by itself, so the unit needs no stop command. A
service that reads the mount should say `After=sacdfs.service` and `Requires=sacdfs.service`.

**fstab.** One line in `/etc/fstab`:

```text
/srv/sacd-images  /srv/sacd  fuse.sacdfs  ro,allow_other,format=dsf,_netdev,nofail  0 0
```

Options are written without the leading dashes and with underscores: `cache_mb=64`,
`pcm_rate=88200`, `flatten`. A list uses `+` in place of the comma: `format=dsf+wav`. An
option sacdfs does not know is an error. On Fedora, `mount` needs a helper named `mount.fuse`,
which the package `fuse` brings.

## More

The rest of this page is reference. Read the part you need.

## DSF files

Standard DSF files: DSD64 (2.8224 MHz, 1 bit), with an ID3v2.4 tag at the end.

- The audio is the disc's own DSD. sacdfs does not convert it. Some discs store it
  compressed with DST (Direct Stream Transfer), which is lossless. sacdfs decodes it.
- The tests compare the audio with checksums made by an independent extractor
  ([quality](quality/README.md#dsf-files-the-discs-own-audio)).
- The pauses between tracks are left out. `--pauses kept` gives each track with its pause, as
  some extractors write them.
- The channel layout follows the disc: stereo, 5.0 or 5.1.

## WAV files

The same tracks converted to 24-bit PCM, for players and DACs that do not take DSD.

| Option | Default | Other values | Change it when |
|---|---|---|---|
| `--pcm-rate` | `176400` | `88200`, `352800` | your player or DAC takes no more than 88.2 kHz, or your CPU is slow; or your DAC takes 352.8 kHz |
| `--pcm-cutoff` | `40` (kHz) | `30`, `wide` (about 80 kHz; needs 176.4 or 352.8 kHz) | you want more or less of the band above 20 kHz. DSD has strong noise up there; the low-pass keeps it away from your amplifier and speakers |
| `--pcm-filter` | `precise` | `fast` | your CPU cannot keep up. `precise` measures better and takes about 1.8 times the CPU time. The 32-bit x86 build uses `fast` by default |
| `--pcm-gain` | `0` (dB) | `-60` to `24` | the WAV files are too quiet next to your other music. At 0 dB nothing can clip. With a gain, samples over full scale are limited and the log counts them |

- The files are gapless: played one after the other, the tracks of an area are one continuous
  stream.
- A file over 4 GiB is written as RF64, the WAV format for large files, which FFmpeg and
  most current software read. Stereo at
  176.4 kHz reaches that after about 67 minutes, six channels after about 22.
- The same release, options and image always give the same bytes. A new release can change
  them when the conversion improves; the changelog says so. The DSF bytes do not change.
- Measured figures for both filters: [quality](quality/README.md#wav-files-the-conversion).

A program that reads every file in full (a loudness scan, a fingerprinter) makes sacdfs
convert every WAV file. Give such programs a mount with `--format dsf`.

## Tags

Both files of a track carry the same ID3v2.4 tag, made from the text on the disc: title,
performer, album, album artist, track and disc number, composer, date, genre, ISRC and more.
WAV files also carry a `LIST`/`INFO` chunk for software that reads only that, such as Windows
Explorer.

- **A disc without text.** A track without a title is tagged `Track NN`. If the disc names no
  album or artist, sacdfs takes them from the path of the image when it has a clear shape:
  `Artist - 2001 - Album.iso`, or `Artist/2001 - Album/Artist - Album.iso`. Nothing is looked
  up on the network for this.
- **Multichannel copies.** The album tag of the files in `Multichannel` ends in
  ` (Multichannel)`. Without that, many music servers merge the two areas into one album with
  every track twice. `--no-multichannel-album-suffix` turns it off.
- **Your own tags.** The mount is read-only, so a tag editor cannot change the files. Put
  your corrections into a tags file per disc, or a sidecar file next to the image, and sacdfs
  serves them ([tags](tags.md)).
- **A sidecar file from foobar2000.** Put `Album.xml` in the same folder as `Album.iso`. It
  can correct the disc's text and add what the disc does not have: the original release date
  (`originaldate`), tempo (`bpm`), key (`initialkey`), `isrc`, and MusicBrainz and AcoustID
  ids. Players get each as the usual tag
  ([all fields](tags.md#tag-corrections-from-a-sidecar-file)).

### Looking tags up

`sacdfs tags fetch` looks a disc up on MusicBrainz and writes what it finds into the disc's
tags file. A mount with `--musicbrainz` does the same in the background. Nothing is sent
anywhere unless you ask for it ([tags](tags.md#looking-tags-up-sacdfs-tags-fetch)).

## One area of each disc: `--areas`

A player that scans both folders shows every disc twice. `--areas stereo` or
`--areas multichannel` leaves the other area out. A disc that has only the other area still
shows that one, and `-v` names these discs.

## DSD128, DSD256 and DSD512: `--upsample`

For a DAC that sounds better to you at a higher DSD rate, sacdfs can also show each stereo
disc at DSD128, DSD256 or DSD512. It is off unless you ask:

```text
sacdfs --upsample dsd256 SOURCE MOUNTPOINT
```

Each disc then has a folder `Stereo [DSD256]` next to `Stereo`, with the same file names.
Name several rates with commas: `dsd128,dsd256,dsd512`.

- The files are made by [dsd-upsample](https://github.com/dsd-toolbox/dsd-upsample-rs) from
  the disc's DSD64, and are the same bytes that its command line makes from the DSF file.
- Stereo and DSF only: no multichannel, no WAV.
- A file is made when a player first reads its audio, and kept in a cache folder
  (`--upsample-cache`, 10 GiB by default). Listing folders and reading tags make nothing.
- The files play 6 dB quieter than the DSD64 ones. The converter leaves this headroom so that
  it does not have to limit the signal. Make it up with the volume control.
- From 0.13.0 the DSD128 and DSD256 files are not the same bytes as before: the converter has
  better noise filters at these rates ([figures](quality/0.13.0.md)). Whether that can be heard
  was not tested. DSD512 did not change. Files that an older version left
  in the cache folder are not played any more. They go when the room is needed, or you can
  delete them while sacdfs is not running.
- The conversion runs while you listen, so it needs a CPU that is faster than playback.
  DSD512 needs the most. Play one album at the rate you want before you rely on it. If the CPU
  is too slow, the track stutters and the log reports reads that had to wait.
- DSD1024 is not offered here: converting while playing leaves too little margin. The
  dsd-upsample command line makes such files ahead of time.
- It works on Linux (x86-64 and ARM 64-bit), macOS and Windows.

## Cover art and other files next to the images

Files that lie next to an image show up next to its tracks, unchanged and read-only:

- pictures (`jpg`, `jpeg`, `png`, `webp`), playlists (`m3u`, `m3u8`);
- folders named `Artwork` or `Scans`, with everything in them.

The pictures also appear inside `Stereo` and `Multichannel`, and one of them under the name
`cover.jpg` (or `.png`, `.webp`) if none has that name. Some music servers look for art only
beside the audio files, and some only for that name.

`--sidecars` changes the list. `--sidecars default,cue,Covers/` adds `.cue` files and a
`Covers` folder. `--sidecars default,-webp` removes one. `--sidecars none` shows only audio.
Audio files are not in the default on purpose: extracted copies next to an image would show
every track twice.

Playlists are passed as they are. Write their entries as paths inside the mount, for example
`Album/disc/Stereo/01 - Title.dsf`.

### The whole library: `--sidecars all`

If your library mixes SACD images with FLAC or other files, `--sidecars all` makes the mount
show everything: every folder, and every file that is not an image, read-only, next to the
tracks of the images. Your player then needs one library folder and not two. Extracted DSF
files next to their image show twice; `-v` names these folders.

## Images that change, and damaged images

- **A new or removed image** shows or goes within a few seconds.
- **An image that is replaced** while sacdfs runs is opened again. The new disc appears
  within about 2 seconds on a local mount. NFS clients, a Mac among them, can
  need up to a minute, because they keep folders in a cache. To avoid a gap, copy the new
  image to a name that does not end in `.iso`, then rename it.
- **A damaged image** never stops the mount. Depending on the damage, a folder or a file is
  missing, a file gives a read error, or the missing part plays as silence. The log has a
  warning for each.
- **A damaged master table of contents.** A disc holds three copies of its master table of
  contents (at sectors 510, 520 and 530). When the first cannot be used (its signature is
  gone, or its sectors are zeroed or garbage), sacdfs lists and serves the disc from the next
  usable copy, with one warning in the log naming the copy used. A disc with no usable copy
  is not shown. A first copy with its signature intact but wrong area pointers or an
  unsupported version is refused, as the specification asks.
- **A damaged area table of contents.** Each area (stereo, multichannel) has its own table of
  contents with a second copy. When the first copy has lost its signature, the area is read
  from the second copy, with one warning per image and area. Damage behind an intact
  signature is not repaired. If neither copy can be used (for example a file too short for
  the table), the disc is shown without that area and a warning names it.
- **A read error in an area table** (a bad spot on a drive, a share that is away): sacdfs
  tries the image again after 1 s and then 2 s, so a short failure never shows half a disc.
  If the error is still there at the third try (at least 3 seconds after the first), the disc
  is shown with the area that can be read and one warning names the other. While the mount is
  in use, sacdfs looks again in the background (after 4 s at first, later once a minute, or
  less often on a slow drive); once readable, the whole disc appears without a remount and
  open files play on. If no area or no master table can be read, the disc stays out after
  three tries until its file changes or the mount restarts. A permanent error (stale handle,
  refused access) keeps the disc out at once until its file changes.

## Memory and speed

- sacdfs uses little memory: about 45 to 70 MiB while it reads with the default settings and
  a small library, plus about 53 KiB for each image. `--cache-mb` (default 32) sets the size
  of its cache of decoded audio.
- `--threads N` limits the decoding threads. On a NAS that has other work, fewer threads keep
  sacdfs from crowding it out. A player that reads at playing speed needs a small part of one
  core.
- On a slow CPU, use `--pcm-filter fast`, `--pcm-rate 88200`, or `--format dsf`.
- When the images are on a network share, keep the seek index on (it is by default): it
  remembers where the audio is in each image, so a seek reads the image once and not several
  times.

Measured speeds, with the machines named: [quality](quality/README.md#speed).

## Limits

- Output is DSF and WAV. No DFF, no FLAC, no DoP (DSD packed into PCM frames for a DAC), no
  44.1 kHz or 16-bit PCM.
- Tags cannot be edited in the mount ([tags](tags.md) shows the other way).
- The upsampled files are stereo DSF only.
- With `--flatten`, a second image added to a folder that was collapsed shows after a remount.
- The mount has no extended attributes.
- While a disc is shown incomplete after a lasting read error in one area's table, a tags
  file made for the whole disc does not apply to it. Damage behind an intact table signature
  is not repaired.

## See also

- [Options](options.md)
- [Players](clients.md)
- [Tags](tags.md)
- [Troubleshooting](troubleshooting.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
