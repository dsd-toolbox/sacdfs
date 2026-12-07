<img src="https://raw.githubusercontent.com/dsd-toolbox/sacdfs/main/docs/assets/icon-256.png" alt="" width="96">

# sacdfs

[![CI](https://github.com/dsd-toolbox/sacdfs/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/dsd-toolbox/sacdfs/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/sacdfs)](https://crates.io/crates/sacdfs)
[![Licence: GPL-3.0-or-later](https://img.shields.io/badge/licence-GPL--3.0--or--later-blue)](COPYING)

sacdfs shows your Super Audio CD images (`.iso` files) as DSF and WAV tracks, with tags, to any
player or music server, with nothing extracted: keep the ISOs, delete the extracted copies.
It is for people who keep their SACD collection as ISO files on a NAS or a Linux computer and
play it from other devices; install it with one command (Windows, macOS and other ways are under
[Platforms](#platforms)):

<!-- docs-run: skip="installs sacdfs for real, which needs /dev/fuse and a mount; the docs-run container has neither" -->
```sh
curl -fsSL https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh \
  | sudo sh -s -- --iso-dir /volume1/music
```

## Platforms

| System | Delivered as | Status | Guide |
|---|---|---|---|
| Linux and NAS systems | `.tar.gz` and `install.sh`, `.rpm`, `.deb`, COPR, container image | Supported | [install guide](docs/install/README.md) · [binary](docs/install/binary.md) · [packages](docs/install/packages.md) · [container](docs/install/docker-podman.md) |
| 32-bit x86 NAS | Static `.tar.gz` (from 0.7.1) | Stereo discs; slow on multichannel DST | [32-bit x86](docs/install/binary.md#32-bit-x86) |
| Windows 10 and 11, x64 | <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-x86_64-windows.zip`' -->`sacdfs-0.10.0-x86_64-windows.zip`<!-- /facts --> and [WinFsp](https://winfsp.dev) | Works; not code-signed | [windows.md](docs/install/windows.md) |
| macOS 11 or later | <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-aarch64-macos.tar.gz`' -->`sacdfs-0.10.0-aarch64-macos.tar.gz`<!-- /facts -->, `-x86_64-macos.tar.gz`; no macFUSE | Works; signed and notarised | [macos.md](docs/install/macos.md) |

Any other system can play the discs from a NAS or Linux computer that runs sacdfs, over its SMB or
NFS share ([clients](docs/clients.md)). What was tested on which system is on each install page.

## Quick start

You need a NAS or Linux computer you can log in to over SSH as an administrator, and the folder on
it that holds your `.iso` files. The commands use `/volume1/music`, a music folder on a Synology
NAS; type your own folder instead.

1. Install sacdfs and start it: run the install command at the top of this page, with your own
   folder in place of `/volume1/music`. The installer works out what it runs on and sets sacdfs up to match. It ends with `Done.` and
   where the tracks are: a folder, or, where Docker or Podman runs, SMB and NFS addresses to give
   your player (then skip to step 3).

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
sacdfs again. No `curl`, or checking the download first: see the
[install guide](docs/install/README.md). On TrueNAS SCALE, install it from Apps, Discover Apps
([guide](docs/install/truenas-scale.md)). Other ways in: [container](docs/install/docker-podman.md)
· [release binary or source](docs/install/binary.md).

**Have a NAS?** Tell us how it went on real hardware: [beta testing](docs/beta-testing.md).

### Listening in DSD128 and DSD256

From 0.10.0, `--upsample dsd128,dsd256` also shows each disc's stereo area as DSD128 and DSD256 DSF
files, made on first read and cached. It is off unless you ask for it. How to use it, where it runs
and its options: [user guide](docs/user-guide.md#listening-in-dsd128-and-dsd256---upsample).

## Documentation

All documents are listed in [docs/README.md](docs/README.md). The main ones:

- [User guide](docs/user-guide.md): tags, [MusicBrainz lookup](docs/user-guide.md#your-own-tags---tags),
  [audio fingerprint lookup](docs/user-guide.md#by-audio-fingerprint---acoustid), sidecar files,
  mounting at boot, troubleshooting
- [Before you delete extracts](docs/user-guide.md#before-you-delete-extracts): `sacdfs verify`
- [Clients](docs/clients.md) · [options](docs/options.md) · [what the mount shows](docs/layout.md) ·
  [limits](docs/limits.md) · [deployment](docs/deployment.md) ·
  [small NAS sizing](docs/deployment.md#small-nas-sizing)
- [Changelog](CHANGELOG.md) · [releases](https://github.com/dsd-toolbox/sacdfs/releases) ·
  [contributing](CONTRIBUTING.md)

## Licence and credits

The code is free software under the [GNU General Public License](COPYING), version 3 or (at your
option) any later version. The text, documentation, icons and data are licensed under
[CC BY 4.0](LICENSES/CC-BY-4.0.txt): reuse them with credit to the sacdfs authors.

How to cite: see [CITATION.cff](CITATION.cff), which GitHub's "Cite this repository" button reads.
From 0.9.0 on, each release is archived with a DOI on Zenodo.

- [scarletbook](https://github.com/aclater/scarletbook-rs) (MIT OR Apache-2.0) does the SACD
  parsing and DST decoding, through its public APIs.
- [dsd2pcm](https://crates.io/crates/dsd2pcm) (MIT OR Apache-2.0) does the DSD-to-PCM
  conversion behind the WAV files, with its `precise` filter by default and the older `fast`
  filter ([WAV quality](docs/pcm-quality.md#precise-and-fast)).
- [pysacd](https://github.com/dsd-toolbox/pysacd) (GPL-2.0-or-later) made the reference hashes the
  DSF files are checked against; sacdfs 0.1's converter was ported from it, with a first stage
  after Sebastian Gesemann's dsd2pcm (BSD-3-Clause).
- The test corpus in `tests/corpus/`, from [sacd-spec](https://github.com/aclater/sacd-spec), is
  public domain under CC0 1.0 ([licence](tests/corpus/LICENSE)).

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
