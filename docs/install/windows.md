[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Windows: install sacdfs

# Windows: install sacdfs

This shows your SACD images as a drive of DSF and WAV files on a Windows PC. Any player on
the PC can open them, and it takes about 10 minutes.

If your images are on a NAS, you have two ways. Install sacdfs on the NAS
([install guide](README.md)) and open its share from Windows
([how](../deployment.md#windows)). Or install it on the PC as below and give it the share
that holds the images ([images on a NAS](#images-on-a-nas)).

**Tested:** 0.10.2, on Windows 11 with WinFsp 2.2 in a virtual machine: the steps with the zip, the launcher, the drive for every user, and Remove.

## What you need

- Windows 10 or 11 on a 64-bit Intel or AMD processor.
- A folder with your SACD images (`.iso` files). This page uses `D:\Music\SACD`; type your
  own.
- [WinFsp](https://winfsp.dev) 2.1 or later, the driver that lets a program show a drive.
  The setup program installs it for you.

## The setup program

The setup program installs WinFsp, if it is missing or older than 2.1, and sacdfs, with one
administrator prompt.

1. **Download it and check it.** Open PowerShell (Start menu, type `powershell`) and type:

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   cd $HOME\Downloads
   # facts:release repo=dsd-toolbox/sacdfs fmt='curl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-windows-setup.exe\ncurl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-windows-setup.exe.sha256\n(Get-FileHash sacdfs-{version}-x86_64-windows-setup.exe).Hash -eq (Get-Content sacdfs-{version}-x86_64-windows-setup.exe.sha256).Split(" ")[0]'
   curl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.13.0/sacdfs-0.13.0-x86_64-windows-setup.exe
   curl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.13.0/sacdfs-0.13.0-x86_64-windows-setup.exe.sha256
   (Get-FileHash sacdfs-0.13.0-x86_64-windows-setup.exe).Hash -eq (Get-Content sacdfs-0.13.0-x86_64-windows-setup.exe.sha256).Split(" ")[0]
   # /facts
   ```

   *You should see* `True`. If you see `False`, delete both files and download them again.
2. **Open the `.exe`** in your Downloads folder, accept the administrator prompt and follow
   the pages. The setup program is not code-signed yet, so Windows warns that the publisher
   is unknown. The check in step 1 showed that the file is the one we published.
3. **Mount your images.** Open a new, normal PowerShell window, not "Run as administrator":
   a drive mounted from an administrator window is hidden from Explorer. Pick a free drive
   letter and write it with its colon. This page uses `S:`.

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   sacdfs-win D:\Music\SACD S:
   ```

   *You should see* log lines, the last ending `mounted D:\Music\SACD on S:`. Leave the
   window open: the drive stays while sacdfs-win runs. To have the drive without a window,
   go on to [Keep it running without a window](#keep-it-running-without-a-window) afterwards.
4. **Open the drive.** In Explorer, open This PC, then drive S:. *You should see* one folder
   per disc, each with a `Stereo` folder and, on multichannel discs, a `Multichannel`
   folder. Point the library of your player at `S:\`.
5. **Stop it** with Ctrl+C in its window. *You should see* `unmounted`, and the drive goes
   away.

The setup program puts sacdfs in `C:\Program Files\sacdfs` and registers it with the WinFsp
launcher, so you can go straight to step 2 of
[Keep it running without a window](#keep-it-running-without-a-window). To remove it,
uninstall "sacdfs" in Windows Settings, Apps. WinFsp stays.

## Steps

These steps install from the zip, without the setup program. Use a normal PowerShell
window.

1. **Install WinFsp.**

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   winget install WinFsp.WinFsp
   ```

   If PowerShell does not know `winget`, download the newest `.msi` file from
   [WinFsp's releases](https://github.com/winfsp/winfsp/releases) and open it.
2. **Download sacdfs and its checksum.**

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   cd $HOME\Downloads
   # facts:release repo=dsd-toolbox/sacdfs fmt='curl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-windows.zip\ncurl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/{tag}/sacdfs-{version}-x86_64-windows.zip.sha256'
   curl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.13.0/sacdfs-0.13.0-x86_64-windows.zip
   curl.exe -fLO https://github.com/dsd-toolbox/sacdfs/releases/download/v0.13.0/sacdfs-0.13.0-x86_64-windows.zip.sha256
   # /facts
   ```
3. **Check the download.**

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   # facts:release repo=dsd-toolbox/sacdfs fmt='(Get-FileHash sacdfs-{version}-x86_64-windows.zip).Hash -eq (Get-Content sacdfs-{version}-x86_64-windows.zip.sha256).Split(" ")[0]'
   (Get-FileHash sacdfs-0.13.0-x86_64-windows.zip).Hash -eq (Get-Content sacdfs-0.13.0-x86_64-windows.zip.sha256).Split(" ")[0]
   # /facts
   ```

   *You should see* `True`.
4. **Unpack it into your programs folder.**

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   # facts:release repo=dsd-toolbox/sacdfs fmt='Expand-Archive sacdfs-{version}-x86_64-windows.zip $env:LOCALAPPDATA\Programs\sacdfs'
   Expand-Archive sacdfs-0.13.0-x86_64-windows.zip $env:LOCALAPPDATA\Programs\sacdfs
   # /facts
   Unblock-File $env:LOCALAPPDATA\Programs\sacdfs\sacdfs-win.exe
   ```
5. **Mount your images.**

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   & $env:LOCALAPPDATA\Programs\sacdfs\sacdfs-win.exe D:\Music\SACD S:
   ```

   *You should see* log lines, the last ending `mounted D:\Music\SACD on S:`. Then open the
   drive and stop it as in steps 4 and 5 of [The setup program](#the-setup-program).

Only the Windows user who started sacdfs-win sees the drive.

## Keep it running without a window

WinFsp has a service, the launcher, that starts sacdfs-win in the background under your own
account and stops it cleanly.

1. **Register sacdfs-win with the launcher.** The setup program has done this: go to
   step 2. After the zip, do it once in PowerShell as administrator (right-click the Start
   button, then "Terminal (Admin)"). The lines tell the launcher where the program is and
   let normal users start and stop it:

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

   If the administrator is another account than yours, the first line fails with
   `Cannot find path`. Copy `sacdfs-win.exe` from your own
   `AppData\Local\Programs\sacdfs` folder to `C:\Program Files` by hand, then run the other
   lines.
2. **Start it,** in a normal PowerShell window. `music` is a name for this mount:

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   & "C:\Program Files (x86)\WinFsp\bin\launchctl-x64.exe" start sacdfs music D:\Music\SACD S:
   ```

   *You should see* `OK`, and the drive S: in Explorer. No window stays open.
3. **Stop it:**

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   & "C:\Program Files (x86)\WinFsp\bin\launchctl-x64.exe" stop sacdfs music
   ```

   *You should see* `OK`, and the drive goes away.

## Start it when you log on

With the launcher registered, a scheduled task starts the drive at each logon. In a normal
PowerShell window:

<!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
```powershell
$launchctl = "C:\Program Files (x86)\WinFsp\bin\launchctl-x64.exe"
$action = New-ScheduledTaskAction -Execute $launchctl -Argument "start sacdfs music D:\Music\SACD S:"
$trigger = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
Register-ScheduledTask -TaskName sacdfs -Action $action -Trigger $trigger
```

*You should see* a table with the task `sacdfs` and `Ready`. To remove the task, type
`Unregister-ScheduledTask -TaskName sacdfs -Confirm:$false`.

## For every user of the PC

To give every user of the PC the same drive, run sacdfs-win as the SYSTEM account. The
images must then be on a local disk: SYSTEM cannot open a mapped network drive or a share
that needs a password. In PowerShell as administrator:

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

*You should see* `OK`. After the setup program, write
`C:\Program Files\sacdfs\sacdfs-win.exe` in the third line. Only administrators can start
and stop this drive; stop it with `stop sacdfs-all music`.

## Images on a NAS

The images folder can be a network share. Mount it by the path of the share, here a NAS
named `nas` with a share `isos`:

<!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
```powershell
sacdfs-win \\nas\isos S:
```

- After the zip, write the full path of `sacdfs-win.exe` as in step 5.
- A drive letter mapped to the share works too: `sacdfs-win N:\ S:`.
- The launcher works too, except as SYSTEM.
- For the logon task, save the password of the share once with
  `cmdkey /add:nas /user:music /pass:secret`. Type the name of your NAS, your user name and
  your password in place of `nas`, `music` and `secret`. Use the path of the share in the
  task.
- If the NAS restarts while you play, playback can stop. The drive works again when the NAS
  is back.

## Options

sacdfs-win takes the same options as sacdfs on Linux, for example `--format dsf`,
`--flatten`, `--tags` and `--upsample` ([options](../options.md)). `sacdfs-win --help` lists
them. These are for Windows only:

- `--allow-other[=yes|no]`: let the other users of the PC read the drive. You need it to
  share the drive over SMB. By default only you and administrators can read it.
- `--log-file FILE`: write the log to a file.
- `--no-kernel-cache`: do not let Windows keep file contents and folder listings in memory.

The seek index is kept in `%LOCALAPPDATA%\sacdfs`.

## Update

- **Setup program:** stop the drive, then download and open the setup program of the new
  release.
- **Zip:** stop the drive and do steps 2 to 4 again, with `-Force` after `Expand-Archive`.
  If you registered the launcher, copy the new `sacdfs-win.exe` to `C:\Program Files` again
  as administrator.

## Remove

1. Stop the drive (Ctrl+C, or `stop sacdfs music` with the launcher).
2. **Setup program:** uninstall "sacdfs" in Windows Settings, Apps.
3. **Zip:** in a normal PowerShell window:

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   Unregister-ScheduledTask -TaskName sacdfs -Confirm:$false -ErrorAction SilentlyContinue
   Remove-Item -Recurse $env:LOCALAPPDATA\Programs\sacdfs, $env:LOCALAPPDATA\sacdfs -ErrorAction SilentlyContinue
   ```

   Then, if you registered the launcher, in PowerShell as administrator:

   <!-- docs-run: skip="Windows PowerShell commands; the docs-run container is Linux" -->
   ```powershell
   Remove-Item "HKLM:\SOFTWARE\WOW6432Node\WinFsp\Services\sacdfs", "HKLM:\SOFTWARE\WOW6432Node\WinFsp\Services\sacdfs-all" -ErrorAction SilentlyContinue
   Remove-Item "C:\Program Files\sacdfs-win.exe", C:\ProgramData\sacdfs.log -ErrorAction SilentlyContinue
   ```

Remove WinFsp like any other app if nothing else uses it. Your images stay.

## If something goes wrong

- **You see:** `WinFsp is not installed`. **Do this:** install WinFsp, then open a new
  PowerShell window.
- **You see:** no drive in Explorer. **Do this:** sacdfs-win was started from an
  administrator window. Stop it and start it from a normal one.
- **You see:** `cannot mount on S:` and an error such as `HRESULT(0xD0000022)`. **Do this:**
  the letter is taken. Pick another, and write it with its colon. `S` without a colon is
  taken as a folder name.
- **You see:** the launcher says `OK` but no drive appears. **Do this:** sacdfs-win stopped
  at once. Add `--log-file` with a file you can write to the `CommandLine` value of the
  registration, start it again and read that file.
- **You see:** `KO launcher: error 2`. **Do this:** the name is not registered, or that
  mount is not running. Check the name.
- **You see:** `KO launcher: error 5` for `sacdfs-all`. **Do this:** use an administrator
  window.
- **You see:** a folder of images cannot be renamed. **Do this:** close the player that
  reads from it. sacdfs-win closes an image 10 seconds after its last read.
- **Anything else:** start sacdfs-win with `-v` for more detail, and
  [report it](https://github.com/dsd-toolbox/sacdfs/issues).

## Details

- **WinFsp:** sacdfs-win uses WinFsp - Windows File System Proxy, Copyright (C) Bill
  Zissimopoulos, <https://github.com/winfsp/winfsp>, under WinFsp's FLOSS exception.
- **Licence:** sacdfs is GPL-3.0-or-later. The Windows program links the winfsp crate,
  which is LGPL-3.0-only; the Windows program as a whole is under GPL-3.0.

### Names on Windows

Windows refuses some characters that disc and folder names can have. sacdfs-win shows
`"` `*` `:` `<` `>` `?` `\` `|` and a space or dot at the end of a name as look-alike
characters, the same ones a NAS's SMB share shows. A device name such as `CON` or `NUL`
gets `_` after it. Of two names that differ only in upper and lower case, the first is
shown and the other is left out, with a line in the log.

### The Windows download warning

The program is not code-signed. Windows warns only about a program that carries the mark of
a browser download. The commands on this page leave no mark. If you downloaded the zip with
a browser and unpacked it in Explorer, run `Unblock-File` on `sacdfs-win.exe` after the
checksum matched.

### Microsoft Defender and the first open

Microsoft Defender scans each file of the drive the first time a program opens it. A first
library scan of thousands of files is therefore slower than later ones.

## See also

- [Options](../options.md)
- [User guide](../user-guide.md)
- [Players](../clients.md)
- [macOS](macos.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
