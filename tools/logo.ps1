# Makes assets/logo.ico out of assets/logo.svg: tools/logo.ps1 [-Preview out.png]. With -Theme for the body, from corner to
# corner, and for what's on it, it's the logo of a theme: see logos.ps1.
# Only knows what that drawing uses: rectangles with round corners, plain or with one gradient from the first corner to the last.
# Edges go to whole pixels, so that it's sharp in the small sizes too. Run it after changing the drawing.
param([string]$From = "$PSScriptRoot\..\assets\logo.svg", [string]$To = "$PSScriptRoot\..\assets\logo.ico", [string]$Preview, [string[]]$Theme)
Add-Type -AssemblyName System.Drawing
$drawing = Get-Content -Raw $From
foreach ($i in 0..2) { if ($Theme) { $drawing = $drawing.Replace(('#ff9a2e', '#f04a12', '#ffffff')[$i], $Theme[$i]) } }
$svg = ([xml]$drawing).svg
$whole = [float]$svg.viewBox.Split(' ')[2]
$colors = @{}
foreach ($one in $svg.defs.linearGradient) { $colors["url(#$($one.id))"] = $one.stop.'stop-color' }
function New-Picture([int]$size) {
    $picture = [Drawing.Bitmap]::new($size, $size, 'Format32bppArgb')
    $canvas = [Drawing.Graphics]::FromImage($picture); $canvas.SmoothingMode = 'AntiAlias'; $canvas.PixelOffsetMode = 'Half'
    $scale = $size / $whole
    foreach ($rect in $svg.rect) {
        $left, $top = $rect.x, $rect.y | ForEach-Object { [math]::Round([float]$_ * $scale, [MidpointRounding]::AwayFromZero) }
        $right = [math]::Round(([float]$rect.x + [float]$rect.width) * $scale, [MidpointRounding]::AwayFromZero)
        $bottom = [math]::Round(([float]$rect.y + [float]$rect.height) * $scale, [MidpointRounding]::AwayFromZero)
        $wide, $tall = ($right - $left), ($bottom - $top)
        $round = [math]::Min([float]$rect.rx * 2 * $scale, [math]::Min($wide, $tall))
        $shape = [Drawing.Drawing2D.GraphicsPath]::new()
        $shape.AddArc($left, $top, $round, $round, 180, 90); $shape.AddArc($right - $round, $top, $round, $round, 270, 90)
        $shape.AddArc($right - $round, $bottom - $round, $round, $round, 0, 90); $shape.AddArc($left, $bottom - $round, $round, $round, 90, 90)
        $shape.CloseFigure()
        $alpha = if ($rect.'fill-opacity') { [int](255 * [float]$rect.'fill-opacity') } else { 255 }
        $pair = if ($colors[$rect.fill]) { $colors[$rect.fill] } else { $rect.fill, $rect.fill }
        $first, $last = $pair | ForEach-Object { [Drawing.Color]::FromArgb($alpha, [Drawing.ColorTranslator]::FromHtml($_)) }
        $box = [Drawing.RectangleF]::new($left - 1, $top - 1, $wide + 2, $tall + 2)
        $canvas.FillPath([Drawing.Drawing2D.LinearGradientBrush]::new($box, $first, $last, 45.0), $shape)
    }
    $canvas.Dispose(); $picture
}
$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$pictures = foreach ($size in $sizes) {
    $bytes = [IO.MemoryStream]::new(); (New-Picture $size).Save($bytes, [Drawing.Imaging.ImageFormat]::Png); , $bytes.ToArray()
}
$file = [IO.MemoryStream]::new(); $out = [IO.BinaryWriter]::new($file)
$out.Write([uint16]0); $out.Write([uint16]1); $out.Write([uint16]$sizes.Count)
$at = 6 + 16 * $sizes.Count
foreach ($i in 0..($sizes.Count - 1)) {
    # 256 is written as 0.
    $out.Write([byte]($sizes[$i] % 256)); $out.Write([byte]($sizes[$i] % 256)); $out.Write([uint16]0)
    $out.Write([uint16]1); $out.Write([uint16]32); $out.Write([uint32]$pictures[$i].Length); $out.Write([uint32]$at)
    $at += $pictures[$i].Length
}
foreach ($one in $pictures) { $out.Write([byte[]]$one) }
[IO.File]::WriteAllBytes([IO.Path]::GetFullPath($To), $file.ToArray())
if ($Preview) {
    # On a light and a dark taskbar, in their own sizes, and the small ones again eight times as large.
    $sheet = [Drawing.Bitmap]::new(1000, 600); $canvas = [Drawing.Graphics]::FromImage($sheet)
    foreach ($row in 0, 1) {
        $canvas.FillRectangle([Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml(('#e8eef4', '#1c1c1c')[$row])), 0, 300 * $row, 1000, 300)
        $canvas.InterpolationMode = 'NearestNeighbor'; $canvas.PixelOffsetMode = 'Half'
        $x = 20
        foreach ($size in 16, 24, 32) { $canvas.DrawImage((New-Picture $size), $x, 300 * $row + 40, $size, $size); $x += $size + 20 }
        $canvas.DrawImage((New-Picture 16), 180, 300 * $row + 22, 256, 256); $canvas.DrawImage((New-Picture 32), 456, 300 * $row + 22, 256, 256)
        $canvas.DrawImage((New-Picture 256), 732, 300 * $row + 22, 256, 256)
    }
    $sheet.Save($Preview)
}
