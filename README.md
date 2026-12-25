<img src="https://raw.githubusercontent.com/dsd-toolbox/sacdfs/main/docs/assets/icon-256.png" alt="" width="96">

# sacdfs

[![CI](https://github.com/dsd-toolbox/sacdfs/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/dsd-toolbox/sacdfs/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/sacdfs)](https://crates.io/crates/sacdfs)
[![Licence: GPL-3.0-or-later](https://img.shields.io/badge/licence-GPL--3.0--or--later-blue)](COPYING)

sacdfs shows Super Audio CD images (`.iso` files) as folders of DSF and WAV tracks, with tags,
to any player or music server, with nothing extracted, so you keep the ISOs and can delete the
extracted copies.

It is for people who keep an SACD collection as ISO files on a NAS, a Linux computer, a Windows
PC or a Mac, and play it there or from other devices. On a NAS or a Linux computer one command
installs it (for Windows, macOS and other ways to install, see [Platforms](#platforms)):

<!-- docs-run: skip="installs sacdfs for real, which needs /dev/fuse and a mount; the docs-run container has neither" -->
```sh
curl -fsSL https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh \
  | sudo sh -s -- --iso-dir /volume1/music
```

## What you get

- **DSF and WAV, side by side.** DSF tracks whose audio is byte-identical to the reference
  extractors, and the same tracks as gapless 24-bit WAV for players that cannot play DSD, with
  the disc's speaker layout for 5.0 and 5.1 ([what the mount shows](docs/layout.md)).
- **Fast.** On 8 CPUs of a desktop from 2020 (Ryzen 9 5950X), with the image in memory, DSF files read at
  about 2.9 GB/s from a plain DSD disc and about 250 MB/s from a DST disc, which is 120 times real time
  for six channels ([performance](docs/performance.md)).
- **DSD128, DSD256 and DSD512 when you ask.** `--upsample` also shows each stereo disc at those rates
  ([user guide](docs/user-guide.md#listening-in-dsd128-dsd256-and-dsd512---upsample)).
- **One area of each disc.** `--areas stereo` (or `multichannel`) shows each disc once in
  players that scan both folders ([`--areas`](docs/user-guide.md#one-area-of-each-disc---areas)).
- **Shares with a login.** With Docker or Podman, the installer makes a password for the SMB share
  and shows it once ([who can reach the shares](docs/install/installer.md#who-can-reach-the-shares)).
  Where both would work, it asks whether to run in a container or directly on the system
  ([changing the route later](docs/install/installer.md#changing-the-route-later)).
- **The whole library in one mount.** `--sidecars all` also shows the folders and files that
  are not images, read-only ([the whole library](docs/user-guide.md#the-whole-library---sidecars-all)).
- **A Windows setup program.** One installer for WinFsp and sacdfs
  ([setup program](docs/install/windows.md#the-setup-program)).
- **Art your music server finds.** Folder art, scans and playlists next to your images show in
  the mount, and the folder art also inside each `Stereo` and `Multichannel` folder, for servers
  that look only beside the audio.
- **Tags.** ID3v2.4 tags from the disc's own text, your own tag files, and lookup by
  [MusicBrainz](docs/tags.md#looking-tags-up-sacdfs-tags-fetch) or by
  [audio fingerprint](docs/tags.md#by-audio-fingerprint---acoustid).
- **Your images stay as they are.** The mount is read-only. A damaged image still plays: a
  missing frame is filled with DSD silence and logged. [`sacdfs verify`](docs/verify.md) checks
  extracted copies against the images before you delete them.
- **New discs show up by themselves.** Add an image and it appears the next time its folder is
  listed, with no remount.
- **Runs where your music is.** A NAS, a Linux computer, a Windows PC (with WinFsp) or a Mac
  (no macFUSE needed), from packages, a container or the TrueNAS app ([Platforms](#platforms)).
- **Tested hard.** CI runs the mount tests, sanitizers, Miri and fuzzing; the soak runs for release
  candidates only, which also pass client, upgrade and performance checks
  ([development](docs/development.md)).

## Platforms

| System | Delivered as | How it is tested | Guide |
|---|---|---|---|
| Linux and NAS systems | `.tar.gz` and `install.sh`, `.rpm`, `.deb`, COPR, container image | Every change, in CI | [install guide](docs/install/README.md) · [binary](docs/install/binary.md) · [packages](docs/install/packages.md) · [apt repository](docs/install/packages.md#debian-and-ubuntu-apt-repository-updates-through-apt) · [container](docs/install/docker-podman.md) |
| 32-bit x86 NAS | Static `.tar.gz` (from 0.7.1) | Every change, in CI. Stereo discs play; multichannel DST is slow | [32-bit x86](docs/install/binary.md#32-bit-x86) |
| Windows 10 and 11, x64 | <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-x86_64-windows-setup.exe`' -->`sacdfs-0.12.4-x86_64-windows-setup.exe`<!-- /facts --> or <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-x86_64-windows.zip`' -->`sacdfs-0.12.4-x86_64-windows.zip`<!-- /facts --> and [WinFsp](https://winfsp.dev) | Every change: the files are compared with Linux's. The rest by hand. Not code-signed | [windows.md](docs/install/windows.md) |
| macOS 11 or later | <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-aarch64-macos.tar.gz`' -->`sacdfs-0.12.4-aarch64-macos.tar.gz`<!-- /facts -->, `-x86_64-macos.tar.gz`; no macFUSE | Every release: mount tests on Apple Silicon and Intel. The rest by hand. Signed and notarised | [macos.md](docs/install/macos.md) |

A failure on Linux, a NAS or 32-bit x86 holds up a release; one on Windows or macOS is reported
and fixed, but does not hold one up ([test plan](docs/test-plan.md)).

Any other system can play the discs from a NAS or Linux computer that runs sacdfs, over its SMB or
NFS share ([clients](docs/clients.md)). What was tested on which system is on each install page.

### Tested before release

<!-- tested-release -->
Release [0.12.4](https://github.com/dsd-toolbox/sacdfs/releases/tag/v0.12.4), as on its page:

Counted by a script from the job records of the released commit; the checks of the single changes before it are not included.

- **Machine hours:** 19.4 in 154 jobs (12.6 in 34 on our own machines, 6.8 in 120 on GitHub)
- **Longest continuous job:** 2.0 hours
- **Tests passed:** 13,514, counted in the job logs; a test that runs in several jobs counts in each
- **Fuzz inputs:** 104,110,695, counted in the job logs
- **Systems:** Linux ARM64, Linux x86-64, Windows x86-64, macOS ARM64, macOS x86-64
- **Not finished when this was counted:** 1 job
- **Not covered:** images of real discs (the jobs use synthetic ones), NAS hardware, listening and playback on a DAC, Windows 10 and 11 as a desktop (the jobs run on Windows Server), the Finder and players on macOS.

[Test plan](https://github.com/dsd-toolbox/sacdfs/blob/v0.12.4/docs/test-plan.md#what-no-release-job-tests)
<!-- /tested-release -->

## Quick start

On a Windows PC or a Mac, sacdfs runs on that computer, with the ISO files on it, and needs no NAS:
follow [windows.md](docs/install/windows.md) or [macos.md](docs/install/macos.md). The steps below
are for a NAS or a Linux computer.

You need a NAS or Linux computer you can log in to over SSH as an administrator, and the folder on
it that holds your `.iso` files. The commands use `/volume1/music`, a music folder on a Synology
NAS; type your own folder instead.

1. Run the install command at the top of this page, with your own folder in place of
   `/volume1/music`. The installer works out what it runs on and sets sacdfs up to match.

   *You should see* `Done.` at the end, and where the tracks are: a folder, or, where Docker or
   Podman runs, SMB and NFS addresses to give your player (then skip to step 3).

2. Look at the tracks in that folder: `/srv/sacd` on a Linux computer, `/volume1/sacd` on a
   Synology NAS. On a Linux computer:

   <!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
   ```sh
   ls -R /srv/sacd
   ```

   *You should see* a folder per disc, with `Stereo` and `Multichannel` folders of numbered
   `.dsf` and `.wav` tracks.

3. Play from your Macs, PCs and players over the network: share that folder with the system's
   own file sharing (SMB or NFS), or use the addresses the container route printed. Each
   [guide per NAS and player](docs/install/README.md#pick-a-guide) shows how.

Add `--dry-run` to the installer to see what it would change first, and `--uninstall` to remove
sacdfs again. If you have no `curl`, or want to check the download before you run it, see the
[install guide](docs/install/README.md). On TrueNAS SCALE, install sacdfs from Apps, Discover
Apps ([guide](docs/install/truenas-scale.md)). Other ways to install:
[container](docs/install/docker-podman.md) · [release binary or source](docs/install/binary.md).

If something does not work, see troubleshooting for [a mount](docs/user-guide.md#troubleshooting)
or for [the container on a NAS](docs/troubleshooting.md).

**Testers wanted.** sacdfs lets a player or music server play your SACD images without extracting them. We have tried it on most NAS systems only
in virtual machines, so a report from a real one helps most: Synology, QNAP, UGREEN, Unraid, TrueNAS, ASUSTOR,
TerraMaster, OpenMediaVault or a home-built box, with the player or server you use there. Tell us whether the discs show up and play, with
titles and art, and where you got stuck; a failure helps as much as a success. Use the
[NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml) (it needs a free GitHub
account); [beta testing](docs/beta-testing.md) shows how to collect the details without sharing anything private.

## Documentation

All documents are listed in [docs/README.md](docs/README.md). The main ones:

- [Install guide](docs/install/README.md): a guide per NAS, system and player
- [User guide](docs/user-guide.md): mounting, the options in use, sidecar files (art, scans,
  playlists), mounting at boot, [troubleshooting](docs/user-guide.md#troubleshooting)
- [Tags](docs/tags.md): your own tags, [MusicBrainz lookup](docs/tags.md#looking-tags-up-sacdfs-tags-fetch)
  and [lookup by audio fingerprint](docs/tags.md#by-audio-fingerprint---acoustid), and
  [corrections from a foobar2000 sidecar file](docs/tags.md#tag-corrections-from-a-sidecar-file)
- [Before you delete extracts](docs/verify.md): `sacdfs verify` checks them against the images
- [Listening in DSD128, DSD256 and DSD512](docs/user-guide.md#listening-in-dsd128-dsd256-and-dsd512---upsample):
  `--upsample` also shows each stereo disc at those rates; off unless you ask for it
- [Clients](docs/clients.md): players and music servers, with the settings for each
- [Options](docs/options.md) ([as JSON for front ends](docs/options.md#for-front-ends---help-json)) ·
  [what the mount shows](docs/layout.md) · [limits](docs/limits.md)
- [Deployment](docs/deployment.md): the container and its shares,
  [who can reach them](docs/deployment.md#who-can-reach-the-shares) ·
  [every container setting](docs/deployment.md#settings) ·
  [the privileges it gives up](docs/deployment.md#privileges) ·
  [small NAS sizing](docs/deployment.md#small-nas-sizing) ·
  [container troubleshooting](docs/troubleshooting.md) ·
  [log lines that are not faults](docs/troubleshooting.md#warnings-in-the-log-that-are-not-faults)
- [Changelog](CHANGELOG.md) · [releases](https://github.com/dsd-toolbox/sacdfs/releases) ·
  [contributing](CONTRIBUTING.md)

## Licence and credits

The code is free software under the [GNU General Public License](COPYING), version 3 or (at your
option) any later version. The text, documentation, icons and data are licensed under
[CC BY 4.0](LICENSES/CC-BY-4.0.txt): reuse them with credit to the sacdfs authors.

The release archives and packages carry `THIRD-PARTY-LICENSES`, the notices of the bundled
crates ([package details](docs/install/packages.md#details)).

How to cite: see [CITATION.cff](CITATION.cff), which GitHub's "Cite this repository" button reads.
From 0.9.0 on, each release is archived with a DOI on Zenodo.

- [scarletbook](https://github.com/dsd-toolbox/scarletbook-rs) (MIT OR Apache-2.0) does the SACD
  parsing and DST decoding, through its public APIs.
- [dsd2pcm](https://crates.io/crates/dsd2pcm) (MIT OR Apache-2.0) does the DSD-to-PCM
  conversion behind the WAV files, with its `precise` filter by default and the older `fast`
  filter ([WAV quality](docs/pcm-quality.md#precise-and-fast)).
- [pysacd](https://github.com/dsd-toolbox/pysacd) (GPL-2.0-or-later) made the reference hashes the
  DSF files are checked against; sacdfs 0.1's converter was ported from it, with a first stage
  after Sebastian Gesemann's dsd2pcm (BSD-3-Clause).
- The test corpus in `tests/corpus/`, from [sacd-spec](https://github.com/dsd-toolbox/sacd-spec), is
  public domain under CC0 1.0 ([licence](tests/corpus/LICENSE)).

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
