<img src="https://raw.githubusercontent.com/dsd-toolbox/sacdfs/main/deploy/icon.svg" alt="" width="96">

[sacdfs](../README.md) › Documentation

# Documentation

Every sacdfs document, grouped by what you want to do. Start with the install guide, then the
user guide.

## Install

- [Install guide](install/README.md): the one-line installer, and a guide per NAS, system and player
- [Linux without a container](install/binary.md) · [Linux packages](install/packages.md) ·
  [Docker or Podman](install/docker-podman.md) · [NAS over SSH](install/nas-binary.md)
- [Windows](install/windows.md) · [macOS](install/macos.md) ·
  [Linux clients of the shares](install/linux-client.md)
- [Unraid and TrueNAS app-store entries](install/store-apps.md)
- [Beta testing on a NAS](beta-testing.md)

## Use

- [User guide](user-guide.md): mounting, formats, sidecar files, mounting at boot, troubleshooting
- [Tags and MusicBrainz lookup](tags.md): your own tags, `sacdfs tags`, `--musicbrainz`, AcoustID
- [Before you delete extracts](verify.md): `sacdfs verify`
- [Clients](clients.md): players and music servers tested, with their settings
- [Deployment reference](deployment.md): containers, shares, memory limits, every setting and why

## Reference

- [Options](options.md): every option of `sacdfs`
- [What the mount shows](layout.md)
- [Limits](limits.md)

## Internals

- [Design](design.md): architecture and decisions, with the reasons
- [Performance](performance.md): measurements by release
- [PCM quality](pcm-quality.md): how good the WAV conversion is
- [Release quality comparison](quality/README.md): the WAV view measured against the previous release, by version
- [Development](development.md): leak hunting, memory profiling, skipped and real-disc tests
- [Icon](assets/README.md): the sacdfs icon and its files
- [Engineering notes](notes/README.md): the project's records, such as the client test log and trace replay

## Project

- [Releasing](release.md) · [release test plan](test-plan.md)
- [Changelog](../CHANGELOG.md) · [contributing](../CONTRIBUTING.md) · [security](../SECURITY.md)

## See also

- [README](../README.md)
- [Releases](https://github.com/dsd-toolbox/sacdfs/releases)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
