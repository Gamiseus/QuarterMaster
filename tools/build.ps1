# Builds QuarterMaster. Run it through build.bat in the folder above:
#
#   build            a release: installer, portable zip and language packs, in dist\
#   build programs   only the programs, in target\release\ (qm-launcher.exe, qm.exe, qm_winmm.dll)
#   build dev        starts the launcher from source; the window follows edits in launcher-ui\
#   build test       runs the tests
#   build site       the program that builds the website, target\release\qm-site-builder.exe
#   build clean      deletes everything the commands above made
#
# The version is in Cargo.toml, under [workspace.package]. Nothing else has to be edited for a
# release: the texts for translators, the editor schemas, the launcher's bindings.ts and the
# installer's language list are written again by every build.
#
# Optional settings, as environment variables:
#   QM_GAME_DIR      the game's folder: the new loader is copied there as winmm.dll
#   QM_RELEASE_KEY   the key that signs updates. Without it everything is built, unsigned; the
#                    programs work, but launchers do not take them as an update.
param([ValidateSet("release", "programs", "dev", "test", "site", "clean")][string]$Command = "release")
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$ui = Join-Path $root "launcher-ui"
$launcher = Join-Path $root "crates\qm-launcher"
$target = Join-Path $root "target"
$out = Join-Path $target "release"
$dist = Join-Path $root "dist"
$tauriVersion = "2.12.4"
$total = [Diagnostics.Stopwatch]::StartNew()

function Stop-Build([string]$message) {
    Write-Host "[STOP] $message" -ForegroundColor Red
    exit 1
}

function Step([string]$Name, [string]$Dir, [scriptblock]$Action) {
    Write-Host "[....] $Name"
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Push-Location $Dir
    try {
        $global:LASTEXITCODE = 0
        & $Action
        if ($LASTEXITCODE -ne 0) { Stop-Build "$Name failed (exit code $LASTEXITCODE). The lines above say why." }
    } finally {
        Pop-Location
    }
    Write-Host ("[ OK ] {0} ({1:N0} s)" -f $Name, $clock.Elapsed.TotalSeconds) -ForegroundColor Green
}

function Test-Tools {
    $missing = @()
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        $missing += "Rust: https://rustup.rs (the right version is then fetched by itself)"
    }
    if (-not (Get-Command node -ErrorAction SilentlyContinue)) {
        $missing += "Node.js 20 or newer: https://nodejs.org"
    }
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    $vc = if (Test-Path $vswhere) {
        & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    }
    if (-not $vc) {
        $missing += "Visual Studio Build Tools with 'Desktop development with C++': https://visualstudio.microsoft.com/visual-cpp-build-tools/"
    }
    if ($missing) { Stop-Build ("Install these first, then open a new window and run build again:`n  " + ($missing -join "`n  ")) }
}

function Install-Packages {
    $installed = Join-Path $ui "node_modules\.package-lock.json"
    $lock = Join-Path $ui "package-lock.json"
    if ((Test-Path $installed) -and (Get-Item $installed).LastWriteTime -ge (Get-Item $lock).LastWriteTime) { return }
    Step "Launcher packages" $ui { npm ci --no-audit --no-fund }
    (Get-Item $installed).LastWriteTime = Get-Date
}

# Tauri's command: the installed one, or else the ready-made one from npm.
function Invoke-Tauri {
    if (Get-Command cargo-tauri -ErrorAction SilentlyContinue) { cargo tauri @args }
    else { npx --yes "@tauri-apps/cli@$tauriVersion" @args }
}

# The files a build writes from the Rust sources, and the launcher's pages are made from.
function Get-Generated {
    $files = @(Get-Item (Join-Path $ui "src\lib\bindings.ts")) + @(Get-ChildItem (Join-Path $root "schemas") -Filter *.json)
    ($files | ForEach-Object { (Get-FileHash $_.FullName).Hash }) -join " "
}

# The key that signs updates; nothing where there is none.
function Get-ReleaseKey {
    $key = if ($env:QM_RELEASE_KEY) { $env:QM_RELEASE_KEY } else { Join-Path (Split-Path $root -Parent) "release-keys\quartermaster-update.key" }
    if (Test-Path $key) { $key }
}

function Build-Programs {
    $signer = if (Get-ReleaseKey) { "-p", "qm-release-sign" } else { @() }
    Step "Texts" $ui { npm run --silent locales }
    $before = Get-Generated
    foreach ($round in 1, 2) {
        Step "Launcher pages" $ui { npm run --silent build -- --logLevel warn }
        # One command, so what the programs share is compiled once.
        Step "Programs" $root {
            cargo build --release -p qm-win -p qm-cli -p qm-launcher @signer --features qm-launcher/custom-protocol
        }
        Step "Schemas and bindings" $root {
            & "$out\qm.exe" schema --out schemas | Out-Null
            if ($LASTEXITCODE -ne 0) { return }
            $p = Start-Process "$out\qm-launcher.exe" -ArgumentList "--write-bindings", "`"$ui\src\lib\bindings.ts`"" -PassThru -Wait
            $global:LASTEXITCODE = $p.ExitCode
        }
        $after = Get-Generated
        if ($after -eq $before) { break }
        # A change in Rust reached the files the pages use: once more, with them.
        $before = $after
    }
}

function Build-Packages([string]$version) {
    New-Item -ItemType Directory $dist -Force | Out-Null
    Get-ChildItem $dist -File | Where-Object { $_.Name -like "QuarterMaster_*" -or $_.Name -eq "built-from.txt" } | Remove-Item -Force

    Step "Installer" $launcher { Invoke-Tauri bundle --config tauri.installer.conf.json }
    $setup = "QuarterMaster_${version}_x64-setup.exe"
    Copy-Item (Join-Path $out "bundle\nsis\$setup") $dist

    $zip = Join-Path $dist "QuarterMaster_$version.zip"
    Step "Portable zip and language packs" $root {
        Compress-Archive -DestinationPath $zip -Path "$out\qm-launcher.exe", "$out\qm.exe", "$out\qm_winmm.dll", "$launcher\installer\portable.txt"
        $hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
        # No byte-order mark and no path: the launcher reads the first word.
        [IO.File]::WriteAllText("$zip.sha256", "$hash  QuarterMaster_$version.zip`n")
        & "$out\qm.exe" language pack languages $dist
    }

    $key = Get-ReleaseKey
    if ($key) {
        Step "Signature" $root { & "$out\qm-release-sign.exe" sign $zip --key $key }
    } else {
        Write-Host "[NOTE] No release key, so the update is unsigned. That is fine unless you publish for everyone's launcher."
    }

    # What this was built from, as git's hash of the whole folder; the release script compares it
    # with the commit it publishes. On a copy of git's index, so nothing gets staged.
    if (Test-Path (Join-Path $root ".git")) {
        $env:GIT_INDEX_FILE = Join-Path $env:TEMP "qm-built-from-$PID"
        try {
            Step "Source stamp" $root {
                git read-tree HEAD
                git -c core.safecrlf=false add -A
                [IO.File]::WriteAllText((Join-Path $dist "built-from.txt"), (git write-tree))
            }
        } finally {
            Remove-Item $env:GIT_INDEX_FILE -ErrorAction SilentlyContinue
            $env:GIT_INDEX_FILE = $null
        }
    }
}

# Empties target\, but for target\release\qm-data: the profiles and saves of whoever ran the launcher
# from there.
function Clear-Target {
    if (-not (Test-Path $target)) { return }
    Get-ChildItem $target -Force | Where-Object { $_.Name -ne "release" } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
    if (Test-Path $out) { Get-ChildItem $out -Force | Where-Object { $_.Name -ne "qm-data" } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue }
}

# Cargo never deletes builds it stopped using, so target\ is cleared when the Rust version changed
# or it has grown past $maxGB. Not while another cargo runs.
function Clear-OldBuilds([int]$maxGB = 25) {
    if (-not (Test-Path $target) -or (Get-Process cargo, rustc -ErrorAction SilentlyContinue)) { return }
    Push-Location $root
    $rust = (rustc -vV | Out-String).Trim()
    Pop-Location
    $stamp = Join-Path $target ".qm-toolchain"
    $known = if (Test-Path $stamp) { [IO.File]::ReadAllText($stamp).Trim() } else { $rust }
    $bytes = 0
    foreach ($f in (New-Object IO.DirectoryInfo $target).EnumerateFiles("*", "AllDirectories")) { $bytes += $f.Length }
    if ($known -ne $rust -or $bytes -gt $maxGB * 1GB) {
        Write-Host ("[NOTE] Clearing old builds in target\ ({0:N0} GB); this build starts from nothing." -f ($bytes / 1GB))
        Clear-Target
    }
    New-Item -ItemType Directory $target -Force | Out-Null
    [IO.File]::WriteAllText($stamp, $rust)
}

# Runs commands side by side and shows what each said when it ends.
function Invoke-Together([object[]]$Jobs) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $running = foreach ($j in $Jobs) {
        $log = Join-Path $env:TEMP "qm-$PID-$($j.Name -replace '\W', '-').log"
        $p = Start-Process cmd -NoNewWindow -PassThru -WorkingDirectory $j.Dir -ArgumentList "/c $($j.Run) > `"$log`" 2>&1"
        $null = $p.Handle  # PowerShell 5.1 has no ExitCode unless the handle was read
        [pscustomobject]@{ Name = $j.Name; Process = $p; Log = $log }
    }
    $failed = @()
    foreach ($r in $running) {
        $r.Process.WaitForExit()
        if ($r.Process.ExitCode -eq 0) {
            Write-Host ("[ OK ] {0} (within {1:N0} s)" -f $r.Name, $clock.Elapsed.TotalSeconds) -ForegroundColor Green
        } else {
            Get-Content $r.Log -Encoding UTF8
            Write-Host "[FAIL] $($r.Name)" -ForegroundColor Red
            $failed += $r.Name
        }
        Remove-Item $r.Log -ErrorAction SilentlyContinue
    }
    if ($failed) { Stop-Build "Failed: $($failed -join ', '). What each said is above." }
}

if ($Command -eq "clean") {
    Write-Host "Deleting the builds in target"
    Clear-Target
    $made = "launcher-ui\dist", "launcher-ui\.dist-build", "launcher-ui\dist-e2e", "launcher-ui\test-results",
        "launcher-ui\playwright-report", "crates\qm-launcher\gen"
    foreach ($d in $made) {
        $path = Join-Path $root $d
        if (-not (Test-Path $path)) { continue }
        Write-Host "Deleting $d"
        Remove-Item $path -Recurse -Force -ErrorAction SilentlyContinue
        if (Test-Path $path) { Stop-Build "$d could not be deleted: close the program that uses files in it." }
    }
    if (Test-Path $dist) { Get-ChildItem $dist -File | Where-Object { $_.Name -like "QuarterMaster_*" -or $_.Name -eq "built-from.txt" } | Remove-Item -Force }
    exit 0
}

Test-Tools
if ($Command -eq "site") {
    Step "Site builder" $root { cargo build --release -p qm-site-builder }
    Write-Host "target\release\qm-site-builder.exe"
    exit 0
}
Install-Packages
if ($Command -eq "dev") {
    Push-Location $launcher
    try { Invoke-Tauri dev } finally { Pop-Location }
    exit $LASTEXITCODE
}
if ($Command -eq "test") {
    Invoke-Together @(
        @{ Name = "Rust tests"; Dir = $root; Run = "cargo test --workspace --quiet" },
        @{ Name = "Launcher types"; Dir = $ui; Run = "npm run --silent check" },
        @{ Name = "Launcher tests"; Dir = $ui; Run = "npm test --silent" },
        @{ Name = "Every page opens"; Dir = $ui; Run = "npm run --silent e2e" }
    )
    exit 0
}

if ([IO.File]::ReadAllText((Join-Path $root "Cargo.toml")) -notmatch '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"') {
    Stop-Build "Cargo.toml has no version under [workspace.package]."
}
$version = $Matches[1]
Write-Host "QuarterMaster $version"
Clear-OldBuilds
Build-Programs
if ($Command -eq "release") { Build-Packages $version }

if ($env:QM_GAME_DIR) {
    if (-not (Test-Path (Join-Path $env:QM_GAME_DIR "mnb.exe"))) { Write-Host "[NOTE] QM_GAME_DIR has no mnb.exe, so the loader was not copied: $env:QM_GAME_DIR" }
    else {
        try { Copy-Item "$out\qm_winmm.dll" (Join-Path $env:QM_GAME_DIR "winmm.dll") -Force; Write-Host "Loader copied to $env:QM_GAME_DIR" }
        catch { Write-Host "[NOTE] The loader was not copied to the game: is the game running?" }
    }
}
# For whoever also keeps the website's repository next to this one.
& (Join-Path $PSScriptRoot "sync-site.ps1") -Quiet

Write-Host ""
Write-Host ("QuarterMaster {0} is built ({1:N0} s)." -f $version, $total.Elapsed.TotalSeconds) -ForegroundColor Green
if ($Command -eq "release") {
    Get-ChildItem $dist -File | ForEach-Object { Write-Host ("  dist\{0}  ({1:N1} MB)" -f $_.Name, ($_.Length / 1MB)) }
} else {
    Write-Host "  target\release\: qm-launcher.exe, qm.exe, qm_winmm.dll"
}
exit 0
