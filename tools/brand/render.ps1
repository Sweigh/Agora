<#
.SYNOPSIS
  Render Agora's brand images (README banner, GitHub social preview) from the
  HTML in this folder with Microsoft Edge in headless mode.

.DESCRIPTION
  banner.html          -> docs/images/banner.png            (1600x480, top of the README)
  social-preview.html  -> docs/images/social-preview.png    (1280x640; upload it on GitHub:
                          Settings > General > Social preview, no API for it)
  The project page (site/) uses copies: site/og.png = the social preview.
#>
$ErrorActionPreference = "Stop"
$here = $PSScriptRoot
$root = Split-Path (Split-Path $here -Parent) -Parent
$edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
if (-not (Test-Path $edge)) { $edge = "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe" }
if (-not (Test-Path $edge)) { throw "Microsoft Edge not found" }

$out = Join-Path $root "docs\images"
New-Item -ItemType Directory -Force $out | Out-Null

$jobs = @(
    @{ src = "banner.html";         png = "banner.png";         w = 1600; h = 480 },
    @{ src = "social-preview.html"; png = "social-preview.png"; w = 1280; h = 640 }
)
foreach ($j in $jobs) {
    $url = "file:///" + ((Join-Path $here $j.src) -replace '\\', '/')
    $png = Join-Path $out $j.png
    $profileDir = Join-Path ([IO.Path]::GetTempPath()) "agora-brand-edge"
    & $edge --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 `
        "--user-data-dir=$profileDir" "--window-size=$($j.w),$($j.h)" `
        "--virtual-time-budget=3000" "--screenshot=$png" $url | Out-Null
    if (-not (Test-Path $png)) { throw "Edge didn't write $png" }
    Write-Host "Rendered $png"
}
Copy-Item (Join-Path $out "social-preview.png") (Join-Path $root "site\og.png") -Force -ErrorAction SilentlyContinue
