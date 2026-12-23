# SPDX-License-Identifier: GPL-3.0-or-later
#
# Robocopy from a sacdfs-win mount (docs/test-plan.md, Windows-specific checks), run by the
# candidate gate's windows job and by hand on a Windows test machine:
#
#   powershell -File winfsp\ci\robocopy.ps1 -Exe PATH\sacdfs-win.exe -Source tests\corpus\images `
#       -Mount W: -Files <count in the reference>
#
# Mounts SOURCE on Mount, copies it with `robocopy /E /COPY:DAT /DCOPY:DAT`, and requires:
# the exit code is 1 (files copied, none failed); every file has the same bytes and the same
# last-write time as on the mount; a second pass copies nothing (exit code 0, no file listed as
# copied or newer). Then stops the mount. Exits 1 on any failure.
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $Source,
    [string] $Mount = "W:",
    [Parameter(Mandatory)] [int] $Files,
    [string] $Work = $env:TEMP
)
$ErrorActionPreference = "Stop"
$failed = New-Object System.Collections.Generic.List[string]
function Check([string] $name, [bool] $ok, [string] $detail = "") {
    $line = "{0} {1}{2}" -f ($(if ($ok) { "PASS" } else { "FAIL" })), $name, $(if ($detail) { ": $detail" } else { "" })
    Write-Host $line
    if (-not $ok) { $failed.Add($name) }
}

$exe = (Resolve-Path $Exe).Path
$src = (Resolve-Path $Source).Path.TrimEnd('\')
$log = Join-Path $Work "sacdfs-robocopy-mount.log"
$dest = Join-Path $Work "robocopy-dest-$PID"
if (Test-Path "$Mount\") { throw "$Mount exists already: give a free drive letter (-Mount)" }
New-Item -ItemType Directory -Force $dest | Out-Null

$p = Start-Process $exe -ArgumentList "`"$src`" $Mount --log-file `"$log`"" -PassThru -WindowStyle Hidden
try {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while (-not (Test-Path "$Mount\") -and $sw.Elapsed.TotalSeconds -lt 60 -and -not $p.HasExited) {
        Start-Sleep -Milliseconds 100
    }
    Check "mount" (Test-Path "$Mount\") "up after $([int]$sw.Elapsed.TotalMilliseconds) ms"
    if (-not (Test-Path "$Mount\")) { throw "no mount at $Mount" }

    # /NP /NJH /NJS /NDL keep the log to one line per file; /R:0 so a failure is not retried.
    $pass1 = Join-Path $Work "robocopy-pass1.txt"
    & robocopy.exe "$Mount\" $dest /E /COPY:DAT /DCOPY:DAT /R:0 /W:0 /NP /NJH /NJS /NDL /LOG:$pass1 | Out-Null
    $code1 = $LASTEXITCODE
    Check "first pass exit code" ($code1 -eq 1) "code $code1 (1 = files copied, nothing failed)"

    $a = @(Get-ChildItem -LiteralPath "$Mount\" -Recurse -File -Force)
    $b = @(Get-ChildItem -LiteralPath $dest -Recurse -File -Force)
    Check "file count" (($a.Count -eq $Files) -and ($b.Count -eq $Files)) "mount $($a.Count), copy $($b.Count), expected $Files"

    $differ = 0; $timeDiffer = 0
    $mroot = "$Mount\"
    foreach ($f in $a) {
        $rel = $f.FullName.Substring($mroot.Length)
        $c = Join-Path $dest $rel
        if (-not (Test-Path -LiteralPath $c)) { $differ++; continue }
        $ci = Get-Item -LiteralPath $c
        if ($ci.Length -ne $f.Length) { $differ++; continue }
        if ([Math]::Abs(($ci.LastWriteTimeUtc - $f.LastWriteTimeUtc).TotalSeconds) -gt 2) { $timeDiffer++ }
        if ((Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash -ne (Get-FileHash -LiteralPath $c -Algorithm SHA256).Hash) { $differ++ }
    }
    Check "bytes identical" ($differ -eq 0) "$differ of $($a.Count) differ"
    Check "last-write times kept" ($timeDiffer -eq 0) "$timeDiffer of $($a.Count) differ by more than 2 s"

    $pass2 = Join-Path $Work "robocopy-pass2.txt"
    & robocopy.exe "$Mount\" $dest /E /COPY:DAT /DCOPY:DAT /R:0 /W:0 /NP /NJH /NJS /NDL /LOG:$pass2 | Out-Null
    $code2 = $LASTEXITCODE
    $listed = @(Get-Content $pass2 -ErrorAction SilentlyContinue | Where-Object { $_ -match "New File|Newer|Older|Modified|Changed|Extra" }).Count
    Check "second pass copies nothing" (($code2 -eq 0) -and ($listed -eq 0)) "code $code2, $listed files listed"
}
finally {
    if (-not $p.HasExited) {
        Stop-Process $p.Id -Force
        $p.WaitForExit(10000) | Out-Null
    }
    Remove-Item -LiteralPath $dest -Recurse -Force -ErrorAction SilentlyContinue
}
if ($failed.Count) { Write-Host "FAILED: $($failed -join ', ')"; exit 1 }
Write-Host "all robocopy checks passed"
exit 0
