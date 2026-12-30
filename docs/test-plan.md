[sacdfs](../README.md) › [Documentation](README.md) › Release test plan

# Release test plan

What is tested before a sacdfs release, on what, and when a result blocks the release.

CI proves that sacdfs does what its tests say. Real clients have shown things CI could not: Roon
sending tens of thousands of extended-attribute requests, `ls -l` failing over NFS, Plex merging
album copies, a read stalling for hours on a NAS. So a release is not ready until the clients
people use have run it.

**Who runs it.** The pull-request level is CI, which anyone can read and run. The rest is run by
the project on its own hardware, because it needs real discs, NAS systems, virtual machines
and real players. You can run parts of it yourself; the scripts are in this repository and named
below.

**Goals and results.** The tables and lists on this page say what should be tested and how. Only
the cells headed "Last result" say what was run, and a row with no result is untested. Results go
into [clients](clients.md), [the measurement record](notes/performance-measurements.md) and the
release notes, as counts and characteristics, never disc or album names. The results of releases
up to 0.7.2 are in [the record of results](notes/test-results.md).

## When each level runs

| Level | Runs on | Contents | Blocks |
|---|---|---|---|
| **Pull request** | CI | Unit, corpus, mount, container share and NFS export tests; fuzz smoke; informational benchmark | The merge |
| **Change check** | The PR's build | Any client the change could affect, plus the [scenarios](#scenarios-for-a-release) it adds | The merge |
| **Release candidate** | Each `-rc` tag's published binary and image | Everything below: [clients](#clients), [behaviour](#behaviour-every-client), [protocols](#protocols-and-file-systems), [regressions](#regressions-that-must-stay-fixed), [upgrade](#upgrade-and-rollback), [performance](#performance-and-endurance) | The final tag |
| **After the tag** | The published artifacts | [Install channels](#install-channels) | Nothing; a failure means a new patch release |

**The rule for later candidates.** The full client matrix runs on the first release candidate. A
later candidate re-runs what its shipped-code changes could affect, plus the artifacts, memory, share
paths and the soak, and lists what changed and what carried over; a carried-over result is quoted
with the candidate that produced it. If a candidate changes decoding, naming, the file tree or
dependencies, the affected clients run again. The final tag must carry only the version change on
top of the last candidate.

## When a soak is needed

The soak ([performance and endurance](#performance-and-endurance)) takes two hours of a machine
and fails a release if it fails. It runs when the shipped code it exercises has changed.

**A soak is needed when shipped code changed since the last soak that passed.** Decide by the
diff, not by judgement: compare `src/` and `Cargo.lock` between the last soaked tag and the candidate, ignoring
the version line (`git diff <soaked-tag> <candidate> -- src Cargo.lock`). An empty diff means no
soak. These don't need one:

- documentation, CHANGELOG, CI and test-only changes;
- a version bump;
- a final on the same code as a release candidate that passed;
- a container base image change, which the container CI checks cover.

**What the diff touches decides the rest.** Self-contained code outside the mount's read path, such
as `verify` exit codes or the `tags` commands, may rely on its own tests; the release pull request
says so, with the reason. Anything on the read path needs a soak: the read path itself, threads, the
cache, memory, the watchdog, the mount lifecycle, and the dependencies under them (scarletbook,
rayon, the FUSE library).

**How often.** Once per candidate, not once per PR. A comparison soak (two builds against each
other) must give each build the same load. A PR that is risky for the read path may also run a
shorter, stall-heavy soak before it merges; that run does not replace the candidate's soak.

**What the soak does not cover.** A long hang of one image's source with clients that keep
retrying ([#241](https://github.com/dsd-toolbox/sacdfs/issues/241)). `tests/stall.rs` covers that
case (`retrying_clients_of_a_stalled_image_leave_threads_to_the_others`); a soak pass says nothing
about it.

## Test libraries

All libraries are images of real discs, which the project owns and cannot publish. The
synthetic corpus in `tests/corpus/` is for CI only: what breaks clients comes from real pressings,
so gaps in coverage are filled by real discs as the library grows.

| Library | Size | Used for |
|---|---|---|
| **Small** | 5 images, 93 tracks: plain DSD, DST, hybrid, DST stereo-only, raw | Every client; results compare directly across releases |
| **Medium** | About 35 images, including discs with missing frames, untitled tracks and pauses | Roon and Plex, which behave differently at scale |
| **Whole library** | All images (over 400), over 4,800 DSF files, with the non-SACD images left in | Tree comparison, scan timing, Roon and Plex in daily use |
| **Large file** | Multichannel discs that pass 4 GiB per track at `--pcm-rate 352800` | RF64 WAV: no disc in the library passes 4 GiB at the default rate |

**What no test disc covers yet:** Japanese, Chinese or Korean disc text; plain-DSD multichannel;
3.0 and 4.0 layouts; multichannel-only discs; single-track discs; discs over 40 tracks. The
release notes state these as untested until such a disc is in the library.

## Clients

Each client has a tier, which says what a failure means:

- **Tier 1 blocks a release** if something that worked in the previous release no longer does.
- **Tier 2 is reported** and filed as an issue, but does not block.
- **Tier 3** is tested when someone has the hardware, and otherwise stated as untested.

| Client | Tier | Connection | How it runs | Last result recorded in [clients.md](clients.md) |
|---|---|---|---|---|
| Roon | 1 | SMB, same NAS | Long-running NAS install | 0.4.1-rc.1: Roon 2.74, whole library, Force Rescan sent no extended-attribute requests |
| Plex | 1 | SMB, same NAS; and rslave bind | Long-running NAS install, API checks. The scripted-server test does not cover Plex | 0.4.1-rc.1: upgrade and rollback fine, 3 albums still blank |
| Jellyfin | 1 | rslave bind | Scripted container | 0.4.1-rc.1, against 0.4.0 |
| Navidrome | 1 | rslave bind | Scripted container | 0.4.1-rc.1, against 0.4.0 |
| Lyrion (LMS) | 1 | rslave bind | Scripted container | 0.4.1-rc.1, against 0.4.0 |
| MPD (so moOde, Volumio) | 1 | rslave bind | Scripted container | 0.4.1-rc.1, against 0.4.0 |
| MinimServer | 1 | rslave bind | Scripted container | 0.4.1-rc.1, against 0.4.0 |
| Windows 11 Explorer, PowerShell, Robocopy | 1 | SMB 3 | Unattended VM, not a physical client | 0.4.1-rc.1 |
| Windows 11, native: `sacdfs-win` on WinFsp (Explorer as a normal user, Robocopy, files over 4 GiB, WinFsp.Launcher) | 2 | Local drive letter (WinFsp) | `windows` workflow on every pull request (corpus bytes against Linux); Robocopy (copy, bytes, times, a second pass that copies nothing: `winfsp/ci/robocopy.ps1`) and WinFsp.Launcher (`winfsp/ci/launcher.ps1`) in the candidate gate's `windows` job; Explorer as a normal user and files over 4 GiB in a Windows 11 VM by hand | 0.6.5-rc.1: guide followed, 186 of 186 files identical to Linux ([results](notes/test-results.md#results-065-gate)); not in 0.4.1 or 0.5.0 |
| Linux NFS and SMB mounts (Fedora, RHEL, Debian, Ubuntu) | 1 | NFSv4, SMB 3 | VMs and containers | 0.4.1-rc.1 on seven distributions |
| FFmpeg, sox, mediainfo, ExifTool, mpv, VLC | 2 | Mount and shares | Script: tags, duration, format, seek | 0.4.1-rc.1 |
| foobar2000 | 2 | SMB 3 | Windows VM | 0.4.1-rc.1 |
| JRiver Media Center | 2 | SMB 3 | Windows VM, trial | 0.4.1-rc.1, partial |
| Kodi, Gerbera (DLNA), Strawberry | 2 | Mount and shares | Containers or VMs | Kodi 21.3 on main (November 2026), Windows WinFsp and SMB; Gerbera and Strawberry **never** |
| macOS 15 in a VM on Apple hardware (and the newest release when available): `mount_smbfs`, `cp`, `rsync`, Spotlight, Quick Look, CoreAudio tools; Finder and free players (library import, tags and art, with audio off) | 2 | SMB 3 | macOS 15 in a VM on Apple hardware, tests run over SSH | File tools on 0.4.0; macOS 27.2 VM results in clients.md since: SMB on 0.6.0-rc.1, media servers on main (November 2026); Finder **never**; players scripted ([macOS players](#macos-players)): the Music import has not run, because the VM has no desktop session; macOS's own audio stack read all 455 WAV files through the NFS mount on 0.12.1 (2026-12-24, [macOS players](#macos-players)) |
| macOS, native: `sacdfs-nfs` mounted by the Mac's own NFS client. Still to check by hand: the Finder, Quick Look, "Connect to Server" (`nfs://localhost:PORT/`), players (see [macOS players](#macos-players)), sleep and wake, a real login and logout with the launch agent, the Intel archive on a Mac, macOS older than 15, speed against Linux on real discs | 2 | Local NFSv3 on 127.0.0.1 | `tests/macos-nfs.sh` in the release run on GitHub's macOS 26 (Apple Silicon) and macOS 15 (Intel) runners; the install guide walked in a macOS 27.2 VM on Apple hardware over SSH; the rest needs a Mac with a screen (a VM with a desktop session or a test Mac) | 0.7.0-rc.1: 910 of 910 corpus files identical to Linux, NFC and NFD lookups, writes refused, a read across a restart; 0.10.2: the [install guide](install/macos.md) walked, every file identical to the Linux mount, the signature and notarisation checks, a restart during a read; the upsampled view on the lab's Mac (December 2026); hand checks above **never** |
| Sonos, using the music-library share | 3 | SMB | Needs a Sonos system; record its format and protocol limits | **Never** |
| Phones and hardware streamers (WiiM, Bluesound, others) | 3 | SMB, NFS, UPnP | No hardware to automate | **Never** |

The version of each client is recorded with each run. Tier 1 clients are updated to their current
version at each candidate; a result that changes after a client update is reported as such.

## What no release job tests

The release page names these after its test figures ("Not covered"; the text is `NOT_COVERED` in `release.yml`, job `tested`: change both
together). Some are tested by hand on a candidate, as the tables here say.

- Images of real discs: the jobs use synthetic test images.
- NAS hardware.
- Listening, and playback on a DAC.
- Windows 10 and 11 as a desktop: the Windows jobs run on Windows Server.
- The Finder and players on macOS: the macOS jobs mount and read only.

## Player check

On every release candidate the workflow `players` (`.github/workflows/players.yml`, `examples/player_check`) mounts the test corpus with the candidate's own binary (`--format dsf`), starts Jellyfin, Navidrome, Lyrion and MPD in containers, one after the other, with the mount bound `ro,rslave`, lets each import it, and compares what the player shows with the files' own tags: tracks found against expected, titles, artists, albums, art, and that a stereo and a multichannel area stay separate albums. A field a player cannot report (MPD gives no art and no album id) is "not checked", and so is a field the file leaves empty, where players show a placeholder. Discs with the same tags may be shown as one album. The expected list is what the mount shows, so a disc that is missing from the mount altogether is not noticed here; the corpus tests (`tests/corpus.rs`) compare each image with its expected result. Each player gets a result file, and a page is made of them (`compatibility.md` in the artifact `players`); a Developer copies that page into [compatibility.md](compatibility.md) by pull request (the workflow does not push).

**What a failure means.** The workflow is a job of the release's dry run (`release.yml`), which is started by itself on every release candidate. It does not pass for one of two reasons, and its message says which. "sacdfs shows something wrong" (exit code 1): a player shows something else than the files say, or the mount did not start or stopped answering. "Not checked" (any other exit code): a player or its download failed, after three tries, or was not ready in time (10 minutes a player, 35 for the whole job) while the mount still answered (each check asks the mount first, past the cache of the kernel). That says nothing about sacdfs, and it never counts as a pass. In the dry run both are only warnings until the check has been green once on GitHub's machines; then it stops a release ([release.md](release.md) says when to switch). Started by hand it is strict now. By hand: `gh workflow run players.yml`, which builds the binary itself, or on a Linux machine with rootless podman:

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```bash
cargo build --release --bins --example player_check
target/release/examples/player_check check target/release/sacdfs tests/corpus/images out 0.12.4
```

**The mount against a plain copy, covers included** (`examples/player_check/copy.rs`, part of the same workflow). The test corpus has no covers, so this check gives every disc a picture of its own through a tags folder, shared by all files of the disc. It copies all files off the mount and gives the mount and the copy to a Jellyfin each. Title, artist, album, album artist, track number, length and the bytes of the shown cover must be equal for every file, DSF and WAV; title, artist and album must also be what the file says, and no disc may show another disc's cover. Two servers and not two libraries in one, because Jellyfin can keep one embedded cover for an album and artist, which would hide a wrong one. The servers cannot reach the network, so nothing from the web replaces what the files hold. `--spoil title` and `--spoil cover` change one file of the copy; the check must then fail and name that file. Not covered: covers from a metadata sidecar, and pictures near the size limit.

The candidate gate's `acoustid-soak` job runs the soak with fingerprinting against a mock service (`scripts/soak.py --acoustid-every`, see [development.md](development.md)): `tags fetch --acoustid` over every corpus image, again and again, for one hour while the mount serves reads. It fails on a failed fingerprinting run, a peak resident size over 64 MiB, or seek reads slowed while fingerprinting. It does not reach AcoustID or MusicBrainz and uses no real discs; the binary is built with the `mock-endpoints` feature, which no release has. The job is not yet part of the verdict.

The container images are pinned by digest in `examples/player_check/check.rs`, and the digest each run used is written into its result file (`image`). One version can move by itself, and the page shows the one that ran: MPD is the pinned Debian package, or the current one of the same Debian release when the mirror no longer holds it. Updating another player means changing the digest in a pull request.

Still outside it: MinimServer (run by hand on 0.12.0; the automatic run follows), Windows Explorer (the Windows jobs), and Plex and Roon (they need an account or a licence, so they stay hand runs with the owner's accounts). Each shows as "not run" on the page, with the reason.

## macOS players

The library import of a free player on macOS is scripted, so that it runs in a macOS VM without
anyone at its screen: `tests/macos-player-import.sh OUT`, run from a Linux machine, with
`VM` (ssh target of the VM), `SHARE` (`//user@host/share`) and `SERVER_LOG` (a command that prints
the server's log, which runs with `RUST_LOG=info,fuser::request=debug`). It mounts the share with
`mount_smbfs`, mutes the output, imports the WAV files into Music (it comes with macOS and imports
no DSF) through Music's scripting interface, dismisses first-run sheets through accessibility, and
compares the track count, titles, artists, albums and embedded pictures with the files' own tags
(`scripts/player_import.py`). The report adds the macOS and Music versions and the FUSE requests
of the import per kind (`scripts/fuse_requests.py`). It fails when the library differs from the
share.

The VM is prepared once: automatic login to the desktop (Music needs a window server), the
share's password in the login keychain, and Automation (Music, System Events) and Accessibility
granted to `sshd-keygen-wrapper`. Without a desktop session the check stops at once and says so
(otherwise Music fails to start with osascript error -10810). Run it on macOS 27.2 and on macOS 15, and write the result into
the macOS row of the release's [clients](#clients) table.

On a Mac or macOS VM without a Linux server, `tests/macos-player-import-nfs.sh SACDFS-NFS OUT`
runs the same import on the Mac itself: it serves the test corpus with `sacdfs-nfs`, mounts it
with the Mac's own NFS client and runs the same comparison, with the same desktop session and
permissions. It counts no requests (the NFS front end logs none).

Without a desktop session, `tests/macos-audio-check.sh SACDFS-NFS OUT` checks what macOS's own audio
stack makes of the mount: it serves the test corpus with `sacdfs-nfs`, mounts it with the Mac's NFS
client, and runs `afinfo` on every WAV file, whose channel count and sample rate must equal the
file's own header. It plays three files for one second with `afplay -v 0` (volume zero). It needs
no login and no permission. Result on 0.12.1, macOS 27.2 in a VM on Apple hardware, 2026-12-24:
455 of 455 files read and equal, 0 failed, 3 played. Limits: channels and rate only (no length),
three files played, and the Music app not tested. The bytes were compared with Linux by
`tests/macos-nfs.sh` on GitHub's macOS runners (910 of 910 files for 0.12.0).

A second player can be added as one
function in `player_import.py`; a player that imports DSF is the useful next one.

## macOS: the first read after a restart

`tests/macos-smb-restart-read.sh OUT` checks that a macOS SMB client's first read after a
container restart gives the file's bytes or an error, never a short read with no error
(public issue 583). It runs from a Linux machine with `VM`, `SHARE`, `HOST` (the server as the VM
reaches it), `RESTART` (a command that restarts the container) and, optionally, `SERVER_LOG`; run
the server with `SMB_LOG_LEVEL=3` so that its log shows the client's reopen and read requests.
Each of `ROUNDS` (default 20) restarts waits from the VM until port 445 answers and then reads one
DSF file at once, with the size the client shows before and after and `smbutil statshares`. A
round is ok, an error, or a drop of the mount (the known one, mounted again for the next round);
it fails on a read of no data, or of other data, with no error, and when port 445 does not answer
within 60 seconds or the probe gives no result. Run it in the macOS run of each release, on
macOS 27.2 and macOS 15.

## Behaviour: every client

Each Tier 1 and Tier 2 client is judged on the same list. Anything not checked is reported as not
checked, never as passing.

1. **Found:** tracks found against the expected count, per format (`dsf`, `dsf,wav`).
2. **Metadata:** title, artist, album, track number, year, codec, channels, and duration within a
   small tolerance of the TOC.
3. **Albums:** count as expected, multichannel copies separate where documented, no merged or
   duplicate albums.
4. **Art:** folder art shown for the areas that have it.
5. **Playback:** starts, plays to the end, and for DST multichannel and plain DSD both. Time to
   first byte is recorded.
6. **Seek:** to 60 % of a track; time to next bytes recorded.
7. **Quiet rescan:** with nothing changed, a second scan reports no changes and no re-import.
8. **Library changes:** add, rename and remove an image, and add a sidecar. Each is seen, and
   nothing else is touched.
9. **Restart:** restart sacdfs during playback and during a scan. The client recovers by itself or
   the documented step works.
10. **Output version change:** an option change, such as `--pcm-cutoff` or `--pcm-filter`, is seen on the next scan (the WAV files' time and NFS generation move; the DSF files' do not).
11. **Load on sacdfs:** peak memory, CPU seconds, bytes served, and FUSE requests per kind. A request
    count that jumps is a failure until explained.
12. **Logs:** no new errors or warnings on either side.

## Protocols and file systems

Run through each access path: FUSE mount, SMB 3, NFSv4 on its default and custom ports, and an
rslave bind into a container.

- `ls -l`, `stat`, `find`, `du`, `df` (non-zero sizes), `tree`.
- `getfattr`, `listxattr`, `getxattr`; the error each returns, and the client's reaction.
- Byte identity: a copy through each path hashes the same as through the mount, for DSF and WAV.
- Read-only: write, rename, delete and `touch` fail cleanly, with no hang.
- Reads: sequential, random, concurrent readers on one file, four players plus a tagger.
- Case and character handling in names: long names, non-ASCII, names illegal on Windows and macOS.
- macOS-specific: `._` files, `.DS_Store`, Spotlight indexing and Quick Look must not fail or cause
  a read storm.
- Windows-specific: a second Robocopy pass skips everything; file times survive. A Windows VM that
  times copies uses a virtio-net card (NetKVM driver) or turns receive-side scaling off on an emulated
  e1000e card: with RSS on, e1000e copies run at one of two speeds per connection, 3 to 4.5 times apart
  ([#225](https://github.com/dsd-toolbox/sacdfs/issues/225), [client notes](clients.md#windows-explorer-powershell-and-robocopy)).
- Stable identity: inodes and mtimes hold across a restart, and NFS handles stay valid.
- **RF64:** a real file over 4 GiB reads, seeks and hashes correctly through every path, and
  FFmpeg, sox and at least one server read it. Clients that can't are named in the docs.

## Regressions that must stay fixed

Each past client-visible bug gets its scenario re-run at every candidate.

| Issue | Check |
|---|---|
| [#62](https://github.com/dsd-toolbox/sacdfs/issues/62) | `df` and SMB free space report a real size |
| [#64](https://github.com/dsd-toolbox/sacdfs/issues/64), [#123](https://github.com/dsd-toolbox/sacdfs/issues/123) | mtimes move when bytes change; Roon sees an upgrade and a new sidecar by itself |
| [#71](https://github.com/dsd-toolbox/sacdfs/issues/71) | Worst read under four players and a tagger is within the documented target |
| [#72](https://github.com/dsd-toolbox/sacdfs/issues/72) | No long stall reading 6-channel DST over SMB on the NAS; the soak's stall injection recovers |
| [#73](https://github.com/dsd-toolbox/sacdfs/issues/73), [#150](https://github.com/dsd-toolbox/sacdfs/issues/150) | Memory after an import replay and an hour of reads is within the documented figure |
| [#95](https://github.com/dsd-toolbox/sacdfs/issues/95) | Folder art found by LMS, MPD and MinimServer |
| [#96](https://github.com/dsd-toolbox/sacdfs/issues/96) | MPD's first scan cost, `dsf` against `dsf,wav` |
| [#101](https://github.com/dsd-toolbox/sacdfs/issues/101) | Sidecars added after the mount appear |
| [#138](https://github.com/dsd-toolbox/sacdfs/issues/138) | Plex with the documented setting keeps the album copies apart |
| [#174](https://github.com/dsd-toolbox/sacdfs/issues/174) | `ls -l` over NFS works, **and** Roon's Force Rescan sends no extended-attribute storm. These two pulled against each other once, so they are always checked together |
| [#175](https://github.com/dsd-toolbox/sacdfs/issues/175) | Folders with no SACD below them are hidden |
| `verify` | A file it can't check gives an ERROR row and a non-zero exit, and an interrupted run leaves nothing that reads as a finished report. Users delete extracts on its word |

## Real-disc tests

Real images can't go into CI, so four `#[ignore]`d tests (`dsf_header::real_discs_head_reads`,
`library_index::real_discs`, `wav::real_discs`, `sequential_reads::real_discs_sequential_reads`)
run by hand. Before each release candidate the
project runs, on a build of the candidate commit:

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
scripts/real-discs.sh DIR
```

`DIR` is the Small library's images ([Test libraries](#test-libraries)) or larger, SACDs only. The
release notes record the counts (images, tests passed of 4, skipped) and the exit status, never
disc titles. Exit 0 passes. Exit 77 (no images given) is a skip and is reported as one: the check
was not run, which [the exit criteria](#exit-criteria) do not count as passed. Details:
[development.md](development.md#real-disc-tests).

The run is checked to fail when it should: on a directory holding only an empty file, only random
bytes named `.iso`, or a real image next to random bytes, each of the tests fails (images
that don't open, compare nothing or serve no file), and on a truncated copy of a real image (the
TOC says more sectors than the file holds). A corrupt image of the right size is not caught.
For a long run use `nice`; it is not timed.

## Install channels

Run on the release they describe, following the docs as written, in a clean environment.

- **Binary archive** on the oldest supported distributions (RHEL 8.10, Debian 10, Ubuntu 20.04, Fedora 29, each in a VM with its own kernel, 4.18 to 5.4) and on current Fedora, RHEL (UBI), Debian
  and Ubuntu (containers); checksum verified in the clean environment, attestation verified where `gh` is installed. RHEL 8 needs the UBI repositories for `fuse3` when the VM is not registered; UBI 9 has no `fuse3`; Debian 10's repositories moved to archive.debian.org.
- **Container,** x86-64 and arm64, anonymous pull, under Docker and rootful and rootless Podman.
  Rootless Podman runs SMB only (NFS needs a rootful container, documented). Podman has no
  health check from the published OCI image: give it `--health-*` options. Docker reads it from the
  image. arm64 runs natively under CI, and a smoke build runs on the project's own arm64 board ([arm64 plan](arm64-test-plan.md)); there is no arm64 NAS to test on, and the docs say so;
  on an x86-64 host with `qemu-user` binfmt, `podman run --platform linux/arm64` can start the
  arm64 image for a smoke test of SMB.
- **crates.io:** `cargo install --locked sacdfs` in a clean container; confirm the published
  version and its source. The release workflow publishes every final version.
- **TrueNAS catalog:** the release steps do not submit the app to the TrueNAS catalog; its copy
  there is updated separately and can trail a release. The catalog app is not re-run, and no page
  may say the catalog carries the current release.
- **Public pages:** the README, the DSD Toolbox listing, the organisation profile and the repository
  description say what this release adds. CI checks the README (the check "release pages",
  `scripts/check-release-pages.py`): every Added or Changed item of the release's CHANGELOG section
  is linked from the README or skipped with a reason, and a release pull request changes the
  README. The other three are read in the [docs audit](release.md#after-the-release-run-the-docs-audit)
  after the release, before it is announced.
- **NAS guides:** TrueNAS SCALE (the YAML; the catalog app is not re-run) and
  OpenMediaVault are re-run. Each other guide says at
  its top what it was checked on, and stays that way until it is re-run: Synology (DSM 7.4.1)
  and QNAP (QuTScloud 5.2.9) on 0.6.0 in VMs, not on vendor hardware; UGOS Pro on 0.6.0 only on
  a Linux system with UGREEN's kernel in a VM; Unraid not tested. Steps not run are marked
  *(untested)*.
- **fstab and systemd** recipes in a VM.

## Upgrade and rollback

On the whole library, with an existing index cache and tags directory:

1. Previous release, scan in Roon and Plex to quiet.
2. Upgrade. Record what each client re-reads; compare with the upgrade notes. Unannounced re-imports
   are a failure.
3. A **tree comparison** of the whole mount against the previous release: every changed name is
   expected and explained, and the count of unchanged names is reported.
4. **Audio identity:** hashes of audio across a disc sample match the previous release, or the change
   is declared in the release notes and bumps the output version. The candidate gate does this with
   `.forgejo/gate/audio-identity.sh`; a version that shows more than the previous release on purpose
   (a disc that a fix makes readable) names each added file in `.forgejo/gate/identity-additions/VERSION.txt`,
   with the same file of an undamaged twin disc from the previous release's own output as its expected
   content, and only for the pair of versions named in the list.
5. Roll back to the previous release. It starts, and clients return to a working state.

## Performance and endurance

Every report has a table with a column per release, marks regressions, and says when runs aren't
comparable. Each machine has its own table. A timed run has the machine to itself. Even so, record
the load and, where the CPU has them, the thermal-throttle counters of each run, alternate the
builds, and repeat a round that was disturbed.

- Reads: DST stereo, DST multichannel, plain DSD; DSF and WAV; 11 alternating rounds, medians.
- Whole library: mount, first listing, import-style scan.
- NAS: SMB and NFS throughput on the NAS itself.
- Memory: import replay and the default cache's peak.
- **Soak:** two hours with induced stalls (`scripts/soak.py`), passing its memory, thread, file and
  cache checks. Pass criteria ([development.md](development.md#the-soak)): memory within the cache cap
  plus noise, and a trend of at most 4 MiB/h once the largest single step in the second half is set
  aside (healthy runs step by 3 to 6.5 MiB, and a
  steady climb of 10 MiB/h still fails, a 2-hour run catching about 5 MiB/h and up); threads at the
  first half's median + 4 at the median and end, with a spike above median + 16 allowed for under two
  minutes and never above median + 32; open files and cache directory level. Whether a candidate needs one is decided by [When a soak is needed](#when-a-soak-is-needed).
  It does not cover a long hang with retrying clients ([#241](https://github.com/dsd-toolbox/sacdfs/issues/241)),
  which `tests/stall.rs` covers.
- Weekly leak checks and fuzzing are green on the release commit.

## Read counts by phase

The image reads of a whole-library scan are counted per phase with
`scripts/read_phases.py run --sacdfs BIN --library DIR --out RESULT.json`: the DSF-only library
mounted with a fresh index cache for each phase, and the "image reads for audio" line the mount
logs at unmount, for (1) listing the tree, (2) listing then 90 s idle, (3) listing then the first
and the last 64 KiB of every file. Run it for the candidate and for the previous release, then
`read_phases.py check --base PREVIOUS.json --head CANDIDATE.json`: it fails a phase that reads
more than 1 % over the base in calls or bytes, and more than 50 calls and 1 MiB (the folder
warmer's own timing). Not a timing run: low priority, any host that mounts the
library. A failure is bisected by building the commits between the two releases and running the
failing phase on each.

Base for 0.8.0, on a library of 7,519 DSF files (`scripts/read-phases-0.8.0.json`):
listing 0 calls and 0 bytes; listing and 90 s idle 3 calls and 335,872 bytes; head and tail
20,522 calls and 1,528,744,192 bytes (the default index cache, fresh). A different library needs
its own base run on the previous release. 0.8.0 itself read 7.9 % more bytes than 0.7.2 in the
third phase; the cause is in scarletbook 0.7.0 and later, and the CHANGELOG records it
([record](notes/performance-measurements.md#image-reads-by-phase-scarletbook-062-against-070-and-later-080)).

## Scenarios for a release

A release that changes behaviour adds its scenarios here, for the change it carries, and they run at its candidates. The scenarios of 0.4.1 (hidden folders, `cover.jpg`, fallback names, the thread check) are in [the record](notes/test-results.md#scenarios-for-041).

## Memory of the upsampled view

The view (`--upsample`) is checked for leaks in two ways. Each check carries a control that must
fail, to show that the check can fail.

**In process, exact (`tests/upsample_memory.rs`, in the normal test run, about a minute).** It
measures with `dhat`, which counts every live byte of the process.

- The test file is pinned by its hash: sha256 `2939acc7861419518427d961c4b477918f017077cfe15e42fd779c5ce217176a`.
  A release candidate records the hash of the file it ran; a changed hash is a changed check, to be reviewed
  again (the history of the hash is in [the record](notes/test-results.md#memory-of-the-upsampled-view-measurements)).
- *Cycles:* 8 cycles of a tree, cache and engine doing everything the view does, including a failing
  renderer, a cancelled render, a refused oversize file and four malformed corpus images. The live heap
  must be exactly equal after cycle 2, the thread count equal, and the peak at most 48,000,000 bytes.
- *One open cache:* 100 conversions, each a full render, with a warm-up of 30 and a pace of 100 ms. The live
  heap must be exactly equal from conversion 30, the thread count equal, the render threads held at most 2,
  and the mapped size within 32 MiB (the range seen was 8,124 to 8,296 kB in 8 runs). The mapped-size
  condition is a bound, not an exact one, because malloc's mappings come and go.
- *Controls:* a leak of 4 KiB and a thread kept per cycle, and the same per conversion with a finished
  thread nobody joined; leaks of 64 and 1,024 bytes per cycle; each must fail its check, in the same run.
- *What the check lets go before it reads the heap:* the garbage of rayon's queues (crossbeam-epoch frees a
  dead thread's 2,072-byte and 2,304-byte blocks late, whenever a later thread collects) and what the engine
  keeps in its process-wide pools (decoders, converters, reply buffers: bounded by the most readers ever at
  work at once, so they are given back at the end of each cycle, as an idle daemon does). The check itself
  stays exact; the view's own pools are therefore not measured as flat by this check.
- Smallest detectable leak: 1 byte per cycle for the live heap.

**On the daemon (RssAnon of the sacdfs process; not exact).** The rule, fixed before a run:
calibration of 3 runs (a warm-up of 60 cycles, then 20 measured), a margin of the larger of 3 times the largest
spread and 64 KiB, and both the spread and the first-to-last drift within it. Its controls: a process that
leaks 0 KiB per cycle passes, and one that leaks 64 KiB per cycle must fail. The warm-up must cover the idle
release (about 70 MB, 40 to 75 s after the last render read). A candidate that passed measured
5.93 MB anonymous and a drift of 20 KiB, with margins from spreads of 40, 20 and 20 KiB.

Not yet in either check: the bytes-at-exit check on the released binary, LeakSanitizer and Valgrind
cross-checks, and the `upsample_read` fuzz run under a memory limit.

## Exit criteria

A final tag needs all of:

- every Tier 1 client passes, or has a failure that also exists in the previous release, and that
  failure is filed and in the docs;
- no regression in the [table above](#regressions-that-must-stay-fixed);
- audio identical, or the change declared;
- the [real-disc tests](#real-disc-tests) pass on the last candidate (exit 0), or are reported as not run;
- no unexplained performance regression over 10 %;
- the [read counts by phase](#read-counts-by-phase) pass against the previous release, or the growth is explained and in the CHANGELOG;
- the soak passes on the last candidate, or the [soak rule](#when-a-soak-is-needed) shows none is
  needed (the final carries only the version change on top of a candidate that passed);
- [clients.md](clients.md) states the versions and results of this release, and anything not run is
  stated as untested;
- the tagged commit is on `main` or on a `release/X.Y.Z` branch pushed before the tag: the release
  workflow's first job refuses any other commit (`.github/scripts/check-tag-reachable.sh`).

If a check cannot be run, the release notes say so; it is never counted as passed.

## See also

- [Release process](release.md)
- [Clients](clients.md)
- [Development](development.md)
- [Results of earlier releases](notes/test-results.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
