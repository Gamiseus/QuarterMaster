# Builds what a QuarterMaster release holds, into target\release\dist:
#   QuarterMaster_<version>_x64-setup.exe   the installer (recommended download)
#   QuarterMaster_<version>.zip             the portable copy (launcher, loader, qm.exe); launchers also update from it
#   QuarterMaster_<version>.zip.sig         its ed25519 signature; launchers refuse an update without it.
#                                           Only with the maintainer's release key: without it everything
#                                           else is built, unsigned (fine for a fork or a local test).
#   QuarterMaster_<version>.zip.sha256      for people checking the download by hand
#   QuarterMaster_<version>_language_<code>.zip  one per language in languages\; launchers and the installer
#                                           download them from the release and check them against the
#                                           SHA-256 they were built with, so all come from one build.
#   built-from.txt                          what the files were built from, as git's hash of the whole tree;
#                                           not for the release, whose script compares it with the commit
# Run check.ps1 first: this script only builds.
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$launcher = Join-Path $root "crates\qm-launcher"
$release = Join-Path $root "target\release"
$dist = Join-Path $release "dist"

# The release key is kept outside every repository (tools/qm-release-sign made it).
$key = if ($env:QM_RELEASE_KEY) { $env:QM_RELEASE_KEY } else { Join-Path (Split-Path $root -Parent) "release-keys\quartermaster-update.key" }
$signed = Test-Path $key
if (-not $signed) {
    Write-Host "[WARN] No release key at $key (set QM_RELEASE_KEY for another path): the files are built unsigned, and launchers will not update from them."
}

$conf = Get-Content (Join-Path $launcher "tauri.conf.json") -Raw | ConvertFrom-Json
$version = $conf.version

function Invoke-Native {
    param([string]$Name, [string]$Dir, [scriptblock]$Action)
    Push-Location $Dir
    try {
        & $Action
        if ($LASTEXITCODE -ne 0) { throw "$Name failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
    Write-Host "[OK] $Name"
}

# Emptied before anything is built: a file in it is always from this build, and a release started too
# early finds nothing to upload.
if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }
New-Item -ItemType Directory -Path $dist | Out-Null

# The launcher embeds the English texts, and the loader and qm.exe the packs' checksums.
Invoke-Native "texts for translators (npm run locales)" (Join-Path $root "launcher-ui") { npm run locales }

if (Test-Path (Join-Path $root ".git")) {
    # On a copy of git's index, so nothing gets staged.
    $env:GIT_INDEX_FILE = Join-Path $env:TEMP "qm-built-from-$PID"
    try {
        Invoke-Native "what this is built from (built-from.txt)" $root {
            git read-tree HEAD
            git -c core.safecrlf=false add -A
            [System.IO.File]::WriteAllText((Join-Path $dist "built-from.txt"), (git write-tree))
        }
    } finally {
        Remove-Item $env:GIT_INDEX_FILE -ErrorAction SilentlyContinue
        $env:GIT_INDEX_FILE = $null
    }
}

Invoke-Native "loader (qm_winmm.dll)" $root { cargo build --release -p qm-win }
Invoke-Native "command-line tool (qm.exe)" $root { cargo build --release -p qm-cli }
# Must run from qm-launcher: enables custom-protocol so the frontend is embedded.
Invoke-Native "launcher and installer" $launcher { cargo tauri build --config tauri.installer.conf.json }

$exe = Join-Path $release "qm-launcher.exe"
$dll = Join-Path $release "qm_winmm.dll"
$cli = Join-Path $release "qm.exe"
$portable = Join-Path $launcher "installer\portable.txt"
$setup = Get-ChildItem (Join-Path $release "bundle\nsis") -Filter "QuarterMaster_${version}_*-setup.exe" |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $setup) { throw "The installer was not built (target\release\bundle\nsis)." }

Copy-Item $setup.FullName (Join-Path $dist $setup.Name)

$zip = Join-Path $dist "QuarterMaster_$version.zip"
Compress-Archive -Path $exe, $dll, $cli, $portable -DestinationPath $zip -CompressionLevel Optimal
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
# No BOM and no path: the launcher reads the first word.
[System.IO.File]::WriteAllText("$zip.sha256", "$hash  QuarterMaster_$version.zip`n")
Invoke-Native "language packs" $root { & $cli language pack (Join-Path $root "languages") $dist }
if ($signed) {
    Invoke-Native "signature (.zip.sig)" $root { cargo run -q --release -p qm-release-sign -- sign $zip --key $key }
}

Write-Host ""
Write-Host "Release files for v$version in ${dist}:"
Get-ChildItem $dist | ForEach-Object { Write-Host ("  {0}  ({1:N1} MB)" -f $_.Name, ($_.Length / 1MB)) }
if (-not $signed) { Write-Host "[WARN] UNSIGNED: no .zip.sig, so launchers will not install this as an update." }
