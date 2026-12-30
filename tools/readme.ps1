# Makes the README's pictures of the bar and its flyouts: tools/readme.ps1 folder [-Exe ..]
# On a backdrop of its own, with stand-in songs and devices, so nothing of whoever runs it gets in. About 40 seconds at the bottom of the main monitor.
# Look at them before they're published. `flyout.ps1` finds sections in up to three groups; with more it opens another one, with real data.
# The settings' pictures come from tests: TEST_PICTURES=folder cargo test -p quartz --test panel --test looks --test tiling
param([Parameter(Mandatory)][string]$Out, [string]$Exe = "$PSScriptRoot\..\target\release\quartz.exe")
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
if (-not ('Dpi' -as [type])) { Add-Type 'using System;using System.Runtime.InteropServices;public class Dpi{[DllImport("user32.dll")]public static extern bool SetThreadDpiAwarenessContext(IntPtr v);}' }
[void][Dpi]::SetThreadDpiAwarenessContext([IntPtr](-4))
$Out = (New-Item -ItemType Directory -Force $Out).FullName
$temp = (New-Item -ItemType Directory -Force (Join-Path ([IO.Path]::GetTempPath()) "quartz-readme-$PID")).FullName

function New-Blobs($path, $width, $height, $ground, $blobs) {
    $picture = [Drawing.Bitmap]::new($width, $height); $canvas = [Drawing.Graphics]::FromImage($picture); $canvas.SmoothingMode = 'AntiAlias'
    $canvas.Clear([Drawing.ColorTranslator]::FromHtml($ground))
    foreach ($blob in $blobs) {
        $color, $x, $y, $size = $blob; $color = [Drawing.ColorTranslator]::FromHtml($color)
        $shape = [Drawing.Drawing2D.GraphicsPath]::new(); $shape.AddEllipse([int](($x - $size) * $width), [int]($y * $height - $size * $width), [int](2 * $size * $width), [int](2 * $size * $width))
        $brush = [Drawing.Drawing2D.PathGradientBrush]::new($shape); $brush.CenterColor = $color; $brush.SurroundColors = @([Drawing.Color]::FromArgb(0, $color))
        $canvas.FillPath($brush, $shape)
    }
    $picture.Save($path); $picture.Dispose()
}
$screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$width = [Math]::Min(1800, $screen.Width); $height = [Math]::Min(900, $screen.Height)
$left = $screen.Left + [int](($screen.Width - $width) / 2); $top = $screen.Bottom - $height
New-Blobs "$temp\back.png" $width $height '#1b1b3a' @(('#f38ba8', .18, .95, .32), ('#89b4fa', .5, .55, .34), ('#cba6f7', .8, 1.0, .33), ('#fab387', .36, 1.1, .2), ('#74c7ec', .97, .4, .25))
New-Blobs "$temp\cover.png" 320 320 '#2b1055' @(('#ff6fb5', .25, .3, .6), ('#b8326e', .8, .75, .55), ('#5a3fb0', .85, .1, .5))
@"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Windows.Forms.Primitives, System.ComponentModel.Primitives, System.Drawing.Primitives 'using System.Windows.Forms;public class Back:Form{protected override bool ShowWithoutActivation=>true;protected override CreateParams CreateParams{get{var p=base.CreateParams;p.ExStyle|=0x08000088;return p;}}}'
[void][Windows.Forms.Application]::SetHighDpiMode('PerMonitorV2')
`$form = [Back]::new(); `$form.FormBorderStyle = 'None'; `$form.StartPosition = 'Manual'; `$form.AutoScaleMode = 'None'
`$form.Bounds = [Drawing.Rectangle]::new($left, $top, $width, $height); `$form.BackgroundImage = [Drawing.Image]::FromFile('$temp\back.png')
[Windows.Forms.Application]::Run(`$form)
"@ | Set-Content "$temp\back.ps1"

$song = @{ app = 'spotify.exe'; title = 'Glass Garden'; artist = 'The Example Band'; album = 'Prisms'; position = 83; end = 214; cover = "$temp\cover.png" }
$playing = ConvertTo-Json -Compress @($song)
$devices = ConvertTo-Json -Compress @(@{ id = 'a'; name = 'Headphones'; about = 'USB Audio'; percent = 42; default = $true; form = 'headphones' }, @{ id = 'b'; name = 'Speakers'; about = 'Desktop Audio'; percent = 65 },
    @{ id = 'm'; name = 'Microphone'; about = 'USB Audio'; input = $true; percent = 80; default = $true })
$drives = @{ letter = 'C:'; name = 'System'; free = 412GB; total = 1000GB }, @{ letter = 'D:'; name = 'Data'; free = 338GB; total = 1000GB }
ConvertTo-Json -Compress -Depth 4 @{ processor = 23; speed = 3500; cores = 8; threads = 16; memory = @(20GB, 32GB); swap = @(1GB, 8GB)
    history = @(0..60 | ForEach-Object { , @((8 + 15 * [Math]::Exp(-[Math]::Pow(($_ - 40) / 9, 2))), 62) }); disks = $drives
    processes = @(, @('browser', 14, 12.4, 3GB)) + @(, @('editor', 1, 6.1, 1GB)); name = 'EXAMPLE-PC'; system = 'Windows 11 Pro'; uptime = 273600 } | Set-Content "$temp\system.json"
ConvertTo-Json -Compress -Depth 4 @{ adapters = @(@{ name = 'Ethernet'; kind = 'wired'; main = $true; ipv4 = @('192.0.2.10'); gateway = @('192.0.2.1'); dns = @('192.0.2.53') }); history = @(, @(2e6, 1e5)) } | Set-Content "$temp\network.json"
# Made-up events, so the calendar has its dots. Days are counted from 1970; `repeat` and `color` as in `home/own.rs`.
$day = ([datetime]'2026-12-31' - [datetime]'1970-01-01').Days
$events = @(@(-30, $null, 'monthly', 2, 'Rent'), @(-27, 1080, 'weekly', 4, 'Volleyball'), @(-24, 570, 'weekly', 5, 'Stand-up'), @(-13, $null, 'yearly', 7, "Sam's birthday"),
    @(-3, 840, 'never', 3, 'Dentist'), @(0, 660, 'never', 0, 'Call with Alex'), @(0, 1200, 'yearly', 1, "New Year's Eve dinner"))
$id = 0
ConvertTo-Json -Compress -Depth 4 @{ events = @($events | ForEach-Object { $id++; $one = @{ id = $id; day = $day + $_[0]; repeat = $_[2]; color = $_[3]; title = $_[4] }; if ($null -ne $_[1]) { $one.at = $_[1] }; $one }) } | Set-Content "$temp\home.json"
# For each of them, so that nothing real shows whichever opens.
$standins = @{ Playing = $playing; Devices = $devices; Network = "$temp\network.json"; System = "$temp\system.json"; Around = 24; Exe = $Exe }
$look = 'bar.direction=bottom', 'skin=glass', 'glass.tint=0.55', 'media.joinClock=true', 'arrangement={"left":null,"middle":[["clock","media"],["volume","network"],["cpu","memory","disk","power"]],"right":null}'

& "$PSScriptRoot\alone.ps1" {
    $back = Start-Process pwsh "-NoProfile -File `"$temp\back.ps1`"" -WindowStyle Hidden -PassThru
    Start-Sleep 6
    try {
        $before = @{}
        foreach ($one in 'mocha', 'latte') {
            $with = @{ QUARTZ_HOME = "$temp\$one"; QUARTZ_PRETEND = 'pointer'; QUARTZ_GLAZEWM_PORT = '1'; QUARTZ_PLAYING = $playing; QUARTZ_MONITOR = 'primary' }
            foreach ($name in $with.Keys) { $before[$name] = [Environment]::GetEnvironmentVariable($name); Set-Item "env:$name" $with[$name] }
            foreach ($set in $look + "theme.preset=catppuccin-$one") { $path, $value = $set -split '=', 2; & $Exe set $path $value | Out-Null }
            $bar = Start-Process $Exe -PassThru; Start-Sleep 4
            try { & "$PSScriptRoot\look.ps1" "$Out\bar-$one.png" -Zoom 1 -Exe $Exe; & $Exe quit | Out-Null }
            finally {
                if (-not $bar.WaitForExit(3000)) { Stop-Process -Id $bar.Id }
                foreach ($name in $before.Keys) { [Environment]::SetEnvironmentVariable($name, $before[$name]) }
            }
        }
        $all = $look + 'theme.preset=catppuccin-mocha'
        & "$PSScriptRoot\flyout.ps1" "$Out\home.png" -Section clock -Today 2026-12-31 -Kept "$temp\home.json" -Set $all @standins
        & "$PSScriptRoot\flyout.ps1" "$Out\volume.png" -Section volume -Set $all @standins
        & "$PSScriptRoot\flyout.ps1" "$Out\system.png" -Section cpu -Set $all @standins
        # A city that's nobody's here, with its real weather and map.
        $there = 'bar.direction=bottom', 'skin=glass', 'glass.tint=0.55', 'theme.preset=catppuccin-mocha', 'weather.place=London', 'arrangement={"left":null,"middle":[["clock"],["weather"],["power"]],"right":null}'
        & "$PSScriptRoot\flyout.ps1" "$Out\weather.png" -Section weather -Set $there -Wait 6000 -Exe $Exe
    } finally { Stop-Process -Id $back.Id; [void]$back.WaitForExit(5000) }
}
Remove-Item -Recurse $temp
