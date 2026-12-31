<img src="https://raw.githubusercontent.com/dsd-toolbox/sacdfs/main/docs/assets/icon-256.png" alt="" width="96">

# sacdfs

[![CI](https://github.com/dsd-toolbox/sacdfs/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/dsd-toolbox/sacdfs/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/sacdfs)](https://crates.io/crates/sacdfs)
[![Licence: GPL-3.0-or-later](https://img.shields.io/badge/licence-GPL--3.0--or--later-blue)](COPYING)

sacdfs shows Super Audio CD images (`.iso` files) as folders of DSF and WAV tracks with tags.
Your player or music server reads those tracks like any other files. Nothing is extracted: the
tracks are made while they are read, and the images are never changed.

On a NAS or a Linux computer, one command installs it. Type the folder that holds your
images in place of `/volume1/music`. If you play with Roon, or want a Windows drive letter
on `\\nas\sacd`, add `--method ctl` (Synology, QNAP, ASUSTOR) or `--method systemd` (other
systems) at the end of the line ([why](docs/install/README.md#program-or-container)). Where
Docker or Podman is present and you run it in a terminal, the installer asks which route to
take ([changing the route later](docs/install/installer.md#changing-the-route-later)):

<!-- docs-run: skip="installs sacdfs for real, which needs /dev/fuse and a mount; the docs-run container has neither" -->
```sh
curl -fsSL https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh \
  | sudo sh -s -- --iso-dir /volume1/music
```

If the images are on a Windows PC or a Mac, or on a network share that it opens, sacdfs
runs on that computer: [Windows](docs/install/windows.md), [macOS](docs/install/macos.md).

## What you get

- **Each track twice.** A DSF file with the disc's own audio (DSD, the one-bit audio of an
  SACD), and a 24-bit WAV file for players that cannot play DSD. Stereo and multichannel areas are in separate folders
  ([what the mount shows](docs/user-guide.md#what-the-mount-shows)).
- **Tags and cover art.** Tags come from the disc's text. You can correct them with your own
  files, or look them up on MusicBrainz ([tags](docs/tags.md)). Cover art, scans and playlists
  that lie next to an image show up next to its tracks.
- **Higher DSD rates if you want them.** `--upsample` also shows each stereo disc as DSD128,
  DSD256 or DSD512 ([user guide](docs/user-guide.md#dsd128-dsd256-and-dsd512---upsample)).
- **Read-only.** sacdfs cannot write to your images. A damaged image still plays: a frame that
  cannot be read becomes silence, and the log says so
  ([damaged images](docs/user-guide.md#images-that-change-and-damaged-images)).

## Platforms

| System | What you install | Guide |
|---|---|---|
| NAS (x86-64 or ARM 64-bit) with SSH | `install.sh`, which picks the right way for the system | [install guide](docs/install/README.md) |
| TrueNAS SCALE | the sacdfs app from Apps, Discover Apps | [TrueNAS](docs/install/truenas-scale.md) |
| Linux | a package, a release archive or a container | [packages or archive](docs/install/packages.md) · [container](docs/install/docker-podman.md) |
| Windows 10 and 11, x64 | <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-x86_64-windows-setup.exe`' -->`sacdfs-0.12.5-x86_64-windows-setup.exe`<!-- /facts -->, which also installs [WinFsp](https://winfsp.dev). Not code-signed | [Windows](docs/install/windows.md) |
| macOS 11 or later, Apple silicon and Intel | <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-aarch64-macos.tar.gz`' -->`sacdfs-0.12.5-aarch64-macos.tar.gz`<!-- /facts --> or `-x86_64-macos.tar.gz`. Signed and notarised. No macFUSE needed | [macOS](docs/install/macos.md) |

Any other device plays the tracks over the network (SMB or NFS) from a computer that runs
sacdfs ([players](docs/clients.md)). A 32-bit x86 NAS takes the
[static archive](docs/install/binary.md#32-bit-x86). What is tested on which system is in
[quality](docs/quality/README.md#what-is-tested).

### Tested before release

<!-- tested-release -->
Release [0.12.5](https://github.com/dsd-toolbox/sacdfs/releases/tag/v0.12.5), as on its page:

Counted by a script from the job records of the released commit; the checks of the single changes before it are not included.

- **Machine hours:** 20.8 in 145 jobs (13.7 in 33 on our own machines, 7.1 in 112 on GitHub)
- **Longest continuous job:** 2.1 hours
- **Tests passed:** 13,787, counted in the job logs; a test that runs in several jobs counts in each
- **Fuzz inputs:** 83,847,984, counted in the job logs
- **Systems:** Linux ARM64, Linux x86-64, Windows x86-64, macOS ARM64, macOS x86-64
- **Not finished when this was counted:** 3 jobs
- **Not covered:** images of real discs (the jobs use synthetic ones), NAS hardware, listening and playback on a DAC, Windows 10 and 11 as a desktop (the jobs run on Windows Server), the Finder and players on macOS.

[Test plan](https://github.com/dsd-toolbox/sacdfs/blob/v0.12.5/docs/quality/README.md#what-no-release-job-tests)
<!-- /tested-release -->

## Quick start

For a NAS or a Linux computer. You need an administrator login over SSH (a way to type
commands on the NAS from another computer) and the folder that holds your `.iso` files.

1. Run the install command at the top of this page with your own folder, and with
   `--method` if you play with Roon or want a Windows drive letter.

   *You should see* `Done.` at the end, followed by where the tracks are. That is either a
   folder (for example `/volume1/sacd`), or, where Docker or Podman runs sacdfs, an SMB and an
   NFS address with a user name and a password. Write the password down: it is shown once.

2. If it named a folder, look into it. Type the folder that the installer printed:

   <!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
   ```sh
   ls /volume1/sacd
   ```

   *You should see* one folder per disc. Inside are `Stereo` and `Multichannel` folders with
   numbered `.dsf` and `.wav` tracks.

3. Point your player at the tracks. If it runs on another device, share the folder with the
   file sharing of your NAS (SMB or NFS, the two common ways to open folders over a network),
   or use the addresses from step 1. The [players](docs/clients.md) page has the settings
   for Roon, Plex, Jellyfin and others.

Add `--dry-run` to the install command to see what it would change, and `--uninstall` to
remove sacdfs again. Your images stay. To change an option later, see
[after the installer](docs/install/README.md#after-the-installer). If something does not
work, see [troubleshooting](docs/troubleshooting.md).

## Documentation

- [Install](docs/install/README.md): the installer, and a page for each system
- [User guide](docs/user-guide.md): what the mount shows, the formats, the options you will
  use, sharing with other devices, starting at boot
- [Players](docs/clients.md): settings for players and music servers
- [Tags](docs/tags.md): your own tags, MusicBrainz and fingerprint lookup,
  [corrections from a sidecar file](docs/tags.md#tag-corrections-from-a-sidecar-file)
- [Verify](docs/verify.md): check extracted files against the images before you delete them
- [Options](docs/options.md): every option, and
  [the same list as JSON](docs/options.md#for-front-ends---help-json)
- [The container](docs/deployment.md): [its settings](docs/deployment.md#settings),
  [who can reach the shares](docs/deployment.md#who-can-reach-the-shares), memory
- [Troubleshooting](docs/troubleshooting.md), including
  [log lines that are not faults](docs/troubleshooting.md#warnings-in-the-log-that-are-not-faults)
- [Quality](docs/quality/README.md): what is measured and tested, with the conditions
- [Changelog](CHANGELOG.md) · [contributing](CONTRIBUTING.md) · [security](SECURITY.md)

## Licence and credits

The code is free software under the [GNU General Public License](COPYING), version 3 or (at
your option) any later version. The documentation, icons and data are under
[CC BY 4.0](LICENSES/CC-BY-4.0.txt).

[CITATION.cff](CITATION.cff) says how to cite sacdfs. From 0.9.0 on, each release is archived
with a DOI on Zenodo.

The release files carry `THIRD-PARTY-LICENSES`, the notices of the Rust crates inside the
programs ([package details](docs/install/packages.md#details)).

- [scarletbook](https://github.com/dsd-toolbox/scarletbook-rs) (MIT OR Apache-2.0) reads the
  images and decodes DST.
- [dsd2pcm](https://github.com/dsd-toolbox/dsd2pcm-rs) (MIT OR Apache-2.0) converts DSD to PCM
  for the WAV files.
- [dsd-upsample](https://github.com/dsd-toolbox/dsd-upsample-rs) (MIT OR Apache-2.0) makes the
  DSD128, DSD256 and DSD512 files.
- The test images in `tests/corpus/` come from
  [sacd-spec](https://github.com/dsd-toolbox/sacd-spec) and are in the public domain
  (CC0 1.0, [licence](tests/corpus/LICENSE)).

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
