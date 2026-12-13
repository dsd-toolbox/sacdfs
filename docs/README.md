<img src="https://raw.githubusercontent.com/dsd-toolbox/sacdfs/main/deploy/icon.svg" alt="" width="96">

[sacdfs](../README.md) › Documentation

# Documentation

Every sacdfs document, by what you want to do. Start with the install guide, then the user guide.

## Install

- [Install guide](install/README.md): the one-line installer, and a guide per NAS, system and player
- [Linux without a container](install/binary.md) · [Linux packages](install/packages.md) ·
  [Docker or Podman](install/docker-podman.md) · [NAS over SSH](install/nas-binary.md)
- [Windows](install/windows.md) · [macOS](install/macos.md) ·
  [Linux clients of the shares](install/linux-client.md)
- [Unraid and TrueNAS app-store entries](install/store-apps.md)
- [Beta testing on a NAS](beta-testing.md)

## Use

- [User guide](user-guide.md): mounting, the options in use, sidecar files, mounting at boot,
  troubleshooting a mount
- [Tags and MusicBrainz lookup](tags.md): your own tags, `sacdfs tags import` and `fetch`, the background lookup
- [Before you delete extracts](verify.md): `sacdfs verify`
- [Clients](clients.md): players and music servers, with their settings
- [Compatibility](compatibility.md): what each player shows of the test library, written by the candidate gate
- [Troubleshooting the container](troubleshooting.md): what to do when the container, or sacdfs on
  a NAS, does not start, refuses clients or gives errors
- [Deployment](deployment.md): containers, shares, memory limits, every setting and why
  (operators)

## Reference

- [Options](options.md): every option of `sacdfs`
- [What the mount shows](layout.md)
- [Limits](limits.md)

## Internals

- [Design](design.md): architecture and decisions, with the reasons
- [PCM quality](pcm-quality.md): how good the WAV conversion is
- [Development](development.md): leak hunting, memory profiling, skipped and real-disc tests
- [Release quality comparison](quality/README.md): the WAV view measured against the previous release
- [Performance](performance.md): what speed to expect, the targets and the settings that matter
  (the measurements are in the notes)
- [Release test plan](test-plan.md): what is tested, on what, and when a result blocks a release
- [ARM (aarch64 Linux) test plan](arm64-test-plan.md): what is built and tested on arm64, and what is not
  (the results are in the notes)
- [Notes](notes/README.md): the engineering records, measurements and test logs
- [Icon](assets/README.md): the sacdfs icon and its files

## Project

- [Releasing](release.md) · [Maintaining](notes/maintaining.md)
- [Changelog](../CHANGELOG.md) · [contributing](../CONTRIBUTING.md) · [security](../SECURITY.md)
- [README](../README.md) · [Releases](https://github.com/dsd-toolbox/sacdfs/releases)

## See also

- [Engineering records](notes/README.md): the project's measurements and test logs, for maintainers
- [README](../README.md) · [Releases](https://github.com/dsd-toolbox/sacdfs/releases)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
