<#
.SYNOPSIS
    Assembles the portable Max Player folder and zip from a release build.

.DESCRIPTION
    The NSIS installer is produced by `tauri build`. This script gathers the
    raw executable, its companion DLLs (notably WebView2Loader.dll), the
    bundled mpv/VLC engine trees and documentation into a portable folder,
    then zips it.

.PARAMETER ReleaseDir
    Directory containing max-player.exe. Defaults to the GNU target used by
    this repository, then the normal Cargo release directory.

.PARAMETER NoZip
    Only assemble the folder; do not create the zip archive.
#>
[CmdletBinding()]
param(
    [string]$ReleaseDir,
    [switch]$NoZip
)

$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $PSScriptRoot
$Conf = Get-Content (Join-Path $RepoRoot 'src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json
$Version = $Conf.version

if (-not $ReleaseDir) {
    $candidates = @(
        $(if ($env:CARGO_TARGET_DIR) { Join-Path $env:CARGO_TARGET_DIR 'x86_64-pc-windows-gnu\release' }),
        (Join-Path $RepoRoot 'src-tauri\target\x86_64-pc-windows-gnu\release'),
        (Join-Path $RepoRoot 'src-tauri\target\release')
    ) | Where-Object { $_ }
    $ReleaseDir = $candidates | Where-Object { Test-Path (Join-Path $_ 'max-player.exe') } | Select-Object -First 1
}

if (-not $ReleaseDir -or -not (Test-Path (Join-Path $ReleaseDir 'max-player.exe'))) {
    throw "max-player.exe was not found. Build first (tauri build --bundles nsis) or pass -ReleaseDir."
}

$DistRoot = Join-Path $RepoRoot 'dist'
$FolderName = "Max-Player-$Version-win64-portable"
$OutDir = Join-Path $DistRoot $FolderName
New-Item -ItemType Directory -Force -Path $DistRoot | Out-Null
if (Test-Path $OutDir) { Remove-Item -Recurse -Force $OutDir }
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Copy-Item (Join-Path $ReleaseDir 'max-player.exe') (Join-Path $OutDir 'Max-Player.exe') -Force
Get-ChildItem -Path $ReleaseDir -Filter '*.dll' -File | ForEach-Object {
    Copy-Item $_.FullName (Join-Path $OutDir $_.Name) -Force
}

$EnginesSource = Join-Path $RepoRoot 'src-tauri\resources\engines'
if (-not (Test-Path (Join-Path $EnginesSource 'mpv\mpv.exe')) -or
    -not (Test-Path (Join-Path $EnginesSource 'vlc\vlc.exe'))) {
    throw 'Engines are missing. Run scripts/fetch-engines.ps1 first.'
}
Copy-Item $EnginesSource (Join-Path $OutDir 'engines') -Recurse -Force

Copy-Item (Join-Path $RepoRoot 'README.md') $OutDir -Force
Copy-Item (Join-Path $RepoRoot 'LICENSE') $OutDir -Force
Copy-Item (Join-Path $RepoRoot 'THIRD_PARTY_NOTICES.md') $OutDir -Force
New-Item -ItemType Directory -Force -Path (Join-Path $OutDir 'docs') | Out-Null
Copy-Item (Join-Path $RepoRoot 'docs\FEATURES.md') (Join-Path $OutDir 'docs\') -Force

if (-not $NoZip) {
    $Zip = Join-Path $DistRoot "$FolderName.zip"
    if (Test-Path $Zip) { Remove-Item $Zip -Force }
    Compress-Archive -Path $OutDir -DestinationPath $Zip -CompressionLevel Optimal
    Write-Host "Portable zip: $Zip"
}

Write-Host "Portable folder: $OutDir"
Get-ChildItem $OutDir | Select-Object Name, Length | Format-Table -AutoSize
