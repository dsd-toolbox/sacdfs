# SPDX-License-Identifier: GPL-3.0-or-later
# Runs on the lab's Windows VM, in the source tree (candidate-gate.yml, job windows), with Windows PowerShell 5.1: build the
# front end and the converter, then winfsp\ci\checks.ps1 and winfsp\ci\launcher.ps1 as .github/workflows/windows.yml does, and
# then winfsp\ci\robocopy.ps1, which that workflow does not run (the gate runs one check more).
# WinFsp and the Rust toolchain are part of the VM's image. Exits 1 on any failure.
param([Parameter(Mandatory)] [string] $Reference)
$ErrorActionPreference = "Continue"
$work = Join-Path (Get-Location) "gate-out"
New-Item -ItemType Directory -Force $work | Out-Null
function Run([string] $what, [scriptblock] $b) {
    Write-Host "== $what"
    & $b
    if ($LASTEXITCODE) { Write-Host "FAILED ($LASTEXITCODE): $what"; exit $LASTEXITCODE }
}
$env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
Run "front end build" { Push-Location winfsp; try { cargo build --release --locked --features upsample } finally { Pop-Location } }
Run "converter build" { cargo build --release --locked --features win-cachefs --example dsf_upsample }
Run "checks.ps1" { powershell -NoProfile -File winfsp\ci\checks.ps1 -Exe winfsp\target\release\sacdfs-win.exe -Source tests\corpus\images -Mount X: -Reference $Reference -Work $work -Converter target\release\examples\dsf_upsample.exe }
$files = @(Get-Content $Reference).Count
Run "launcher.ps1" { powershell -NoProfile -File winfsp\ci\launcher.ps1 -Exe winfsp\target\release\sacdfs-win.exe -Source tests\corpus\images -Files $files -Work $work }
Run "robocopy.ps1" { powershell -NoProfile -File winfsp\ci\robocopy.ps1 -Exe winfsp\target\release\sacdfs-win.exe -Source tests\corpus\images -Mount W: -Files $files -Work $work }
exit 0
