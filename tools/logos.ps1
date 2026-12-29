# Makes assets/logos/<theme>.ico, the logo in the colours of each preset: tools/logos.ps1 [-Sheet out.png]
# Run it after changing the drawing or a preset. A new preset needs one, which a test checks.
param([string]$Sheet)
Add-Type -AssemblyName System.Drawing
$to = "$PSScriptRoot\..\assets\logos"
$null = New-Item -ItemType Directory -Force $to
$source = Get-Content -Raw "$PSScriptRoot\..\crates\core\src\presets.rs"
$names = foreach ($theme in ($source -split '(?m)^    Theme \{' | Select-Object -Skip 1)) {
    $name = [regex]::Match($theme, 'name: "(.+?)"').Groups[1].Value
    $rgb = { '#' + [regex]::Match($theme, "\b$($args[0]): Rgb\(0x(\w+)\)").Groups[1].Value }
    # The drawing itself is in the colours of the first one.
    $colors = if ($name -ne 'tau') { (& $rgb volume_end), (& $rgb volume_start), (& $rgb bg) }
    & "$PSScriptRoot\logo.ps1" -To "$to\$name.ico" -Theme $colors
    $name
}
if ($Sheet) {
    # Each large, and as it's seen on a light and a dark taskbar.
    $wide, $tall = 230, 150
    $picture = [Drawing.Bitmap]::new($wide * 5, $tall * 2); $canvas = [Drawing.Graphics]::FromImage($picture)
    $canvas.Clear([Drawing.ColorTranslator]::FromHtml('#808890')); $canvas.TextRenderingHint = 'AntiAlias'
    $font = [Drawing.Font]::new('Segoe UI', 10)
    foreach ($i in 0..($names.Count - 1)) {
        $x, $y = ($wide * ($i % 5)), ($tall * [math]::Floor($i / 5))
        $draw = { param($size, $left, $top) $canvas.DrawImage([Drawing.Icon]::new("$to\$($names[$i]).ico", $size, $size).ToBitmap(), $x + $left, $y + $top, $size, $size) }
        & $draw 64 16 22
        foreach ($row in 0, 1) {
            $canvas.FillRectangle([Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml(('#e8eef4', '#1c1c1c')[$row])), $x + 100, $y + 14 + 42 * $row, 110, 40)
            & $draw 32 108 (18 + 42 * $row); & $draw 24 148 (22 + 42 * $row); & $draw 16 182 (26 + 42 * $row)
        }
        $canvas.DrawString($names[$i], $font, [Drawing.Brushes]::White, $x + 14, $y + 108)
    }
    $picture.Save($Sheet)
}
