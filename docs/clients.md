[sacdfs](../README.md) › [Documentation](README.md) › Players and music servers

# Players and music servers

How to add a sacdfs library to each player and music server, the settings that matter, and
whether we ran it.

Settings are given as container variables (`SACDFS_FORMATS=dsf`). Each one has an option of
the same meaning for sacdfs as a program (`--format dsf`): see
[the container's settings](deployment.md#settings) and [options](options.md). Where to write
them after the installer is in
[after the installer](install/README.md#after-the-installer).

## A streamer or player that reads a network share

Give it the share: the folder that your NAS shares, or the container's address.

- DSF files hold DSD. A player must be able to play DSD to play them.
- WAV files are 24-bit PCM. Use them where the player cannot play DSD.
- sacdfs shows both by default. If your player plays DSD, show DSF only
  (`SACDFS_FORMATS=dsf`), so that every track is listed once. If it does not, show WAV only
  (`SACDFS_FORMATS=wav`).
- If the player cannot name a port for the share, sacdfs must run as a program on the NAS
  ([program or container](install/README.md#program-or-container)).

We ran only the players that have a section on this page.

## What applies to every music server

- **Show DSF only** (`SACDFS_FORMATS=dsf`) to a server that scans a library. With both
  formats every track is listed twice, and several servers read megabytes of every WAV file
  during a scan, which sacdfs must convert. Keep `dsf,wav` only where a player needs WAV.
- **Put the two areas of a disc under one album folder** with `SACDFS_FLATTEN=1`.
- **Multichannel albums:** sacdfs adds ` (Multichannel)` to the album tag of multichannel
  files, so a server lists the stereo and the multichannel area as two albums.
- **Cover art:** a cover next to the image shows in each area folder, also under the name
  `cover.jpg` (or `.png`, `.webp`).
- **Give the server the tracks as a folder.** A server on another computer mounts the share
  ([how](deployment.md#mounting-the-shares-on-clients)). If your server runs in a container
  on the same computer, bind the folder above sacdfs's mount into it with `ro,rslave`
  ([how](deployment.md#players-on-the-same-host-no-smb-hop)). The examples below then use
  `/music/sacd`.
- **A scan with nothing changed** reads nothing from the images. New images and new cover
  art show within a few seconds, without a restart.

What we check before each release is at the [end of this page](#what-we-ran).

## Roon

Roon reads the library over SMB on port 445, as a network share.

1. Start sacdfs with `SACDFS_FORMATS=dsf` and `SACDFS_FLATTEN=1`. The share needs a user
   name and a password: the container's SMB user, or a user of your NAS where the NAS
   shares the folder.
2. Make the share reachable on port 445. Roon's "Add network share" cannot name a port. On
   a NAS where sacdfs runs as a program, the NAS's own file sharing is on port 445
   ([program or container](install/README.md#program-or-container)). On TrueNAS,
   [share through TrueNAS's own SMB](install/truenas-scale.md#share-through-truenass-own-smb-port-445);
   the share is then `\\nas\sacd\sacd`.
3. If Roon Server runs in a container, give that container `cap_add: [SYS_ADMIN,
   DAC_READ_SEARCH]` and `security_opt: [apparmor=unconfined]`. Roon mounts network shares
   itself, inside its container. Without them Roon's log says `could not mount`.
4. In Roon: Settings, Storage, Add Folder, Add network share. Type the share, the user and
   the password.

- Roon's audio analysis reads every track in full. The computer is busy for a while after
  you add a large library.
- If you also have the same discs as extracted files, remove them from Roon, or Roon may
  play either copy.
- Write playlist entries as paths relative to the playlist.

**Ran:** by hand, last on a release candidate of 0.4.1: Roon Server 2.74 as an app on the
same TrueNAS as sacdfs, 4,902 DSF files. Not since, and not on Windows or macOS.

## Plex

1. Give Plex the tracks as a folder, for example `/music/sacd`. For the Plex app on TrueNAS,
   use an **SMB share** storage entry
   ([TrueNAS guide](install/truenas-scale.md#share-through-truenass-own-smb-port-445)).
2. Add Library, type Music, and the folder. Before you finish, open Advanced and turn on
   **Prefer local metadata**.

- Without **Prefer local metadata**, Plex gives the stereo and the multichannel album the
  same name. For a library that exists, turn it on and run Refresh All Metadata.
- Plex's nightly deep analysis reads every file once. Turn it off in Plex's scheduled tasks
  if the computer is busy every night.
- Two faults from our runs are not explained: in one library 3 albums showed no album title
  in Plex, and in another Plex did not see 20 of 291 images. Please
  [report](#report-a-player) what you see.

**Ran:** by hand, last on a release candidate of 0.4.1: Plex Media Server 1.43.5 as an app
on a NAS over SMB. Not since: Plex needs an account, which our automatic checks do not have.

## Jellyfin

1. Give Jellyfin the tracks as a folder, for example with
   `-v /srv/sacdfs-mnt:/music:ro,rslave`.
2. Dashboard, Libraries, Add Media Library. Content type Music, folder `/music/sacd`.
3. Leave the library's audio normalisation setting (LUFS) off, as it is by default. With it
   on, Jellyfin reads every file in full a second time.

- Use `SACDFS_FORMATS=dsf`: Jellyfin reads 5 to 14 MB of every WAV file during a scan.
- A library added while Jellyfin's own first scan runs can show 0 albums. Scan again.

**Ran:** on every release candidate (see [What we ran](#what-we-ran)).

## Navidrome

1. Give Navidrome the tracks as a folder, for example with
   `-v /srv/sacdfs-mnt:/music:ro,rslave`.
2. Set `ND_MUSICFOLDER=/music/sacd`. Navidrome scans by itself.

- `dsf` and `dsf,wav` both work.
- Keep Navidrome's database on a volume (`-v navidrome-data:/data`).
- Navidrome shows discs with the same album and artist tags as one album.

**Ran:** on every release candidate.

## Lyrion / Logitech Media Server

1. Give Lyrion the tracks as a folder.
2. Settings, Basic Settings, Media Folders: type the folder and click Apply. A new Lyrion
   has no music folder and scans nothing until you set one.
3. Choose "Clear library and rescan everything" and click Rescan.

- Lyrion passes DSF to the player unchanged, so the player must play DSD. A stereo-only
  player, such as squeezelite, stops on multichannel files.
- Lyrion shows the bitrate of DSF files as 0, also for files on a normal disk.
- If you started sacdfs as a normal user, without `--allow-other`, the Lyrion container
  cannot read the mount. In a rootless container, add `-e PUID=0 -e PGID=0 -e
  EXTRA_ARGS="--user root"`.

**Ran:** on every release candidate, for the library. Playback to a player: by hand on
0.4.1, with squeezelite, stereo only.

## MPD, moOde, Volumio

1. Mount the share, or sacdfs itself, on the computer that runs MPD.
2. In `/etc/mpd.conf`, set `music_directory` to the folder, for example
   `music_directory "/mnt/sacd"`. On moOde and Volumio, add the share as a music source in
   their web settings.
3. Start MPD, then build its database:

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   sudo systemctl enable --now mpd
   mpc update --wait
   mpc stats
   ```

   *You should see* `Songs:` with the number of your tracks.

- Use `SACDFS_FORMATS=dsf`: MPD reads about 5 MB of every WAV file during a scan.
- MPD plays DSF as DSD (`mpc status` shows `audio: dsd64:2`). It sends DSD to an output
  that takes it, and converts for one that does not.
- MPD takes cover art only from a file named `cover.*`, which sacdfs shows.
- `mpc stats` shows 0 songs: the user `mpd` cannot read the folder. Check with
  `sudo -u mpd ls /mnt/sacd`.

**Ran:** MPD on every release candidate, for the library, without a sound device. moOde and
Volumio: never.

## MinimServer

Give MinimServer the tracks as a folder and set it as the content directory. Use
`SACDFS_FORMATS=dsf` and `SACDFS_FLATTEN=1`. MinimServer serves DSF as it is; a player that
cannot play DSD needs MinimStreamer to convert, which we did not run.

**Ran:** by hand, last on 0.7.2: MinimServer 2.2 (official image) listed and served the
files. Not since.

## foobar2000

Add the share (`\\nas\sacd`), a mapped drive or the [sacdfs drive](install/windows.md) to
the Media Library, or drop a folder on the playlist. foobar2000 plays WAV without more; for
DSF it needs a component that reads DSD, such as foo_input_sacd. sacdfs needs no setting.

**Ran:** by hand, last on 0.6.5: foobar2000 2.26 with foo_input_sacd 2.0.27 on Windows 11 in
a virtual machine, over SMB and on the sacdfs drive. Not on a physical PC, and not with a
DSD sound device.

## JRiver Media Center

Import the share or the drive as a library folder. JRiver reads the tags and plays DSF and
WAV. sacdfs needs no setting.

**Ran:** by hand, last on 0.6.5: JRiver Media Center 36 (trial) on Windows 11 in a virtual
machine: import and the start of playback. Seeking and multichannel were not
checked.

## Windows Explorer

Open `\\nas\sacd` or map a drive ([how](deployment.md#windows)).

- The share needs a user name and a password: Windows 11 (24H2 and later) refuses shares
  without a login. With the container that is its SMB user. Where the NAS shares the
  folder, it is a user of the NAS.
- Explorer shows artist, album and title for WAV files. For DSF it shows only size and date,
  because Windows has no reader for DSF tags.
- Text that Windows-1252 cannot hold (Japanese, Cyrillic, Greek) is not shown by Explorer
  for WAV files. Players that read the ID3 tag of the WAV file show it.
- A title with `:` or `?` shows a placeholder sign in Explorer and opens normally
  ([file names over SMB](deployment.md#file-names-over-smb)).
- Copying, also with Robocopy, works. Every write is refused: the share is read-only.

To mount images on the Windows PC itself, without a server, see the
[Windows guide](install/windows.md).

**Ran:** the sacdfs drive: Windows jobs in CI on changes to the Windows code and every
night. SMB from Windows 11 (build 26200) in a virtual machine: by hand, last on 0.7.2. Not
on a physical PC.

## macOS

Connect in Finder or mount over NFS ([how](deployment.md#macos)).

- After the container restarts, connect to an SMB share again.
- Some names with accents fail to open over SMB after macOS has listed their folder. The
  line `dir_cache_off=yes` under `[default]` in `~/Library/Preferences/nsmb.conf` cures it.
- macOS itself does not play DSF. Quick Look shows previews of DSF and WAV files.

To mount images on the Mac itself, see the [macOS guide](install/macos.md).

**Ran:** by hand from the command line, macOS 15.7 and 27.2 in virtual machines on Apple
hardware, 0.4.0 to 0.8.0. Finder and player apps were not run.

## Command-line tools

FFmpeg, ffprobe, MediaInfo and mpv read both formats, with tags and seeking. sox and
ExifTool read the WAV files only: they have no DSF reader. VLC 3 plays the WAV files and
cannot decode DSD. All of this is the same for a DSF file on a normal disk.

**Ran:** by hand on a release candidate of 0.4.1, with the Debian 13 packages.

## Other players

Tried by hand in November 2026, on 0.6.5 or on the development version of that month:

- **Emby 4.10:** finds every track. It shows no album art, also for the same files on a
  normal disk.
- **Kodi 21:** plays. It shows discs with the same tags as one album.
- **Asset UPnP, MusicBee, MPC-HC:** find and play the DSF files.
- **Windows Media Player:** adds the WAV files. It cannot read DSF.

One user reported a Netgear ReadyNAS (2-core Pentium, 1,891 images, sacdfs built from
source, shared by the NAS's own Samba) playing to an Eversolo streamer, HEOS devices, JRiver
and USB Audio Player Pro ([#287](https://github.com/dsd-toolbox/sacdfs/issues/287)). We did
not run these.

## What we ran

For every release candidate, a job of the release gate (`players`) starts Jellyfin,
Navidrome, Lyrion and MPD, lets each import the test images, and compares the tracks,
titles, albums and areas each one shows with the files. Its result is the table in
[compatibility.md](compatibility.md). The job reports; a failure in it does not yet stop a
release. It plays nothing to a sound device.

Everything else on this page was run by hand, on the release named in its section, and is
not repeated for each release.

## Report a player

Tell us what works and what does not: open an
[issue](https://github.com/dsd-toolbox/sacdfs/issues) titled "Client: name and version",
with the sacdfs version, how the player reaches the files (SMB, NFS, a folder), the sacdfs
settings, and what you saw.

## See also

- [The container](deployment.md)
- [Compatibility](compatibility.md): the release gate's table
- [Troubleshooting](troubleshooting.md)
- [User guide](user-guide.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
