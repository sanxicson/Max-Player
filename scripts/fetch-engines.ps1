<#
.SYNOPSIS
    Downloads the playback engines Max Player bundles: mpv (shinchiro build) and VLC.

.DESCRIPTION
    Engine binaries are not stored in git (mpv.exe alone is > 100 MB and the VLC
    tree is ~190 MB). Run this script once before `tauri build`, or let the
    GitHub Actions release workflow run it for you.

    The script is idempotent: existing extracted engines are skipped unless -Force
    is passed.

.PARAMETER Force
    Re-download and re-extract even if the engine already exists.

.PARAMETER SevenZip
    Path to a 7-Zip executable. Auto-detected from PATH, C:\tools\7zip and the
    usual Program Files locations when omitted.
#>
[CmdletBinding()]
param(
    [switch]$Force,
    [string]$SevenZip
)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

# Keep these in sync with docs and the README. The mpv build is pinned so
# releases are reproducible; bump the tag/asset name together.
$MpvTag = '20261210'
$MpvAsset = 'mpv-x86_64-20261210-git-afd386480c.7z'
$MpvUrl = "https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/$MpvTag/$MpvAsset"

$VlcVersion = '3.0.24'
# download.videolan.org is the canonical release host. get.videolan.org is a
# mirror redirector and has occasionally returned an error page in CI, so keep
# it as a fallback after checksum verification.
$VlcUrls = @(
    "https://download.videolan.org/pub/videolan/vlc/$VlcVersion/win64/vlc-$VlcVersion-win64.zip",
    "https://get.videolan.org/vlc/$VlcVersion/win64/vlc-$VlcVersion-win64.zip",
    "https://ftp.fau.de/videolan/vlc/$VlcVersion/win64/vlc-$VlcVersion-win64.zip"
)
$VlcSha256 = 'fcf30850371ad10c9373cc4f0f4501e7dee49e3e9ae9f20c72fb2661a1ca6323' # official vlc-3.0.24-win64.zip

$RepoRoot = Split-Path -Parent $PSScriptRoot
$EnginesDir = Join-Path $RepoRoot 'src-tauri\resources\engines'
$MpvDir = Join-Path $EnginesDir 'mpv'
$VlcDir = Join-Path $EnginesDir 'vlc'
$CacheDir = Join-Path $env:TEMP 'maxplayer-engines'

function Find-SevenZip {
    param([string]$Hint)
    $candidates = @()
    if ($Hint) { $candidates += $Hint }
    $cmd = Get-Command '7z.exe', '7za.exe', '7zr.exe' -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($cmd) { $candidates += $cmd.Source }
    $candidates += 'C:\tools\7zip\7zr.exe'
    $candidates += 'C:\Program Files\7-Zip\7z.exe'
    $candidates += 'C:\Program Files (x86)\7-Zip\7z.exe'
    foreach ($c in $candidates) {
        if ($c -and (Test-Path -LiteralPath $c)) { return $c }
    }
    return $null
}

function Get-Download {
    param([string]$Url, [string]$Destination)
    if ((Test-Path -LiteralPath $Destination) -and ((Get-Item -LiteralPath $Destination).Length -gt 0)) {
        Write-Host "  cached: $(Split-Path -Leaf $Destination)"
        return
    }
    Write-Host "  downloading $Url"
    Invoke-WebRequest -Uri $Url -OutFile $Destination -UseBasicParsing
}

New-Item -ItemType Directory -Force -Path $EnginesDir, $CacheDir | Out-Null

# ---------------------------------------------------------------- mpv ------
$mpvExe = Join-Path $MpvDir 'mpv.exe'
if ($Force -or -not (Test-Path -LiteralPath $mpvExe)) {
    Write-Host 'Fetching mpv ...'
    $sevenZip = Find-SevenZip -Hint $SevenZip
    if (-not $sevenZip) {
        throw '7-Zip was not found. Install 7-Zip or pass -SevenZip <path to 7z.exe/7zr.exe>.'
    }
    $archive = Join-Path $CacheDir $MpvAsset
    Get-Download -Url $MpvUrl -Destination $archive

    $extract = Join-Path $CacheDir 'mpv-extract'
    if (Test-Path -LiteralPath $extract) { Remove-Item -Recurse -Force -LiteralPath $extract }
    New-Item -ItemType Directory -Force -Path $extract | Out-Null
    & $sevenZip x $archive "-o$extract" -y | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "7-Zip failed to extract $archive (exit $LASTEXITCODE)." }

    New-Item -ItemType Directory -Force -Path $MpvDir | Out-Null
    foreach ($name in @('mpv.exe', 'mpv.com', 'd3dcompiler_43.dll', 'manual.pdf', 'mpv')) {
        $src = Join-Path $extract $name
        if (Test-Path -LiteralPath $src) {
            Copy-Item -LiteralPath $src -Destination (Join-Path $MpvDir $name) -Recurse -Force
        }
    }
    if (-not (Test-Path -LiteralPath $mpvExe)) { throw 'mpv.exe was not found in the downloaded archive.' }
    Write-Host "  mpv ready: $mpvExe"
} else {
    Write-Host "mpv already present: $mpvExe"
}

# ---------------------------------------------------------------- VLC ------
$vlcExe = Join-Path $VlcDir 'vlc.exe'
if ($Force -or -not (Test-Path -LiteralPath $vlcExe)) {
    Write-Host 'Fetching VLC ...'
    $archive = Join-Path $CacheDir "vlc-$VlcVersion-win64.zip"
    $expectedHash = $VlcSha256.ToLowerInvariant()
    $archiveValid = $false

    if ((Test-Path -LiteralPath $archive) -and $VlcSha256 -match '^[0-9a-f]{64}$') {
        $existingHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash.ToLowerInvariant()
        $archiveValid = ($existingHash -eq $expectedHash)
        if (-not $archiveValid) { Remove-Item -Force -LiteralPath $archive }
    }

    if (-not $archiveValid) {
        $lastError = $null
        foreach ($url in $VlcUrls) {
            try {
                Write-Host "  downloading $url"
                if (Test-Path -LiteralPath $archive) { Remove-Item -Force -LiteralPath $archive }
                Invoke-WebRequest -Uri $url -OutFile $archive -UseBasicParsing
                if ($VlcSha256 -notmatch '^[0-9a-f]{64}$') {
                    Write-Warning 'VLC SHA-256 pin is missing; skipping checksum verification.'
                    $archiveValid = $true
                    break
                }
                $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $archive).Hash.ToLowerInvariant()
                if ($hash -eq $expectedHash) {
                    $archiveValid = $true
                    break
                }
                Write-Warning "Checksum mismatch from $url (got $hash); trying next mirror."
                Remove-Item -Force -LiteralPath $archive -ErrorAction SilentlyContinue
            } catch {
                $lastError = $_
                Write-Warning "Download failed from $url : $($_.Exception.Message)"
            }
        }
        if (-not $archiveValid) {
            throw "Could not download a verified VLC $VlcVersion archive. Last error: $lastError"
        }
    }

    $extract = Join-Path $CacheDir 'vlc-extract'
    if (Test-Path -LiteralPath $extract) { Remove-Item -Recurse -Force -LiteralPath $extract }
    Expand-Archive -LiteralPath $archive -DestinationPath $extract -Force

    $root = Join-Path $extract "vlc-$VlcVersion"
    if (-not (Test-Path -LiteralPath $root)) {
        $root = Get-ChildItem -LiteralPath $extract -Directory | Select-Object -First 1 -ExpandProperty FullName
    }
    New-Item -ItemType Directory -Force -Path $VlcDir | Out-Null
    Copy-Item -Path (Join-Path $root '*') -Destination $VlcDir -Recurse -Force
    if (-not (Test-Path -LiteralPath $vlcExe)) { throw 'vlc.exe was not found in the extracted VLC archive.' }
    Write-Host "  VLC ready: $vlcExe"
} else {
    Write-Host "VLC already present: $vlcExe"
}

Write-Host ''
Write-Host 'Playback engines are ready:'
Write-Host "  mpv  $mpvExe"
Write-Host "  vlc  $vlcExe"
Write-Host ''
Write-Host 'Licences for both engines ship inside their folders (VLC: COPYING.txt) and are listed in THIRD_PARTY_NOTICES.md.'
