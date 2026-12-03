# Run with Windows PowerShell to regenerate the shared Explorer and tray icon.
[CmdletBinding()]
param([string] $Output)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
if (!$Output) { $Output = Join-Path $PSScriptRoot '..\icon_ScreenShotTool.ico' }

function New-IconPath([float] $left, [float] $top, [float] $size, [float] $radius) {
    $path = [Drawing.Drawing2D.GraphicsPath]::new()
    $right = $left + $size
    $bottom = $top + $size
    $diameter = 2 * $radius
    $path.AddArc($left, $top, $diameter, $diameter, 180, 90)
    $path.AddArc(($right - $diameter), $top, $diameter, $diameter, 270, 90)
    $path.AddArc(($right - $diameter), ($bottom - $diameter), $diameter, $diameter, 0, 90)
    $path.AddArc($left, ($bottom - $diameter), $diameter, $diameter, 90, 90)
    $path.CloseFigure()
    return $path
}

function New-IconFrame([int] $size) {
    $sourceSize = [Math]::Max(256, $size)
    $master = [Drawing.Bitmap]::new($sourceSize, $sourceSize, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $graphics = [Drawing.Graphics]::FromImage($master)
    $tile = New-IconPath 4 4 120 29
    $border = New-IconPath 6 6 116 27
    $cream = [Drawing.Color]::FromArgb(255, 246, 225)
    $apricot = [Drawing.Color]::FromArgb(255, 181, 112)
    $tileInk = [Drawing.Drawing2D.LinearGradientBrush]::new(
        [Drawing.Rectangle]::new(4, 4, 120, 120), [Drawing.Color]::FromArgb(174, 83, 47),
        [Drawing.Color]::FromArgb(52, 29, 24), 65)
    $rim = [Drawing.Pen]::new([Drawing.Color]::FromArgb(154, 253, 166, 100), 2)
    $bracket = [Drawing.Pen]::new($cream, $(if ($size -le 24) { 9 } else { 7 }))
    $bracket.StartCap = $bracket.EndCap = [Drawing.Drawing2D.LineCap]::Round
    $bracket.LineJoin = [Drawing.Drawing2D.LineJoin]::Round
    $sun = [Drawing.SolidBrush]::new($cream)
    $peak = [Drawing.SolidBrush]::new($apricot)
    $fold = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(220, 112, 62))
    try {
        $graphics.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
        $graphics.ScaleTransform(($sourceSize / 128.0), ($sourceSize / 128.0))
        $graphics.FillPath($tileInk, $tile)
        if ($size -ge 24) { $graphics.DrawPath($rim, $border) }

        # Rotate one crop corner to keep the aperture optically centered in all sizes.
        $corner = [Drawing.PointF[]]@(
            [Drawing.PointF]::new(29, 48), [Drawing.PointF]::new(29, 29), [Drawing.PointF]::new(48, 29))
        for ($quarter = 0; $quarter -lt 4; $quarter++) {
            $state = $graphics.Save()
            $graphics.TranslateTransform(64, 64)
            $graphics.RotateTransform(90 * $quarter)
            $graphics.TranslateTransform(-64, -64)
            $graphics.DrawLines($bracket, $corner)
            $graphics.Restore($state)
        }

        $mountain = [Drawing.PointF[]]@(
            [Drawing.PointF]::new(40, 86), [Drawing.PointF]::new(62, 59),
            [Drawing.PointF]::new(73, 71), [Drawing.PointF]::new(84, 60),
            [Drawing.PointF]::new(90, 86))
        if ($size -le 24) {
            $mountain = [Drawing.PointF[]]@([Drawing.PointF]::new(41, 85),
                [Drawing.PointF]::new(64, 59), [Drawing.PointF]::new(88, 85))
        }
        $graphics.FillPolygon($peak, $mountain)
        if ($size -gt 24) {
            $plane = [Drawing.PointF[]]@([Drawing.PointF]::new(62, 59),
                [Drawing.PointF]::new(86, 86), [Drawing.PointF]::new(70, 86))
            $graphics.FillPolygon($fold, $plane)
        }
        $graphics.FillEllipse($sun, 74, 41, 13, 13)

        $frame = [Drawing.Bitmap]::new($size, $size, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
        $sampler = [Drawing.Graphics]::FromImage($frame)
        $png = [IO.MemoryStream]::new()
        try {
            $sampler.CompositingMode = [Drawing.Drawing2D.CompositingMode]::SourceCopy
            $sampler.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $sampler.PixelOffsetMode = [Drawing.Drawing2D.PixelOffsetMode]::Half
            $sampler.DrawImage($master, 0, 0, $size, $size)
            $frame.Save($png, [Drawing.Imaging.ImageFormat]::Png)
            return , $png.ToArray()
        } finally {
            $png.Dispose()
            $sampler.Dispose()
            $frame.Dispose()
        }
    } finally {
        foreach ($resource in @($graphics, $tile, $border, $tileInk, $rim, $bracket, $sun, $peak, $fold, $master)) {
            $resource.Dispose()
        }
    }
}

$sizes = @(16, 20, 24, 32, 40, 48, 64, 96, 256)
$frames = foreach ($size in $sizes) { , (New-IconFrame $size) }
$stream = [IO.MemoryStream]::new()
$writer = [IO.BinaryWriter]::new($stream)
try {
    $writer.Write([uint16] 0)
    $writer.Write([uint16] 1)
    $writer.Write([uint16] $sizes.Count)
    $offset = 6 + 16 * $sizes.Count
    for ($i = 0; $i -lt $sizes.Count; $i++) {
        $edge = [byte] ($sizes[$i] % 256)
        $writer.Write($edge)
        $writer.Write($edge)
        $writer.Write([uint16] 0)
        $writer.Write([uint16] 1)
        $writer.Write([uint16] 32)
        $writer.Write([uint32] $frames[$i].Length)
        $writer.Write([uint32] $offset)
        $offset += $frames[$i].Length
    }
    foreach ($frame in $frames) { $writer.Write([byte[]] $frame) }
    [IO.File]::WriteAllBytes($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output), $stream.ToArray())
} finally {
    $writer.Dispose()
    $stream.Dispose()
}
