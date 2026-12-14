# SPDX-License-Identifier: GPL-3.0-or-later
#
# The Windows installer (#220), run by the windows-installer workflow and by hand on a Windows
# test machine, as administrator:
#
#   pwsh -File packaging\windows\ci\test-installer.ps1 -Setup PATH\sacdfs-setup.exe -Source tests\corpus\images -Files 1 [-WinFspPreinstalled]
#
# Installs silently, checks the program, PATH, launcher entry and WinFsp, mounts SOURCE through
# the launcher and counts the files (at least -Files), unmounts, uninstalls and checks that sacdfs is gone and
# WinFsp is not. With -WinFspPreinstalled, WinFsp must already be there and must be untouched.
# Exits 1 on any failure.
param(
    [Parameter(Mandatory)] [string] $Setup,
    [Parameter(Mandatory)] [string] $Source,
    [Parameter(Mandatory)] [int] $Files,
    [switch] $WinFspPreinstalled,
    [string] $Work = $env:TEMP
)
$ErrorActionPreference = "Stop"
$failed = New-Object System.Collections.Generic.List[string]
function Check([string] $name, [bool] $ok, [string] $detail = "") {
    $line = "{0} {1}{2}" -f ($(if ($ok) { "PASS" } else { "FAIL" })), $name, $(if ($detail) { ": $detail" } else { "" })
    Write-Host $line
    if (-not $ok) { $failed.Add($name) }
}
function Run([string] $exe, [string[]] $argv) {
    $p = Start-Process $exe -ArgumentList $argv -Wait -PassThru
    $p.ExitCode
}
function MachinePath { [Environment]::GetEnvironmentVariable("Path", "Machine") }

$setup = (Resolve-Path $Setup).Path
$src = (Resolve-Path $Source).Path.TrimEnd('\')
$dir = Join-Path $env:ProgramFiles "sacdfs"
$winfspDll = Join-Path ${env:ProgramFiles(x86)} "WinFsp\bin\winfsp-x64.dll"
$launchctl = Join-Path ${env:ProgramFiles(x86)} "WinFsp\bin\launchctl-x64.exe"
$key = "HKLM:\SOFTWARE\WOW6432Node\WinFsp\Services\sacdfs"

$before = if (Test-Path $winfspDll) { (Get-Item $winfspDll).VersionInfo.FileVersion } else { "" }
Check "WinFsp before" (($before -ne "") -eq [bool]$WinFspPreinstalled) "'$before'"

$log = Join-Path $Work "sacdfs-setup.log"
Check "install exit code" ((Run $setup @("/quiet", "/norestart", "/log", $log)) -eq 0)

Check "program installed" (Test-Path (Join-Path $dir "sacdfs-win.exe"))
Check "folder on the system PATH" (($env:ProgramFiles + "\sacdfs") -in (((MachinePath) -split ";") | ForEach-Object { $_.TrimEnd("\") }))
Check "WinFsp present" (Test-Path $winfspDll)
$after = if (Test-Path $winfspDll) { (Get-Item $winfspDll).VersionInfo.FileVersion } else { "" }
if ($WinFspPreinstalled) { Check "WinFsp left alone" ($after -eq $before) "$before -> $after" }
$props = if (Test-Path $key) { Get-ItemProperty $key } else { $null }
Check "launcher entry" ($null -ne $props -and $props.Executable -eq (Join-Path $dir "sacdfs-win.exe") `
    -and $props.CommandLine -eq "%1 %2" -and $props.RunAs -eq "." -and $props.JobControl -eq 1 `
    -and $props.Security -eq "D:P(A;;RPWPLC;;;BU)")

if (Test-Path $launchctl) {
    $out = & $launchctl start sacdfs setup-test "$src\" "Y:" 2>&1 | Out-String
    Check "mount start" ($out -match "OK") $out.Trim()
    $count = 0
    foreach ($i in 1..60) {
        if (Test-Path "Y:\") {
            $count = @(Get-ChildItem -LiteralPath "Y:\" -Recurse -File -Force -ErrorAction SilentlyContinue).Count
            if ($count -ge $Files) { break }
        }
        Start-Sleep -Seconds 1
    }
    Check "mount files" ($count -ge $Files) "$count, at least $Files"
    $out = & $launchctl stop sacdfs setup-test 2>&1 | Out-String
    Check "mount stop" ($out -match "OK") $out.Trim()
    $gone = $false
    foreach ($i in 1..30) { if (-not (Test-Path "Y:\")) { $gone = $true; break }; Start-Sleep -Seconds 1 }
    Check "unmounted" $gone
}

# Uninstall: the bundle registers itself in the uninstall list; running the setup again with
# /uninstall removes it.
Check "uninstall exit code" ((Run $setup @("/uninstall", "/quiet", "/norestart", "/log", (Join-Path $Work "sacdfs-setup-un.log"))) -eq 0)
Check "program removed" (-not (Test-Path $dir))
Check "PATH entry removed" (($env:ProgramFiles + "\sacdfs") -notin (((MachinePath) -split ";") | ForEach-Object { $_.TrimEnd("\") }))
Check "launcher entry removed" (-not (Test-Path $key))
Check "WinFsp stays" (Test-Path $winfspDll)

if ($failed.Count) {
    Write-Host "FAILED: $($failed -join ', ')"
    foreach ($f in Get-ChildItem $Work -Filter "sacdfs-setup*.log") { Write-Host "--- $($f.FullName)"; Get-Content $f.FullName -Tail 60 }
    exit 1
}
Write-Host "All installer checks passed."
