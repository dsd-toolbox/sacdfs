[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Linux packages: .rpm and .deb

# Linux packages: .rpm and .deb

Each release has sacdfs as `.rpm` and `.deb` packages, for x86_64 and aarch64, and
Fedora and RHEL can also get it from a COPR repository that dnf keeps up to date
([COPR](#fedora-and-rhel-copr-updates-through-dnf)). A package installs `/usr/bin/sacdfs`, with
`sacdfs-ctl`, a systemd unit and a settings file, and needs FUSE 3 (package `fuse3`, which the
package manager installs with it). About 5 minutes.

**Tested:** 0.6.5, the packages built by the release workflow: install, verify, upgrade from a 0.6.4 package and removal in containers of UBI 9 and 10, Fedora 44 and 45, Debian 12 and 13 and Ubuntu 22.04 and 24.04 (x86_64 and aarch64), and the service at boot on RHEL 10 and Debian 13 in VMs; 0.7.2, the download, check and install steps on UBI 10 and Debian 13 containers; the COPR steps in containers. Not tested: the COPR packages on aarch64, the apt repository (it is not published yet). [Record](../notes/install-tests.md#linux-packages).

| System | Package |
|---|---|
| Fedora 44 and 45, RHEL 9 and 10 | <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-1.x86_64.rpm`' -->`sacdfs-0.10.2-1.x86_64.rpm`<!-- /facts -->, <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-1.aarch64.rpm`' -->`sacdfs-0.10.2-1.aarch64.rpm`<!-- /facts --> |
| Debian 12 and 13, Ubuntu 22.04 and 24.04 | <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs_{version}-1_amd64.deb`' -->`sacdfs_0.10.2-1_amd64.deb`<!-- /facts -->, <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs_{version}-1_arm64.deb`' -->`sacdfs_0.10.2-1_arm64.deb`<!-- /facts --> |

The `.deb` files are for Debian 12 and 13 and Ubuntu 22.04 and 24.04; they need `fuse3` and glibc 2.17 or later, which all four
have. The upsampled view (`--upsample`) is in the x86_64 package only. For `apt upgrade` to bring
new releases, use the [apt repository](#debian-and-ubuntu-apt-repository-updates-through-apt).

The packages are not signed with a package key. Check each download against its `.sha256`
file, and, on a computer with the GitHub CLI, against its attestation, which shows that
GitHub's release workflow built it.

The commands below are for x86_64; on aarch64 (`uname -m` prints `aarch64`) use the aarch64
(rpm) or arm64 (deb) file instead.

## Fedora and RHEL

1. **Download the package and its checksum, and check it:**

   <!-- docs-run: group=packages-rpm image=fedora45 setup="dnf -y -q install sudo tar iproute && echo assumeyes=True >> /etc/dnf/dnf.conf" -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-1.x86_64.rpm\ncurl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-1.x86_64.rpm.sha256\nsha256sum -c sacdfs-{version}-1.x86_64.rpm.sha256'
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.10.2/sacdfs-0.10.2-1.x86_64.rpm
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.10.2/sacdfs-0.10.2-1.x86_64.rpm.sha256
   sha256sum -c sacdfs-0.10.2-1.x86_64.rpm.sha256
   # /facts
   ```

   *You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-1.x86_64.rpm: OK`' -->`sacdfs-0.10.2-1.x86_64.rpm: OK`<!-- /facts -->. With the GitHub CLI,
   <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`gh attestation verify sacdfs-{version}-1.x86_64.rpm -R dsd-toolbox/sacdfs`' -->`gh attestation verify sacdfs-0.10.2-1.x86_64.rpm -R dsd-toolbox/sacdfs`<!-- /facts --> also checks where it
   was built.

2. **Install it:**

   <!-- docs-run: group=packages-rpm image=fedora45 expect="Complete!" -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='sudo dnf install ./sacdfs-{version}-1.x86_64.rpm'
   sudo dnf install ./sacdfs-0.10.2-1.x86_64.rpm
   # /facts
   ```

   *You should see* `Complete!`, with `fuse3` installed too if it wasn't there.

3. **Name your folders** in `/etc/sysconfig/sacdfs` (`sudoedit /etc/sysconfig/sacdfs`): the
   folder that holds your SACD images, and an empty folder to show the tracks in. For example:

   ```text
   SACDFS_IMAGES=/srv/sacd-images
   SACDFS_MOUNT=/srv/sacd
   ```

4. **Start sacdfs, and start it at each boot:**

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   sudo systemctl enable --now sacdfs
   ls /srv/sacd
   ```

   *You should see* one folder per disc. `sudo journalctl -u sacdfs` shows its log.

## Debian and Ubuntu

1. **Download the package and its checksum, and check it:**

   <!-- docs-run: group=packages-deb image=debian setup="apt-get update -qq && apt-get install -y -qq sudo curl ca-certificates && echo 'APT::Get::Assume-Yes \"true\";' > /etc/apt/apt.conf.d/90yes" -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs_{version}-1_amd64.deb\ncurl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs_{version}-1_amd64.deb.sha256\nsha256sum -c sacdfs_{version}-1_amd64.deb.sha256'
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.10.2/sacdfs_0.10.2-1_amd64.deb
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.10.2/sacdfs_0.10.2-1_amd64.deb.sha256
   sha256sum -c sacdfs_0.10.2-1_amd64.deb.sha256
   # /facts
   ```

   *You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs_{version}-1_amd64.deb: OK`' -->`sacdfs_0.10.2-1_amd64.deb: OK`<!-- /facts -->. With the GitHub CLI,
   <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`gh attestation verify sacdfs_{version}-1_amd64.deb -R dsd-toolbox/sacdfs`' -->`gh attestation verify sacdfs_0.10.2-1_amd64.deb -R dsd-toolbox/sacdfs`<!-- /facts --> also checks where it was
   built.

2. **Install it:**

   <!-- docs-run: group=packages-deb image=debian -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='sudo apt install ./sacdfs_{version}-1_amd64.deb'
   sudo apt install ./sacdfs_0.10.2-1_amd64.deb
   # /facts
   ```

3. **Name your folders** in `/etc/default/sacdfs` (`sudoedit /etc/default/sacdfs`), as in
   step 3 for Fedora above.

4. **Start sacdfs, and start it at each boot:**

   <!-- docs-run: skip="needs /dev/fuse, a mount or systemd, which the docs-run container does not have" -->
   ```sh
   sudo systemctl enable --now sacdfs
   ls /srv/sacd
   ```

## Update

Download the newer release's package and install it the same way (`sudo dnf install ./FILE` or `sudo apt install ./FILE`, with the new file name). Your settings file is kept, and a running sacdfs restarts on the new program. To have `dnf upgrade` or `apt upgrade` do it, use one of the repositories below.

## Remove

- **Fedora and RHEL:** `sudo dnf remove sacdfs`. A settings file you changed is kept as `/etc/sysconfig/sacdfs.rpmsave`.
- **Debian and Ubuntu:** `sudo apt remove sacdfs` keeps `/etc/default/sacdfs`; `sudo apt purge sacdfs` removes it too.

Removing the package stops and disables the service. The seek index cache in `/var/cache/sacdfs` goes with `dnf remove` and `apt purge`.

## If something goes wrong

- **You see:** `ls /srv/sacd` shows nothing after step 4. **Do this:** the two folders in the settings file are wrong or the images folder is empty. Read `sudo journalctl -u sacdfs`, fix the settings file, and `sudo systemctl restart sacdfs`.
- **You see:** a warning from the package that `/usr/local/bin/sacdfs` or `/etc/systemd/system/sacdfs.service` exists. **Do this:** an installer setup is next to the package. The unit in `/etc/systemd/system` takes precedence over the package's: remove it and run `sudo systemctl daemon-reload`.
- **You see:** `sha256sum: WARNING: ... did NOT match`. **Do this:** delete both files and download them again.

## Updates through dnf or apt

The repositories below are for `dnf upgrade` and `apt upgrade`. Without them, use [Update](#update) above.

### Fedora and RHEL: COPR (updates through dnf)

The same packages, built from the release's source by Fedora's COPR service, come from a dnf
repository, so `dnf upgrade` brings each new release. The repository's packages are signed by
COPR, and dnf checks the signature.

The COPR repository currently has 0.7.2, not the latest release, so `dnf` installs 0.7.2 from it.
For the latest release, install the `.rpm` from the release page ([Fedora and RHEL](#fedora-and-rhel)).

Fedora 44 and 45:

<!-- docs-run: group=packages-copr image=fedora45 setup="dnf -y -q install sudo tar iproute && echo assumeyes=True >> /etc/dnf/dnf.conf" -->
```sh
sudo dnf copr enable aclater/sacdfs
sudo dnf install sacdfs
```

RHEL 9 (on RHEL 10, put `10` for each `9`):

<!-- docs-run: group=packages-rhel image=ubi9 setup="dnf -y -q install sudo && echo assumeyes=True >> /etc/dnf/dnf.conf" expect="Complete!" -->
```sh
sudo curl -fsSL -o /etc/yum.repos.d/aclater-sacdfs.repo https://copr.fedorainfracloud.org/coprs/aclater/sacdfs/repo/rhel-9/aclater-sacdfs-rhel-9.repo
sudo dnf install sacdfs
```

*You should see* `Complete!`; `sacdfs --version` then prints <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs {version}`' -->`sacdfs 0.10.0`<!-- /facts -->. On RHEL,
`sudo dnf copr enable aclater/sacdfs` alone looks for an EPEL build, which this project
doesn't have; with `dnf-plugins-core` installed, `sudo dnf copr enable aclater/sacdfs
rhel-9-x86_64` works too. Then go on with step 3 above (settings, then start).

A COPR build sorts newer than the release's `.rpm` of the same version (`0.7.2-1.el9` after
`0.7.2-1`), so once the repository is enabled, `dnf upgrade` replaces a downloaded package with
it. The files are laid out the same; the program is built from the release's source by COPR
instead of being the release archive's.

### Debian and Ubuntu: apt repository (updates through apt)

**Not published yet.** No release has made this repository so far (0.10.2 was to be the first; its
signing key was not ready, so the release job published nothing). Until a release note says it
is there, the addresses below answer "not found": install the `.deb` from the section above.
What follows describes how it will work.

The same `.deb` packages come from a signed apt repository on GitHub Pages, so `apt upgrade`
brings each new release. It has one suite, `stable`, for Debian 12 and 13 and Ubuntu 22.04 and
24.04 (amd64 and arm64): the package is the same on all of them. Older versions stay in the
repository. The packages are signed through the repository: apt checks the signature of the
repository's `Release` file, made with a key used only for this repository.

1. **Fetch the repository's key:**

   <!-- docs-run: skip="the repository is published with the first release that has it" -->
   ```sh
   sudo install -d -m 0755 /etc/apt/keyrings
   sudo curl -fsSL -o /etc/apt/keyrings/sacdfs-archive-keyring.asc https://dsd-toolbox.github.io/sacdfs/sacdfs-archive-keyring.asc
   ```

2. **Add the repository** (the file names the key it is signed with):

   <!-- docs-run: skip="the repository is published with the first release that has it" -->
   ```sh
   sudo curl -fsSL -o /etc/apt/sources.list.d/sacdfs.sources https://dsd-toolbox.github.io/sacdfs/sacdfs.sources
   ```

3. **Install it:**

   <!-- docs-run: skip="the repository is published with the first release that has it" -->
   ```sh
   sudo apt update
   sudo apt install sacdfs
   ```

Then name your folders and start sacdfs as in steps 3 and 4 above. `sudo apt upgrade` updates it
later. Do not use `apt-key` or `trusted=yes`: the `Signed-By` line in the sources file limits
the key to this repository.

**The key** is published at the address in step 1, and used for this repository only. To check
a key file, `gpg --show-keys /etc/apt/keyrings/sacdfs-archive-keyring.asc` prints its
fingerprint, which must be this one (the release job refuses to sign with any other key):

```text
(not set yet: the fingerprint is stated here when the key is made, before the first release that publishes the repository)
```

**Rotation and loss.** The key is replaced before it expires (every three years), or at once if
it is lost or exposed: a new key signs the repository, the new public key replaces the file at
the address in step 1, and a release note says so. Until you fetch the new file, `apt update`
reports a signature it cannot verify and installs nothing: that is the safe failure. To
recover, run step 1 again, and `sudo apt update`. If the old key was exposed, check the new
fingerprint against the one above on GitHub before you trust the new file. Installed packages keep
working throughout.

**Not yet run against the published repository:** the CI test (release workflow, job "apt
repository test") builds the repository with a throwaway key and, in a clean container of each of
the four releases and both architectures, does steps 1 to 3 against a local copy, runs the smoke
test (mount a test image, read files, unmount), checks that apt refuses the repository without
its key, and that `apt upgrade` takes a higher version from a scratch copy. The published
repository is first made by the release job on a final version's tag.

## Details

- **Files:** `/usr/bin/sacdfs`, `/usr/bin/sacdfs-ctl`, `/usr/lib/systemd/system/sacdfs.service`,
  the settings (`/etc/sysconfig/sacdfs` on Fedora and RHEL, `/etc/default/sacdfs` on Debian and
  Ubuntu; the unit and `sacdfs-ctl` both read it), and the README, changelog and licence. The
  service keeps its seek index cache in `/var/cache/sacdfs`, which removal (`dnf remove`,
  `apt purge`) deletes. In the release's `.rpm` and `.deb` files the program is the release
  archive's, byte for byte.
- **The service** is not enabled or started when the package is installed. Removing the
  package stops and disables it. Options for sacdfs go in `SACDFS_OPTIONS` in the settings file
  ([options](../options.md)).
- **Next to an install.sh setup:** the installer's systemd route uses `/usr/local/bin/sacdfs`,
  `/etc/systemd/system/sacdfs.service` and `/etc/default/sacdfs`. The package warns when it
  finds them. `/etc/systemd/system/sacdfs.service` takes precedence over the package's unit:
  remove it and run `sudo systemctl daemon-reload` to use the package's.
  The installer's `--uninstall` of that route also deletes `/etc/default/sacdfs` (from reading
  install.sh; not run with the package), which on Debian and Ubuntu is the package's settings
  file: uninstall an installer setup before installing the package, not after.

## See also

- [Linux without a container](binary.md)
- [User guide](../user-guide.md)
- [Options](../options.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
