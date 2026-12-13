# A part of check.ps1 that runs in its own process beside `cargo test`:
#   -Part ui       the launcher UI checks (they share no files with the Rust tests)
#   -Part release  the release builds (cargo locks target\release apart from target\debug)
# Stops at the first failure; prints an [OK] or [FAIL] line per step.
param([ValidateSet("ui", "release")][string]$Part)
$root = Split-Path $PSScriptRoot -Parent

function Step([string]$Name, [string]$Dir, [scriptblock]$Action) {
    Set-Location $Dir
    $sw = [Diagnostics.Stopwatch]::StartNew()
    & $Action
    if ($LASTEXITCODE -ne 0) {
        Write-Host "[FAIL] $Name"
        Write-Host "exit code $LASTEXITCODE"
        exit 1
    }
    Write-Host ("[OK] {0} ({1:N0} s)" -f $Name, $sw.Elapsed.TotalSeconds)
}

if ($Part -eq "ui") {
    $ui = Join-Path $root "launcher-ui"
    Step "npm run check" $ui { npm run check }
    Step "npm test" $ui { npm test }
    # Playwright builds the mock bundle into launcher-ui\dist-e2e and serves it on port 5173
    # (vite preview); that port must be free.
    # Visual baselines are valid for the Windows 11 reference environment (Segoe UI Variable);
    # on a different setup, regenerate them with: npx playwright test --update-snapshots
    Step "npm run e2e" $ui { npm run e2e }
} else {
    # The loader DLL builds in its own folder, so cargo does not queue it behind the launcher
    # (one lock per folder) and it runs during the launcher's long single-threaded link.
    $dll = Start-Process cargo -NoNewWindow -PassThru -WorkingDirectory $root `
        -ArgumentList "build --release -p qm-win --target-dir target\gate-dll"
    $null = $dll.Handle
    $sw = [Diagnostics.Stopwatch]::StartNew()
    # Must run from qm-launcher: enables custom-protocol so the frontend is embedded.
    Set-Location (Join-Path $root "crates\qm-launcher")
    $tauri = [Diagnostics.Stopwatch]::StartNew()
    cargo tauri build
    if ($LASTEXITCODE -ne 0) {
        cmd /c "taskkill /PID $($dll.Id) /T /F >nul 2>&1"
        Write-Host "[FAIL] cargo tauri build"
        exit 1
    }
    Write-Host ("[OK] cargo tauri build ({0:N0} s)" -f $tauri.Elapsed.TotalSeconds)
    $dll.WaitForExit()
    if ($dll.ExitCode -ne 0) {
        Write-Host "[FAIL] cargo build --release -p qm-win"
        exit 1
    }
    Write-Host ("[OK] cargo build --release -p qm-win (done within {0:N0} s)" -f $sw.Elapsed.TotalSeconds)
    # In-game tests load target\release\qm_winmm.dll: make it the one just checked. Cargo
    # hard-links that file to its own copy, so it is replaced, not written through.
    $shipped = Join-Path $root "target\release\qm_winmm.dll"
    Remove-Item $shipped -Force -ErrorAction SilentlyContinue
    Copy-Item (Join-Path $root "target\gate-dll\release\qm_winmm.dll") $shipped
}
exit 0
