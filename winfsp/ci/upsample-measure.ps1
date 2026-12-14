# SPDX-License-Identifier: GPL-3.0-or-later
#
# Memory and speed of the upsampled view on Windows (#452), the counterpart of tests/upsample_memory.rs
# on Linux and tests/macos-upsample.sh on a Mac. Mounts SOURCE with `--upsample dsd128`, reads every
# file of the first `Stereo [DSD128]` folders whole (first read = the render, second = the cache), and
# prints time per read and the server's peak working set and peak commit. By hand on a test machine:
#
#   powershell -File winfsp\ci\upsample-measure.ps1 -Exe PATH\sacdfs-win.exe -Source tests\corpus\images
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $Source,
    [string] $Mount = "X:",
    [string] $Work = $env:TEMP,
    [int] $Files = 3
)
$ErrorActionPreference = "Stop"
$cache = Join-Path $Work "sacdfs-upsample-measure-cache-$PID"
Remove-Item $cache -Recurse -Force -ErrorAction SilentlyContinue
$log = Join-Path $Work "sacdfs-upsample-measure-$PID.log"
$p = Start-Process $Exe -ArgumentList "`"$Source`" $Mount --log-file `"$log`" --upsample dsd128 --upsample-cache `"$cache`" --upsample-renders 2" -PassThru -WindowStyle Hidden
try {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    while (-not (Test-Path "$Mount\") -and $sw.Elapsed.TotalSeconds -lt 60 -and -not $p.HasExited) { Start-Sleep -Milliseconds 50 }
    if (-not (Test-Path "$Mount\")) { Get-Content $log -Tail 30 -ErrorAction SilentlyContinue; throw "no mount at $Mount" }
    $views = @(Get-ChildItem -LiteralPath "$Mount\" -Recurse -Directory -Filter "Stereo [DSD128]")
    $list = @($views | ForEach-Object { Get-ChildItem -LiteralPath $_.FullName -File -Filter *.dsf } | Sort-Object Length -Descending | Select-Object -First $Files)
    if (-not $list) { throw "the view holds no DSF file" }
    foreach ($f in $list) {
        $sw.Restart(); $h1 = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash; $t1 = [int]$sw.Elapsed.TotalMilliseconds
        $sw.Restart(); $h2 = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash; $t2 = [int]$sw.Elapsed.TotalMilliseconds
        $p.Refresh()
        "{0}: {1:N1} MiB, first read {2} ms, second read {3} ms, same bytes {4}, server working set now {5} MiB" -f `
            $f.Name, ($f.Length / 1MB), $t1, $t2, ($h1 -eq $h2), [int]($p.WorkingSet64 / 1MB)
    }
    $p.Refresh()
    "MEASURE server peak working set {0} MiB, peak commit {1} MiB; {2} logical CPUs; Windows {3}" -f `
        [int]($p.PeakWorkingSet64 / 1MB), [int]($p.PeakPagedMemorySize64 / 1MB), $env:NUMBER_OF_PROCESSORS, [Environment]::OSVersion.Version
} finally {
    if (-not $p.HasExited) { Stop-Process $p.Id -Force }
    Start-Sleep -Milliseconds 500
    Remove-Item $cache -Recurse -Force -ErrorAction SilentlyContinue
}
