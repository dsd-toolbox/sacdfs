[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › MPD (and moOde, Volumio): play your SACD images through sacdfs

# MPD (and moOde, Volumio): play your SACD images through sacdfs

MPD is a music player that runs in the background; moOde and Volumio are built on it. This guide lets it play your SACD images through sacdfs. About 10 minutes.

**Tested:** 0.6.0, with MPD 0.24.18 and mpc 0.35 (Fedora 44 packages, in a container, with a null audio output) against a sacdfs SMB mount on Fedora Linux. Not tested: moOde and Volumio, the packages on a bare host started with systemd, a real sound output, DoP or native DSD to a DAC, MPD reading a share on a NAS from another machine. [Record](../notes/install-tests.md#mpd-moode-and-volumio).

## What you need

- sacdfs running and mounted at `/srv/media/sacd` on the machine where MPD runs, as in [A player on the same computer](docker-podman.md#a-player-on-the-same-computer) (two extra options for the sacdfs container and one mount command).
- MPD and its command-line client: `sudo dnf install mpd mpc` (Fedora, RHEL) or `sudo apt install mpd mpc` (Debian, Ubuntu).
- A sound output (a DAC or sound card) set up in `mpd.conf`.

## Steps

1. **Check the mount.**

   <!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
   ```sh
   ls /srv/media/sacd
   ```

   *You should see:* your artist or disc folders.

2. **Point MPD at it.** Open `/etc/mpd.conf` with `sudo nano /etc/mpd.conf` and set this line (it is already there; replace its value):

   ```text
   music_directory "/srv/media/sacd"
   ```

   On moOde or Volumio, set the music source in their web settings instead.

3. **Start MPD.**

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   sudo systemctl enable --now mpd
   ```

   *You should see:* `systemctl status mpd` says `active (running)`.

4. **Build the database.**

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   mpc update --wait
   mpc stats
   ```

   *You should see:* `Songs:` with your track count.

## Check it worked

<!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
```sh
mpc list album
mpc add "Artist/Disc/Stereo/01 - Title.dsf"   # one of the paths from: mpc listall
mpc play
mpc status
```

Each multichannel area is its own album, "Album (Multichannel)". While a DSF track plays, MPD's status shows `audio: dsd64:2` (`dsd64:6` for 5.1).

## Update

Update MPD with your package manager (`sudo dnf upgrade mpd` or `sudo apt upgrade mpd`). Nothing changes in `mpd.conf`; run `mpc update` after you upgrade sacdfs.

## Remove

Set `music_directory` back to your old folder in `/etc/mpd.conf` and restart MPD (`sudo systemctl restart mpd`); to remove MPD itself, `sudo dnf remove mpd mpc` or `sudo apt remove mpd mpc`.

## If something goes wrong

- **You see:** `mpc stats` shows 0 songs. **Do this:** the mount is missing, or the user MPD runs as cannot read it. Run `findmnt /srv/media/sacd`, then `sudo -u mpd ls /srv/media/sacd`. If `findmnt` shows nothing, mount it again as in [linux-client.md](linux-client.md); if only the second fails, the mount is private to another user.
- **You see:** a very slow first update, or every track twice. **Do this:** sacdfs is serving WAV too. Start it with `SACDFS_FORMATS=dsf` ([how](docker-podman.md#a-player-on-the-same-computer)). MPD's FFmpeg probes about 5 MB of each WAV file, which sacdfs must convert: the first scan took 10 times as long with `dsf,wav`. If another client needs WAV, give it a second sacdfs container or mount with `dsf,wav`.
- **You see:** no sound but MPD says it plays. **Do this:** the `audio_output` in `mpd.conf` is not your device. Check `mpc outputs` and the ALSA section of MPD's manual.

## Details

- **Art.** MPD looks only for files named `cover.*` in a track's folder. sacdfs also shows a folder's cover as `cover.jpg` or `cover.png` inside each area folder, so no renaming is needed. A cover named `Cover.PNG` (other case) counts as a cover and is not aliased; not tried with MPD.
- **MPD in a container.** Share the folder that holds the mount, not the mount point, with `ro,rslave` (`-v /srv/media:/media:ro,rslave`, and `--security-opt label=disable` on SELinux hosts); then use `/media/sacd` as `music_directory`. More: [A player on the same computer](docker-podman.md#a-player-on-the-same-computer).
- **DSD output.** DSF plays as DSD: DoP or native DSD to a capable output, otherwise MPD converts it.
- **Numbers from earlier checks:** [clients.md](../clients.md#mpd-moode-volumio). After `mpc update` with nothing changed, MPD opened no files.

## See also

- [Install guide: which player](README.md#which-player-or-music-server)
- [Clients](../clients.md)
- [Deployment reference](../deployment.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
