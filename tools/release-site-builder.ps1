# Releases qm-site-builder: tags the current commit qm-site-builder-v<version> and pushes the tag,
# which starts .github/workflows/site-builder-release.yml on GitHub. The workflow tests and builds
# qm-site-builder.exe and publishes it as a pre-release with its SHA-256. This script then waits
# for the release and offers to pin it in the site repository's workflows.
#
#   release-site-builder.bat               check, ask, tag, push, wait, offer to pin
#   tools\release-site-builder.ps1 -DryRun only the checks; no tag, no push
#   ... -NoWait                            stop after the push
#   ... -SkipTests                         skip the local cargo test
#   ... -Site DIR                          the site repository, if not next to this workspace
#
# The version is the one in tools/qm-site-builder/Cargo.toml. Raise it there (and add its section
# to the site's CHANGELOG.md), commit, then run this.
param(
    [switch]$DryRun,
    [switch]$NoWait,
    [switch]$SkipTests,
    [string]$Site
)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$workspace = Split-Path $root -Parent
$repo = "Gamiseus/QuarterMaster"
$workflowFile = ".github/workflows/site-builder-release.yml"
Set-Location $root

function Fail([string]$message) {
    Write-Host ""
    Write-Host "[STOP] $message" -ForegroundColor Red
    exit 1
}

# Runs git and returns its exit code and output. Windows PowerShell turns a native command's
# redirected stderr into errors under "Stop", so this one call runs under "Continue".
function Invoke-Git {
    $ErrorActionPreference = "Continue"
    $out = & git.exe @args 2>&1
    $code = $LASTEXITCODE
    return @{ Code = $code; Out = (($out | ForEach-Object { "$_" }) -join "`n").Trim() }
}

# --- The version and the tag --------------------------------------------------------------------
$cargo = [IO.File]::ReadAllText((Join-Path $root "tools/qm-site-builder/Cargo.toml"))
if ($cargo -notmatch '(?m)^version\s*=\s*"([^"]+)"') { Fail "No version in tools/qm-site-builder/Cargo.toml." }
$version = $Matches[1]
$tag = "qm-site-builder-v$version"
$branch = (Invoke-Git rev-parse --abbrev-ref HEAD).Out
$head = (Invoke-Git rev-parse --short HEAD).Out
Write-Host "qm-site-builder $version from $branch at $head; the tag will be $tag."

# --- What the build reads must be committed -----------------------------------------------------
# The workflow builds the tagged commit, so uncommitted changes to these would not be in it.
$buildInputs = @("tools/qm-site-builder", "crates/qm-schema", "schemas", "Cargo.toml", "Cargo.lock",
    "rust-toolchain.toml", ".cargo", $workflowFile)
$dirty = (Invoke-Git status --porcelain --untracked-files=no -- @buildInputs).Out
if ($dirty) {
    Fail ("These files the builder is built from have uncommitted changes, which the release " +
        "would not contain. Commit them first:`n$dirty")
}
if ((Invoke-Git ls-tree --name-only HEAD -- $workflowFile).Out -ne $workflowFile) {
    Fail "$workflowFile is not in the commit being tagged, so the tag would start nothing. Commit it first."
}

# --- The tag must be new ------------------------------------------------------------------------
if ((Invoke-Git rev-parse -q --verify "refs/tags/$tag").Code -eq 0) {
    Fail "The tag $tag already exists here. Raise the version in tools/qm-site-builder/Cargo.toml."
}
$remote = Invoke-Git ls-remote --tags origin "refs/tags/$tag"
if ($remote.Code -ne 0) { Fail "Could not reach origin: $($remote.Out)" }
if ($remote.Out) { Fail "The tag $tag is already on GitHub. Raise the version in tools/qm-site-builder/Cargo.toml." }

# --- The site's changelog should say what the version changes -----------------------------------
if (-not $Site) {
    foreach ($name in "gamiseus.github.io", "gamiseus.githhub.io") {
        $candidate = Join-Path $workspace $name
        if (Test-Path $candidate) { $Site = $candidate; break }
    }
}
if ($Site -and (Test-Path (Join-Path $Site "CHANGELOG.md"))) {
    $log = [IO.File]::ReadAllText((Join-Path $Site "CHANGELOG.md"))
    if ($log -notmatch "(?m)^## $([regex]::Escape($version))\s*$") {
        Write-Host "[WARN] The site's CHANGELOG.md has no '## $version' section." -ForegroundColor Yellow
    }
}

# --- A local test run ---------------------------------------------------------------------------
if (-not $SkipTests) {
    Write-Host "Testing qm-site-builder (cargo test -p qm-site-builder)..."
    & cargo test -q -p qm-site-builder
    if ($LASTEXITCODE -ne 0) { Fail "cargo test failed." }
}

if ($DryRun) {
    Write-Host ""
    Write-Host "Dry run: every check passed. Without -DryRun this would tag $head as $tag and push the tag." -ForegroundColor Green
    exit 0
}

# --- Tag and push -------------------------------------------------------------------------------
Write-Host ""
$answer = Read-Host "Tag $head as $tag and push it to GitHub, which publishes the builder? Type the version ($version) to go on"
if ($answer.Trim() -ne $version) { Write-Host "Nothing done."; exit 0 }

$made = Invoke-Git tag -a $tag -m "qm-site-builder $version"
if ($made.Code -ne 0) { Fail "git tag failed: $($made.Out)" }
$pushed = Invoke-Git push origin "refs/tags/$tag"
if ($pushed.Code -ne 0) {
    Invoke-Git tag -d $tag | Out-Null
    Fail "git push failed, so the tag was removed again: $($pushed.Out)"
}
Write-Host "Pushed $tag. The build: https://github.com/$repo/actions/workflows/site-builder-release.yml" -ForegroundColor Green
if ($NoWait) { exit 0 }

# --- Wait for the release -----------------------------------------------------------------------
$hashUrl = "https://github.com/$repo/releases/download/$tag/qm-site-builder.exe.sha256"
Write-Host "Waiting for the release (usually 5 to 10 minutes; Ctrl+C stops waiting, not the build)..."
$hash = $null
$deadline = (Get-Date).AddMinutes(40)
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
while ((Get-Date) -lt $deadline) {
    try {
        $text = (Invoke-WebRequest $hashUrl -UseBasicParsing -TimeoutSec 30).Content
        if ($text -is [byte[]]) { $text = [Text.Encoding]::ASCII.GetString($text) }
        if ($text -match '^([0-9a-f]{64})') { $hash = $Matches[1]; break }
    } catch { }
    Start-Sleep -Seconds 20
    Write-Host "." -NoNewline
}
Write-Host ""
if (-not $hash) { Fail "No release after 40 minutes. See https://github.com/$repo/actions" }

Write-Host "Released: https://github.com/$repo/releases/tag/$tag" -ForegroundColor Green
Write-Host ""
Write-Host "  BUILDER_TAG: $tag"
Write-Host "  BUILDER_SHA256: $hash"

# --- Pin it in the site's workflows -------------------------------------------------------------
if (-not $Site) { Write-Host "Set those two lines in the site's build.yml and check-registration.yml."; exit 0 }
$files = @("build.yml", "check-registration.yml") | ForEach-Object { Join-Path $Site ".github/workflows/$_" } | Where-Object { Test-Path $_ }
if (-not $files) { Write-Host "No site workflows found under $Site."; exit 0 }
$answer = Read-Host "Write them into $($files.Count) workflow file(s) in $Site? (y/N)"
if ($answer -notmatch '^[yY]') { Write-Host "Not written."; exit 0 }
$utf8 = New-Object Text.UTF8Encoding($false)
foreach ($file in $files) {
    $text = [IO.File]::ReadAllText($file)
    $new = [regex]::Replace($text, '(?m)^(\s*BUILDER_TAG:\s*)\S+', "`${1}$tag")
    $new = [regex]::Replace($new, '(?m)^(\s*BUILDER_SHA256:\s*)\S+', "`${1}$hash")
    if ($new -ne $text) { [IO.File]::WriteAllText($file, $new, $utf8); Write-Host "Updated $file" }
    else { Write-Host "No BUILDER_TAG or BUILDER_SHA256 line in $file" -ForegroundColor Yellow }
}
Write-Host "Commit both files in the site repository in one commit, then push it to use the new builder."
