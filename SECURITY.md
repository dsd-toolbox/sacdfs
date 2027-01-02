# Security policy

## Supported versions

Security fixes go into the latest [release](https://github.com/dsd-toolbox/sacdfs/releases)
and into `main`. Older releases get no fixes: upgrade to the latest one.

## Reporting a vulnerability

Do not open a public issue, pull request or discussion for a vulnerability. Report it
privately:

**<https://github.com/dsd-toolbox/sacdfs/security/advisories/new>**

This is the "Report a vulnerability" button on the repository's
[Security tab](https://github.com/dsd-toolbox/sacdfs/security). Only the maintainers see the
report. If you cannot use it, open an issue that says only that you have a security report
and need a private way to send it.

Please include:

- the version (`sacdfs --version`), your system, and how sacdfs was installed;
- the command line or the settings;
- the input that causes the problem, if there is one. Do not send copyrighted disc contents:
  a synthetic image, or the few sectors involved, is enough;
- what happens, and why, if you know.

If you are not sure that a problem is a security problem, report it privately anyway. Reports
found with a fuzzer, a scanner or an AI tool are welcome when they come with a way to
reproduce the problem. Mark a problem that is already public or being exploited as such.

## What to expect

These are targets, not guarantees:

- an acknowledgement within 7 days;
- an assessment (confirmed or not, and how severe) within 14 days;
- a fix for a confirmed problem within 90 days, released as a new version.

You are told when the report is confirmed or declined, and when the fix is out.
Please keep the details private until the fixed release is out, or until 90 days after your
report, whichever comes first. The report is then published as a GitHub security advisory
that names the affected and the fixed versions, and credits you unless you prefer otherwise.

## Scope

sacdfs treats every disc image and everything in it as written by an attacker. In scope:

- a crash, a hang, or unbounded use of memory or CPU caused by an image;
- reading data outside the image files, or showing one image's data as another's;
- anything that lets a user of the mount write to it or to the images;
- text from an image or from a tag lookup that reaches a shell or controls a terminal;
- an answer to a tag lookup, from the service or from anyone on the network path, that does
  more than set tags;
- the installer, the container image and the service files: more privileges than the
  documentation describes, or running code that did not come from the release;
- a way round the checks on a release's files.

Reading images and decoding DST happen in
[scarletbook](https://github.com/dsd-toolbox/scarletbook-rs). A problem there belongs to
that project, but a report here is welcome too.

Out of scope: `--allow-other` lets every local user read the mount, by design. A user who
can write to the images folder controls what the mount shows.

## Privileges

On Linux, sacdfs started as root gives up `CAP_SYS_ADMIN` and every other capability except
`CAP_DAC_OVERRIDE` (or `CAP_DAC_READ_SEARCH`, only where `CAP_DAC_OVERRIDE` is not held), once
the mount exists and its unmount helper is armed, and sets `no_new_privs`. It keeps
`CAP_SYS_ADMIN` where the unmount helper is not running (for example Linux before 4.11, or
when the helper could not start or arm), with `SACDFS_KEEP_SYS_ADMIN=1`, and on ARM 64-bit:
the helper has not been run as root on ARM hardware yet. The log says `keeping CAP_SYS_ADMIN`
with the reason. On x86_64, 32-bit x86 and aarch64 it also puts, once the mount exists, a
seccomp deny-list on all its threads ([what it denies](docs/deployment.md#privileges)). The
container's capabilities are in [the container page](docs/deployment.md#capabilities).

## Checking a release

Every release file has a SHA-256 checksum file and a signed build provenance attestation.
The installer checks the checksum of what it downloads. To check a file yourself, see
[the Linux install page](docs/install/packages.md#binaries).
