# Generates the Max Player application icons (PNG set + Windows ICO).
# Requires Windows PowerShell / .NET (System.Drawing).
param(
    [string]$OutDir = (Join-Path $PSScriptRoot '..\src-tauri\icons')
)

Add-Type -AssemblyName System.Drawing
$OutDir = [System.IO.Path]::GetFullPath($OutDir)
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

function New-RoundedRect {
    param([single]$X, [single]$Y, [single]$W, [single]$H, [single]$R)
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $R * 2
    $path.AddArc($X, $Y, $d, $d, 180, 90)
    $path.AddArc($X + $W - $d, $Y, $d, $d, 270, 90)
    $path.AddArc($X + $W - $d, $Y + $H - $d, $d, $d, 0, 90)
    $path.AddArc($X, $Y + $H - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    return $path
}

function New-IconBitmap {
    param([int]$Size)
    $bmp = New-Object System.Drawing.Bitmap($Size, $Size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)

    $pad = [single]($Size * 0.055)
    $rect = New-Object System.Drawing.RectangleF($pad, $pad, [single]($Size - 2 * $pad), [single]($Size - 2 * $pad))
    $radius = [single]($Size * 0.225)
    $path = New-RoundedRect $rect.X $rect.Y $rect.Width $rect.Height $radius

    $c1 = [System.Drawing.Color]::FromArgb(255, 124, 92, 255)
    $c2 = [System.Drawing.Color]::FromArgb(255, 42, 169, 255)
    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush($rect, $c1, $c2, 48.0)
    $g.FillPath($brush, $path)

    # Soft highlight in the upper left.
    $hl = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(38, 255, 255, 255))
    $hlPath = New-RoundedRect $pad ([single]($pad - $Size * 0.02)) ([single]($Size * 0.52)) ([single]($Size * 0.40)) ([single]($Size * 0.16))
    $g.FillPath($hl, $hlPath)

    # Play triangle.
    $tri = @(
        (New-Object System.Drawing.PointF([single]($Size * 0.385), [single]($Size * 0.275))),
        (New-Object System.Drawing.PointF([single]($Size * 0.385), [single]($Size * 0.725))),
        (New-Object System.Drawing.PointF([single]($Size * 0.735), [single]($Size * 0.50)))
    )
    $white = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(250, 255, 255, 255))
    $g.FillPolygon($white, [System.Drawing.PointF[]]$tri)

    # Small accent rounded square at bottom right (keeps the mark recognisable at 16px).
    $dot = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(235, 255, 214, 102))
    $dotSize = [single]($Size * 0.15)
    $dotPad = [single]($Size * 0.105)
    $dotPath = New-RoundedRect ([single]($Size - $pad - $dotSize - $dotPad * 0.25)) ([single]($Size - $pad - $dotSize - $dotPad * 0.25)) $dotSize $dotSize ([single]($dotSize * 0.32))
    $g.FillPath($dot, $dotPath)

    $g.Dispose()
    $brush.Dispose()
    $hl.Dispose()
    $hlPath.Dispose()
    $white.Dispose()
    $dot.Dispose()
    $dotPath.Dispose()
    $path.Dispose()
    return $bmp
}

$pngSizes = @(16, 24, 32, 48, 64, 128, 256, 512)
$pngData = @{}
foreach ($s in $pngSizes) {
    $bmp = New-IconBitmap -Size $s
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $bytes = $ms.ToArray()
    $pngData[$s] = $bytes
    $name = switch ($s) {
        512 { 'icon.png' }
        256 { '128x128@2x.png' }
        default { "$($s)x$($s).png" }
    }
    # Tauri expects 32x32.png and 128x128.png under those exact names.
    if ($s -eq 256) { $name = 'icon-256.png' }
    [System.IO.File]::WriteAllBytes((Join-Path $OutDir $name), $bytes)
    if ($s -eq 128) { [System.IO.File]::WriteAllBytes((Join-Path $OutDir '128x128.png'), $bytes) }
    if ($s -eq 32) { [System.IO.File]::WriteAllBytes((Join-Path $OutDir '32x32.png'), $bytes) }
    $ms.Dispose()
    $bmp.Dispose()
}

# Multi-resolution ICO containing PNG-compressed frames (supported since Vista).
$icoSizes = @(16, 24, 32, 48, 64, 128, 256)
$count = $icoSizes.Count
$header = New-Object System.Collections.Generic.List[byte]
$header.AddRange([byte[]](0, 0, 1, 0))
$header.Add([byte]($count -band 0xFF))
$header.Add([byte](($count -shr 8) -band 0xFF))
$offset = 6 + 16 * $count
$entries = New-Object System.Collections.Generic.List[byte]
foreach ($s in $icoSizes) {
    $data = $pngData[$s]
    $entries.Add([byte]$(if ($s -ge 256) { 0 } else { $s }))
    $entries.Add([byte]$(if ($s -ge 256) { 0 } else { $s }))
    $entries.Add([byte]0)
    $entries.Add([byte]0)
    $entries.Add([byte]1)
    $entries.Add([byte]0)
    $entries.Add([byte]32)
    $entries.Add([byte]0)
    $sizeBytes = [BitConverter]::GetBytes([uint32]$data.Length)
    $offBytes = [BitConverter]::GetBytes([uint32]$offset)
    $entries.AddRange([byte[]]$sizeBytes)
    $entries.AddRange([byte[]]$offBytes)
    $offset += $data.Length
}
$ico = New-Object System.Collections.Generic.List[byte]
$ico.AddRange($header)
$ico.AddRange($entries)
foreach ($s in $icoSizes) { $ico.AddRange([byte[]]$pngData[$s]) }
[System.IO.File]::WriteAllBytes((Join-Path $OutDir 'icon.ico'), $ico.ToArray())

Write-Host "Icons written to $OutDir"
