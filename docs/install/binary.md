[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Linux from the release archive

# Linux from the release archive

This puts sacdfs on a Linux computer from the release archive, for your own user, without a
package and without a container. It takes about 10 minutes. On Fedora, RHEL, Debian and
Ubuntu a [package](packages.md) is less work; on a NAS, use [the installer](README.md) or
the [NAS steps](nas-binary.md).

## What you need

- A Linux computer with an x86_64 or aarch64 processor (`uname -m` prints which), and glibc
  2.17 or later. For 32-bit x86 see [below](#32-bit-x86).
- A folder with your SACD images. The steps use `~/music/sacd-images`.
- `fusermount3`, which lets a normal user mount. Step 1 installs it. Root does not need it.

## Steps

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

## If something goes wrong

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

## See also

- [Linux packages](packages.md)
- [NAS by hand](nas-binary.md)
- [User guide](../user-guide.md)
- [Options](../options.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
