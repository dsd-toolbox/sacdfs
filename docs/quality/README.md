[sacdfs](../../README.md) › [Documentation](../README.md) › Quality

# Quality

What sacdfs promises about the audio it serves, how that is checked, and what was measured.
A figure is written as current only if a check repeats it before every release. Every other
figure names the release, the date and the tool it was measured with.

## DSF files: the disc's own audio

The DSF files hold the DSD of the disc, bit for bit. For a disc stored with DST compression,
sacdfs decodes the DST, which is lossless. Nothing else is done to the audio.

How this is checked:

- **Against known results, on every change.** The test images in `tests/corpus/` (136 cases
  from [sacd-spec](https://github.com/dsd-toolbox/sacd-spec)) come with the SHA-256 of every
  channel of every track. `tests/corpus.rs` reads each track through sacdfs and compares the
  checksums. It also reads at random offsets and compares with the whole file.
- **Against a second, independent program, on every change.** `tests/differential.rs` reads
  the same images with pysacd 0.2.2, the last version of that program with its own parser
  and DST decoder. It compares the track list, and the start, the length and the SHA-256 of
  each channel of each track. The job runs on the project's own test machines; the test
  skips where pysacd 0.2.2 is not installed.
- **Against the previous release, on every release candidate.** The candidate and the
  previous release both mount the test images in five output configurations. Every file name
  and the SHA-256 of every file must be the same, DSF and WAV. A wanted change of the bytes
  has to be declared.

The test images are synthetic. Tests on real discs exist (`scripts/real-discs.sh`) and are
run by hand, because disc images cannot be part of the repository.

## WAV files: the conversion

The WAV files are made by the crate `dsd2pcm` (0.3.1).

**Asserted on every change.** `tests/pcm.rs` measures the `fast` filter with a test signal
from a fifth-order one-bit modulator, at every rate and cutoff, and fails if a limit is
missed:

| Property | Limit in the test | Measured |
|---|---|---|
| Ripple up to 20 kHz | ±0.01 dB | ±0.004 dB |
| Stopband, from 48 kHz with the 40 kHz filter | at least 105 dB down | 110.8 to 111.1 dB |
| Stopband, from 36 kHz with the 30 kHz filter | at least 105 dB down | 109.6 to 110.2 dB |
| Level: 100 % DSD modulation is PCM full scale | 1 kHz at -6 dBFS within the ripple | within 0.004 dB |
| DSD silence | exact digital zero | exact zero at every rate and cutoff |
| Timing | no offset between DSF and WAV | below 0.0001 samples |
| Same input, same output | every frame alone equals the whole-area conversion | holds for 1 to 6 channels |

The same tests pin a checksum of the output for both filters (the first 8 bytes of its
SHA-256), so a change of a single sample fails them.

**Measured for release 0.12.1, for both filters.** On 2026-12-24, when dsd2pcm went from
0.2.1 to 0.3.1, on synthetic DSD64 signals: a 1 kHz tone at 0 dB SACD, 24-bit output, 40 kHz
cutoff. The tool was [audioproof](https://github.com/dsd-toolbox/audioproof) 0.2.0, which
was called dsd-measure before. The current pin in [suites/sacdfs.toml](../../suites/sacdfs.toml)
is audioproof 0.2.1.

| Rate (kHz) | Filter | SINAD (dB) | Noise, 20 Hz to 20 kHz (dBFS) | Alias rejection (dB) |
|---:|---|---:|---:|---:|
| 88.2 | `fast` | 121.89 | -126.63 | -111.77 |
| 88.2 | `precise` | 141.81 | -148.93 | -158.64 |
| 176.4 | `fast` | 122.03 | -126.65 | -137.92 |
| 176.4 | `precise` | 143.60 | -151.45 | -161.80 |
| 352.8 | `fast` | 122.04 | -126.65 | not measurable |
| 352.8 | `precise` | 144.81 | -153.53 | not measurable |

The build of 0.12.0 gave the same figures and byte-identical WAV files in the same run. The
whole table, with the wide cutoff and the upsampled files, is on the page of
[0.12.1](0.12.1.md). Compare figures only within one page: an earlier measurement with the
older tool read up to 0.2 dB (SINAD) and 3.5 dB (alias rejection) differently.

### When the converter did not change

When the converter or its version changes, the release gate (`.forgejo/gate/quality.sh` in
this repository) refuses the release unless a page `docs/quality/<version>.md` with a table
of results exists. When neither changed, the page says so and shows that the code and the
versions are the same. The pages: [0.13.0](0.13.0.md)
(dsd-upsample 0.5.0, upsampled view measured), [0.12.3](0.12.3.md) (scarletbook 1.5.0 and dsd-upsample
0.3.1, output compared byte for byte and upsampled view measured; 0.12.2 was not published),
[0.12.1](0.12.1.md) (WAV view measured), [0.12.0](0.12.0.md) (the upsampled files measured).

`precise` takes about 1.8 times the converter's CPU time of `fast`.

## Speed

Nothing is decoded until a file's audio is read, so mounting and listing cost almost nothing.
The table shows how fast tracks are read. Each row names the release it was measured on.
They are guides to a class of machine, not promises.

| Machine | Release | Result |
|---|---|---|
| 8 CPUs of a Ryzen 9 5950X, the image in memory | 0.12.0 | DSF: plain DSD stereo 2.9 GB/s (4,100 times playing speed), DST stereo 246 MB/s (350 times), DST with 6 channels 257 MB/s (120 times). WAV at 176.4 kHz: 780, 250 and 80 times playing speed |
| A 16-core desktop (Zen 5), images on NVMe | 0.1.0 | A first seek in a DSF file takes 1.5 to 2 ms, in a WAV file about 3 ms |
| A NAS with hard disks (Core i5-1235U), sacdfs in the container on it | 0.1.0 | A first seek over NFS or SMB takes 15 to 22 ms when the NAS has that part of the image in memory, 31 to 61 ms from its disks. DST with 6 channels reads at about 40 times playing speed |
| Two cores of a Ryzen AI Max+ 395, one decoding thread, WAV at 176.4 kHz, `precise` | 0.9.0, on a busy desktop | Plain DSD stereo about 214 times playing speed, DST stereo about 54, DST 5.1 about 18 |
| Fast cores held to about half a CPU, standing in for a 2-core 32-bit Atom NAS | 0.7 | DST with 6 channels decodes at about 2 times playing speed as DSF and 1.05 to 1.4 times as WAV. Starting a track can stutter for a few seconds |

**Checked on every release candidate.** The `perf` job reads DST stereo, DST multichannel and
plain DSD from the test images with the candidate and with the previous release, 11 rounds
each on a quiet machine. A workload more than 10 % slower than the previous release fails the
candidate.

To measure your own machine, time a copy of an album out of the mount:
`time cp -r MOUNTPOINT/Artist/Album /tmp/album`.

## What is tested

| When | Linux x86-64 | Linux ARM 64-bit | 32-bit x86 | Windows x64 | macOS |
|---|---|---|---|---|---|
| Every change | unit, corpus and mount tests; container shares and NFS export; a short fuzz run | unit, corpus and mount tests on a hosted ARM machine | unit, corpus and mount tests | when the change touches code that Windows uses: the files are compared with those Linux serves | when the change touches code that macOS uses: mount tests through the Mac's own NFS client |
| Every night | address and thread sanitizers, Miri, fuzzing, the tests of the row above | the tests of the row above | the tests of the row above | the tests of the row above | the tests of the row above |
| Every week | fuzzing of every target, leak check with Valgrind, a 20-minute soak on the test images | | | | |
| Every release candidate | the release gate, listed below the table. A failure stops the release | a release check on an ARM board of our own. A failure is reported and does not stop the release | | a check in a virtual machine. A failure is reported and does not stop the release | a check in a virtual machine. A failure is reported and does not stop the release |
| Every release | packages installed and upgraded from the previous release, on Fedora, RHEL, Debian and Ubuntu containers | the ARM files are built and tested after the release and added to it | build and corpus checksums | build and tests on a hosted Windows machine. Not code-signed | mount tests on Apple silicon (macOS 26) and Intel (macOS 15); signed and notarised |

The release gate runs on the project's own test machines; its scripts are in `.forgejo/gate/`.
These jobs must pass:

- `tests`: all tests, with FUSE mounts and the NFS front end.
- `privileged-real`: the unmount helper, the dropping of privileges and file handles, as root.
- `glibc217`: the release build and its tests on glibc 2.17.
- `heap-flat`: memory of the upsampled files does not grow over repeated runs.
- `memcheck`: every test program under Valgrind.
- `soak`: 2 hours of reading, with stalls made on purpose.
- `fuzz`: 20 minutes for every fuzz target.
- `stop-checks` and `stop-checks-root`: sacdfs stops cleanly with files held open, on an
  early stop signal and on an unmount from outside.
- `audio-identity`: file names and SHA-256 of every file against the previous release.
- `perf`: speed against the previous release.
- `quality`: the results page described under [WAV files](#wav-files-the-conversion).

These jobs report and do not stop a release: `players`, `acoustid-soak` (one hour of
fingerprint lookups against a mock service), and the Windows and macOS checks in virtual
machines.

Not tested by any job: real NAS hardware of any vendor, and players other than Jellyfin,
Navidrome, Lyrion and MPD, which the release candidate check drives against a mount. Their
result does not stop a release. What was tried by hand is on the [players](../clients.md)
page and on each install page.

## What no release job tests

The release page names these after its test figures ("Not covered"; the text is `NOT_COVERED` in `release.yml`, job `tested`: change both together). Some are tested by hand on a candidate.

- Images of real discs: the jobs use synthetic test images.
- NAS hardware.
- Listening, and playback on a DAC.
- Windows 10 and 11 as a desktop: the Windows jobs run on Windows Server.
- The Finder and players on macOS: the macOS jobs mount and read only.

## How it works

These facts explain why the output can be trusted.

- **Tracks are made when they are read.** sacdfs keeps no copy of the audio. Each read of a
  DSF file maps to frames of the image, which are read, decoded if they are DST, and returned.
- **Sizes are known before anything is decoded.** The disc's table of contents gives every
  track's length, so a file's size is exact from the first listing. Listing folders and
  reading tags decode no audio.
- **Read-only by construction.** The file system has no code path that writes to an image or
  to the mount. Every image is treated as untrusted input: a broken one can lose its own
  folder or file, and never stops the mount.
- **Damage is filled and logged.** A frame that is missing from an image becomes DSD silence
  (the byte 0x69). An invalid DST frame becomes the byte 0x55. The log has a warning each
  time, so silence in a file is never unexplained.
- **WAV files are gapless.** The first and last frames of a track are converted together
  with the audio of the neighbouring tracks. Played one after the other, the WAV files of an
  area are one continuous stream. DSD silence converts to exact zero.
- **Same input, same bytes.** A release gives the same bytes for the same image and options
  on every CPU and with any number of threads. File times and NFS identities are derived
  from the image and the options, so they are the same after every restart.
- **Memory is bounded.** Decoded audio is held in one cache of fixed size (`--cache-mb`),
  shared by all open files. The rest grows only with the number of images listed.

### Libraries

- [scarletbook](https://github.com/dsd-toolbox/scarletbook-rs) reads the images and decodes
  DST. The pin is scarletbook 1.5.0, from crates.io (`=1.5.0`).
- [dsd2pcm](https://github.com/dsd-toolbox/dsd2pcm-rs) converts DSD to PCM.
- [dsd-upsample](https://github.com/dsd-toolbox/dsd-upsample-rs) makes the DSD128, DSD256 and
  DSD512 files. Its measured quality is on its own
  [quality page](https://github.com/dsd-toolbox/dsd-upsample-rs/blob/main/docs/quality/README.md).

## See also

- [User guide](../user-guide.md)
- [Options](../options.md)
- [Contributing](../../CONTRIBUTING.md): how to run the tests

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
