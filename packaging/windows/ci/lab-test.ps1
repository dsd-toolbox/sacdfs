# SPDX-License-Identifier: GPL-3.0-or-later
#
# The Windows installer test (#220) on the lab Windows machine, run from the checkout:
#   forge try REPO REF -- "windows: pwsh -File packaging\windows\ci\lab-test.ps1 [-WinFspPreinstalled]"
# (or powershell -File). It builds sacdfs-win and the setup with WiX, then runs test-installer.ps1.
# The test needs administrator rights (it installs a driver); the script says so and stops if it
# has none. -BuildOnly needs none: it builds sacdfs.msi and the setup, proves that the WiX sources
# compile, prints the two files' sizes and stops before anything is installed. WinFsp's MSI is the
# pinned 2.1 one, checked by SHA-256 and signature, as in the windows-installer workflow.
param([switch] $WinFspPreinstalled, [switch] $ProbeOnly, [switch] $BuildOnly)
$ErrorActionPreference = "Stop"
$WixVersion = "4.0.5"
$WinFspUrl = "https://github.com/winfsp/winfsp/releases/download/v2.1/winfsp-2.1.25156.msi"
$WinFspSha = "073a70e00f77423e34bed98b86e600def93393ba5822204fac57a29324db9f7a"

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
Write-Host "user: $env:USERNAME, administrator: $admin"
foreach ($t in "cargo", "dotnet", "wix", "msiexec") {
    $c = Get-Command $t -ErrorAction SilentlyContinue
    Write-Host ("{0}: {1}" -f $t, $(if ($c) { $c.Source } else { "MISSING" }))
}
if ($ProbeOnly) { exit 0 }
if (-not $admin -and -not $BuildOnly) { Write-Host "NEEDS-ADMIN: the installer test installs a driver and writes HKLM"; exit 2 }

$work = Join-Path $env:TEMP "sacdfs-installer-test"
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory $work | Out-Null
$msi = Join-Path $work "winfsp.msi"
Invoke-WebRequest $WinFspUrl -OutFile $msi
if ((Get-FileHash $msi -Algorithm SHA256).Hash -ne $WinFspSha) { throw "WinFsp MSI: SHA-256 differs" }
$sig = Get-AuthenticodeSignature $msi
if ($sig.Status -ne 'Valid') { throw "WinFsp MSI signature: $($sig.Status)" }

if (-not (Get-Command wix -ErrorAction SilentlyContinue)) {
    dotnet tool install --global wix --version $WixVersion
    $env:PATH += ";$env:USERPROFILE\.dotnet\tools"
}
wix extension add --global "WixToolset.Bal.wixext/$WixVersion"
wix extension add --global "WixToolset.Util.wixext/$WixVersion"

$env:RUSTFLAGS = "-C target-feature=+crt-static"
Push-Location winfsp
cargo build --release --locked
if ($LASTEXITCODE -ne 0) { throw "cargo build" }
Pop-Location

$out = Join-Path $work "setup"
New-Item -ItemType Directory $out | Out-Null
wix build packaging\windows\sacdfs.wxs -arch x64 -d Version=0.0.1 -d Exe=winfsp\target\release\sacdfs-win.exe -d Copying=COPYING -d Licenses=THIRD-PARTY-LICENSES -o "$out\sacdfs.msi"
if ($LASTEXITCODE -ne 0) { throw "wix build sacdfs.msi" }
wix build packaging\windows\bundle.wxs -arch x64 -ext WixToolset.Bal.wixext -ext WixToolset.Util.wixext `
    -d Version=0.0.1 -d WinFspMsi=$msi -d SacdfsMsi="$out\sacdfs.msi" -d Notice=packaging\windows\notice.rtf -o "$out\sacdfs-setup.exe"
if ($LASTEXITCODE -ne 0) { throw "wix build sacdfs-setup.exe" }
if ($BuildOnly) {
    foreach ($f in "$out\sacdfs.msi", "$out\sacdfs-setup.exe") { Write-Host ("BUILT {0}: {1} bytes" -f (Split-Path $f -Leaf), (Get-Item $f).Length) }
    exit 0
}

$a = @()
if ($WinFspPreinstalled) {
    $a += "-WinFspPreinstalled"
    $p = Start-Process msiexec.exe -ArgumentList "/i", $msi, "/qn", "/norestart" -Wait -PassThru
    if ($p.ExitCode -notin 0, 3010) { throw "msiexec /i: $($p.ExitCode)" }
}
& powershell -File packaging\windows\ci\test-installer.ps1 -Setup "$out\sacdfs-setup.exe" -Source tests\corpus\images -Files 1 -Work $work @a
exit $LASTEXITCODE
