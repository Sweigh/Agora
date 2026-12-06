<#
.SYNOPSIS
  Build, sign and (optionally) publish an Agora release for the in-app updater.

.DESCRIPTION
  1. Builds the NSIS installer with updater artifacts, signed with your private
     key (tauri.conf.json: bundle.createUpdaterArtifacts = true, so plain
     `npm run tauri build` fails without the key - use this script).
  2. Writes latest.json (what the updater in installed copies reads).
  3. Copies installer, .sig, latest.json and a portable folder to the publish folder.
  4. With -Publish: creates GitHub release v<version> on the source repo
     (Sweigh/Agora, must be public) and uploads the installer, signature and
     latest.json. Then posts the same latest.json as release v<version> on the
     old releases repo (-FeedRepo, Sweigh/Agora-releases): copies of Agora up to
     0.11.x only know that repo's address, and the latest.json there points at
     the installer on the source repo. Installed Agoras see the update on their
     next start (endpoint: releases/latest/download/latest.json).

  Bump the version first (package.json, src-tauri/Cargo.toml, src-tauri/tauri.conf.json)
  and commit it.

.EXAMPLE
  .\scripts\release.ps1 -Notes "Fixes PoE2 tier badges"
  .\scripts\release.ps1 -NotesFile notes.md -Publish
#>
param(
    [string]$Notes = "",
    [string]$NotesFile = "",
    [switch]$Publish,
    [string]$KeyPath = (Join-Path $env:USERPROFILE ".tauri\agora-updater.key"),
    [string]$Repo = "Sweigh/Agora",
    [string]$FeedRepo = "Sweigh/Agora-releases",
    [string]$PublishDir = (Join-Path $env:USERPROFILE "projects\New folder\Agora\publish")
)

$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
Set-Location $root

$conf = Get-Content "src-tauri/tauri.conf.json" -Raw | ConvertFrom-Json
$version = $conf.version
# -Encoding UTF8: Windows PowerShell 5.1 reads a BOM-less file as ANSI, which
# garbled the arrow in "Settings -> Display" in the 0.5.0 notes
if ($NotesFile) { $Notes = Get-Content $NotesFile -Raw -Encoding UTF8 }
if (-not $Notes) { $Notes = "Agora $version" }
Write-Host "Agora $version -> $Repo" -ForegroundColor Cyan

# ---- The repo installs download from must be public ----
# A private repo's release files need a GitHub login: installs and updates
# would fail. Help's report links also point at Sweigh/Agora's issues.
if ($Publish) {
    $visibility = (gh repo view $Repo --json visibility -q .visibility)
    if ($LASTEXITCODE -ne 0) { throw "Couldn't read $Repo with gh (gh auth status?)" }
    if ($visibility -ne "PUBLIC") {
        throw "$Repo is $visibility. Installs and updates can't download from a private repo: make it public first."
    }
}

# ---- oo2core.dll isn't in the repo (proprietary): the installer needs it ----
# Without it Agora.Json.exe can't read the game files (no bases, mods, tiers).
if (-not (Test-Path "src-tauri/resources/tools/oo2core.dll")) {
    throw "src-tauri/resources/tools/oo2core.dll is missing (not in git; see README 'Building'). Not building."
}

# ---- Signing key (never committed; see CLAUDE.md "In-App Updater") ----
if (-not (Test-Path $KeyPath)) { throw "Signing key not found: $KeyPath (run: npx tauri signer generate -w `"$KeyPath`")" }
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content $KeyPath -Raw
if (-not $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD) {
    $secure = Read-Host "Signing key password" -AsSecureString
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = [Runtime.InteropServices.Marshal]::PtrToStringAuto(
        [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure))
}

# ---- No personal paths in the binary ----
# rustc writes each crate's source path (e.g. <home>\.cargo\registry\...) into
# panic messages; remap the home folder so the Windows user name never ships.
$oldRustFlags = $env:RUSTFLAGS
$env:RUSTFLAGS = (("--remap-path-prefix=$env:USERPROFILE=~ " + $oldRustFlags).Trim())

try {
    npm run tauri build
    if ($LASTEXITCODE -ne 0) { throw "tauri build failed ($LASTEXITCODE)" }
}
finally {
    Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY -ErrorAction SilentlyContinue
    Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD -ErrorAction SilentlyContinue
    if ($oldRustFlags) { $env:RUSTFLAGS = $oldRustFlags } else { Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue }
}

$builtExe = Join-Path $root "src-tauri\target\release\agoratauri.exe"
if (Test-Path $builtExe) {
    $text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($builtExe))
    $userDir = "\Users\" + $env:USERNAME + "\"
    if ($text.IndexOf($userDir, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        throw "The built exe still contains '$userDir' (a personal path). Not publishing."
    }
}

# ---- Artifacts ----
$nsis = "src-tauri/target/release/bundle/nsis"
$installerName = "Agora_${version}_x64-setup.exe"
$installer = Join-Path $nsis $installerName
$sig = "$installer.sig"
foreach ($f in $installer, $sig) { if (-not (Test-Path $f)) { throw "Missing build output: $f" } }

$latest = [ordered]@{
    version   = $version
    notes     = $Notes.Trim()
    pub_date  = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    platforms = [ordered]@{
        "windows-x86_64" = [ordered]@{
            signature = (Get-Content $sig -Raw).Trim()
            url       = "https://github.com/$Repo/releases/download/v$version/$installerName"
        }
    }
}
$latestPath = Join-Path (Resolve-Path $nsis).Path "latest.json"
[IO.File]::WriteAllText($latestPath, ($latest | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding $false))

# ---- Publish folder (installer, sig, latest.json, portable) ----
New-Item -ItemType Directory -Force $PublishDir | Out-Null
Copy-Item $installer, $sig, $latestPath $PublishDir -Force
$portable = Join-Path $PublishDir "Agora_${version}_portable"
New-Item -ItemType Directory -Force (Join-Path $portable "resources\tools") | Out-Null
Copy-Item "src-tauri/target/release/agoratauri.exe" (Join-Path $portable "Agora.exe") -Force
Copy-Item "src-tauri/resources/tools/*" (Join-Path $portable "resources\tools") -Force
Write-Host "Published to $PublishDir" -ForegroundColor Green

# ---- GitHub release (public) ----
if ($Publish) {
    # Notes go through a file: Windows PowerShell 5.1 doesn't escape double
    # quotes in native-command arguments, so `--notes $Notes` with a quote in
    # the notes split them into words that gh took as asset files
    # ("no matches found for `at`", v0.4.0).
    $notesTmp = Join-Path ([IO.Path]::GetTempPath()) "agora-release-notes-$version.md"
    [IO.File]::WriteAllText($notesTmp, $Notes.Trim(), (New-Object Text.UTF8Encoding $false))
    try {
        gh release create "v$version" --repo $Repo --title "Agora $version" --notes-file $notesTmp $installer $sig $latestPath
        if ($LASTEXITCODE -ne 0) { throw "gh release create failed ($LASTEXITCODE)" }
    }
    finally {
        Remove-Item $notesTmp -ErrorAction SilentlyContinue
    }
    Write-Host "Released v$version on https://github.com/$Repo/releases" -ForegroundColor Green

    # ---- Update feed for copies that only know the old releases repo ----
    if ($FeedRepo -and $FeedRepo -ne $Repo) {
        $feedNotes = Join-Path ([IO.Path]::GetTempPath()) "agora-feed-notes-$version.md"
        [IO.File]::WriteAllText($feedNotes, "Update feed for copies of Agora up to 0.11.x. Agora is released on https://github.com/$Repo/releases.", (New-Object Text.UTF8Encoding $false))
        try {
            gh release create "v$version" --repo $FeedRepo --title "Agora $version" --notes-file $feedNotes $latestPath
            if ($LASTEXITCODE -ne 0) { throw "gh release create on $FeedRepo failed ($LASTEXITCODE): older copies won't see v$version until it's posted there" }
        }
        finally {
            Remove-Item $feedNotes -ErrorAction SilentlyContinue
        }
        Write-Host "Posted latest.json on https://github.com/$FeedRepo/releases (update feed for older copies)" -ForegroundColor Green
    }
} else {
    Write-Host "Not uploaded. Re-run with -Publish to create the GitHub release." -ForegroundColor Yellow
}
