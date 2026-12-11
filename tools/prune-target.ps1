# Keeps target\ from growing without end. check.ps1 and build.bat run it before they build.
#  - A new Rust toolchain makes every earlier build unusable: target\debug and target\release
#    are cleared (target\release\dist, the release files, is kept).
#  - Cargo never deletes builds it stopped using. When target\debug, target\release (without
#    dist) or another folder in target\ is over its limit, it is cleared and the next build
#    there starts from scratch.
# Nothing is pruned while cargo or rustc is running (another build may be using the files).
param([int]$MaxDebugGB = 30, [int]$MaxReleaseGB = 15, [int]$MaxOtherGB = 10)

$target = Join-Path (Split-Path $PSScriptRoot -Parent) "target"
if (-not (Test-Path $target)) { exit 0 }

if (Get-Process cargo, rustc -ErrorAction SilentlyContinue) {
    Write-Host "[INFO] prune-target: cargo is running, nothing pruned"
    exit 0
}

function Get-SizeGB([string]$dir, [string[]]$skip = @()) {
    if (-not (Test-Path $dir)) { return 0 }
    $sum = 0
    foreach ($e in Get-ChildItem $dir -Force) {
        if ($skip -contains $e.Name) { continue }
        if ($e.PSIsContainer) {
            $s = (Get-ChildItem $e.FullName -Recurse -File -Force -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum
            if ($s) { $sum += $s }
        } else { $sum += $e.Length }
    }
    return [math]::Round($sum / 1GB, 1)
}

function Clear-Dir([string]$dir, [string]$why, [string[]]$keep = @()) {
    if (-not (Test-Path $dir)) { return }
    Write-Host "[INFO] prune-target: clearing $dir ($why)"
    Get-ChildItem $dir -Force | Where-Object { $keep -notcontains $_.Name } |
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
}

$debug = Join-Path $target "debug"
$release = Join-Path $target "release"

# rustc -vV names the toolchain rust-toolchain.toml picks, commit hash included.
Push-Location (Split-Path $target -Parent)
$toolchain = (rustc -vV | Out-String).Trim()
Pop-Location
$stamp = Join-Path $target ".qm-toolchain"
$old = if (Test-Path $stamp) { (Get-Content $stamp -Raw).Trim() } else { "" }
$others = @(Get-ChildItem $target -Directory -Force | Where-Object { @("debug", "release") -notcontains $_.Name })
if ($old -ne $toolchain) {
    if ($old) {
        Clear-Dir $debug "the Rust toolchain changed"
        Clear-Dir $release "the Rust toolchain changed" @("dist")
        foreach ($o in $others) { Clear-Dir $o.FullName "the Rust toolchain changed" }
    }
    Set-Content $stamp $toolchain
}

$d = Get-SizeGB $debug
if ($d -gt $MaxDebugGB) { Clear-Dir $debug "$d GB, limit $MaxDebugGB GB" }
$r = Get-SizeGB $release @("dist")
if ($r -gt $MaxReleaseGB) { Clear-Dir $release "$r GB, limit $MaxReleaseGB GB" @("dist") }
foreach ($o in $others) {
    $s = Get-SizeGB $o.FullName
    if ($s -gt $MaxOtherGB) { Clear-Dir $o.FullName "$s GB, limit $MaxOtherGB GB" }
}
exit 0
