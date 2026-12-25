[sacdfs](../README.md) › [Documentation](README.md) › Beta testing sacdfs on a NAS

# Beta testing sacdfs on a NAS

**We want to hear from NAS owners, at any skill level.** Most people who keep Super Audio CD
images keep them on a NAS: Synology, QNAP, UGREEN, Unraid, TrueNAS, ASUSTOR, TerraMaster, OpenMediaVault
or a home-built box. So far sacdfs has been checked on most of those systems only in virtual machines
(the only real NAS is an ASUSTOR AS-302T), and a report from your NAS tells us what a VM cannot.

## What to do

1. **Pick your NAS in the [install guides](install/README.md)** and follow its guide. Each guide
   says at its top what it was tested on. A guide that was tested only in a VM, or not at all, is
   where we most need you.
2. **Try it with your player or server**, if you have one: Roon, Plex, Jellyfin, Navidrome, Lyrion, MPD
   or just a file manager. See whether the discs show up, play, and have titles and art.
3. **Tell us how it went** with the
   [NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml).
   You need a free GitHub account. Only a few fields are required.

**A failure is as useful to us as a success.** "I got stuck at step 3 and saw this message" lets
us fix a guide or a bug before others meet it. You don't need to understand the cause. If you
can't finish, tell us where you stopped.

If the installer says your system isn't supported (an older or 32-bit processor, an old system),
tell us with the [unsupported system form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=unsupported-system.yml).
Requests there show which systems are worth a new build.

## Before a new version

- **What is coming** is in the [changelog](../CHANGELOG.md), under "Unreleased".
- **When you have to prepare for something,** we open an [issue](https://github.com/dsd-toolbox/sacdfs/issues) named
  "Preparing for" and the version, before the release. It says what changes, what to do and what to test. No such issue
  means: nothing to prepare that we know of.
- **To be told,** open the [project page](https://github.com/dsd-toolbox/sacdfs), choose "Watch", then "Custom", and tick
  "Issues" and "Releases". GitHub then sends you a mail. It needs a free account.
- **To try the version before it is out:** a release candidate is not on the release page. Its programs, packages and
  image are built and tested by a run of the [release workflow](https://github.com/dsd-toolbox/sacdfs/actions/workflows/release.yml)
  and can be downloaded there under "Artifacts", with a GitHub account, for a week (the images for three days, some files longer). There are no macOS
  programs there: on a Mac, build the commit from source. The issue links the run; take the files only from that run, because the same list also shows runs of changes that nobody has checked yet. Or build the commit from [source](development.md).
- **Answer in that issue,** "works" or what went wrong. A fault you find there is fixed before others meet it.

## sacdfs does not touch your ISOs

sacdfs only reads your disc images. It shows them as folders of DSF and WAV files, made on the fly,
and the result is read-only. Nothing is written back to the ISO files, and the guides mount your
images folder read-only (`:ro`) as well, so even a bug in sacdfs could not change them. The only things it
keeps are its own cache (a Docker volume or a folder, which you can delete) and, if you switch them on, tags
files in a folder you choose.

## Collecting the details we need

The commands below only read information. They don't change anything and don't print passwords,
serial numbers or your NAS's name. (We leave out `uname -a` on purpose, because it prints the
host name.) Look at the output before you paste it, and remove anything you'd rather keep private.

You run them in a terminal on the NAS, usually over SSH. Most NAS systems have SSH switched off until
you turn it on in their settings; your vendor's help explains how. If you'd rather not use a terminal,
fill in what you know on the form and skip the rest.

### The installer's report

The installer prints the system details for you. Run this, as a normal user, on the NAS, and paste
its block into the form (with your result, whether it worked or not):

<!-- docs-run: setup="dnf -y -q install sudo tar iproute wget less && echo assumeyes=True >> /etc/dnf/dnf.conf && mkdir -p /volume1/music /etc/systemd/system" -->
```sh
curl -fsSL https://github.com/dsd-toolbox/sacdfs/releases/latest/download/install.sh | sh -s -- --report
```

It changes nothing and sends nothing. The block covers the processor, memory, OS and NAS version,
kernel, C library, FUSE, systemd and the container engine, with no host name, address, serial
number, user name or folder. If the installer stopped because your system isn't supported, it
already printed this block, with a link to the
[unsupported system form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=unsupported-system.yml).
The block replaces sections 1 and 2 below; the log (section 3) is still useful.

### 1. System details (all platforms)

This block works on any Linux-based NAS. It prints the CPU, RAM, kernel, whether `/dev/fuse` exists,
which `fusermount` helper is installed, the container runtime, and the sacdfs version if the binary
is on your path. Paste it into the terminal as it is:

<!-- docs-run: skip="ends by listing /dev/fuse, which the docs-run container does not have" -->
```sh
echo "== Kernel"; uname -srm
echo "== CPU and RAM"
grep -m1 'model name' /proc/cpuinfo
grep MemTotal /proc/meminfo
echo "== FUSE"
ls -l /dev/fuse 2>&1
grep -w fuse /proc/filesystems || echo "fuse not listed in /proc/filesystems"
command -v fusermount3 fusermount || echo "no fusermount found"
echo "== Container runtime"
docker --version 2>/dev/null || echo "docker: not installed"
podman --version 2>/dev/null || echo "podman: not installed"
echo "== sacdfs"
sacdfs --version 2>/dev/null || echo "sacdfs: not on the PATH (fine for the container route)"
```

What the lines tell us: no `/dev/fuse` and no `fuse` line usually means the FUSE kernel module isn't
loaded, which is the first thing to fix on some NAS systems (the [Synology guide](install/synology.md)
shows how). On ARM NAS systems `model name` may not exist; `uname -srm` still tells us the
architecture.

### 2. The NAS operating system and version (pick your platform)

| Your NAS | Command |
|---|---|
| Synology DSM | `grep -E '^(productversion\|buildnumber)' /etc.defaults/VERSION` |
| ASUSTOR ADM | `grep -E '^(Model\|Version) ' /etc/nas.conf` |
| TerraMaster TOS | `cat /etc/tos/config/version` |
| QNAP QTS / QuTS hero | `getcfg System Version -f /etc/config/uLinux.conf` |
| UGREEN UGOS Pro | `head -4 /etc/os-release` |
| Unraid | `cat /etc/unraid-version` |
| TrueNAS SCALE, OpenMediaVault | `head -4 /etc/os-release` (a plain Debian file; also visible in the web interface under System) |

In the `grep` commands the backslash before the `|` is only for the table; type a plain `|`.
Don't paste `/etc/nas.conf` as a whole: it holds your NAS's name and serial number.

Both Synology and ASUSTOR will also tell you the model in the web interface, which is the easiest
way to fill in "NAS make and model".

### 3. The sacdfs log

Pick the line that matches how you installed sacdfs, and paste the last part of its output into the
form's log box. If nothing happened at all, say so; an empty log is also a result.

| How you run sacdfs | Command |
|---|---|
| Podman | `podman logs --tail 200 sacdfs 2>&1` |
| Docker, Docker Compose, Container Manager, Container Station | `docker logs --tail 200 sacdfs 2>&1` (with Compose: `docker compose logs --tail 200`) |
| The plain binary, started with `--log-file /path/sacdfs.log` | `tail -n 200 /path/sacdfs.log` |
| The plain binary, started without `--log-file` | Stop it, then start it again with `-v --log-file /path/sacdfs.log` ([options](options.md)) |
| A NAS web interface (container or app logs page) | Open the container or app, find "Log" or "Logs", copy the end |

If you use the second binary row, try the thing that failed again, then copy the log. A mount that
works logs a line starting `mounted`.

Disc folder names and file names appear in the log. Read it first and replace what you don't want public.
The log never contains the audio.

## Removing sacdfs afterwards

Removing it leaves your ISOs, and anything else in your music folder, exactly as they were.

**Container route** (the same commands work for `docker`):

<!-- docs-run: skip="starts or builds containers, which needs a container engine inside the docs-run container" -->
```sh
podman stop sacdfs
podman rm sacdfs
podman volume rm sacdfs-cache     # sacdfs's own cache; only if you used a volume of that name
```

If you used Compose, run `docker compose down` in the folder of your compose file instead of the first
two lines. If you also want the image gone: `podman rmi ghcr.io/dsd-toolbox/sacdfs:TAG`, with the tag you
pulled. Remove any share or mount you added on your other computers, or they will point at
nothing. In a NAS web interface, stop and delete the container or app there instead; its
volume or data folder is deleted separately.

**Binary route:**

1. Stop whatever starts it: delete the entry you added in the NAS's task scheduler or startup scripts,
   the `/etc/fstab` line, or the systemd service (`systemctl disable --now sacdfs`, then delete the
   unit file).
2. Unmount it: `fusermount3 -u /path/to/mountpoint`, `fusermount -u /path/to/mountpoint`, or as
   root `umount /path/to/mountpoint`.
3. Delete the `sacdfs` file, its log, and the empty mountpoint folder. Any NFS or SMB share you made of
   the mount should be removed from the NAS's sharing settings.

Check with `ls /path/to/mountpoint`, which should now be empty, and with
`mount | grep sacdfs`, which should print nothing.

## How far this page was checked

The installer's report block ran in BusyBox and Fedora 44 containers and on QNAP QuTScloud 5.2.9
and TerraMaster TOS 7.0. The version commands ran on Synology DSM 7.4.1, ASUSTOR ADM 5.1.4 and
TerraMaster TOS 7.0. The log commands ran with Podman 6.1.3 and the 0.4.1 image, and with the
0.4.1-rc.3 binary on TerraMaster TOS 7.0 and ASUSTOR ADM 5.1. The removal steps ran with Podman
6.1.3, and the unmount on TerraMaster and ASUSTOR. Every NAS system here was a VM, not the
vendor's hardware. Everything else on this page is written from the vendors' documentation and
was not run. If a command is wrong on your NAS, say so in your report.

## Questions

Ask in the report, or in [an issue](https://github.com/dsd-toolbox/sacdfs/issues). Reports so far are listed
under the [nas-test-report label](https://github.com/dsd-toolbox/sacdfs/issues?q=label%3Anas-test-report). Other ways to help are
in [CONTRIBUTING.md](../CONTRIBUTING.md).

## See also

- [Install guide](install/README.md)
- [Clients](clients.md)
- [User guide: troubleshooting](user-guide.md#troubleshooting)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
