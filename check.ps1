# One-command check for the QuarterMaster workspace.
$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$maxBytes = 37.5 * 1024 * 1024

# The launcher UI checks and the release builds run in their own processes beside
# `cargo test` (tools\check-part.ps1); their output is shown when they end.
$script:parts = @()
function Start-Part([string]$Part) {
    # Named for this run: two gates at once (another checkout) must not read each other's logs.
    $log = Join-Path $env:TEMP "qm-check-$Part-$PID.log"
    $p = Start-Process powershell -NoNewWindow -PassThru -RedirectStandardOutput $log `
        -RedirectStandardError "$log.err" `
        -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$root\tools\check-part.ps1`" -Part $Part"
    $null = $p.Handle  # PowerShell 5.1 reports no ExitCode unless the handle was read
    $script:parts += [pscustomobject]@{ Part = $Part; Process = $p; Log = $log }
}
function Stop-Parts {
    # taskkill /T also ends node, the Playwright server (port 5173) and cargo.
    foreach ($x in $script:parts) {
        if (-not $x.Process.HasExited) { cmd /c "taskkill /PID $($x.Process.Id) /T /F >nul 2>&1" }
    }
}
function Wait-Part([pscustomobject]$x) {
    $x.Process.WaitForExit()
    Get-Content $x.Log, "$($x.Log).err" -ErrorAction SilentlyContinue
    Remove-Item $x.Log, "$($x.Log).err" -ErrorAction SilentlyContinue
    if ($x.Process.ExitCode -ne 0) {
        Stop-Parts
        Write-Host "[FAIL] $($x.Part) part (tools\check-part.ps1 -Part $($x.Part); output above)"
        exit 1
    }
}

function Invoke-Step {
    param([string]$Name, [string]$Dir, [scriptblock]$Action)
    Push-Location $Dir
    $sw = [Diagnostics.Stopwatch]::StartNew()
    try {
        & $Action
        if ($LASTEXITCODE -ne 0) { throw "exit code $LASTEXITCODE" }
    } catch {
        Pop-Location
        Stop-Parts
        Write-Host "[FAIL] $Name"
        Write-Host $_
        exit 1
    }
    Pop-Location
    Write-Host ("[OK] {0} ({1:N0} s)" -f $Name, $sw.Elapsed.TotalSeconds)
}

# Old builds pile up in target\ (see the script); clear them before building.
& "$root\tools\prune-target.ps1"

# fmt gates only the new crates; legacy crates are not refactored by this plan.
# clippy -D warnings gates the new crates and qm-schema (clean since Phase D).
Invoke-Step "cargo fmt (qm-service, qm-launcher, qm-site-builder)" $root { cargo fmt -p qm-service -p qm-launcher -p qm-site-builder -- --check }
Invoke-Step "cargo clippy (qm-service, qm-launcher, qm-site-builder, qm-schema)" $root { cargo clippy -p qm-service -p qm-launcher -p qm-site-builder -p qm-schema --all-targets --no-deps -- -D warnings }
# DLL-path crates: no -D warnings, so module-level deny attributes gate and legacy warnings do not.
Invoke-Step "cargo clippy (qm-core, qm-win; deny attributes)" $root { cargo clippy -p qm-core -p qm-win --no-deps }
# The site repository holds copies of the wiki, the changelog and the schemas; skipped when it is
# not next to this workspace.
Invoke-Step "site content is current (tools\sync-site.ps1)" $root { & "$root\tools\sync-site.ps1" -Check }
Start-Part ui
Start-Part release
Invoke-Step "cargo test --workspace" $root { cargo test --workspace }
foreach ($x in $script:parts) { Wait-Part $x }

# Svelte's server entry in the client bundle throws at runtime and no test catches it.
$assets = Join-Path $root "launcher-ui\dist\assets"
if (-not (Test-Path $assets)) {
    Write-Host "[FAIL] frontend bundle check: $assets is missing"
    exit 1
}
$scripts = @(Get-ChildItem $assets -Filter *.js)
if ($scripts.Count -eq 0) {
    Write-Host "[FAIL] frontend bundle check: no .js files in $assets"
    exit 1
}
$bad = $scripts |
    Where-Object { Select-String -Path $_.FullName -Pattern "is not available on the server" -SimpleMatch -Quiet }
if ($bad) {
    Write-Host "[FAIL] frontend bundle contains Svelte's server entry: $($bad.Name -join ', ')"
    exit 1
}
Write-Host "[OK] frontend bundle has no Svelte server entry"

$exe = Join-Path $root "target\release\qm-launcher.exe"
$dll = Join-Path $root "target\gate-dll\release\qm_winmm.dll"
if (-not (Test-Path $exe) -or -not (Test-Path $dll)) {
    Write-Host "[FAIL] release artifacts exist (qm-launcher.exe, qm_winmm.dll)"
    exit 1
}
Write-Host "[OK] release artifacts exist"

$size = (Get-Item $exe).Length
$mb = [math]::Round($size / 1MB, 2)
if ($size -gt $maxBytes) {
    Write-Host "[FAIL] size check: qm-launcher.exe is $mb MB (limit 37.5 MB)"
    exit 1
}
Write-Host "[OK] size check: qm-launcher.exe is $mb MB (limit 37.5 MB)"

Write-Host "[OK] All checks passed"
