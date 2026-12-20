[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Windows: install sacdfs

# Windows: install sacdfs

This shows your SACD images as a drive letter of DSF and WAV files on a Windows PC, which any
player on that PC can open. About 10 minutes. To play the discs from a NAS instead, install
sacdfs on the NAS ([install guide](README.md)) and open its share from Windows.

**Tested:** 0.10.2, on Windows 11 (build 26300, x64) with WinFsp 2.2, over SSH, as a standard user and as an administrator: steps 2 to 6 with every file read to the end and writes refused, the launcher (register, start, stop, and a standard user starting and stopping its own mount), `sacdfs-all` as SYSTEM, the Windows service, a source ending in a backslash and a drive root, and Remove. Not tested: installing WinFsp with winget, Ctrl+C (step 7), the drive in Explorer, a drive mounted from an administrator window, the logon task firing at a real logon, a NAS share as the source. The logon task, the NAS section and Windows 10 were last checked on 0.6.5. [Record](../notes/install-tests.md#windows).

## The setup program

`sacdfs-<version>-x86_64-windows-setup.exe` installs WinFsp (its own signed installer, only when it is missing or older than 2.1) and sacdfs in one step, with one administrator prompt. It puts `sacdfs-win.exe` on the path and registers it with the WinFsp launcher. Uninstall it in Apps: that removes sacdfs and its registry keys and leaves WinFsp. It is not code-signed yet, so Windows warns before it runs. The steps below stay for anyone who prefers the zip.

To use it, download it and its checksum, check the download, and open it:

<!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
```powershell
cd $HOME\Downloads
# facts:release repo=dsd-toolbox/sacdfs fmt='curl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-windows-setup.exe\ncurl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-windows-setup.exe.sha256\n(Get-FileHash sacdfs-{version}-x86_64-windows-setup.exe).Hash -eq (Get-Content sacdfs-{version}-x86_64-windows-setup.exe.sha256).Split(" ")[0]'
curl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.11.2/sacdfs-0.11.2-x86_64-windows-setup.exe
curl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.11.2/sacdfs-0.11.2-x86_64-windows-setup.exe.sha256
(Get-FileHash sacdfs-0.11.2-x86_64-windows-setup.exe).Hash -eq (Get-Content sacdfs-0.11.2-x86_64-windows-setup.exe.sha256).Split(" ")[0]
# /facts
```

*You should see* `True`; if you see `False`, delete both files and download them again. Then open the `.exe`, accept the administrator prompt and follow the pages. Windows may warn that the publisher is unknown: the setup is not signed yet, which is why the checksum matters.

## What you need

- Windows 10 or 11, x64.
- [WinFsp](https://winfsp.dev) 2.1 or later: the file system driver sacdfs runs on. The steps
  install it.
- A folder with your SACD images (`.iso` files). The examples use `D:\Music\SACD`; change it to
  yours.

## Steps

Open **PowerShell** (Start menu, type `powershell`). Use a normal window, not "Run as
administrator": a drive mounted from an administrator window is hidden from Explorer.

1. **Install WinFsp.** Type:

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   winget install WinFsp.WinFsp
   ```

   The first time, winget asks you to accept the Microsoft Store source terms: type `Y`. Windows
   then asks to allow the installer to make changes. On an account that isn't an administrator,
   it asks for an administrator's name and password instead.

   Windows 10 and some Windows 11 installs have no winget (PowerShell then says it does not know `winget`). There, download the newest `winfsp-<version>.msi` from [WinFsp's releases](https://github.com/winfsp/winfsp/releases) and open it.

2. **Download sacdfs-win and its checksum.**

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   cd $HOME\Downloads
   # facts:release repo=dsd-toolbox/sacdfs fmt='curl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-windows.zip\ncurl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-windows.zip.sha256'
   curl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.11.2/sacdfs-0.11.2-x86_64-windows.zip
   curl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.11.2/sacdfs-0.11.2-x86_64-windows.zip.sha256
   # /facts
   ```

3. **Check the download.**

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   # facts:release repo=dsd-toolbox/sacdfs fmt='(Get-FileHash sacdfs-{version}-x86_64-windows.zip).Hash -eq (Get-Content sacdfs-{version}-x86_64-windows.zip.sha256).Split(" ")[0]'
   (Get-FileHash sacdfs-0.11.2-x86_64-windows.zip).Hash -eq (Get-Content sacdfs-0.11.2-x86_64-windows.zip.sha256).Split(" ")[0]
   # /facts
   ```

   *You should see* `True`. If you see `False`, delete both files and download them again.

4. **Unpack it into your programs folder.**

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   # facts:release repo=dsd-toolbox/sacdfs fmt='Expand-Archive sacdfs-{version}-x86_64-windows.zip $env:LOCALAPPDATA\Programs\sacdfs'
   Expand-Archive sacdfs-0.11.2-x86_64-windows.zip $env:LOCALAPPDATA\Programs\sacdfs
   # /facts
   Unblock-File $env:LOCALAPPDATA\Programs\sacdfs\sacdfs-win.exe
   ```

   *You should see* nothing: the prompt comes back. `Unblock-File` tells Windows the file is the
   one you checked, so it doesn't warn about a downloaded program. It matters only if you
   downloaded the zip with a browser and unpacked it with Explorer (**Extract all**); after the
   commands above there is no mark to remove
   ([The Windows download warning](#the-windows-download-warning)).

5. **Mount your images.** Pick a free drive letter and write it with its colon; this uses `S:` (`S` alone is taken as a folder name).

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   & $env:LOCALAPPDATA\Programs\sacdfs\sacdfs-win.exe D:\Music\SACD S:
   ```

   *You should see* log lines, each starting with a time stamp and `INFO`: the number of image files first, then a line ending `mounted D:\Music\SACD on S:`. Some windows also print `The service sacdfs has been started.` after it. Leave the window open: the drive stays while sacdfs-win runs. The drive is visible only in the Windows sign-in session that started it (another signed-in user, or a remote session, does not see it).

6. **Open the drive.** In Explorer, open **This PC**, then the drive **S:**. *You should see* one
   folder per disc, each with `Stereo` and, for multichannel discs, `Multichannel` folders of
   `.dsf` and `.wav` files. Point your player's library at `S:\`.

7. **Stop it** with **Ctrl+C** in its window. *You should see* `unmounted`, and the drive goes
   away.

## Keep it running without a window

WinFsp comes with a service, WinFsp.Launcher, that starts and stops file systems on request.
Registered once by an administrator, it lets each user start sacdfs-win in the background,
under their own account, and stop it cleanly.

1. **Register sacdfs-win with the launcher** (once, in PowerShell **as administrator**):

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   Copy-Item $env:LOCALAPPDATA\Programs\sacdfs\sacdfs-win.exe "C:\Program Files\sacdfs-win.exe"
   $key = "HKLM:\SOFTWARE\WOW6432Node\WinFsp\Services\sacdfs"
   New-Item $key -Force | Out-Null
   Set-ItemProperty $key Executable "C:\Program Files\sacdfs-win.exe"
   Set-ItemProperty $key CommandLine "%1 %2"
   Set-ItemProperty $key Security "D:P(A;;RPWPLC;;;BU)"
   Set-ItemProperty $key RunAs "."
   Set-ItemProperty $key JobControl 1 -Type DWord
   ```

   If you use a standard (non-administrator) account, the administrator window runs as the
   administrator, so the first line can't find the program and fails with "Cannot find path".
   Copy `sacdfs-win.exe` from your own account's `AppData\Local\Programs\sacdfs` folder (under
   `C:\Users`) to `C:\Program Files` instead, then run the other lines. The first line works as
   written only when the administrator window runs as the account that did step 4.

   `RunAs "."` runs sacdfs-win as the user who starts it; `Security` lets every user of the PC
   (`BU`) start and stop their own. The program goes under
   `C:\Program Files`, where only administrators can change it, because the launcher may run it
   as SYSTEM.

2. **Start it** (a normal PowerShell window from now on), with your folder and drive letter.
   `music` is a name for this mount, used to stop it:

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   & "C:\Program Files (x86)\WinFsp\bin\launchctl-x64.exe" start sacdfs music D:\Music\SACD S:
   ```

   *You should see* `OK`, and the drive `S:` in Explorer. No window stays open. A folder with a backslash at the end (`D:\Music\SACD\`) and a whole drive (`E:\`) work too.

   Only the user who started it sees this drive. For a drive every user sees, use [For every user of the PC](#for-every-user-of-the-pc).

3. **Stop it:**

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   & "C:\Program Files (x86)\WinFsp\bin\launchctl-x64.exe" stop sacdfs music
   ```

   *You should see* `OK`, and the drive goes away.

## Start it when you log on

With the launcher registered (above), a scheduled task can start it at each logon. In a normal
PowerShell window:

<!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
```powershell
$launchctl = "C:\Program Files (x86)\WinFsp\bin\launchctl-x64.exe"
$action = New-ScheduledTaskAction -Execute $launchctl -Argument "start sacdfs music D:\Music\SACD S:"
$trigger = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
Register-ScheduledTask -TaskName sacdfs -Action $action -Trigger $trigger
```

*You should see* a table with the task `sacdfs` and `Ready` under State. At your next logon the
drive comes back by itself. Stop it as in step 3 above; remove the task with
`Unregister-ScheduledTask -TaskName sacdfs -Confirm:$false`. To try it without logging off, run `Start-ScheduledTask -TaskName sacdfs` in a window on the PC's own screen; over SSH the task does not run (its last result is 267011).

## For every user of the PC

The launcher can also run sacdfs-win as the SYSTEM account, so that one drive is seen in every
user's session. SOURCE must then be a folder SYSTEM can read: a local disk, not a mapped network
drive (`The system cannot find the path specified`) nor a network share that needs a user name
and password (`Access is denied`), and every user of the PC can read the files
(`--allow-other=no` limits them to administrators). In PowerShell **as administrator**, register
it under a second name, without `RunAs`:

<!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
```powershell
$key = "HKLM:\SOFTWARE\WOW6432Node\WinFsp\Services\sacdfs-all"
New-Item $key -Force | Out-Null
Set-ItemProperty $key Executable "C:\Program Files\sacdfs-win.exe"
Set-ItemProperty $key CommandLine "%1 %2 --log-file C:\ProgramData\sacdfs.log"
Set-ItemProperty $key Security "D:P(A;;RPWPLC;;;BA)"
Set-ItemProperty $key JobControl 1 -Type DWord
& "C:\Program Files (x86)\WinFsp\bin\launchctl-x64.exe" start sacdfs-all music D:\Music\SACD S:
```

*You should see* `OK`. Only administrators may start and stop this one (`BA`); stop it with
`launchctl-x64.exe stop sacdfs-all music`.

sacdfs-win also runs as an ordinary Windows service. Make it from `cmd.exe` (PowerShell 5 mangles the quotes), as administrator, with SOURCE and the drive letter in its command line:

<!-- docs-run: skip="Windows commands; the docs-run container is Linux" -->
```cmd
sc.exe create sacdfs-svc binPath= "\"C:\Program Files\sacdfs-win.exe\" D:\Music\SACD S: --log-file C:\ProgramData\sacdfs.log" start= auto
sc.exe start sacdfs-svc
```

Stop and remove it with `sc.exe stop sacdfs-svc` and `sc.exe delete sacdfs-svc`.

## Images on a NAS

SOURCE can be a folder on a network share, so the images stay on a NAS and the PC shows them as
a drive. The examples use a NAS called `nas` with a share `isos` and the user `music`; use yours.

Mount it with the share's path, or with a drive letter mapped to it (`secret` stands for the
share's password):

<!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
```powershell
& $env:LOCALAPPDATA\Programs\sacdfs\sacdfs-win.exe \\nas\isos S:
```

<!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
```powershell
net use N: \\nas\isos /user:music secret
& $env:LOCALAPPDATA\Programs\sacdfs\sacdfs-win.exe N:\ S:
```

Both work with the launcher too (`launchctl-x64.exe start sacdfs music \\nas\isos S:`, or `N:`
without the backslash), except as SYSTEM (see [For every user of the PC](#for-every-user-of-the-pc)). For the logon task, save
the share's password for your account once, so the task can reach the share at the next logon,
then use the share's path in the task:

<!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
```powershell
cmdkey /add:nas /user:music /pass:secret
```

If the NAS restarts while you play, playback can stop (foobar2000 did), as it does with any file
on a share. The drive works again once the NAS is back.

## Options

sacdfs-win takes the options of the Linux mount that mean the same on Windows, with the same
defaults: `--format`, `--pauses`, `--pcm-rate`, `--flatten`, `--sidecars`, `--tags`,
`--musicbrainz`, `--index-cache` and the others in [options](../options.md), including `--upsample`: the upsampled view (DSD128, DSD256 and DSD512 folders) is there on Windows x86-64, with the cache folder made with an access list for its owner only (`--upsample-cache`). The release's automated check on GitHub's Windows machine lists the view, reads one file whole and compares it with the converter's own bytes; it has not been walked by hand. It is also on Linux x86-64 and aarch64 and on macOS ([user guide](../user-guide.md#listening-in-dsd128-dsd256-and-dsd512---upsample)).
`sacdfs-win --help` lists these. The tuning options (`--threads`, `--cache-mb`, `--pcm-cutoff`,
`--pcm-filter`, `--pcm-gain` and the rest under [Tuning](../options.md#tuning)) work too, but
`--help` leaves them out. Windows only:

- `--no-kernel-cache`: by default Windows keeps file contents and folder listings in memory
  until sacdfs-win says they changed. This turns that off; every read reaches sacdfs-win.
- `--allow-other[=yes|no]`: let the other users of the PC read the drive (needed to share it
  over SMB). By default only the user who started sacdfs-win can, besides administrators; run as
  SYSTEM, everyone can, unless `--allow-other=no`. The old `--no-allow-other` still works and
  logs one line naming `--allow-other=no`.
- `--log-file FILE`: append the log there instead of the window. Each start writes a `---- sacdfs-win VERSION started TIME, pid N ----` line first.

The seek index is kept in `%LOCALAPPDATA%\sacdfs` unless `--index-cache` names another folder; sacdfs-win makes the folder when it first has an index to keep. (`--help` names the Linux folder there; on Windows it is this one.)

## Update

Stop the drive (Ctrl+C, or step 3 of the launcher), then do steps 2 to 4 again with the new release, adding `-Force` to `Expand-Archive` so that it replaces the old files. If you registered the launcher, copy the new `sacdfs-win.exe` to `C:\Program Files` again, in PowerShell as administrator. The registry entries and the logon task stay as they are.

## Remove

Leave out what you did not set up: the commands below print `Cannot find path` for anything that was never made, which is harmless.

1. Stop the drive: `& "C:\Program Files (x86)\WinFsp\bin\launchctl-x64.exe" stop sacdfs music`,
   and, in PowerShell as administrator, `stop sacdfs-all music` the same way if you set that up. If you made the Windows service, `sc.exe stop sacdfs-svc` and `sc.exe delete sacdfs-svc`.
2. In a normal PowerShell window, remove the logon task, the program and its seek index:

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   Unregister-ScheduledTask -TaskName sacdfs -Confirm:$false -ErrorAction SilentlyContinue
   Remove-Item -Recurse $env:LOCALAPPDATA\Programs\sacdfs, $env:LOCALAPPDATA\sacdfs -ErrorAction SilentlyContinue
   ```

3. In PowerShell **as administrator**, remove the launcher entries, the copied program, the
   SYSTEM log and the SYSTEM account's seek index:

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   Remove-Item "HKLM:\SOFTWARE\WOW6432Node\WinFsp\Services\sacdfs", "HKLM:\SOFTWARE\WOW6432Node\WinFsp\Services\sacdfs-all" -ErrorAction SilentlyContinue
   Remove-Item "C:\Program Files\sacdfs-win.exe", C:\ProgramData\sacdfs.log -ErrorAction SilentlyContinue
   Remove-Item -Recurse C:\Windows\System32\config\systemprofile\AppData\Local\sacdfs -ErrorAction SilentlyContinue
   ```

   Remove WinFsp like any other app if nothing else uses it.

## If something goes wrong

- **"WinFsp is not installed":** install WinFsp (step 1), then open a new PowerShell window.
- **The drive isn't in Explorer:** sacdfs-win was started from an administrator window. Stop it
  and start it from a normal one.
- **`cannot mount on S:` followed by an error text** (for example `HRESULT(0xD0000022)`): the letter is taken. Pick another.
- **A folder in your images can't be renamed while mounted:** close the player that reads from
  it; sacdfs-win closes images 10 seconds after their last read.
- **The launcher says `OK` but no drive appears:** sacdfs-win stopped at once, and the
  launcher keeps no output. To see why, add `--log-file` with a file you can write to the
  registration's `CommandLine` (as for `sacdfs-all` above, which logs to
  `C:\ProgramData\sacdfs.log`), start it again and read that file.
- **`cannot mount on C:: Error { code: HRESULT(0xD0000022) ...`:** that drive letter is taken. Choose a free one. Write the letter with its colon (`S:`): `S` alone is taken as a folder name and mounts there without a message.
- **`KO launcher: error 2`** (the exit code is still 0): `launchctl start` was given a name that is not registered, or `launchctl stop` a mount that is not running. Check the name and run the registration step again.
- **`launchctl-x64.exe stop` says `KO launcher: error 5`** for `sacdfs-all`: only administrators may stop it.
- **Something else:** start it with `-v` for more detail, and see
  [reporting a problem](../../CONTRIBUTING.md).

## Details

- **WinFsp:** sacdfs-win uses WinFsp - Windows File System Proxy, Copyright (C) Bill
  Zissimopoulos, <https://github.com/winfsp/winfsp>, under WinFsp's FLOSS exception.
  `sacdfs-win --version` shows the same notice.
- **Licence:** sacdfs is GPL-3.0-or-later; the Windows program links the winfsp crate, which is
  GPL-3.0-only, so the Windows binary is under GPL-3.0.

### Names on Windows

Windows refuses some characters in names that discs and folders can have. sacdfs-win shows them
as the same look-alike characters that a NAS's SMB share shows (Samba's `catia` mapping, as
macOS and Windows SMB clients expect):

| In the name | On Windows |
|---|---|
| `"` `*` `:` `<` `>` `?` `\` `\|` | private-use characters U+F020 to U+F027, which look alike in most fonts |
| a trailing space or dot | U+F028 or U+F029 |
| a bare device name (`CON`, `NUL`, `COM1`...) | the name with `_` after it |

Lookups ignore case, and Windows is told the name as stored. Of two names that differ only in
case, and of names longer than 255 UTF-16 units, the first is shown and the others are left out
with a line in the log.

### The Windows download warning

The program is not code-signed; the release notes say so for each release. Windows warns only
about a program that carries a browser download's mark. The steps above don't leave one:
`curl.exe` doesn't mark its downloads, and `Expand-Archive` doesn't pass a mark on to the
program. Explorer's **Extract all** does. With the mark:

- Opened from Explorer, SmartScreen shows "Windows protected your PC". Run `Unblock-File` on the
  program, after the checksum matched; if it still warns, sign out and back in.
- Started from PowerShell, it runs without that warning. Windows 10 may show "Security scan
  required" for a few seconds the first time.
- Started through the shell (`Start-Process`), Windows may show "Open File – Security Warning"
  instead.

After `Unblock-File`, none of these show.

### Microsoft Defender and the first open

Microsoft Defender scans each file of the drive the first time a program opens it, as it does on
any local disk. sacdfs makes the scanned part on the fly, so the first open of each file costs
about 5 ms more (Windows 11 in a VM, 4 CPUs); later opens in the same session don't. A player
that reads whole albums doesn't notice it; a library scan of thousands of files does, the first
time.

## See also

- [Options](../options.md)
- [macOS](macos.md)
- [Platforms](../../README.md#platforms)
- [Clients](../clients.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
