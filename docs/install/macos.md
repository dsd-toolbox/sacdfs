[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › macOS: mount sacdfs on a Mac

# macOS: mount sacdfs on a Mac

This shows your SACD images as a folder of DSF and WAV files on a Mac. The Mac's own NFS client mounts the folder, so there is nothing else to install and no security setting to change: no macFUSE, no FUSE-T, no kernel extension, no restart.

**Tested:** 0.10.2, on macOS 27.2 on Apple Silicon, in a virtual machine over SSH: steps 1 to 6 with every file read to the end and writes refused (the stop with an interrupt signal in place of Control-C), the signature and notarisation checks, the port-in-use message, and a restart during a read. Not tested: the launch agent, a browser download, the Finder, players, sleep and wake, the Intel archive (beyond the release's own automated test on macOS 15), `gh attestation verify`, the options below, a second user, the upsampled view by hand. Building from source was last run on 0.10.1-rc36. [Record](../notes/install-tests.md#macos).

## What you need

- A Mac with macOS 11 or later, Apple Silicon or Intel, and the Terminal app.
- A folder with your SACD images (`.iso` files) on the Mac, or on a share the Mac has mounted.
  The examples use `~/Music/SACD images`.

## Steps

1. **Download the archive and its checksum** in Terminal. The macOS files of a new version can come
   some hours after the release itself; if the download says 404, use the previous version until then.
   On Apple Silicon (M1 and later):

   <!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
   ```sh
   mkdir -p ~/sacdfs
   cd ~/sacdfs
   # facts:release repo=dsd-toolbox/sacdfs fmt='curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-aarch64-macos.tar.gz\ncurl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-aarch64-macos.tar.gz.sha256'
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.3/sacdfs-0.12.3-aarch64-macos.tar.gz
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.3/sacdfs-0.12.3-aarch64-macos.tar.gz.sha256
   # /facts
   ```

   On an Intel Mac, the same with `x86_64`:

   <!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
   ```sh
   mkdir -p ~/sacdfs
   cd ~/sacdfs
   # facts:release repo=dsd-toolbox/sacdfs fmt='curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-macos.tar.gz\ncurl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-macos.tar.gz.sha256'
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.3/sacdfs-0.12.3-x86_64-macos.tar.gz
   curl -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.12.3/sacdfs-0.12.3-x86_64-macos.tar.gz.sha256
   # /facts
   ```

   The rest of this guide shows the Apple Silicon names; on Intel, put `x86_64` for `aarch64`.

2. **Check the download:**

   <!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='shasum -a 256 -c sacdfs-{version}-aarch64-macos.tar.gz.sha256'
   shasum -a 256 -c sacdfs-0.12.3-aarch64-macos.tar.gz.sha256
   # /facts
   ```

   *You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-{version}-aarch64-macos.tar.gz: OK`' -->`sacdfs-0.12.3-aarch64-macos.tar.gz: OK`<!-- /facts -->. On a computer with the GitHub CLI,
   <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`gh attestation verify sacdfs-{version}-aarch64-macos.tar.gz -R dsd-toolbox/sacdfs`' -->`gh attestation verify sacdfs-0.12.3-aarch64-macos.tar.gz -R dsd-toolbox/sacdfs`<!-- /facts --> also checks that
   GitHub's release workflow built it.

3. **Unpack it:**

   <!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
   ```sh
   # facts:release repo=dsd-toolbox/sacdfs fmt='tar -xzf sacdfs-{version}-aarch64-macos.tar.gz\n~/sacdfs/sacdfs-{version}-aarch64-macos/sacdfs-nfs --version'
   tar -xzf sacdfs-0.12.3-aarch64-macos.tar.gz
   ~/sacdfs/sacdfs-0.12.3-aarch64-macos/sacdfs-nfs --version
   # /facts
   ```

   *You should see* <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`sacdfs-nfs {version}`' -->`sacdfs-nfs 0.12.3`<!-- /facts -->. The folder holds `sacdfs-nfs` (the mount), `sacdfs`
   (`verify` and `tags`), and the licences.

4. **Make an empty folder to mount on, and start sacdfs.**

   <!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
   ```sh
   mkdir -p ~/SACD
   # facts:release repo=dsd-toolbox/sacdfs fmt='~/sacdfs/sacdfs-{version}-aarch64-macos/sacdfs-nfs ~/Music/"SACD images" ~/SACD'
   ~/sacdfs/sacdfs-0.12.3-aarch64-macos/sacdfs-nfs ~/Music/"SACD images" ~/SACD
   # /facts
   ```

   *You should see* log lines ending in `mounted on /Users/you/SACD` and `serving ... on 127.0.0.1:20501` (the
   port differs per user). It keeps running in this Terminal window.

5. **Open the folder.** In another Terminal window, `ls ~/SACD`, or in the Finder, Go > Home,
   then SACD. Each image is a folder with `Stereo` and `Multichannel` folders of DSF and WAV
   files. The files can't be changed.

6. **Stop it** with Control-C in its window. sacdfs unmounts the folder, then stops.

## Downloaded with a browser

A browser marks what it downloads as quarantined. The programs are signed and notarised, so macOS starts them anyway; the first start checks with Apple online. If macOS refuses to start the program all the same (it does for 0.7.2 and earlier, which are not signed), remove the mark. With both files in Downloads, check the archive and remove the mark **before you unpack it**:

<!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
```sh
cd ~/Downloads
# facts:release repo=dsd-toolbox/sacdfs fmt='shasum -a 256 -c sacdfs-{version}-aarch64-macos.tar.gz.sha256\nxattr -d com.apple.quarantine sacdfs-{version}-aarch64-macos.tar.gz'
shasum -a 256 -c sacdfs-0.12.3-aarch64-macos.tar.gz.sha256
xattr -d com.apple.quarantine sacdfs-0.12.3-aarch64-macos.tar.gz
# /facts
mkdir -p ~/sacdfs
# facts:release repo=dsd-toolbox/sacdfs fmt='tar -xzf sacdfs-{version}-aarch64-macos.tar.gz -C ~/sacdfs\n~/sacdfs/sacdfs-{version}-aarch64-macos/sacdfs-nfs --version'
tar -xzf sacdfs-0.12.3-aarch64-macos.tar.gz -C ~/sacdfs
~/sacdfs/sacdfs-0.12.3-aarch64-macos/sacdfs-nfs --version
# /facts
```

Then go on with step 4. If you started the program before removing the mark, macOS keeps refusing that copy: delete the folder and unpack again.

## Alternative: build from source

About 10 minutes and about 2 GB of disk for Apple's command line tools and Rust.

1. **Install Apple's command line tools** (the compiler's linker):

   <!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
   ```sh
   xcode-select --install
   ```

   A window asks to install them: click Install. If it says they are installed already, go
   on.

2. **Install Rust**, for your user only:

   <!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
   ```sh
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
   source ~/.cargo/env
   ```

   *You should see* `Rust is installed now. Great!`.

3. **Build and install sacdfs** with the Mac's mount (`--features nfs`):

   <!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
   ```sh
   export AWS_LC_SYS_USE_SYSTEM=0 AWS_LC_SYS_NO_JITTER_ENTROPY=1
   cargo install --locked --features nfs --git https://github.com/dsd-toolbox/sacdfs sacdfs
   ~/.cargo/bin/sacdfs-nfs --version
   ```

   *You should see* `Installed package sacdfs ...` (`executables sacdfs, sacdfs-nfs`), then
   `sacdfs-nfs` and its version. The programs are in `~/.cargo/bin`: use
   `~/.cargo/bin/sacdfs-nfs` where this guide says <!-- facts:release repo=dsd-toolbox/sacdfs fmt='`~/sacdfs/sacdfs-{version}-aarch64-macos/sacdfs-nfs`' -->`~/sacdfs/sacdfs-0.12.3-aarch64-macos/sacdfs-nfs`<!-- /facts -->.

## Start it at each login

Instead of step 4, write a launch agent with the same command and `--launch-agent`:

<!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
```sh
# facts:release repo=dsd-toolbox/sacdfs fmt='~/sacdfs/sacdfs-{version}-aarch64-macos/sacdfs-nfs --launch-agent ~/Music/"SACD images" ~/SACD'
~/sacdfs/sacdfs-0.12.3-aarch64-macos/sacdfs-nfs --launch-agent ~/Music/"SACD images" ~/SACD
# /facts
launchctl load -w ~/Library/LaunchAgents/io.github.aclater.sacdfs-nfs.plist
```

*You should see* `wrote /Users/you/Library/LaunchAgents/io.github.aclater.sacdfs-nfs.plist`,
then `~/SACD` fills within a few seconds. Run `launchctl load` in a Terminal window on the Mac's own screen: over SSH it fails with `Bootstrap failed: 125: Domain does not support specified action`. It now starts at each login, and again if it fails.
Its log is `~/Library/Logs/sacdfs-nfs.log`. The launch agent names the program by its path, so
keep that folder; after unpacking a newer release elsewhere, write the launch agent again. To
stop it and keep it from starting:

<!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
```sh
launchctl unload -w ~/Library/LaunchAgents/io.github.aclater.sacdfs-nfs.plist
```

## Options

`sacdfs-nfs` takes the same options as `sacdfs` on Linux ([options](../options.md)): for
example `--format dsf` for DSF files only, or `--pcm-rate 88200` for smaller WAV files. These
are its own:

- `--port PORT`: the port (default 20000 plus the last four digits of your user ID; 1007 for
  root).
- `-o LIST`: more mount options, such as `-o nobrowse`, which keeps the mount out of the
  Finder's sidebar.
- `--allow-other`: answer every user (see below). `--listen ADDR`: listen on another address
  than 127.0.0.1, which serves the files to whoever can reach it.

## Other users of the Mac

Each user runs their own `sacdfs-nfs` on their own port. Only you (and root) can read your
mount: sacdfs refuses requests made as another user. This guards against mistakes, not against
someone who wants the files: a program that speaks NFS itself can claim to be you. **Any
user of the Mac can read the files served**, as with `--allow-other` on Linux. If your
`sacdfs-nfs` stops while the folder is mounted, another user could start a server on your port
in the minute before macOS unmounts it, and show you other files there (they can't be run:
the mount is `noexec`).

## Update

Stop it (Control-C), do steps 1 to 3 with the new release, and start it again with the command of step 4. If you use the launch agent, write it again: it names the program by its path.

## Remove

Stop it (Control-C), or, for the launch agent, `launchctl unload -w ~/Library/LaunchAgents/io.github.aclater.sacdfs-nfs.plist` and delete that file. Then delete `~/sacdfs` (the programs), the empty `~/SACD` folder and, if you had the launch agent, `~/Library/Logs/sacdfs-nfs.log`. Your images stay.

## If something goes wrong

- **`sacdfs-nfs: cannot listen on 127.0.0.1:20501: Address already in use (os error 48) (another sacdfs-nfs, or another program, has it: choose another with --port)`:** another `sacdfs-nfs` of
  yours is running (`pgrep -l sacdfs-nfs`), or another program has the port. Stop it, or add
  `--port 20600`.
- **Programs reading the folder wait:** sacdfs stopped while the folder was mounted. Start it
  again with the same command within a minute: the mount picks it up, open files too. After
  about a minute without it, reads fail with `Device not configured` and macOS unmounts the
  folder itself.
- **The folder is empty:** sacdfs isn't running; see the step 4 window or the log.

## Details

- **How it works:** `sacdfs-nfs` serves NFS version 3 on 127.0.0.1 and runs `mount_nfs` as
  you. `sacdfs SOURCE MOUNTPOINT` does the same on a Mac. The mount is read-only, `nosuid`, `nodev` and `noexec`; names are found in both Unicode
  forms (`nfc`). See [design](../design.md#the-nfs-front-end).
- **`sacdfs verify` and `sacdfs tags`** work as on Linux. For example, to compare extracted files with your images, and to print a disc's tag key:

  <!-- docs-run: skip="macOS commands; the docs-run container is Linux" -->
  ```sh
  # facts:release repo=dsd-toolbox/sacdfs fmt='~/sacdfs/sacdfs-{version}-aarch64-macos/sacdfs verify ~/Music/"SACD images" ~/Music/DSF\n~/sacdfs/sacdfs-{version}-aarch64-macos/sacdfs tags key ~/Music/"SACD images"/disc.iso'
  ~/sacdfs/sacdfs-0.12.3-aarch64-macos/sacdfs verify ~/Music/"SACD images" ~/Music/DSF
  ~/sacdfs/sacdfs-0.12.3-aarch64-macos/sacdfs tags key ~/Music/"SACD images"/disc.iso
  # /facts
  ```

  `verify` takes the images, then the folders of extracted files; see [Before you delete extracts](../verify.md).
- **Spotlight** doesn't index the mount, as for NFS mounts in general.
- **Upsampled view (`--upsample`):** it is there on macOS, on Apple Silicon and Intel, with the options of [options](../options.md) (it is also on Linux x86-64 and aarch64, and on Windows x86-64). The automated check on GitHub's Macs (Apple Silicon and Intel) lists the view, reads one file whole and compares its SHA-256 with the engine's own conversion; it has not been tried by hand or with a player. The same check on the lab's Mac (macOS 27.2, Apple Silicon, a virtual machine, release build, the test corpus) measured: the server's highest resident size while it read, about 11.5 MiB (11824 KiB, sampled); the converter alone, about 7 MB (7290880 bytes); the first and second read each under one second (the script counts whole seconds). The corpus files are small, so these figures show no cost per hour of music; the Linux test plan's figures stay the reference. See the [user guide](../user-guide.md#listening-in-dsd128-dsd256-and-dsd512---upsample).
- **Upsample cache folder:** let sacdfs make it. A folder made by hand with `mkdir` (mode 0755)
  is refused; sacdfs creates its own with mode 0700, and the message says so.
- <a id="signing"></a>**Signing:** `sacdfs-nfs` and `sacdfs` in the release
  archives are signed with a Developer ID Application certificate (hardened runtime, secure
  timestamp) and notarised by Apple before they are packed; the release workflow stops rather
  than publish them unsigned. A bare program can't carry Apple's notarisation ticket (only an
  app, a disk image or an installer package can), so macOS checks it with Apple online the
  first time it starts; without a network connection then, a program from a browser download
  is refused. `codesign -dv --verbose=2 sacdfs-nfs` shows the signer
  (`Authority=Developer ID Application: ...`), and
  `codesign --verify --check-notarization -R="notarized" --verbose=2 sacdfs-nfs` checks the
  notarisation with Apple, as the release workflow does before packing.
  Built on your own Mac, the programs need no signature.

## See also

- [Options](../options.md)
- [Windows](windows.md)
- [Platforms](../../README.md#platforms)
- [Design](../design.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
