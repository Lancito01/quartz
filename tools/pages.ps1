# Goes through the settings window and saves pictures: tools/pages.ps1 folder [-Exe ..] [-Monitor \\.\DISPLAY1] [-SettingsMonitor \\.\DISPLAY2]
# Starts a bar with its own settings folder, and stops it again. Takes about 20 seconds. It leaves the focus, the pointer,
# the sound and the player alone. The bar shows on the main monitor and the settings on the one with the pointer, as the owner asked.
param([Parameter(Mandatory)][string]$Out, [string]$Exe = "$PSScriptRoot\..\target\debug\quartz.exe", [string]$Monitor = 'primary', [string]$SettingsMonitor = 'pointer',
    [string]$Settings = '{"sections":{"disk":true},"keys":{"mute":"Ctrl+Alt+Shift+F13","next":"Ctrl+Alt+Shift+F13"}}')
Add-Type -AssemblyName System.Drawing
if (-not ('Pages' -as [type])) { Add-Type 'using System;using System.Runtime.InteropServices;public class Pages{public struct R{public int l,t,r,b;}[DllImport("user32.dll")]public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);[DllImport("user32.dll")]public static extern bool SetThreadDpiAwarenessContext(IntPtr v);[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out R r);}' }
[void][Pages]::SetThreadDpiAwarenessContext([IntPtr](-4))
$env:QUARTZ_HOME = New-Item -ItemType Directory -Force "$Out\home"
Set-Content "$Out\home\config.json" $Settings
$env:QUARTZ_PRETEND = 'pointer'; $env:QUARTZ_MONITOR = $Monitor; $env:QUARTZ_SETTINGS_MONITOR = $SettingsMonitor
function Read-Places { (& $Exe status | Out-String | ConvertFrom-Json).settings.places }
function Save-Window($name) {
    $r = [Pages+R]::new(); [void][Pages]::GetWindowRect($window, [ref]$r)
    $shot = [Drawing.Bitmap]::new($r.r - $r.l, $r.b - $r.t)
    [Drawing.Graphics]::FromImage($shot).CopyFromScreen($r.l, $r.t, 0, 0, $shot.Size)
    $shot.Save("$Out\$name.png"); $shot.Dispose()
}
function Send-Mouse($message, $down, $x, $y) { [void][Pages]::PostMessage($window, $message, [IntPtr]$down, [IntPtr](($y -shl 16) -bor $x)) }
function Send-Click($place) {
    $p = (Read-Places).$place; $x = $p[0] + [int]($p[2] / 2); $y = $p[1] + [int]($p[3] / 2)
    Send-Mouse 0x201 1 $x $y; Send-Mouse 0x202 0 $x $y
}
function Join-Pictures($name, $from) {
    $all = $from | ForEach-Object { [Drawing.Image]::FromFile("$Out\$_.png") }
    $sheet = [Drawing.Bitmap]::new([int]($all | Measure-Object Width -Sum).Sum, $all[0].Height)
    $canvas = [Drawing.Graphics]::FromImage($sheet); $x = 0
    foreach ($one in $all) { $canvas.DrawImage($one, $x, 0, $one.Width, $one.Height); $x += $one.Width; $one.Dispose() }
    $sheet.Save("$Out\$name.png")
}
Start-Process $Exe; Start-Sleep 3
try {
    & "$PSScriptRoot\look.ps1" "$Out\bar.png" -Zoom 2 -Exe $Exe
    [void](& $Exe settings); Start-Sleep 1
    $window = [IntPtr](& $Exe status | Out-String | ConvertFrom-Json).settings.window
    if ($window -eq [IntPtr]::Zero) { throw 'no settings window' }
    Save-Window appearance
    Send-Click 'page sections'; foreach ($i in 1..4) { Save-Window "switch$i" }
    Start-Sleep -Milliseconds 700; Save-Window sections
    # Held in the middle of a drag.
    $p = (Read-Places).'arrangement=cpu'; $y = $p[1] + 16
    Send-Mouse 0x201 1 ($p[0] + 16) $y; foreach ($i in 1..12) { Send-Mouse 0x200 1 ($p[0] + 16 - $i * 14) $y }
    Start-Sleep -Milliseconds 700; Save-Window drag; Send-Mouse 0x202 0 ($p[0] + 16) $y
    Send-Click 'arrangement=cpu'; Start-Sleep -Milliseconds 700; Save-Window cpu
    Send-Click 'page layout'; Start-Sleep -Milliseconds 700; Save-Window layout
    Send-Click 'page keys'; Start-Sleep -Milliseconds 700
    Send-Click 'keys.clickThrough=record'; Start-Sleep -Milliseconds 400; Save-Window keys
    Send-Click 'page config'; Start-Sleep -Milliseconds 700; Save-Window config
    # What the bar says about a click, and about clicks that go through it.
    $status = & $Exe status | Out-String | ConvertFrom-Json
    $volume = $status.items | Where-Object item -eq volume
    $bar = [IntPtr]$status.input
    $x = $status.islands[-1][0] - $status.window[0] + [int]($volume.x + $volume.width / 2)
    function Save-Bar($name) {
        $first = $status.islands[0]; $last = $status.islands[-1]
        & "$PSScriptRoot\shot.ps1" "$Out\$name.png" -X ($first[0] - 20) -Y ($first[1] - 60) -Width ($last[0] + $last[2] + 40 - $first[0]) -Height ($first[3] + 68) -Zoom 2
    }
    [void][Pages]::PostMessage($bar, 0x200, [IntPtr]0, [IntPtr]$x); Start-Sleep 1; Save-Bar tip
    [void][Pages]::PostMessage($bar, 0x2a3, [IntPtr]0, [IntPtr]0)
    [void](& $Exe click-through on); Start-Sleep 1; Save-Bar through; [void](& $Exe click-through off)
    [void](& $Exe skin glass); [void](& $Exe theme catppuccin-latte)
    Send-Click 'page appearance'; Start-Sleep -Milliseconds 700; Save-Window glass
}
finally {
    & $Exe quit
    Remove-Item Env:QUARTZ_HOME, Env:QUARTZ_PRETEND, Env:QUARTZ_MONITOR, Env:QUARTZ_SETTINGS_MONITOR
}
Join-Pictures sheet1 appearance, sections, drag
Join-Pictures sheet2 cpu, layout, keys, config, glass
Join-Pictures sheet3 switch1, switch2, switch3, switch4
Get-Content "$Out\home\quartz.log" -Tail 4
