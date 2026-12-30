[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › macOS: mount sacdfs on a Mac

# macOS: mount sacdfs on a Mac

This shows your SACD images as a folder of DSF and WAV files on a Mac. There is nothing
else to install and no security setting to change: sacdfs uses the NFS client that macOS
already has, so it needs no macFUSE, no kernel extension and no restart. It takes about
5 minutes.

**Tested:** 0.10.2, on macOS 27.2 on Apple Silicon in a virtual machine: steps 1 to 6, the signature and notarisation checks, and a restart during a read. On 0.12.1, same system, 2026-12-24: macOS's own audio tools (`afinfo`, `afplay`) read all 455 WAV test files over the mount with the right channel count and sample rate; three were played. The Music app was not tested.

## What you need

- A Mac with macOS 11 or later, Apple Silicon or Intel, and the Terminal app.
- A folder with your SACD images (`.iso` files), on the Mac or on a share the Mac has
  mounted. This page uses `~/Music/SACD images`; type your own.

## Steps

1. **Download the archive and its checksum** in Terminal. The macOS files of a new version can come
   some hours after the release itself; if the download says 404, use the previous version until then.
   On Apple Silicon (M1 and later):

   <!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
   ```sh
   mkdir -p ~/sacdfs
   cd ~/sacdfs
   # facts:release repo=dsd-toolbox/sacdfs fmt='curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-aarch64-macos.tar.gz\ncurl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-aarch64-macos.tar.gz.sha256'
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.4/sacdfs-0.12.4-aarch64-macos.tar.gz
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.4/sacdfs-0.12.4-aarch64-macos.tar.gz.sha256
   # /facts
   ```

   On an Intel Mac:

   <!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
   ```sh
   mkdir -p ~/sacdfs
   cd ~/sacdfs
   # facts:release repo=dsd-toolbox/sacdfs fmt='curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-macos.tar.gz\ncurl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-macos.tar.gz.sha256'
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.4/sacdfs-0.12.4-x86_64-macos.tar.gz
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.4/sacdfs-0.12.4-x86_64-macos.tar.gz.sha256
   # /facts
   ```

   The next steps show the Apple Silicon names. On Intel, write `x86_64` for `aarch64`.

2. **Check the download:**

   <!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='shasum -a 256 -c sacdfs-{version}-aarch64-macos.tar.gz.sha256'
   shasum -a 256 -c sacdfs-0.12.4-aarch64-macos.tar.gz.sha256
   # /facts
   ```

   *You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-aarch64-macos.tar.gz: OK`' -->`sacdfs-0.12.4-aarch64-macos.tar.gz: OK`<!-- /facts -->. On a computer with the GitHub CLI,
   <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`gh attestation verify sacdfs-{version}-aarch64-macos.tar.gz -R dsd-toolbox/sacdfs`' -->`gh attestation verify sacdfs-0.12.4-aarch64-macos.tar.gz -R dsd-toolbox/sacdfs`<!-- /facts --> also checks that
   GitHub's release workflow built it.

3. **Unpack it:**

   <!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='tar -xzf sacdfs-{version}-aarch64-macos.tar.gz\n~/sacdfs/sacdfs-{version}-aarch64-macos/sacdfs-nfs --version'
   tar -xzf sacdfs-0.12.4-aarch64-macos.tar.gz
   ~/sacdfs/sacdfs-0.12.4-aarch64-macos/sacdfs-nfs --version
   # /facts
   ```

   *You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-nfs {version}`' -->`sacdfs-nfs 0.12.4`<!-- /facts -->. The folder holds `sacdfs-nfs`, which mounts,
   and `sacdfs`, for `sacdfs verify` and `sacdfs tags`.

4. **Make an empty folder and mount your images on it.**

   <!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
   ```sh
   mkdir -p ~/SACD
   # facts:release repo=dsd-toolbox/sacdfs fmt='~/sacdfs/sacdfs-{version}-aarch64-macos/sacdfs-nfs ~/Music/"SACD images" ~/SACD'
   ~/sacdfs/sacdfs-0.12.4-aarch64-macos/sacdfs-nfs ~/Music/"SACD images" ~/SACD
   # /facts
   ```

   *You should see* log lines, one of them ending `mounted on /Users/you/SACD`. sacdfs
   keeps running in this Terminal window.

5. **Open the folder.** In the Finder, choose Go, Home, then SACD. *You should see* one
   folder per disc, each with a `Stereo` folder and, on multichannel discs, a
   `Multichannel` folder. Point your player at this folder.

6. **Stop it** with Control-C in its window. sacdfs unmounts the folder, then stops.

## Downloaded with a browser

The programs are signed and notarised by Apple, so macOS starts them after a browser
download too. The first start checks with Apple online. If macOS refuses to start the
program, check the archive and remove the download mark before you unpack it:

<!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
```sh
cd ~/Downloads
# facts:release repo=dsd-toolbox/sacdfs fmt='shasum -a 256 -c sacdfs-{version}-aarch64-macos.tar.gz.sha256\nxattr -d com.apple.quarantine sacdfs-{version}-aarch64-macos.tar.gz'
shasum -a 256 -c sacdfs-0.12.4-aarch64-macos.tar.gz.sha256
xattr -d com.apple.quarantine sacdfs-0.12.4-aarch64-macos.tar.gz
# /facts
mkdir -p ~/sacdfs
# facts:release repo=dsd-toolbox/sacdfs fmt='tar -xzf sacdfs-{version}-aarch64-macos.tar.gz -C ~/sacdfs\n~/sacdfs/sacdfs-{version}-aarch64-macos/sacdfs-nfs --version'
tar -xzf sacdfs-0.12.4-aarch64-macos.tar.gz -C ~/sacdfs
~/sacdfs/sacdfs-0.12.4-aarch64-macos/sacdfs-nfs --version
# /facts
```

Then go on with step 4. If you started the program before you removed the mark, delete the
unpacked folder and unpack again.

## Start it at each login

Instead of step 4, write a launch agent with the same command and `--launch-agent`. Do
this in a Terminal window on the Mac's own screen, not over SSH:

<!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
```sh
# facts:release repo=dsd-toolbox/sacdfs fmt='~/sacdfs/sacdfs-{version}-aarch64-macos/sacdfs-nfs --launch-agent ~/Music/"SACD images" ~/SACD'
~/sacdfs/sacdfs-0.12.4-aarch64-macos/sacdfs-nfs --launch-agent ~/Music/"SACD images" ~/SACD
# /facts
launchctl load -w ~/Library/LaunchAgents/io.github.aclater.sacdfs-nfs.plist
```

*You should see* a line starting `wrote`, and `~/SACD` fills within a few seconds. sacdfs
now starts at each login. Its log is `~/Library/Logs/sacdfs-nfs.log`. To stop it and keep
it from starting:

<!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
```sh
launchctl unload -w ~/Library/LaunchAgents/io.github.aclater.sacdfs-nfs.plist
```

## Options

`sacdfs-nfs` takes the same options as `sacdfs` on Linux, for example `--format dsf`,
`--flatten`, `--tags` and `--upsample` ([options](../options.md)). These are its own:

- `--port PORT`: the port it serves on. The default is 20000 plus the last four digits of
  your user ID.
- `-o LIST`: more mount options. `-o nobrowse` keeps the mount out of the Finder's sidebar.
- `--allow-other`: answer every user of the Mac, not only you.
- `--listen ADDR`: listen on another address than 127.0.0.1. This serves the files to
  everyone who can reach that address.

## Other users of the Mac

Each user runs their own `sacdfs-nfs`, on their own port. sacdfs refuses requests from
other users, which guards against mistakes. It does not keep the files secret: a program
that speaks NFS itself can claim to be you, so **any user of the Mac can read the files**.

## Update

Stop sacdfs, do steps 1 to 3 with the new release, and start it again with step 4. If you
use the launch agent, write it again: it names the program by its path.

## Remove

Stop sacdfs. If you use the launch agent, unload it as shown above and delete the `.plist`
file. Then delete `~/sacdfs`, the empty `~/SACD` folder and
`~/Library/Logs/sacdfs-nfs.log`. Your images stay.

## If something goes wrong

- **You see:** `cannot listen on 127.0.0.1:20501: Address already in use`. **Do this:**
  another `sacdfs-nfs` of yours runs (`pgrep -l sacdfs-nfs`), or another program has the
  port. Stop it, or add `--port 20600`.
- **You see:** programs that read the folder wait. **Do this:** sacdfs stopped while the
  folder was mounted. Start it again with the same command within a minute and they go on.
  After about a minute, reads fail with `Device not configured` and macOS unmounts the
  folder.
- **You see:** an empty folder. **Do this:** sacdfs is not running. Look at its window or
  its log.
- **You see:** `Bootstrap failed: 125` from `launchctl load`. **Do this:** run it in a
  Terminal window on the Mac's own screen, not over SSH.
- **Anything else:** [troubleshooting](../troubleshooting.md).

## Details

- **How it works:** `sacdfs-nfs` serves NFS version 3 on 127.0.0.1 only, and mounts it as
  you. The mount is read-only.
- **Images that change:** a new image, a replaced one and one overwritten in place all show
  by themselves, without a restart.
- **Spotlight** does not index the mount.
- **Signing:** `sacdfs-nfs` and `sacdfs` are signed with a Developer ID certificate and
  notarised by Apple, and the release workflow stops if they are not.
  `codesign --verify --check-notarization -R="notarized" --verbose=2 sacdfs-nfs` checks it.
- **Every release** is mounted and read on Apple Silicon and on Intel by the release
  workflow before the Mac archives are published.

## Alternative: build from source

Install Apple's command line tools (`xcode-select --install`) and
[Rust](https://rustup.rs), then:

<!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
```sh
export AWS_LC_SYS_USE_SYSTEM=0 AWS_LC_SYS_NO_JITTER_ENTROPY=1
cargo install --locked --features nfs --git https://github.com/dsd-toolbox/sacdfs sacdfs
~/.cargo/bin/sacdfs-nfs --version
```

Use `~/.cargo/bin/sacdfs-nfs` where this page names the program in `~/sacdfs`.

## See also

- [Options](../options.md)
- [User guide](../user-guide.md)
- [Players](../clients.md)
- [Windows](windows.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
