# Saves pictures of a flyout, opened in a bar of its own that does nothing to the sound or a player:
# tools/flyout.ps1 out.png [-Section volume] [-Set skin=glass,theme.preset=nord] [-Devices json] [-Playing json] [-Today 2026-12-27] [-Network file.json] [-System file.json] [-Keys 9,9] [-Zoom 2] [-Kept home.json]
# Run it inside tools/alone.ps1. -Exe takes another build. -Around has that much of what's beside it in the picture, for its shadow; put
# a window of your own there first. -Hover and -Down put the pointer on a part, by its place in the status, or press there.
param([Parameter(Mandatory)][string]$Out, [string]$Section = 'volume', [string[]]$Set = @(), [string]$Devices, [string]$Playing, [string]$Today, [string]$Network, [string]$System, [string]$Kept,
    [int[]]$Keys = @(), [int]$Zoom = 1, [int]$Wait = 700, [int]$Around = 0, [int]$Hover = -1, [int]$Down = -1, [string]$Exe = "$PSScriptRoot\..\target\debug\quartz.exe")
if (-not ('Post' -as [type])) { Add-Type 'using System;using System.Runtime.InteropServices;public class Post{[DllImport("user32.dll")]public static extern bool PostMessageW(IntPtr w,uint m,IntPtr a,IntPtr b);[DllImport("user32.dll")]public static extern bool SetThreadDpiAwarenessContext(IntPtr v);}' }
[void][Post]::SetThreadDpiAwarenessContext([IntPtr](-4))
$home_ = Join-Path ([IO.Path]::GetTempPath()) "quartz-look-$PID"
New-Item -ItemType Directory -Force $home_ | Out-Null
if ($Kept) { Copy-Item $Kept "$home_\home.json" }
$before = @{}
$with = @{ QUARTZ_HOME = $home_; QUARTZ_PRETEND = 'pointer'; QUARTZ_GLAZEWM_PORT = '1' }
if ($Devices) { $with.QUARTZ_DEVICES = $Devices }
if ($Playing) { $with.QUARTZ_PLAYING = $Playing }
if ($Today) { $with.QUARTZ_TODAY = $Today }
if ($Network) { $with.QUARTZ_NETWORK = $Network }
if ($System) { $with.QUARTZ_SYSTEM = $System }
foreach ($name in $with.Keys) { $before[$name] = [Environment]::GetEnvironmentVariable($name); Set-Item "env:$name" $with[$name] }
try {
    foreach ($one in $Set) { $path, $value = $one -split '=', 2; & $Exe set $path $value | Out-Null }
    $bar = Start-Process $Exe -PassThru
    $ask = { & $Exe status 2>$null | Out-String | ConvertFrom-Json -ErrorAction SilentlyContinue }
    Start-Sleep -Milliseconds 1500
    # One that has to ask for something first comes late.
    foreach ($try in 1..40) {
        $status = & $ask
        $item = $status.items | Where-Object item -eq $Section
        if ($item) { break }
        Start-Sleep -Milliseconds 250
    }
    $island = $status.islands[$item.island - 3 + $status.islands.Count]
    $x = [int]($island[0] + $item.x + $item.width / 2 - $status.window[0])
    if ($Section -eq 'media') { $x = [int]($island[0] + $item.x + $item.width - 30 - $status.window[0]) }
    foreach ($message in 0x201, 0x202) { [void][Post]::PostMessageW([IntPtr]$status.input, $message, [IntPtr]::Zero, [IntPtr]((20 -shl 16) -bor $x)) }
    Start-Sleep -Milliseconds 300
    $status = & $ask
    foreach ($key in $Keys) { [void][Post]::PostMessageW([IntPtr]$status.flyout.handle, 0x100, [IntPtr]$key, [IntPtr]::Zero); Start-Sleep -Milliseconds 30 }
    Start-Sleep -Milliseconds $Wait
    $status = & $ask
    $place = $status.flyout.place
    foreach ($at in ($Hover, 0x200), ($Down, 0x201)) {
        if ($at[0] -lt 0) { continue }
        $on = $status.flyout.parts[$at[0]].place; $from = $status.flyout.window
        $point = ([int]($on[1] + $on[3] / 2 - $from[1]) -shl 16) -bor [int]($on[0] + $on[2] / 2 - $from[0])
        [void][Post]::PostMessageW([IntPtr]$status.flyout.handle, $at[1], [IntPtr]::Zero, [IntPtr]$point)
        Start-Sleep -Milliseconds $(if ($at[1] -eq 0x201) { 90 } else { 300 })
    }
    & $PSScriptRoot\shot.ps1 $Out -X ($place[0] - $Around) -Y ($place[1] - $Around) -Width ($place[2] + 2 * $Around) -Height ($place[3] + 2 * $Around) -Zoom $Zoom
    & $Exe quit | Out-Null
    Get-Content "$home_\quartz.log" | Where-Object { $_ -match 'failed|crashed' }
} finally {
    if ($bar -and -not $bar.HasExited) { Stop-Process -Id $bar.Id }
    foreach ($name in $before.Keys) { Set-Item "env:$name" $before[$name] }
    Remove-Item -Recurse -Force $home_ -ErrorAction SilentlyContinue
}
