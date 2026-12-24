[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Linux: packages, archive or source

# Linux: packages, archive or source

Each release has sacdfs as `.rpm` and `.deb` packages for x86_64 and aarch64. A package
installs the program, a systemd service and a settings file, and brings FUSE 3 with it. It
takes about 5 minutes.

On a NAS, use [the installer](README.md) or the [NAS steps](nas-binary.md). On a Linux
computer there are four ways:

- **From a repository,** so that `dnf upgrade` or `apt upgrade` brings new releases:
  [COPR](#fedora-and-rhel-copr-updates-through-dnf) for Fedora and RHEL, the
  [apt repository](#debian-and-ubuntu-apt-repository-updates-through-apt) for Debian and
  Ubuntu.
- **From the release page,** one file that you download and install:
  [below](#one-package-from-the-release-page).
- **The release archive,** for your own user, on any Linux, without a package:
  [below](#the-release-archive).
- **From source:** [below](#from-source).

| System | Package |
|---|---|
| Fedora 44 and 45, RHEL 9 and 10 | <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-1.x86_64.rpm`' -->`sacdfs-0.12.2-1.x86_64.rpm`<!-- /facts -->, <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-1.aarch64.rpm`' -->`sacdfs-0.12.2-1.aarch64.rpm`<!-- /facts --> |
| Debian 12 and 13, Ubuntu 22.04 and 24.04 | <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs_{version}-1_amd64.deb`' -->`sacdfs_0.12.2-1_amd64.deb`<!-- /facts -->, <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs_{version}-1_arm64.deb`' -->`sacdfs_0.12.2-1_arm64.deb`<!-- /facts --> |

The aarch64 and arm64 packages can appear some time after the x86_64 ones of a new release.

## After installing: settings and start

Whichever way you install, the last two steps are the same.

1. **Name your folders** in the settings file: `/etc/sysconfig/sacdfs` on Fedora and RHEL,
   `/etc/default/sacdfs` on Debian and Ubuntu (`sudoedit` opens it). Write the folder that
   holds your images, and an empty folder for the tracks:

   ```text
   SACDFS_IMAGES=/srv/sacd-images
   SACDFS_MOUNT=/srv/sacd
   ```

   Options for sacdfs go into `SACDFS_OPTIONS` in the same file ([options](../options.md)).
2. **Start sacdfs, and start it at each boot:**

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   sudo systemctl enable --now sacdfs
   ls /srv/sacd
   ```

   *You should see* one folder per disc. `sudo journalctl -u sacdfs` shows the log.

## Updates through dnf or apt

### Fedora and RHEL: COPR (updates through dnf)

Fedora's COPR service builds the package from the source of each release and signs it. dnf
checks the signature. A new release can reach COPR some days after the release page;
`dnf info sacdfs` shows the version you would get.

Fedora 44 and 45:

<!-- docs-run: group=packages-copr image=fedora45 setup="dnf -y -q install sudo tar iproute && echo assumeyes=True >> /etc/dnf/dnf.conf" -->
```sh
sudo dnf copr enable aclater/sacdfs
sudo dnf install sacdfs
```

RHEL 9 (on RHEL 10, write `10` for each `9`):

<!-- docs-run: group=packages-rhel image=ubi9 setup="dnf -y -q install sudo && echo assumeyes=True >> /etc/dnf/dnf.conf" expect="Complete!" -->
```sh
sudo curl -fsSL -o /etc/yum.repos.d/aclater-sacdfs.repo https://copr.fedorainfracloud.org/coprs/aclater/sacdfs/repo/rhel-9/aclater-sacdfs-rhel-9.repo
sudo dnf install sacdfs
```

*You should see* `Complete!`. Then do the two steps under
[After installing](#after-installing-settings-and-start).

### Debian and Ubuntu: apt repository (updates through apt)

The `.deb` packages of each release are in a signed apt repository, for Debian 12 and 13
and Ubuntu 22.04 and 24.04, amd64 and arm64.

1. **Fetch the key of the repository:**

   <!-- docs-run: group=packages-apt image=debian setup="apt-get update -qq && apt-get install -y -qq sudo curl ca-certificates && echo 'APT::Get::Assume-Yes \"true\";' > /etc/apt/apt.conf.d/90yes" -->
   ```sh
   sudo install -d -m 0755 /etc/apt/keyrings
   sudo curl -fsSL -o /etc/apt/keyrings/sacdfs-archive-keyring.asc https://dsd-toolbox.github.io/sacdfs/sacdfs-archive-keyring.asc
   ```

2. **Add the repository:**

   <!-- docs-run: group=packages-apt image=debian -->
   ```sh
   sudo curl -fsSL -o /etc/apt/sources.list.d/sacdfs.sources https://dsd-toolbox.github.io/sacdfs/sacdfs.sources
   ```

3. **Install sacdfs:**

   <!-- docs-run: group=packages-apt image=debian -->
   ```sh
   sudo apt update
   sudo apt install sacdfs
   ```

Then do the two steps under [After installing](#after-installing-settings-and-start).

**The key.** `gpg --show-keys /etc/apt/keyrings/sacdfs-archive-keyring.asc` prints the
fingerprint of the key file. It must be this one:

```text
0308 A97B E189 3069 1CF1 9B49 FCC5 6ACC 3142 0D37
```

The key is used for this repository only, and the release workflow refuses to sign with
any other. If the key is ever replaced, a release note says so and `apt update` reports a
signature it cannot check until you fetch the new key file with step 1. Compare the new
fingerprint with the one on this page first. Do not use `apt-key` or `trusted=yes`.

## One package from the release page

The packages on the release page carry no package signature. Check the download against
its `.sha256` file. The commands are for x86_64; on aarch64 use the `aarch64` (rpm) or
`arm64` (deb) file.

**Fedora and RHEL:**

<!-- docs-run: group=packages-rpm image=fedora45 setup="dnf -y -q install sudo tar iproute && echo assumeyes=True >> /etc/dnf/dnf.conf" -->
```sh
# facts:release repo=dsd-toolbox/sacdfs fmt='curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-1.x86_64.rpm\ncurl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-1.x86_64.rpm.sha256\nsha256sum -c sacdfs-{version}-1.x86_64.rpm.sha256'
curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.2/sacdfs-0.12.2-1.x86_64.rpm
curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.2/sacdfs-0.12.2-1.x86_64.rpm.sha256
sha256sum -c sacdfs-0.12.2-1.x86_64.rpm.sha256
# /facts
```

*You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-1.x86_64.rpm: OK`' -->`sacdfs-0.12.2-1.x86_64.rpm: OK`<!-- /facts -->. Then install it:

<!-- docs-run: group=packages-rpm image=fedora45 expect="Complete!" -->
```sh
# facts:release repo=dsd-toolbox/sacdfs fmt='sudo dnf install ./sacdfs-{version}-1.x86_64.rpm'
sudo dnf install ./sacdfs-0.12.2-1.x86_64.rpm
# /facts
```

**Debian and Ubuntu:**

<!-- docs-run: group=packages-deb image=debian setup="apt-get update -qq && apt-get install -y -qq sudo curl ca-certificates && echo 'APT::Get::Assume-Yes \"true\";' > /etc/apt/apt.conf.d/90yes" -->
```sh
# facts:release repo=dsd-toolbox/sacdfs fmt='curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs_{version}-1_amd64.deb\ncurl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs_{version}-1_amd64.deb.sha256\nsha256sum -c sacdfs_{version}-1_amd64.deb.sha256'
curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.2/sacdfs_0.12.2-1_amd64.deb
curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.2/sacdfs_0.12.2-1_amd64.deb.sha256
sha256sum -c sacdfs_0.12.2-1_amd64.deb.sha256
# /facts
```

*You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs_{version}-1_amd64.deb: OK`' -->`sacdfs_0.12.2-1_amd64.deb: OK`<!-- /facts -->. Then install it:

<!-- docs-run: group=packages-deb image=debian -->
```sh
# facts:release repo=dsd-toolbox/sacdfs fmt='sudo apt install ./sacdfs_{version}-1_amd64.deb'
sudo apt install ./sacdfs_0.12.2-1_amd64.deb
# /facts
```

Then do the two steps under [After installing](#after-installing-settings-and-start). To
update, download and install the package of the newer release the same way. Your settings
file is kept.

## The release archive

This puts sacdfs into your own `bin` folder, without a package and without a container. You
need an x86_64 or aarch64 processor (`uname -m` prints which) and glibc 2.17 or later; for
32-bit x86 see [below](#32-bit-x86). The steps use `~/music/sacd-images` as the folder with
your images.

1. **Install the mount helper.** Fedora or RHEL:

   <!-- docs-run: setup="dnf -y -q install sudo tar iproute wget less && echo assumeyes=True >> /etc/dnf/dnf.conf && mkdir -p /volume1/music /etc/systemd/system" -->
   ```sh
   sudo dnf install fuse3
   ```

   Debian or Ubuntu:

   <!-- docs-run: group=deb-binary image=debian setup="apt-get update -qq && apt-get install -y -qq sudo curl ca-certificates && echo 'APT::Get::Assume-Yes \"true\";' > /etc/apt/apt.conf.d/90yes" -->
   ```sh
   sudo apt install fuse3
   ```

2. **Download sacdfs and its checksum.** The commands are for `x86_64`. On `aarch64`, write
   `aarch64` for `x86_64` in every file name of steps 2 to 4.

   <!-- docs-run: -->
   ```sh
   cd ~
   # facts:release repo=dsd-toolbox/sacdfs fmt='curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-linux.tar.gz\ncurl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-linux.tar.gz.sha256'
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.2/sacdfs-0.12.2-x86_64-linux.tar.gz
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.2/sacdfs-0.12.2-x86_64-linux.tar.gz.sha256
   # /facts
   ```

3. **Check the download.**

   <!-- docs-run: -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='sha256sum -c sacdfs-{version}-x86_64-linux.tar.gz.sha256'
   sha256sum -c sacdfs-0.12.2-x86_64-linux.tar.gz.sha256
   # /facts
   ```

   *You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-x86_64-linux.tar.gz: OK`' -->`sacdfs-0.12.2-x86_64-linux.tar.gz: OK`<!-- /facts -->.

4. **Unpack it and put the program in your own `bin` folder.**

   <!-- docs-run: expect="sacdfs {version}" -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='tar -xzf sacdfs-{version}-x86_64-linux.tar.gz'
   tar -xzf sacdfs-0.12.2-x86_64-linux.tar.gz
   # /facts
   mkdir -p ~/.local/bin
   # facts:release repo=dsd-toolbox/sacdfs fmt='install -m 0755 sacdfs-{version}-x86_64-linux/sacdfs ~/.local/bin/'
   install -m 0755 sacdfs-0.12.2-x86_64-linux/sacdfs ~/.local/bin/
   # /facts
   ~/.local/bin/sacdfs --version
   ```

   *You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs {version}`' -->`sacdfs 0.12.2`<!-- /facts -->.

5. **Make an empty folder and mount your images on it.**

   <!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
   ```sh
   mkdir -p ~/sacd
   ~/.local/bin/sacdfs ~/music/sacd-images ~/sacd
   ls ~/sacd
   ```

   *You should see* one folder per disc. sacdfs keeps running in the background.

6. **To stop it,** type:

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   fusermount3 -u ~/sacd
   ```

To update, stop sacdfs, do steps 2 to 4 with the new release, and start it again. To
remove it, stop it and delete `~/.local/bin/sacdfs`, `~/sacd` and the downloaded files.
Starting at boot and the options are in the [user guide](../user-guide.md#start-at-boot).

## Remove

- **Fedora and RHEL:** `sudo dnf remove sacdfs`. A settings file you changed is kept as
  `/etc/sysconfig/sacdfs.rpmsave`.
- **Debian and Ubuntu:** `sudo apt remove sacdfs` keeps `/etc/default/sacdfs`;
  `sudo apt purge sacdfs` removes it too.

Removing the package stops the service. Your images stay.

## If something goes wrong

- **You see:** `ls /srv/sacd` shows nothing. **Do this:** a folder in the settings file is
  wrong, or the images folder is empty. Read `sudo journalctl -u sacdfs`, correct the
  settings file and type `sudo systemctl restart sacdfs`.
- **You see:** a warning that `/usr/local/bin/sacdfs` or
  `/etc/systemd/system/sacdfs.service` exists. **Do this:** sacdfs was also set up by the
  installer. Run the installer with `--uninstall` first, then install the package. Do it in
  this order: on Debian and Ubuntu the installer's uninstall also deletes
  `/etc/default/sacdfs`.
- **You see:** `sha256sum: WARNING: ... did NOT match`. **Do this:** delete both files and
  download them again.
- **You see:** `a user other than root needs FUSE's mount helper, fusermount3, and it isn't installed`.
  **Do this:** step 1.
- **You see:** `the folder to mount on ... does not exist`. **Do this:** `mkdir -p ~/sacd`.
- **You see:** `Illegal instruction`. **Do this:** you have the `x86_64-v3` archive on an
  older CPU. Use the `x86_64` archive.
- **You see:** `Transport endpoint is not connected`. **Do this:** sacdfs was killed and
  left its mount behind. Type `fusermount3 -u ~/sacd`. Never stop sacdfs with `kill -9`.
- **Anything else:** [troubleshooting](../troubleshooting.md).

## Binaries

Each [release](https://github.com/dsd-toolbox/sacdfs/releases) has these archives:

| Archive name ends in | For |
|---|---|
| `x86_64-linux.tar.gz` | any 64-bit Intel or AMD CPU |
| `x86_64-v3-linux.tar.gz` | 64-bit Intel and AMD CPUs with AVX2 (most since about 2015). It stops with `Illegal instruction` on an older CPU. `grep -qw avx2 /proc/cpuinfo && echo v3` tells you |
| `aarch64-linux.tar.gz` | 64-bit ARM. It can appear on the release page some time after the others |
| `i686-linux.tar.gz` | 32-bit x86 ([below](#32-bit-x86)) |

- Each archive holds `sacdfs`, the start script `sacdfs-ctl`, the systemd service file, an
  example settings file, the manual pages, the licences and the changelog.
- All but the `i686` archive also hold `install.sh`. Run from the unpacked folder,
  `sudo sh install.sh --iso-dir /volume1/music` checks the files next to it and downloads
  nothing. This is the way for a NAS that cannot reach GitHub.
- The archives need glibc 2.17 or later. A normal user needs `fusermount3` (FUSE 3) or
  `fusermount` (FUSE 2); root needs neither.
- Every file has a `.sha256` checksum and a build attestation. With the GitHub CLI,
  `gh attestation verify FILE -R dsd-toolbox/sacdfs` shows that the release workflow of this
  repository built the file.

## 32-bit x86

`i686-linux.tar.gz` is a static build for 32-bit x86 CPUs with SSE2 (Pentium 4, Atom and
later), such as older Atom NAS units where `uname -m` prints `i686`.

- Install it by hand with the [NAS steps](nas-binary.md), with `i686` for `x86_64` in the
  file names. The installer and the container are 64-bit only.
- It needs no C library, so the glibc 2.17 rule does not apply. It needs FUSE.
- Stereo discs play. Multichannel DST discs can be too slow for such a CPU.
- Its default WAV filter is `fast`, because `precise` takes about twice the time on these
  CPUs. `--pcm-filter precise` selects it if your CPU has room.
- If a music server scans the mount, use `--format dsf`, so that it does not convert every
  WAV file.
- On a kernel older than 3.16 with `auditd` running, starting any static program can crash
  the kernel (CVE-2014-4508). Check that no `auditd` runs before the first start.

## From source

You need Rust 1.85 or later and a C compiler (`gcc` or `clang`).

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
AWS_LC_SYS_USE_SYSTEM=0 AWS_LC_SYS_NO_JITTER_ENTROPY=1 cargo install --locked sacdfs
```

The two variables build the TLS library, which `sacdfs tags fetch` uses, the same way as in
the release files. In a clone of the repository, `cargo build --release` sets them itself.
How to run the tests is in [CONTRIBUTING.md](../../CONTRIBUTING.md).

## Details

- **Files:** `/usr/bin/sacdfs`, `/usr/bin/sacdfs-ctl`,
  `/usr/lib/systemd/system/sacdfs.service`, the settings file, the manual pages, and the
  README, changelog, licence and `THIRD-PARTY-LICENSES` (the notices of the Rust crates
  inside the program).
- **What they need:** `fuse3`, which the package manager installs with the package, and
  glibc 2.17 or later.
- **The program** in the `.rpm` and `.deb` files of the release page is the one from the
  release archive, byte for byte. COPR builds its own from the same source.
- **The service** is not started when the package is installed. It keeps its seek index in
  `/var/cache/sacdfs`, which `dnf remove` and `apt purge` delete.
- **Tested before each release:** the release workflow installs the packages, upgrades
  from the previous release's package and reads a test image, in containers of the systems
  in the table. For the apt repository it also checks that apt refuses the repository
  without its key.

## See also

- [NAS by hand](nas-binary.md)
- [User guide](../user-guide.md)
- [Options](../options.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
